#![allow(dead_code)]

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use lime_protocol::Segment;
use lime_server::{Converter, ServeError, Server};
use tokio::sync::oneshot;

pub const TIMEOUT: Duration = Duration::from_secs(5);

pub fn unique_pipe_name() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    format!(
        r"\\.\pipe\lime-test-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

pub fn segment(text: &str) -> Segment {
    Segment {
        reading: text.to_owned(),
        surface: text.to_owned(),
    }
}

/// 入力をそのまま 1 文節で返す。`slow` で始まる入力だけ `delay` だけ待つ。
pub struct FakeConverter {
    pub delay: Duration,
}

impl Converter for FakeConverter {
    fn convert(&self, kana: &str) -> Vec<Segment> {
        if kana.starts_with("slow") {
            thread::sleep(self.delay);
        }
        vec![segment(kana)]
    }
}

pub fn identity() -> Arc<dyn Converter> {
    Arc::new(FakeConverter {
        delay: Duration::ZERO,
    })
}

/// 別スレッドのランタイムで動くサーバー。`stop` か drop で止まる。
pub struct TestServer {
    shutdown: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl TestServer {
    pub fn start(name: &str, converter: Arc<dyn Converter>) -> Self {
        Self::try_start(name, converter).expect("bind")
    }

    pub fn try_start(name: &str, converter: Arc<dyn Converter>) -> Result<Self, ServeError> {
        let (shutdown, stop) = oneshot::channel::<()>();
        let (bound_tx, bound_rx) = mpsc::channel();
        let name = name.to_owned();
        let thread = thread::spawn(move || {
            let rt = tokio::runtime::Runtime::new().unwrap();
            rt.block_on(async move {
                let server = match Server::bind(&name, converter) {
                    Ok(server) => server,
                    Err(e) => return bound_tx.send(Err(e)).unwrap(),
                };
                bound_tx.send(Ok(())).unwrap();
                server
                    .run(async {
                        let _ = stop.await;
                    })
                    .await
                    .unwrap();
            });
        });
        match bound_rx.recv().unwrap() {
            Ok(()) => Ok(Self {
                shutdown: Some(shutdown),
                thread: Some(thread),
            }),
            Err(e) => {
                thread.join().unwrap();
                Err(e)
            }
        }
    }

    pub fn stop(mut self) {
        self.shutdown_and_join();
    }

    fn shutdown_and_join(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
        if let Some(t) = self.thread.take() {
            t.join().unwrap();
        }
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.shutdown_and_join();
    }
}
