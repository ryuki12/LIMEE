//! 名前付きパイプの往復時間の計測。サーバーは同じプロセスの別スレッドで動かす。
//!
//! `cargo run --release -p lime-server --example pipe_bench`

use std::sync::Arc;
use std::time::{Duration, Instant};

use lime_client::Client;
use lime_protocol::Segment;
use lime_server::{Converter, Server};
use tokio::sync::oneshot;

const WARMUP: usize = 50;
const SAMPLES: usize = 1000;
const KANA: &str = "きょうはとてもいいてんきなのでさんぽにいきます";
const TIMEOUT: Duration = Duration::from_secs(5);

struct Identity;

impl Converter for Identity {
    fn convert(&self, kana: &str) -> Vec<Segment> {
        vec![Segment {
            reading: kana.to_owned(),
            surface: kana.to_owned(),
        }]
    }
}

fn percentile(sorted: &[Duration], p: f64) -> Duration {
    let rank = ((sorted.len() as f64) * p).ceil() as usize;
    sorted[rank.saturating_sub(1).min(sorted.len() - 1)]
}

fn main() {
    let name = format!(r"\\.\pipe\lime-bench-{}", std::process::id());
    let (stop_tx, stop_rx) = oneshot::channel::<()>();
    let (ready_tx, ready_rx) = std::sync::mpsc::channel();
    let server_name = name.clone();
    let server = std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().expect("runtime");
        rt.block_on(async move {
            let server = Server::bind(&server_name, Arc::new(Identity)).expect("bind");
            ready_tx.send(()).expect("ready");
            server
                .run(async {
                    let _ = stop_rx.await;
                })
                .await
                .expect("serve");
        });
    });
    ready_rx.recv().expect("server ready");

    let client = Client::new(&name);
    for _ in 0..WARMUP {
        client.convert(KANA, TIMEOUT).expect("warmup");
    }
    let mut samples = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let started = Instant::now();
        client.convert(KANA, TIMEOUT).expect("convert");
        samples.push(started.elapsed());
    }
    samples.sort();

    let us = |d: Duration| d.as_micros();
    println!(
        "round trips: {SAMPLES} (warmup {WARMUP}), request: {} chars",
        KANA.chars().count()
    );
    println!(
        "p50={}us p90={}us p99={}us max={}us",
        us(percentile(&samples, 0.50)),
        us(percentile(&samples, 0.90)),
        us(percentile(&samples, 0.99)),
        us(*samples.last().expect("samples")),
    );

    drop(client);
    let _ = stop_tx.send(());
    server.join().expect("server thread");
}
