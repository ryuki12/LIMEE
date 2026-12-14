//! ライブ変換の表示が、打鍵のたびに「A → B → A」と行き来する回数を測る。
//!
//! 文を 1 文字ずつ打つ。打つたびに辞書の結果が出て、ニューラルの答えが届くと差し替わる。
//! 届き方と、打鍵のあとの変換の規則（`Shown::continued` を使うか、毎回辞書か）を変えて、
//! すでに見せた部分が行き来する回数と、Enter で確定する文を数える。答えは、各接頭辞を
//! 先にニューラルに通して持っておく。規則を変えても同じ答えで比べられる。

use std::time::{Duration, Instant};

use lime_core::converter::Shown;
use lime_core::{Converter, Dictionary};

use crate::carry::{Carry, carry_by_count};
use crate::reversals::{Reversals, cells};
use crate::score::edit_distance;

/// 1 件の文を打つ過程。`answers[k - 1]` は、先頭 k 文字のかなへのニューラルの答え。
#[derive(Clone)]
pub struct Typing {
    pub kana: Vec<char>,
    pub answers: Vec<String>,
}

impl Typing {
    fn prefix(&self, chars: usize) -> String {
        self.kana[..chars].iter().collect()
    }

    fn answer(&self, chars: usize) -> &str {
        &self.answers[chars - 1]
    }
}

/// 打鍵のあとの、表示の更新の規則。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// 答えを使わない。今の LIMEE と同じ。
    DictionaryOnly,
    /// 打つたびに辞書で全体を変換し、答えが届いたら差し替える。
    NoCarry,
    /// 答えで決まった文節を残し、後ろを辞書で変換する。
    Carry(Carry),
    /// `Carry` と同じだが、消したときは辞書で全体を変換する。
    CarryUnlessDeleted(Carry),
}

/// 答えが、打鍵に対してどう届くか。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrival {
    /// 次の打鍵の前に届く。
    InTime,
    /// 次の打鍵のあとに届く。そのとき読みは 1 文字長い。`Session::refine` は、読みの先頭に
    /// あたる答えとして使う（`Carry::Boundary` だけ。数で持ち越す規則は古い答えを捨てる）。
    /// 最後の打鍵の答えは、次の打鍵がないので間に合う。
    OneKeyLate,
    /// 奇数文字目の答えは間に合い、偶数文字目の答えは 1 打鍵遅れる。
    Alternate,
}

impl Arrival {
    fn in_time(self, chars: usize, total: usize) -> bool {
        chars == total
            || match self {
                Arrival::InTime => true,
                Arrival::OneKeyLate => false,
                Arrival::Alternate => chars % 2 == 1,
            }
    }
}

/// 1 件を打ち終えるまでに起きたこと。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Outcome {
    pub reversals: usize,
    /// 答えが届いたときに動いた字数（編集距離）の合計。
    pub answer_jump: usize,
    /// 打鍵のたびに、すでに見せた字のうち、打った字のほかに動いた字数（編集距離から 1 を引いた値）の合計。
    pub key_churn: usize,
    pub answers: usize,
    /// 届いたとき、表示が何も変わらなかった答え。
    pub answers_unnoticed: usize,
}

struct Display<'a> {
    converter: &'a Converter<'a>,
    shown: Shown,
    /// 今の読み。
    kana: String,
    /// 数で持ち越す規則のために、答えで決まった先頭の文節の数。
    settled: usize,
    reversals: Reversals,
    text: String,
    outcome: Outcome,
    /// これ以降の更新だけを数える。
    counting: bool,
}

impl<'a> Display<'a> {
    fn new(converter: &'a Converter<'a>) -> Self {
        Display {
            converter,
            shown: Shown::plain(Vec::new()),
            kana: String::new(),
            settled: 0,
            reversals: Reversals::default(),
            text: String::new(),
            outcome: Outcome::default(),
            counting: true,
        }
    }

    fn show(&mut self, shown: Shown) {
        let text = shown.text();

        if text != self.text {
            self.reversals.see(&cells(&shown), self.counting);
            self.text = text;
        }
        self.shown = shown;
    }

    fn carried(&mut self, carry: Carry, kana: &str) -> Shown {
        match carry {
            Carry::Boundary => self.shown.continued(self.converter, kana),
            Carry::AllButLast(last) => {
                let (shown, settled) =
                    carry_by_count(self.converter, &self.shown, self.settled, kana, last);
                self.settled = settled;
                shown
            }
        }
    }

    fn key(&mut self, rule: Rule, kana: &str) {
        let deleting = kana.len() < self.shown.reading().len();
        let shown = match rule {
            Rule::DictionaryOnly | Rule::NoCarry => Shown::dictionary(self.converter, kana),
            Rule::Carry(carry) => self.carried(carry, kana),
            Rule::CarryUnlessDeleted(carry) if !deleting => self.carried(carry, kana),
            Rule::CarryUnlessDeleted(_) => Shown::dictionary(self.converter, kana),
        };
        self.kana = kana.to_owned();
        if self.counting && !self.text.is_empty() {
            let before = self.text.chars().collect::<Vec<_>>();
            let after = shown.text().chars().collect::<Vec<_>>();
            self.outcome.key_churn += edit_distance(&before, &after).saturating_sub(1);
        }
        self.show(shown);
    }

    /// `kana` の答え `surface` が届いた。`kana` は、今の読みか、その先頭。
    fn answer(&mut self, rule: Rule, kana: &str, surface: &str) {
        let boundary = matches!(
            rule,
            Rule::Carry(Carry::Boundary) | Rule::CarryUnlessDeleted(Carry::Boundary)
        );
        let refined = if boundary {
            self.shown
                .refined(self.converter, &self.kana, kana, surface)
        } else if kana == self.kana {
            self.shown.answered(self.converter, kana, surface)
        } else {
            None
        };
        let Some(shown) = refined else {
            return;
        };
        if self.counting {
            let before = self.text.chars().collect::<Vec<_>>();
            let after = shown.text().chars().collect::<Vec<_>>();
            let jump = edit_distance(&before, &after);
            self.outcome.answers += 1;
            self.outcome.answer_jump += jump;
            self.outcome.answers_unnoticed += usize::from(jump == 0);
        }
        self.settled = shown.segments().len();
        self.show(shown);
    }

    fn finish(mut self) -> (Outcome, String) {
        self.outcome.reversals = self.reversals.count;
        (self.outcome, self.text)
    }
}

/// 打つ。`missing` 個の末尾の打鍵の答えは、Enter までに届かない。
fn type_all(display: &mut Display, typing: &Typing, rule: Rule, arrival: Arrival, missing: usize) {
    let total = typing.kana.len();
    let mut late: Option<(String, &str)> = None;
    for chars in 1..=total {
        let kana = typing.prefix(chars);
        display.key(rule, &kana);
        if rule == Rule::DictionaryOnly {
            continue;
        }
        if let Some((earlier, surface)) = late.take() {
            display.answer(rule, &earlier, surface);
        }
        if chars + missing > total {
            continue;
        }
        if arrival.in_time(chars, total) {
            display.answer(rule, &kana, typing.answer(chars));
        } else {
            late = Some((kana, typing.answer(chars)));
        }
    }
}

/// 文を打ち終えるまでの行き来と、最後の表示。
pub fn type_sentence(
    dict: &Dictionary,
    typing: &Typing,
    rule: Rule,
    arrival: Arrival,
) -> (Outcome, String) {
    let converter = Converter::new(dict);
    let mut display = Display::new(&converter);
    type_all(&mut display, typing, rule, arrival, 0);
    display.finish()
}

/// 各接頭辞に、その答えだけを見せたときの行き来。読み直せない答えは、表示を変えない。
/// 辞書の変換を挟まないので、これより減らせない（ニューラルの答えが、読みを 1 文字足す
/// たびに変わる分）。
pub fn answers_only(dict: &Dictionary, typing: &Typing) -> Outcome {
    let converter = Converter::new(dict);
    let mut display = Display::new(&converter);
    for chars in 1..=typing.kana.len() {
        let kana = typing.prefix(chars);
        let dictionary = Shown::dictionary(&converter, &kana);
        if let Some(shown) = dictionary.answered(&converter, &kana, typing.answer(chars)) {
            display.show(shown);
        }
    }
    display.finish().0
}

/// 先頭 1 文字、2 文字、…の接頭辞のうち、答えを読み直せない数と、接頭辞の総数。
pub fn unreadable_prefixes(dict: &Dictionary, typings: &[Typing]) -> (usize, usize) {
    let converter = Converter::new(dict);
    let mut unreadable = 0;
    let mut total = 0;
    for typing in typings {
        for chars in 1..=typing.kana.len() {
            let kana = typing.prefix(chars);
            total += 1;
            unreadable += usize::from(converter.convert_to(&kana, typing.answer(chars)).is_none());
        }
    }
    (unreadable, total)
}

/// 文を打ち終えてから、Backspace で `deletions` 文字消すまでの行き来。打つ間の行き来は
/// 数えない。答えは毎回、次の操作の前に届くものとする。
pub fn delete_from_end(
    dict: &Dictionary,
    typing: &Typing,
    rule: Rule,
    deletions: usize,
) -> (Outcome, String) {
    let converter = Converter::new(dict);
    let mut display = Display::new(&converter);
    display.counting = false;
    type_all(&mut display, typing, rule, Arrival::InTime, 0);
    display.counting = true;
    let total = typing.kana.len();
    for chars in (1..total).rev().take(deletions) {
        let kana = typing.prefix(chars);
        display.key(rule, &kana);
        if rule != Rule::DictionaryOnly {
            display.answer(rule, &kana, typing.answer(chars));
        }
    }
    display.finish()
}

/// 文を打ち終えて Enter を押したときに確定する文。末尾の `missing` 打鍵の答えは、まだ
/// 届いていない。それ以前の答えは、それぞれ次の打鍵の前に届いている。
pub fn enter_text(dict: &Dictionary, typing: &Typing, rule: Rule, missing: usize) -> String {
    let converter = Converter::new(dict);
    let mut display = Display::new(&converter);
    type_all(&mut display, typing, rule, Arrival::InTime, missing);
    display.finish().1
}

/// 文を打つ間の、打鍵ごとの `Shown::continued` の時間と、同じ読みを辞書だけで変換する時間。
/// 答えは毎回、次の打鍵の前に届くものとする。
pub fn key_times(dict: &Dictionary, typing: &Typing) -> (Vec<Duration>, Vec<Duration>) {
    let converter = Converter::new(dict);
    let (mut continued, mut plain) = (Vec::new(), Vec::new());
    let mut shown = Shown::plain(Vec::new());
    for chars in 1..=typing.kana.len() {
        let kana = typing.prefix(chars);
        let started = Instant::now();
        let next = shown.continued(&converter, &kana);
        continued.push(started.elapsed());
        let started = Instant::now();
        Shown::dictionary(&converter, &kana);
        plain.push(started.elapsed());
        shown = next
            .refined(&converter, &kana, &kana, typing.answer(chars))
            .unwrap_or(next);
    }
    (continued, plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_answer_always_arrives() {
        for arrival in [Arrival::InTime, Arrival::OneKeyLate, Arrival::Alternate] {
            assert!(arrival.in_time(4, 4), "{arrival:?}");
        }
        assert!(Arrival::InTime.in_time(1, 4));
        assert!(!Arrival::OneKeyLate.in_time(1, 4));
        assert!(Arrival::Alternate.in_time(1, 4));
        assert!(!Arrival::Alternate.in_time(2, 4));
    }

    fn typing(kana: &str, answers: &[&str]) -> Typing {
        Typing {
            kana: kana.chars().collect(),
            answers: answers.iter().map(|a| (*a).to_owned()).collect(),
        }
    }

    #[test]
    fn whatever_the_rule_the_last_answer_decides_the_final_text() {
        let typing = typing("あい", &["ア", "アイ"]);
        let dict = Dictionary::empty();
        for rule in [
            Rule::NoCarry,
            Rule::Carry(Carry::AllButLast(1)),
            Rule::Carry(Carry::AllButLast(0)),
            Rule::Carry(Carry::Boundary),
        ] {
            let (_, text) = type_sentence(&dict, &typing, rule, Arrival::InTime);
            assert_eq!(text, "アイ", "{rule:?}");
            let (_, text) = type_sentence(&dict, &typing, rule, Arrival::OneKeyLate);
            assert_eq!(text, "アイ", "{rule:?}");
        }
    }

    #[test]
    fn enter_commits_the_dictionarys_text_when_the_last_answers_are_missing() {
        let typing = typing("あい", &["ア", "アイ"]);
        let dict = Dictionary::empty();
        assert_eq!(enter_text(&dict, &typing, Rule::NoCarry, 0), "アイ");
        assert_eq!(enter_text(&dict, &typing, Rule::NoCarry, 1), "あい");
        assert_eq!(enter_text(&dict, &typing, Rule::DictionaryOnly, 0), "あい");
    }

    #[test]
    fn without_answers_the_text_is_the_dictionarys() {
        let typing = typing("あい", &["ア", "アイ"]);
        let (outcome, text) = type_sentence(
            &Dictionary::empty(),
            &typing,
            Rule::DictionaryOnly,
            Arrival::InTime,
        );
        assert_eq!((text.as_str(), outcome.answers), ("あい", 0));
    }

    #[test]
    fn an_answer_that_changes_nothing_is_counted_as_unnoticed() {
        let typing = typing("あい", &["あ", "あい"]);
        let (outcome, _) = type_sentence(
            &Dictionary::empty(),
            &typing,
            Rule::NoCarry,
            Arrival::InTime,
        );
        assert_eq!((outcome.answers, outcome.answers_unnoticed), (2, 2));
    }

    #[test]
    fn deleting_asks_for_the_answer_of_each_shorter_text() {
        let typing = typing("あいう", &["ア", "アイ", "アイウ"]);
        let (outcome, text) = delete_from_end(&Dictionary::empty(), &typing, Rule::NoCarry, 2);
        assert_eq!(text, "ア");
        assert_eq!(
            outcome.answers, 2,
            "only the answers during deleting are counted"
        );
    }
}
