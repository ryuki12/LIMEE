//! 測った結果の表示。

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::time::Duration;

use karukan_engine::kanji::{CONTEXT_TOKEN, INPUT_START_TOKEN, OUTPUT_START_TOKEN};
use karukan_engine::{hiragana_to_katakana, normalize_nfkc};
use lime_core::Dictionary;
use tokenizers::Tokenizer;

use crate::data::Item;
use crate::faithful::is_backed_by_reading;
use crate::neural::{CONVERT_BUDGET, Fate, Output};
use crate::read_back::{self, ReadBack};
use crate::score::{Quadrant, Score, percentile, score, summarize};

/// `neural.rs` が渡す新しいトークンの上限（karukan の `MAX_NEW_TOKENS`）。これに届いた出力は、
/// 途中で打ち切られた疑いがある。
const NEW_TOKEN_CAP: usize = 50;
/// karukan の文脈の長さ。プロンプト + 新しいトークンがこれに収まらないと、1 回きりの文脈で動く。
const CONTEXT_WINDOW: usize = 256;

pub struct Record<'a> {
    pub item: &'a Item,
    pub dictionary: Output,
    pub neural: Output,
    pub neural_ctx: Output,
    /// 文脈なしの答えを辞書の語で読み直したもの。IME が実際に見せる文字列。
    pub read_back: ReadBack,
    /// サーバーが使う `NeuralConverter` の答え（文脈なし）。
    pub production: String,
}

pub struct Report<'a> {
    pub records: &'a [Record<'a>],
    pub dict: &'a Dictionary,
    pub dict_path: &'a Path,
    pub tokenizer: &'a Tokenizer,
    pub reverse: bool,
}

#[derive(Clone, Copy)]
enum Scope {
    All,
    WithContext,
    WithoutContext,
}

impl Scope {
    const ALL: [Scope; 3] = [Scope::All, Scope::WithContext, Scope::WithoutContext];

    fn label(self) -> &'static str {
        match self {
            Scope::All => "all",
            Scope::WithContext => "items with context",
            Scope::WithoutContext => "items without context",
        }
    }

    fn holds(self, item: &Item) -> bool {
        match self {
            Scope::All => true,
            Scope::WithContext => item.has_context(),
            Scope::WithoutContext => !item.has_context(),
        }
    }
}

type Pick = for<'r, 'a> fn(&'r Record<'a>) -> &'r Output;

const CONVERTERS: [(&str, Pick); 4] = [
    ("dictionary", |r| &r.dictionary),
    ("neural, no context", |r| &r.neural),
    ("neural, context given", |r| &r.neural_ctx),
    ("neural, read back", |r| &r.read_back.output),
];

fn fold_width(text: &str) -> String {
    normalize_nfkc(text)
}

pub fn score_of(record: &Record, pick: Pick) -> Score {
    score(&pick(record).text, &record.item.answers)
}

/// 記号や数字の幅の違いだけを許したときの採点。
fn lenient_score_of(record: &Record, pick: Pick) -> Score {
    let answers: Vec<String> = record.item.answers.iter().map(|a| fold_width(a)).collect();
    score(&fold_width(&pick(record).text), &answers)
}

pub fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

impl Report<'_> {
    pub fn print(&self, failures: bool) {
        self.print_setup();
        self.print_accuracy();
        self.print_quadrants();
        self.print_health();
        read_back::print(self);
        self.print_faithfulness();
        self.print_timing();
        if failures {
            self.print_failures();
        }
    }

    fn in_scope(&self, scope: Scope) -> impl Iterator<Item = &Record<'_>> {
        self.records.iter().filter(move |r| scope.holds(r.item))
    }

    fn print_setup(&self) {
        let with = self.in_scope(Scope::WithContext).count();
        println!(
            "items: {} ({with} with context, {} without); dictionary: {}; order: {}",
            self.records.len(),
            self.records.len() - with,
            self.dict_path.display(),
            if self.reverse {
                "reversed"
            } else {
                "as listed"
            },
        );
        let mismatches: Vec<&str> = self
            .records
            .iter()
            .filter(|r| r.production != r.neural.text)
            .map(|r| r.item.index.as_str())
            .collect();
        println!(
            "answers differing between this example's engine call and the server's NeuralConverter: {} {mismatches:?}",
            mismatches.len()
        );
        for (label, pick) in CONVERTERS {
            println!(
                "fingerprint of all {label} outputs: {:016x}",
                self.fingerprint(pick)
            );
        }
        println!();
    }

    /// 全出力をまとめた印。2 回の実行で答えが 1 つでも違えば変わる。
    fn fingerprint(&self, pick: Pick) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.records
            .iter()
            .for_each(|r| pick(r).text.hash(&mut hasher));
        hasher.finish()
    }

    fn print_accuracy(&self) {
        println!(
            "| converter | items | n | exact | exact % | mean CER | exact % ignoring symbol width |"
        );
        println!("| --- | --- | ---: | ---: | ---: | ---: | ---: |");
        for (label, pick) in CONVERTERS {
            for scope in Scope::ALL {
                let strict = summarize(self.in_scope(scope).map(|r| score_of(r, pick)));
                let lenient = summarize(self.in_scope(scope).map(|r| lenient_score_of(r, pick)));
                println!(
                    "| {label} | {} | {} | {} | {:.1} | {:.4} | {:.1} |",
                    scope.label(),
                    strict.items,
                    strict.exact,
                    strict.exact_percent(),
                    strict.mean_cer(),
                    lenient.exact_percent(),
                );
            }
        }
        println!();
    }

    fn print_quadrants(&self) {
        for (label, pick) in &CONVERTERS[1..] {
            let mut counts = [0usize; 4];
            for record in self.records {
                let q = Quadrant::of(
                    score_of(record, CONVERTERS[0].1).exact,
                    score_of(record, *pick).exact,
                );
                counts[Quadrant::ALL.iter().position(|a| *a == q).unwrap_or(0)] += 1;
            }
            println!("dictionary vs {label} (all {} items)", self.records.len());
            println!("| outcome | items |\n| --- | ---: |");
            for (q, n) in Quadrant::ALL.iter().zip(counts) {
                println!("| {} | {n} |", q.label());
            }
            println!();
        }
    }

    fn token_count(&self, text: &str) -> usize {
        self.tokenizer
            .encode(text, false)
            .map_or(0, |encoding| encoding.len())
    }

    fn prompt_tokens(&self, item: &Item, with_context: bool) -> usize {
        let context = if with_context {
            item.context.as_str()
        } else {
            ""
        };
        let prompt = normalize_nfkc(&format!(
            "{CONTEXT_TOKEN}{context}{INPUT_START_TOKEN}{}{OUTPUT_START_TOKEN}",
            hiragana_to_katakana(&item.kana)
        ));
        self.token_count(&prompt)
    }

    fn print_health(&self) {
        println!("What the neural path did besides converting (a fallback is shown as the kana):");
        println!(
            "| row | timed out | over the server's 250 ms | failed | returned the reading unchanged | output at the {NEW_TOKEN_CAP}-token cap (maybe cut) | prompt too long for the session path |"
        );
        println!("| --- | ---: | ---: | ---: | ---: | ---: | ---: |");
        for (label, pick, with_context) in [
            ("neural, no context", CONVERTERS[1].1, false),
            ("neural, context given", CONVERTERS[2].1, true),
        ] {
            let outputs = self.records.iter().map(|r| (r, pick(r)));
            let count = |hit: &dyn Fn(&Record, &Output) -> bool| {
                outputs.clone().filter(|(r, o)| hit(r, o)).count()
            };
            println!(
                "| {label} | {} | {} | {} | {} | {} | {} |",
                count(&|_, o| o.fate == Fate::TimedOut),
                count(&|_, o| o.elapsed > CONVERT_BUDGET),
                count(&|_, o| matches!(o.fate, Fate::Failed(_))),
                count(&|r, o| o.text == r.item.kana),
                count(&|_, o| self.token_count(&o.text) >= NEW_TOKEN_CAP),
                count(&|r, _| {
                    self.prompt_tokens(r.item, with_context) + NEW_TOKEN_CAP >= CONTEXT_WINDOW
                }),
            );
        }
        let longest =
            |texts: Vec<String>| texts.iter().map(|t| self.token_count(t)).max().unwrap_or(0);
        println!(
            "longest output: {} tokens; longest prompt: {} tokens with context, {} without (counted with tokenizer.json, so approximate)\n",
            longest(
                self.records
                    .iter()
                    .map(|r| r.neural_ctx.text.clone())
                    .collect()
            ),
            self.records
                .iter()
                .map(|r| self.prompt_tokens(r.item, true))
                .max()
                .unwrap_or(0),
            self.records
                .iter()
                .map(|r| self.prompt_tokens(r.item, false))
                .max()
                .unwrap_or(0),
        );
    }

    pub fn backed(&self, reading: &str, text: &str) -> bool {
        let words = |rest: &str| {
            self.dict
                .common_prefix(rest)
                .map(|e| (e.surface().to_owned(), e.reading_len))
                .collect()
        };
        is_backed_by_reading(reading, text, &words)
    }

    fn print_faithfulness(&self) {
        println!(
            "Outputs that cannot be built from the reading and dictionary words (a mark for review, not proof of a made-up text):"
        );
        println!("| text | not backed | of |\n| --- | ---: | ---: |");
        for (label, pick) in CONVERTERS {
            let unbacked = self
                .records
                .iter()
                .filter(|r| !self.backed(&r.item.kana, &pick(r).text))
                .count();
            println!("| {label} | {unbacked} | {} |", self.records.len());
        }
        let unbacked_answers = self
            .records
            .iter()
            .filter(|r| r.item.answers.iter().all(|a| !self.backed(&r.item.kana, a)))
            .count();
        println!(
            "| accepted answers (no accepted answer is backed) | {unbacked_answers} | {} |",
            self.records.len()
        );
        // 読みと無関係な出力を、このチェックが拾えるかの対照。
        let shifted = self.records.len().saturating_sub(1);
        let caught = self
            .records
            .iter()
            .zip(self.records.iter().skip(1))
            .filter(|(this, next)| !self.backed(&next.item.kana, &this.neural.text))
            .count();
        println!(
            "| control: each neural output checked against the next item's reading | {caught} | {shifted} |\n"
        );
        for record in self.records {
            for (label, pick) in &CONVERTERS[1..] {
                let output = pick(record);
                if !self.backed(&record.item.kana, &output.text) {
                    println!(
                        "not backed ({label}) #{}: {} <- {}",
                        record.item.index, output.text, record.item.kana
                    );
                }
            }
        }
        println!();
    }

    fn print_timing(&self) {
        println!("Time per conversion of a whole sentence, this machine (ms):");
        println!("| row | n | p50 | p99 | max |\n| --- | ---: | ---: | ---: | ---: |");
        for (label, pick) in CONVERTERS {
            let mut times: Vec<Duration> = self.records.iter().map(|r| pick(r).elapsed).collect();
            times.sort();
            println!(
                "| {label} | {} | {:.3} | {:.3} | {:.3} |",
                times.len(),
                ms(percentile(&times, 0.50)),
                ms(percentile(&times, 0.99)),
                ms(times.last().copied().unwrap_or_default()),
            );
        }
        println!();
    }

    fn print_failures(&self) {
        let wrong = |r: &Record, pick: Pick| !score_of(r, pick).exact;
        let listed = self
            .records
            .iter()
            .filter(|r| wrong(r, CONVERTERS[0].1) || wrong(r, CONVERTERS[1].1));
        for record in listed {
            let item = record.item;
            println!(
                "#{} {}",
                item.index,
                if item.has_context() { "[context]" } else { "" }
            );
            println!("  kana:       {}", item.kana);
            println!("  expected:   {}", item.answers.join(" | "));
            self.print_output("dictionary", record, CONVERTERS[0].1);
            self.print_output("neural", record, CONVERTERS[1].1);
            if item.has_context() {
                self.print_output("neural+ctx", record, CONVERTERS[2].1);
            }
        }
    }

    fn print_output(&self, label: &str, record: &Record, pick: Pick) {
        let output = pick(record);
        let verdict = if score_of(record, pick).exact {
            "ok"
        } else {
            "WRONG"
        };
        let backed = if self.backed(&record.item.kana, &output.text) {
            ""
        } else {
            " unbacked"
        };
        let fate = match &output.fate {
            Fate::Converted => String::new(),
            other => format!(" {other:?}"),
        };
        println!("  {label:<11} {} [{verdict}{backed}{fate}]", output.text);
    }
}
