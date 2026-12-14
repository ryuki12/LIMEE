//! ニューラルの答えを辞書の語で読み直した結果。IME が実際に見せる文字列と同じ。
//!
//! 読み直せた答えはそのまま使い、読み直せなかった答え（読みに合わない文字列）は捨てて、
//! 辞書の変換を見せる（`Session::refine`）。学習は使わない（問題を解くのに学習はない）。

use std::time::{Duration, Instant};

use lime_core::{Converter as DictConverter, Dictionary};

use karukan_engine::normalize_nfkc;

use crate::data::Item;
use crate::neural::Output;
use crate::report::{Record, Report, ms};
use crate::score::percentile;

#[derive(Clone)]
pub struct ReadBack {
    /// 見せる文字列。`elapsed` は、読み直しと、読み直せなかったときの辞書の変換の合計。
    pub output: Output,
    /// 答えを読み直せた。
    pub accepted: bool,
    /// 読み直し（`convert_to`）だけにかかった時間。
    pub attempt: Duration,
}

/// 組み立てられなくなる所を見せる、前後の文字数。
const CONTEXT_CHARS: usize = 6;

fn surfaces(segments: &[lime_core::Segment]) -> String {
    segments.iter().map(|s| s.surface.as_str()).collect()
}

/// `answer` を `item` の読みから読み直す。読み直せなければ辞書の変換にする。
pub fn read_back(dict: &Dictionary, item: &Item, answer: &str) -> ReadBack {
    let converter = DictConverter::new(dict);
    let started = Instant::now();
    let read = converter.convert_to(&item.kana, answer);
    let attempt = started.elapsed();
    let (text, accepted) = match read {
        Some(segments) => (surfaces(&segments), true),
        None => (surfaces(&converter.convert(&item.kana)), false),
    };
    ReadBack {
        output: Output::converted(text, started.elapsed()),
        accepted,
        attempt,
    }
}

fn answers_of(item: &Item) -> String {
    item.answers.join(" | ")
}

fn right(record: &Record, text: &str) -> bool {
    record.item.answers.iter().any(|a| a == text)
}

/// 辞書の語で読みから組み立てられる所までの終わりの数文字と、そこから先の数文字。
fn unspelled(report: &Report, item: &Item, answer: &str) -> String {
    let spelled = DictConverter::new(report.dict).spelled_chars(&item.kana, answer);
    let before: Vec<char> = answer.chars().take(spelled).collect();
    let near_end = before.len().saturating_sub(CONTEXT_CHARS);
    let spelled_end: String = before[near_end..].iter().collect();
    let rest: String = answer.chars().skip(spelled).take(CONTEXT_CHARS).collect();
    format!("...{spelled_end} | {rest}")
}

fn print_rejected(report: &Report) {
    println!("Rejected answers (the dictionary's text is shown instead):");
    for record in report.records.iter().filter(|r| !r.read_back.accepted) {
        let item = record.item;
        let verdict = |text: &str| if right(record, text) { "ok" } else { "WRONG" };
        println!("#{} {}", item.index, item.kana);
        println!("  expected:   {}", answers_of(item));
        println!(
            "  neural:     {} [{}]",
            record.neural.text,
            verdict(&record.neural.text),
        );
        println!(
            "  stops being spelled at: {}",
            unspelled(report, item, &record.neural.text)
        );
        println!(
            "  dictionary: {} [{}]",
            record.dictionary.text,
            verdict(&record.dictionary.text)
        );
    }
    println!();
}

/// 読み直せた答えのうち、見せる文字列が答えと違うもの（記号の幅を戻したもの）。
fn print_changed_by_reading_back(report: &Report) {
    println!(
        "Accepted answers that are shown differently from the neural text (symbol width given back):"
    );
    let mut count = 0;
    for record in report.records.iter().filter(|r| r.read_back.accepted) {
        if record.neural.text == record.read_back.output.text {
            continue;
        }
        count += 1;
        let only_width =
            normalize_nfkc(&record.neural.text) == normalize_nfkc(&record.read_back.output.text);
        println!(
            "#{} {} -> {} ({}; expected {})",
            record.item.index,
            record.neural.text,
            record.read_back.output.text,
            if only_width {
                "width only"
            } else {
                "more than width"
            },
            answers_of(record.item),
        );
    }
    println!("{count} items\n");
}

fn print_time(report: &Report) {
    let mut times: Vec<Duration> = report.records.iter().map(|r| r.read_back.attempt).collect();
    times.sort();
    println!("Time of reading back one whole sentence (`convert_to` only, ms):");
    println!("| n | p50 | p99 | max |\n| ---: | ---: | ---: | ---: |");
    println!(
        "| {} | {:.3} | {:.3} | {:.3} |",
        times.len(),
        ms(percentile(&times, 0.50)),
        ms(percentile(&times, 0.99)),
        ms(times.last().copied().unwrap_or_default()),
    );
    if let Some(longest) = report
        .records
        .iter()
        .max_by_key(|r| r.item.kana.chars().count())
    {
        println!(
            "longest reading: {} chars (#{}), read back in {:.3} ms ({})\n",
            longest.item.kana.chars().count(),
            longest.item.index,
            ms(longest.read_back.attempt),
            if longest.read_back.accepted {
                "accepted"
            } else {
                "rejected"
            },
        );
    }
}

pub fn print(report: &Report) {
    let records = report.records;
    let accepted = records.iter().filter(|r| r.read_back.accepted).count();
    println!("Reading the neural answer back as dictionary words (what the IME shows):");
    println!("| | items |\n| --- | ---: |");
    println!("| answers read back | {accepted} |");
    println!("| answers rejected | {} |", records.len() - accepted);
    println!(
        "| exact, the neural answer as it is | {} |",
        records.iter().filter(|r| right(r, &r.neural.text)).count()
    );
    println!(
        "| exact, read back | {} |",
        records
            .iter()
            .filter(|r| right(r, &r.read_back.output.text))
            .count()
    );
    let gained = records
        .iter()
        .filter(|r| !right(r, &r.neural.text) && right(r, &r.read_back.output.text))
        .count();
    let lost = records
        .iter()
        .filter(|r| right(r, &r.neural.text) && !right(r, &r.read_back.output.text))
        .count();
    println!("| right as an answer, wrong after reading back | {lost} |");
    println!("| wrong as an answer, right after reading back | {gained} |\n");
    print_rejected(report);
    print_changed_by_reading_back(report);
    print_time(report);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kana: &str) -> Item {
        Item {
            index: "1".into(),
            kana: kana.into(),
            context: String::new(),
            answers: vec![kana.into()],
        }
    }

    #[test]
    fn an_answer_the_reading_can_spell_is_shown_as_it_is() {
        let shown = read_back(&Dictionary::empty(), &item("よがけ"), "ヨガケ");

        assert!(shown.accepted);
        assert_eq!(shown.output.text, "ヨガケ");
    }

    #[test]
    fn a_symbol_comes_back_in_the_width_of_the_reading() {
        let shown = read_back(&Dictionary::empty(), &item("（あ）"), "(あ)");

        assert!(shown.accepted);
        assert_eq!(shown.output.text, "（あ）");
    }

    #[test]
    fn an_answer_that_has_nothing_to_do_with_the_reading_gives_the_dictionarys_text() {
        let shown = read_back(&Dictionary::empty(), &item("あい"), "愛");

        assert!(!shown.accepted);
        assert_eq!(shown.output.text, "あい");
    }
}
