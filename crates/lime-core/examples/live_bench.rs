//! Per-keystroke latency of the live conversion and of `Session` against the real dictionary.
//!
//! `cargo run --release -p lime-core --example live_bench [-- path/to/lime.dict]`

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use std::collections::HashMap;
use std::sync::Arc;

use lime_core::{Converter, Dictionary, Key, Learning, NoLearning, Session};

const READING: &str = "きのうともだちとえきまえのかふぇでこーひーをのみながらこんどのりょこうのけいかくについてはなしあいました";
const SENTENCES: [&str; 5] = [
    "きょうはいいてんきですね",
    "わたしはがくせいです",
    "にほんごをにゅうりょくする",
    "らいぶへんかんはべんりです",
    "あしたはあめがふるかもしれない",
];
const OPEN_RUNS: usize = 3;
const WARMUP_ROUNDS: usize = 3;
const MEASURED_ROUNDS: usize = 5;
const TABLE_LENGTHS: [usize; 4] = [1, 10, 26, 52];
const DEFAULT_PATH: &str = "../../data/build/lime.dict";

fn percentile(sorted: &[Duration], p: f64) -> Duration {
    let index = ((sorted.len() as f64 * p).ceil() as usize).clamp(1, sorted.len()) - 1;
    sorted[index]
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn prefixes() -> Vec<&'static str> {
    READING
        .char_indices()
        .map(|(i, c)| &READING[..i + c.len_utf8()])
        .collect()
}

fn run_round(converter: &Converter, prefixes: &[&str]) -> Vec<Duration> {
    prefixes
        .iter()
        .map(|p| {
            let start = Instant::now();
            std::hint::black_box(converter.convert(std::hint::black_box(p)));
            start.elapsed()
        })
        .collect()
}

fn report_open(path: &PathBuf) -> Result<Dictionary, lime_core::DictError> {
    let mut last = None;
    for run in 1..=OPEN_RUNS {
        let start = Instant::now();
        let dict = Dictionary::open(path)?;
        println!("open run {run}: {:.3} ms", ms(start.elapsed()));
        last = Some(dict);
    }
    last.ok_or(lime_core::DictError::Truncated)
}

fn report_live(dict: &Dictionary) {
    let converter = Converter::new(dict);
    let prefixes = prefixes();
    for _ in 0..WARMUP_ROUNDS {
        run_round(&converter, &prefixes);
    }
    let rounds: Vec<Vec<Duration>> = (0..MEASURED_ROUNDS)
        .map(|_| run_round(&converter, &prefixes))
        .collect();
    let mut all: Vec<Duration> = rounds.iter().flatten().copied().collect();
    all.sort();
    println!(
        "per keystroke ({} samples): p50 {:.3} ms  p90 {:.3} ms  p99 {:.3} ms  max {:.3} ms",
        all.len(),
        ms(percentile(&all, 0.50)),
        ms(percentile(&all, 0.90)),
        ms(percentile(&all, 0.99)),
        ms(all[all.len() - 1]),
    );
    println!("by prefix length (chars): median of {MEASURED_ROUNDS} rounds");
    for len in TABLE_LENGTHS {
        let mut times: Vec<Duration> = rounds.iter().map(|r| r[len - 1]).collect();
        times.sort();
        println!("  {len:>3}: {:.3} ms", ms(times[times.len() / 2]));
    }
}

const ROMAJI: &str =
    "kinoutomodachitoekimaenokafedekohiiwonominagarakondonoryokounokeikakunitsuitehanashiaimashita";

/// A few dozen learned choices, as a user would have after some weeks.
struct SampleLearning(HashMap<String, String>);

impl Learning for SampleLearning {
    fn lookup(&self, reading: &str) -> Option<String> {
        self.0.get(reading).cloned()
    }
    fn record(&self, _: &str, _: &str) {}
    fn forget(&self, _: &str, _: &str) {}
}

fn sample_learning() -> SampleLearning {
    let pairs = [
        ("きしゃ", "貴社"),
        ("こんど", "今度"),
        ("けいかく", "計画"),
        ("ともだち", "友達"),
        ("らいむ", "LIME"),
    ];
    SampleLearning(
        pairs
            .iter()
            .map(|(r, s)| (r.to_string(), s.to_string()))
            .collect(),
    )
}

fn session_round(session: &mut Session) -> Vec<Duration> {
    let times = ROMAJI
        .chars()
        .map(|c| {
            let start = Instant::now();
            std::hint::black_box(session.handle(Key::Char(c)));
            std::hint::black_box(session.view());
            start.elapsed()
        })
        .collect();
    session.reset();
    times
}

fn report_session(dict: &Arc<Dictionary>, label: &str, learning: Arc<dyn Learning>) {
    let mut session = Session::new(dict.clone(), learning);
    for _ in 0..WARMUP_ROUNDS {
        session_round(&mut session);
    }
    let mut all: Vec<Duration> = (0..MEASURED_ROUNDS * 4)
        .flat_map(|_| session_round(&mut session))
        .collect();
    all.sort();
    println!(
        "Session::handle + view, {label} ({} samples, up to {} chars): p50 {:.3} ms  p90 {:.3} ms  p99 {:.3} ms  max {:.3} ms",
        all.len(),
        ROMAJI.len(),
        ms(percentile(&all, 0.50)),
        ms(percentile(&all, 0.90)),
        ms(percentile(&all, 0.99)),
        ms(all[all.len() - 1]),
    );
}

fn report_sentences(dict: &Dictionary) {
    let converter = Converter::new(dict);
    for kana in SENTENCES {
        let text: String = converter
            .convert(kana)
            .iter()
            .map(|s| s.surface.as_str())
            .collect();
        println!("{kana} -> {text}");
    }
}

fn main() -> ExitCode {
    let path = std::env::args().nth(1).map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(DEFAULT_PATH),
        PathBuf::from,
    );
    let dict = match report_open(&path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!(
                "cannot open {} ({e}); run `cargo xtask dict` first",
                path.display()
            );
            return ExitCode::FAILURE;
        }
    };
    report_live(&dict);
    let dict = Arc::new(dict);
    report_session(&dict, "no learning", Arc::new(NoLearning));
    report_session(&dict, "learned choices", Arc::new(sample_learning()));
    report_sentences(&dict);
    ExitCode::SUCCESS
}
