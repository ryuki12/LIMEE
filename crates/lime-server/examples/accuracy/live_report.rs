//! `--live`: ちらつきを測る表を出す（測り方は `live.rs`）。

use lime_core::converter::Shown;
use lime_core::{Converter, Dictionary};

use crate::live::{
    Arrival, Outcome, Rule, Typing, answers_only, delete_from_end, type_sentence,
    unreadable_prefixes,
};
use crate::neural::Engine;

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
const TYPING_RULES: [(Rule, &str); 6] = [
    (Rule::DictionaryOnly, "dictionary only (no answers; today)"),
    (Rule::NoCarry, "no carry-over"),
    (
        Rule::Carry { last: 0 },
        "carry over every settled bunsetsu (chosen)",
    ),
    (
        Rule::Carry { last: 1 },
        "carry over all but the last bunsetsu",
    ),
    (Rule::Carry { last: 2 }, "carry over all but the last 2"),
    (Rule::Carry { last: 3 }, "carry over all but the last 3"),
];
const DELETING_RULES: [(Rule, &str); 3] = [
    (Rule::NoCarry, "no carry-over"),
    (
        Rule::CarryUnlessDeleted { last: 1 },
        "carry over typing only; deleting converts afresh",
    ),
    (Rule::Carry { last: 1 }, "carry over typing and deleting"),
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

pub fn print(dict: &Dictionary, typings: &[Typing]) {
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
}
