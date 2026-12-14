//! `--live`: ちらつきを測る表を出す（測り方は `live.rs`）。

use std::time::Duration;

use lime_core::converter::Shown;
use lime_core::{Converter, Dictionary};

use crate::carry::Carry;
use crate::data::Item;
use crate::live::{
    Arrival, Outcome, Rule, Typing, answers_only, delete_from_end, enter_text, key_times,
    type_sentence, unreadable_prefixes,
};
use crate::neural::Engine;

/// Enter を押したとき、末尾の何打鍵分の答えが届いていないか。
const MISSING_ANSWERS: [usize; 6] = [0, 1, 2, 3, 5, 8];
/// 打ち終えたあとに消す文字数。
const DELETIONS: usize = 3;
const MIN_CHARS_TO_DELETE_FROM: usize = DELETIONS + 1;
const ARRIVALS: [(Arrival, &str); 3] = [
    (
        Arrival::InTime,
        "(i) each answer arrives before the next key",
    ),
    (
        Arrival::OneKeyLate,
        "(ii) each answer arrives one key late (every answer but the last is stale and dropped)",
    ),
    (
        Arrival::Alternate,
        "(iii) odd answers in time, even answers one key late",
    ),
];
const DICTIONARY_ONLY: (Rule, &str) = (Rule::DictionaryOnly, "dictionary only (no answers; today)");
const TYPING_RULES: [(Rule, &str); 7] = [
    DICTIONARY_ONLY,
    (Rule::NoCarry, "no carry-over"),
    (
        Rule::Carry(Carry::AllButLast(0)),
        "carry over every settled bunsetsu",
    ),
    (
        Rule::Carry(Carry::AllButLast(1)),
        "carry over all but the last bunsetsu",
    ),
    (
        Rule::Carry(Carry::AllButLast(2)),
        "carry over all but the last 2",
    ),
    (
        Rule::Carry(Carry::AllButLast(3)),
        "carry over all but the last 3",
    ),
    (
        Rule::Carry(Carry::Boundary),
        "carry over up to a dictionary word boundary (chosen)",
    ),
];
const DELETING_RULES: [(Rule, &str); 5] = [
    (Rule::NoCarry, "no carry-over"),
    (
        Rule::CarryUnlessDeleted(Carry::AllButLast(0)),
        "carry over every settled bunsetsu when typing; deleting converts afresh",
    ),
    (
        Rule::Carry(Carry::AllButLast(0)),
        "carry over every settled bunsetsu, typing and deleting",
    ),
    (
        Rule::Carry(Carry::AllButLast(1)),
        "carry over all but the last bunsetsu, typing and deleting",
    ),
    (
        Rule::Carry(Carry::Boundary),
        "carry over up to a dictionary word boundary, typing and deleting (chosen)",
    ),
];

/// 先頭 k 文字のかなごとの、ニューラルの答え。
pub fn typing_of(engine: &Engine, kana: &str) -> Typing {
    let chars: Vec<char> = kana.chars().collect();
    let answers = (1..=chars.len())
        .map(|k| {
            engine
                .convert(&chars[..k].iter().collect::<String>(), "")
                .text
        })
        .collect();
    Typing {
        kana: chars,
        answers,
    }
}

/// 最後の答えを読み直した文字列。どの規則でも、最後の答えが届いたあとはこうなる。
/// 最後の答えが読み直せないときは、規則によって持ち越した語が残るので、比べない。
fn reference_text(dict: &Dictionary, typing: &Typing) -> Option<String> {
    let converter = Converter::new(dict);
    let kana: String = typing.kana.iter().collect();
    let last = typing.answers.last().map_or("", String::as_str);
    Shown::dictionary(&converter, &kana)
        .answered(&converter, &kana, last)
        .map(|shown| shown.text())
}

struct Row {
    label: &'static str,
    outcomes: Vec<Outcome>,
    final_mismatches: usize,
}

impl Row {
    fn of(
        label: &'static str,
        typings: &[Typing],
        mut run: impl FnMut(&Typing) -> (Outcome, String),
        references: Option<&[Option<String>]>,
    ) -> Row {
        let mut outcomes = Vec::new();
        let mut final_mismatches = 0;
        for (at, typing) in typings.iter().enumerate() {
            let (outcome, text) = run(typing);
            outcomes.push(outcome);
            final_mismatches += usize::from(
                references
                    .is_some_and(|r| r[at].as_ref().is_some_and(|expected| *expected != text)),
            );
        }
        Row {
            label,
            outcomes,
            final_mismatches,
        }
    }

    fn print(&self, with_final: bool) {
        let sentences = self.outcomes.len();
        let sum = |pick: fn(&Outcome) -> usize| self.outcomes.iter().map(pick).sum::<usize>();
        let flickering = self.outcomes.iter().filter(|o| o.reversals > 0).count();
        let answers = sum(|o| o.answers);
        let percent = |part: usize, whole: usize| 100.0 * part as f64 / whole.max(1) as f64;
        println!(
            "| {} | {} | {} | {:.2} | {:.1} | {:.1} | {:.1}% | {} |",
            self.label,
            sum(|o| o.reversals),
            flickering,
            sum(|o| o.reversals) as f64 / sentences.max(1) as f64,
            sum(|o| o.key_churn) as f64 / sentences.max(1) as f64,
            sum(|o| o.answer_jump) as f64 / sentences.max(1) as f64,
            percent(sum(|o| o.answers_unnoticed), answers),
            if with_final {
                self.final_mismatches.to_string()
            } else {
                "-".to_owned()
            },
        );
    }
}

fn print_header(title: &str) {
    println!("{title}");
    println!(
        "| rule | reversals | sentences with one | per sentence | chars moved by a key, per sentence | chars moved by an answer, per sentence | answers that changed nothing | final text differs |"
    );
    println!("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |");
}

fn print_typing_tables(dict: &Dictionary, typings: &[Typing], references: &[Option<String>]) {
    for (arrival, title) in ARRIVALS {
        print_header(title);
        for (rule, label) in TYPING_RULES {
            let row = Row::of(
                label,
                typings,
                |t| type_sentence(dict, t, rule, arrival),
                Some(references),
            );
            row.print(rule != Rule::DictionaryOnly);
        }
        if arrival == Arrival::InTime {
            let floor = Row::of(
                "floor: each answer read back is shown as it is (the engine's own changes)",
                typings,
                |t| (answers_only(dict, t), String::new()),
                None,
            );
            floor.print(false);
        }
        println!();
    }
}

/// 打ち終えて Enter を押したとき、確定した文が正解のどれかと一致した数。
fn print_enter_table(dict: &Dictionary, typings: &[Typing], items: &[Item]) {
    println!(
        "Exact matches when the last k answers had not arrived at Enter ({} sentences; the answers before them arrived in time)",
        items.len()
    );
    let heads: Vec<String> = MISSING_ANSWERS.iter().map(|k| format!("k={k}")).collect();
    println!(
        "| rule | {} | reversals (answers in time) |",
        heads.join(" | ")
    );
    println!("| --- |{} ---: |", " ---: |".repeat(MISSING_ANSWERS.len()));
    for (rule, label) in TYPING_RULES {
        let counts: Vec<String> = MISSING_ANSWERS
            .iter()
            .map(|&missing| {
                let exact = typings.iter().zip(items).filter(|(typing, item)| {
                    let text = enter_text(dict, typing, rule, missing);
                    item.answers.contains(&text)
                });
                exact.count().to_string()
            })
            .collect();
        let reversals: usize = typings
            .iter()
            .map(|t| type_sentence(dict, t, rule, Arrival::InTime).0.reversals)
            .sum();
        println!("| {label} | {} | {reversals} |", counts.join(" | "));
    }
    println!();
}

fn percentile(sorted: &[Duration], percent: usize) -> f64 {
    let at = (sorted.len() * percent / 100).min(sorted.len().saturating_sub(1));
    sorted.get(at).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

/// 打鍵ごとの変換の時間。1 回目は辞書のページが読み込まれる分が混ざるので、2 回目で測る。
fn print_key_times(dict: &Dictionary, typings: &[Typing]) {
    let measure = || {
        let (mut continued, mut plain) = (Vec::new(), Vec::new());
        for typing in typings {
            let (c, p) = key_times(dict, typing);
            continued.extend(c);
            plain.extend(p);
        }
        continued.sort();
        plain.sort();
        (continued, plain)
    };
    measure();
    let (continued, plain) = measure();
    println!("Time per key over the {} prefixes (ms)", continued.len());
    println!("| conversion | p50 | p99 | max |\n| --- | ---: | ---: | ---: |");
    for (label, times) in [
        ("Shown::continued (chosen)", &continued),
        ("dictionary alone", &plain),
    ] {
        println!(
            "| {label} | {:.3} | {:.3} | {:.3} |",
            percentile(times, 50),
            percentile(times, 99),
            percentile(times, 100)
        );
    }
    println!();
}

fn print_deleting_table(dict: &Dictionary, typings: &[Typing]) {
    let long: Vec<Typing> = typings
        .iter()
        .filter(|t| t.kana.len() >= MIN_CHARS_TO_DELETE_FROM)
        .cloned()
        .collect();
    print_header(&format!(
        "Deleting the last {DELETIONS} kana after typing {} sentences, answers in time (only the deleting is counted)",
        long.len()
    ));
    for (rule, label) in DELETING_RULES {
        let row = Row::of(
            label,
            &long,
            |t| delete_from_end(dict, t, rule, DELETIONS),
            None,
        );
        row.print(false);
    }
    println!();
}

pub fn print(dict: &Dictionary, typings: &[Typing], items: &[Item]) {
    let references: Vec<Option<String>> = typings.iter().map(|t| reference_text(dict, t)).collect();
    let rejected = references.iter().filter(|r| r.is_none()).count();
    println!(
        "{rejected} sentences whose last answer is not read back are left out of the final-text check."
    );
    let (unreadable, prefixes) = unreadable_prefixes(dict, typings);
    println!(
        "{unreadable} of the {prefixes} answers to a prefix are not read back (mostly the engine finishing a word that is not typed yet); the screen is left as it is for them.\n"
    );
    println!(
        "Reversals (a word shown, then another, then the first again) while typing {} sentences kana by kana. Counted per word, in the text already shown.\n",
        typings.len()
    );
    print_typing_tables(dict, typings, &references);
    print_deleting_table(dict, typings);
    print_enter_table(dict, typings, items);
    print_key_times(dict, typings);
}
