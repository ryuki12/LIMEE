//! ライブ変換の表示が、打鍵のたびに「A → B → A」と行き来する回数を測る。
//!
//! 文を 1 文字ずつ打つ。打つたびに辞書の結果が出て、ニューラルの答えが届くと差し替わる。
//! 届き方と、打鍵のあとの変換の規則（`Shown::continued` を使うか、毎回辞書か）を変えて、
//! すでに見せた部分が行き来する回数を数える。答えは、各接頭辞を先にニューラルに通して
//! 持っておく。規則を変えても同じ答えで比べられる。

use lime_core::converter::Shown;
use lime_core::{Converter, Dictionary};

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
    /// 答えで決まった文節を残し、後ろの `last` 文節だけを辞書で変換し直す。
    Carry { last: usize },
    /// `Carry` と同じだが、消したときは辞書で全体を変換する。
    CarryUnlessDeleted { last: usize },
}

/// 答えが、打鍵に対してどう届くか。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrival {
    /// 次の打鍵の前に届く。
    InTime,
    /// 次の打鍵のあとに届く。そのとき読みはもう違うので、`Session::refine` は捨てる。
    /// 最後の打鍵の答えだけは、次の打鍵がないので届く。
    OneKeyLate,
    /// 奇数文字目の答えは間に合い、偶数文字目の答えは遅れる。
    Alternate,
}

impl Arrival {
    fn applies(self, chars: usize, total: usize) -> bool {
        chars == total
            || match self {
                Arrival::InTime => true,
                Arrival::OneKeyLate => false,
                Arrival::Alternate => chars % 2 == 1,
            }
    }
}

/// 表示中の 1 語。読みの何文字目から何文字、何と表示しているか。
#[derive(Debug, Clone, PartialEq, Eq)]
struct Cell {
    start: usize,
    len: usize,
    text: String,
}

fn cells(shown: &Shown) -> Vec<Cell> {
    let mut at = 0;
    let mut cells = Vec::new();
    for word in shown.segments().iter().flat_map(|s| &s.words) {
        let len = word.reading.chars().count();
        cells.push(Cell {
            start: at,
            len,
            text: word.surface.clone(),
        });
        at += len;
    }
    cells
}

/// 読みの文字ごとに、それを覆う語。
fn cell_per_char(cells: &[Cell]) -> Vec<&Cell> {
    cells
        .iter()
        .flat_map(|cell| std::iter::repeat_n(cell, cell.len))
        .collect()
}

/// 読みの 1 文字について、表示が変わった履歴の末尾 2 つ。
#[derive(Default)]
struct History {
    now: Option<Cell>,
    before: Option<Cell>,
}

/// 見せた字が行き来した数。ある語が、ほかの語に変わり、また元の語に戻ったら 1 回。
/// 語の先頭の文字でだけ数えるので、長い語が 1 回で何回にもならない。
#[derive(Default)]
struct Reversals {
    per_char: Vec<History>,
    count: usize,
}

impl Reversals {
    fn see(&mut self, frame: &[Cell], counted: bool) {
        let covering = cell_per_char(frame);
        self.per_char.truncate(covering.len());
        for (at, cell) in covering.into_iter().enumerate() {
            let Some(history) = self.per_char.get_mut(at) else {
                self.per_char.push(History {
                    now: Some(cell.clone()),
                    before: None,
                });
                continue;
            };
            if history.now.as_ref() == Some(cell) {
                continue;
            }
            if counted && cell.start == at && history.before.as_ref() == Some(cell) {
                self.count += 1;
            }
            history.before = history.now.replace(cell.clone());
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

    fn key(&mut self, rule: Rule, kana: &str) {
        let continued = |last| self.shown.continued(self.converter, kana, last);
        let shown = match rule {
            Rule::DictionaryOnly | Rule::NoCarry => Shown::dictionary(self.converter, kana),
            Rule::Carry { last } => continued(last),
            Rule::CarryUnlessDeleted { last } if kana.len() >= self.shown.reading().len() => {
                continued(last)
            }
            Rule::CarryUnlessDeleted { .. } => Shown::dictionary(self.converter, kana),
        };
        if self.counting && !self.text.is_empty() {
            let before = self.text.chars().collect::<Vec<_>>();
            let after = shown.text().chars().collect::<Vec<_>>();
            self.outcome.key_churn += edit_distance(&before, &after).saturating_sub(1);
        }
        self.show(shown);
    }

    fn answer(&mut self, kana: &str, surface: &str) {
        let Some(shown) = self.shown.answered(self.converter, kana, surface) else {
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
        self.show(shown);
    }

    fn finish(mut self) -> (Outcome, String) {
        self.outcome.reversals = self.reversals.count;
        (self.outcome, self.text)
    }
}

fn type_all(display: &mut Display, typing: &Typing, rule: Rule, arrival: Arrival) {
    let total = typing.kana.len();
    for chars in 1..=total {
        let kana = typing.prefix(chars);
        display.key(rule, &kana);
        if rule != Rule::DictionaryOnly && arrival.applies(chars, total) {
            display.answer(&kana, typing.answer(chars));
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
    type_all(&mut display, typing, rule, arrival);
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
    type_all(&mut display, typing, rule, Arrival::InTime);
    display.counting = true;
    let total = typing.kana.len();
    for chars in (1..total).rev().take(deletions) {
        let kana = typing.prefix(chars);
        display.key(rule, &kana);
        if rule != Rule::DictionaryOnly {
            display.answer(&kana, typing.answer(chars));
        }
    }
    display.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(start: usize, len: usize, text: &str) -> Cell {
        Cell {
            start,
            len,
            text: text.into(),
        }
    }

    fn count(frames: &[Vec<Cell>]) -> usize {
        let mut reversals = Reversals::default();
        frames.iter().for_each(|f| reversals.see(f, true));
        reversals.count
    }

    #[test]
    fn a_word_that_changes_and_changes_back_is_one_reversal() {
        let (a, b) = (cell(0, 2, "今日"), cell(0, 2, "京"));
        assert_eq!(
            count(&[vec![a.clone()], vec![b.clone()], vec![a.clone()]]),
            1
        );
        assert_eq!(
            count(&[vec![a.clone()], vec![b], vec![a.clone(), cell(2, 1, "は")]]),
            1
        );
    }

    #[test]
    fn a_change_that_is_not_undone_is_not_a_reversal() {
        let words = |text: &str| vec![cell(0, 2, text)];
        assert_eq!(count(&[words("今日"), words("京"), words("教")]), 0);
        assert_eq!(
            count(&[words("今日"), words("京"), words("教"), words("今日")]),
            0
        );
    }

    #[test]
    fn a_long_word_counts_once() {
        let long = |text: &str| vec![cell(0, 4, text)];
        assert_eq!(count(&[long("電気"), long("伝記"), long("電気")]), 1);
    }

    #[test]
    fn text_that_is_typed_for_the_first_time_is_not_a_reversal() {
        let frames = [
            vec![cell(0, 1, "あ")],
            vec![cell(0, 1, "あ"), cell(1, 1, "い")],
        ];
        assert_eq!(count(&frames), 0);
    }

    #[test]
    fn deleted_text_forgets_its_history() {
        let two = |b: &str| vec![cell(0, 1, "あ"), cell(1, 1, b)];
        let frames = [two("い"), two("う"), vec![cell(0, 1, "あ")], two("い")];
        assert_eq!(count(&frames), 0);
    }

    #[test]
    fn the_last_answer_always_arrives() {
        for arrival in [Arrival::InTime, Arrival::OneKeyLate, Arrival::Alternate] {
            assert!(arrival.applies(4, 4), "{arrival:?}");
        }
        assert!(Arrival::InTime.applies(1, 4));
        assert!(!Arrival::OneKeyLate.applies(1, 4));
        assert!(Arrival::Alternate.applies(1, 4));
        assert!(!Arrival::Alternate.applies(2, 4));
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
            Rule::Carry { last: 1 },
            Rule::Carry { last: 0 },
        ] {
            let (_, text) = type_sentence(&dict, &typing, rule, Arrival::InTime);
            assert_eq!(text, "アイ", "{rule:?}");
            let (_, text) = type_sentence(&dict, &typing, rule, Arrival::OneKeyLate);
            assert_eq!(text, "アイ", "{rule:?}");
        }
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
