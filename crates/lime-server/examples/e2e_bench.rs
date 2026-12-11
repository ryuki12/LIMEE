//! サーバー経由とプロセス内の直接呼び出しで、ライブ変換の 1 打鍵の時間を比べる。
//!
//! ```text
//! cargo build --release -p lime-server --bins --examples
//! target/release/examples/e2e_bench [latency] [--rounds N]
//! target/release/examples/e2e_bench startup
//! ```
//! 両方を同じ `NeuralConverter` に向け、ラウンドごとに交互に走らせる。差は、パイプ・
//! postcard・tokio・`spawn_blocking`・直列化の分だけになる。

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use lime_client::Client;
use lime_server::{
    Converter, KarukanRefiner, NeuralConverter, Server, find_model_dir, inference_threads,
};
use tokio::sync::oneshot;

const READING: &str = "きのうともだちとえきまえのかふぇでこーひーをのみながらこんどのりょこうのけいかくについてはなしあいました";
/// 前のラウンドの文脈を引き継がないための、無関係な読み。
const RESET_READING: &str = "わたしはがくせいです";
const WARM_UP_ROUNDS: usize = 3;
const DEFAULT_MEASURED_ROUNDS: usize = 5;
const STARTUP_RUNS: usize = 3;
const TIMEOUT: Duration = Duration::from_secs(5);
const READY_DEADLINE: Duration = Duration::from_secs(30);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rounds = flag_value(&args, "--rounds").map_or(DEFAULT_MEASURED_ROUNDS, |v| {
        v.parse().expect("--rounds takes a number")
    });
    match args.first().map(String::as_str) {
        Some("startup") => startup(),
        Some("startup-child") => startup_child(),
        None | Some("latency") | Some("--rounds") => latency(rounds),
        Some(other) => panic!("unknown mode {other:?}"),
    }
}

fn flag_value<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let at = args.iter().position(|a| a == flag)?;
    args.get(at + 1).map(String::as_str)
}

fn model_dir() -> PathBuf {
    let exe = std::env::current_exe().expect("exe path");
    find_model_dir(exe.parent().expect("exe dir"))
        .expect("the model is missing: run `cargo xtask model`")
}

fn prefixes() -> Vec<String> {
    let ends = READING.char_indices().map(|(i, c)| i + c.len_utf8());
    ends.map(|end| READING[..end].to_owned()).collect()
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    let rank = (sorted.len() as f64 * p).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

struct Stats {
    p50: f64,
    p90: f64,
    p99: f64,
    max: f64,
}

fn stats(samples: &[f64]) -> Stats {
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    Stats {
        p50: percentile(&sorted, 0.50),
        p90: percentile(&sorted, 0.90),
        p99: percentile(&sorted, 0.99),
        max: *sorted.last().expect("samples"),
    }
}

fn print_row(label: &str, s: &Stats) {
    println!(
        "| {label:<22} | {:>7.2} | {:>7.2} | {:>7.2} | {:>7.2} |",
        s.p50, s.p90, s.p99, s.max
    );
}

/// 起動したサーバーと、それを止めるための部品。
struct RunningServer {
    name: String,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl RunningServer {
    fn start(converter: Arc<dyn Converter>) -> Self {
        let name = format!(r"\\.\pipe\lime-e2e-bench-{}", std::process::id());
        let (stop, stop_rx) = oneshot::channel::<()>();
        let (bound_tx, bound_rx) = std::sync::mpsc::channel();
        let server_name = name.clone();
        let thread = std::thread::spawn(move || {
            let runtime = tokio::runtime::Runtime::new().expect("runtime");
            runtime.block_on(async move {
                let server = Server::bind(&server_name, converter).expect("bind");
                bound_tx.send(()).expect("bound");
                let _ = server
                    .run(async {
                        let _ = stop_rx.await;
                    })
                    .await;
            });
        });
        bound_rx.recv().expect("server bound");
        Self {
            name,
            stop: Some(stop),
            thread: Some(thread),
        }
    }
}

impl Drop for RunningServer {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// 全部の接頭辞を順に変換して、1 打鍵ごとの時間（ms）と答えの表記を返す。
fn simulate(mut convert: impl FnMut(&str) -> String) -> (Vec<f64>, Vec<String>) {
    let mut times = Vec::new();
    let mut surfaces = Vec::new();
    for prefix in prefixes() {
        let started = Instant::now();
        let surface = convert(&prefix);
        times.push(ms(started.elapsed()));
        surfaces.push(surface);
    }
    (times, surfaces)
}

fn latency(measured_rounds: usize) {
    let dir = model_dir();
    let (refiner, timings) = KarukanRefiner::load(&dir, inference_threads()).expect("load model");
    let converter = Arc::new(NeuralConverter::default());
    converter.install(refiner);
    let server = RunningServer::start(converter.clone());
    let client = Client::new(&server.name);

    let direct = |prefix: &str| join_surfaces(&converter.convert(prefix));
    let piped = |prefix: &str| join_surfaces(&client.convert(prefix, TIMEOUT).expect("convert"));

    // 3 本目は「同じ直接呼び出しをもう 1 回」の対照。サーバーとの差がこれより大きくなければ、
    // 差は測定の揺れの範囲に埋もれている。
    let mut paths: [(&str, Passes); 3] = [
        ("server (pipe)", Passes::default()),
        ("in-process (direct)", Passes::default()),
        ("in-process (control)", Passes::default()),
    ];
    let mut mismatches = 0;
    for round in 0..WARM_UP_ROUNDS + measured_rounds {
        // 順番の有利不利を打ち消すため、ラウンドごとに先頭を回す。
        let mut results: [Option<(Vec<f64>, Vec<String>)>; 3] = [None, None, None];
        for turn in 0..3 {
            let which = (round + turn) % 3;
            results[which] = Some(match which {
                0 => pass(&converter, piped),
                _ => pass(&converter, direct),
            });
        }
        if round < WARM_UP_ROUNDS {
            continue;
        }
        let [Some(s), Some(d), Some(c)] = results else {
            unreachable!("every path ran")
        };
        mismatches += s.1.iter().zip(&d.1).filter(|(a, b)| a != b).count();
        paths[0]
            .1
            .paired
            .extend(s.0.iter().zip(&d.0).map(|(a, b)| a - b));
        paths[2]
            .1
            .paired
            .extend(c.0.iter().zip(&d.0).map(|(a, b)| a - b));
        for (path, times) in paths.iter_mut().zip([s.0, d.0, c.0]) {
            path.1.times.extend(times);
        }
    }

    println!(
        "threads={}, model load {:.0} ms, warm-up {:.0} ms",
        inference_threads(),
        ms(timings.model),
        ms(timings.warm_up)
    );
    println!(
        "{} keystrokes/round x {measured_rounds} measured rounds (+{WARM_UP_ROUNDS} warm-up), \
         {} samples per path; answers differing between server and direct: {mismatches}\n",
        prefixes().len(),
        paths[0].1.times.len()
    );
    println!("| path                   |  p50 ms |  p90 ms |  p99 ms |  max ms |");
    println!("| ---------------------- | ------- | ------- | ------- | ------- |");
    let all: Vec<Stats> = paths.iter().map(|(_, p)| stats(&p.times)).collect();
    for ((label, _), stat) in paths.iter().zip(&all) {
        print_row(label, stat);
    }
    let diff = |a: &Stats, b: &Stats| (a.p50 - b.p50, a.p99 - b.p99);
    let (server_p50, server_p99) = diff(&all[0], &all[1]);
    let (control_p50, control_p99) = diff(&all[2], &all[1]);
    println!(
        "\noverhead server - in-process: p50 {server_p50:+.3} ms, p99 {server_p99:+.3} ms\n\
         noise floor control - in-process: p50 {control_p50:+.3} ms, p99 {control_p99:+.3} ms"
    );
    let paired = |p: &Passes| stats(&p.paired);
    let (sp, cp) = (paired(&paths[0].1), paired(&paths[2].1));
    println!(
        "paired per-keystroke difference vs in-process: server p50 {:+.3} ms, p99 {:+.3} ms; \
         control p50 {:+.3} ms, p99 {:+.3} ms",
        sp.p50, sp.p99, cp.p50, cp.p99
    );
}

#[derive(Default)]
struct Passes {
    times: Vec<f64>,
    /// 同じラウンドの同じ打鍵での、直接呼び出しとの差。
    paired: Vec<f64>,
}

fn join_surfaces(segments: &[lime_protocol::Segment]) -> String {
    segments.iter().map(|s| s.surface.as_str()).collect()
}

fn pass(
    converter: &NeuralConverter,
    convert: impl FnMut(&str) -> String,
) -> (Vec<f64>, Vec<String>) {
    converter.convert(RESET_READING);
    simulate(convert)
}

/// 子プロセスとして、起動の内訳を 1 行で出す。
fn startup_child() {
    let entered = Instant::now();
    let dir = model_dir();
    let (_refiner, timings) = KarukanRefiner::load(&dir, inference_threads()).expect("load");
    let ready = entered.elapsed();
    let tokenizer = std::fs::read(dir.join("tokenizer.json")).expect("tokenizer.json");
    let started = Instant::now();
    tokenizers::Tokenizer::from_bytes(&tokenizer).expect("parse tokenizer");
    println!(
        "ready_ms={:.1} model_ms={:.1} warm_up_ms={:.1} tokenizer_parse_ms={:.1}",
        ms(ready),
        ms(timings.model),
        ms(timings.warm_up),
        ms(started.elapsed())
    );
}

fn startup() {
    println!(
        "| run | child: load+warm-up | model load | of which tokenizer.json parse | warm-up | real lime-server: first answer | first neural answer |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- |");
    for run in 1..=STARTUP_RUNS {
        let child = run_child_breakdown();
        let (first, neural) = time_real_server(run);
        println!(
            "| {run} | {} ms | {} ms | {} ms | {} ms | {first:.1} ms | {neural:.1} ms |",
            child["ready_ms"], child["model_ms"], child["tokenizer_parse_ms"], child["warm_up_ms"]
        );
    }
}

fn run_child_breakdown() -> std::collections::HashMap<String, String> {
    let exe = std::env::current_exe().expect("exe");
    let out = Command::new(exe)
        .arg("startup-child")
        .output()
        .expect("run child");
    assert!(out.status.success(), "child failed");
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect()
}

/// 本物の `lime-server.exe` を起動して、(最初の答えまで, ニューラルの答えまで) の ms を返す。
fn time_real_server(run: usize) -> (f64, f64) {
    let exe = std::env::current_exe().expect("exe");
    let server_exe = exe
        .ancestors()
        .nth(2)
        .expect("target dir")
        .join("lime-server.exe");
    let name = format!(r"\\.\pipe\lime-e2e-startup-{}-{run}", std::process::id());
    let started = Instant::now();
    let child = Command::new(server_exe)
        .args(["--pipe-name", &name])
        .stdout(Stdio::null())
        .spawn()
        .expect("spawn lime-server (build it with --bins)");
    let mut guard = KillOnDrop(child);
    let (mut first, mut neural) = (None, None);
    while neural.is_none() && started.elapsed() < READY_DEADLINE {
        // 接続の失敗が `Client` の再接続待ちに残らないよう、毎回新しい `Client` で試す。
        let answer = Client::new(&name).convert("かんじ", Duration::from_millis(500));
        if let Ok(segments) = answer {
            first.get_or_insert(ms(started.elapsed()));
            if join_surfaces(&segments) != "かんじ" {
                neural = Some(ms(started.elapsed()));
            }
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(guard.0.try_wait().expect("wait").is_none(), "server exited");
    (
        first.expect("no answer"),
        neural.expect("model never became ready"),
    )
}

struct KillOnDrop(Child);

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
