use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use lime_protocol::Segment;

use crate::error::ClientError;
use crate::worker::{self, Job};

/// 期限の足し算があふれたときに使う、実質無期限の長さ。
const UNBOUNDED: Duration = Duration::from_secs(60 * 60 * 24);

/// 変換サーバーへのクライアント。接続は専用のスレッドが持ち、最初の要求で遅延して張る。
pub struct Client {
    jobs: Option<Sender<Job>>,
    worker: Option<JoinHandle<()>>,
}

impl Client {
    pub fn new(pipe_name: impl Into<String>) -> Self {
        let pipe_name = pipe_name.into();
        let (jobs, rx) = mpsc::channel();
        // スレッドを作れなくても panic はしない。以後の要求が `Unavailable` になるだけ。
        let worker = thread::Builder::new()
            .name("lime-client".into())
            .spawn(move || worker::run(pipe_name, rx))
            .ok();
        Self {
            jobs: worker.is_some().then_some(jobs),
            worker,
        }
    }

    /// `timeout` を超えて呼び出し元を待たせない。
    pub fn convert(&self, kana: &str, timeout: Duration) -> Result<Vec<Segment>, ClientError> {
        let jobs = self.jobs.as_ref().ok_or(ClientError::Unavailable)?;
        let now = Instant::now();
        let deadline = now.checked_add(timeout).unwrap_or(now + UNBOUNDED);
        let (reply, answer) = mpsc::sync_channel(1);
        let job = Job {
            kana: kana.to_owned(),
            deadline,
            reply,
        };
        jobs.send(job).map_err(|_| ClientError::Unavailable)?;
        match answer.recv_timeout(timeout) {
            Ok(result) => result,
            Err(RecvTimeoutError::Timeout) => Err(ClientError::Timeout),
            Err(RecvTimeoutError::Disconnected) => Err(ClientError::Unavailable),
        }
    }
}

impl Drop for Client {
    /// ワーカーが I/O の途中でも、その要求の期限までには終わる。
    fn drop(&mut self) {
        self.jobs.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
