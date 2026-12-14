use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use lime_protocol::Segment;

use crate::error::ClientError;
use crate::event::Event;
use crate::inbox::Job;
use crate::shared::Shared;
use crate::worker;
use crate::{Answer, Listener};

/// 期限の足し算があふれたときに使う、実質無期限の長さ。
const UNBOUNDED: Duration = Duration::from_secs(60 * 60 * 24);

/// ワーカーの起動の状態。スレッドは最初の要求まで作らない。
enum Worker {
    NotStarted {
        pipe_name: String,
        listener: Listener,
    },
    Running(JoinHandle<()>),
    /// スレッドを作れなかった。以後の要求は何もしない。
    Unavailable,
}

/// 変換サーバーへのクライアント。接続は専用のスレッドが持ち、最初の要求で遅延して張る。
///
/// 打鍵の経路は `submit`。置くだけで戻り、I/O もスレッドの待ちもしない。
pub struct Client {
    shared: Option<Arc<Shared>>,
    worker: Mutex<Worker>,
}

impl Client {
    /// 答えを受け取らないクライアント。同期の `convert` だけを使う側のため。
    pub fn new(pipe_name: impl Into<String>) -> Self {
        Self::with_listener(pipe_name, |_| {})
    }

    /// `submit` した読みの答えは、ワーカーのスレッドで `listener` に渡る。
    /// `listener` は何もロックしない短い処理にすること（次の要求がその間待たされる）。
    pub fn with_listener(
        pipe_name: impl Into<String>,
        listener: impl Fn(Answer) + Send + 'static,
    ) -> Self {
        let shared = Event::new()
            .ok()
            .map(|cancel| Arc::new(Shared::new(cancel)));
        let worker = match shared {
            Some(_) => Worker::NotStarted {
                pipe_name: pipe_name.into(),
                listener: Box::new(listener),
            },
            None => Worker::Unavailable,
        };
        Self {
            shared,
            worker: Mutex::new(worker),
        }
    }

    /// `kana` の変換をサーバーに頼む。答えは `listener` に届く。呼び出し元を待たせない。
    ///
    /// 要求は同時に 1 つだけ送る。処理中に来た読みは、最新の 1 つだけが待つ。
    /// つながらない間は、何もせずに戻る。
    pub fn submit(&self, kana: &str) {
        let Some(shared) = self.shared.as_ref() else {
            return;
        };
        if shared.is_quiet() || !self.ensure_started(shared) {
            return;
        }
        shared.inbox.put_latest(kana);
    }

    /// `timeout` を超えて呼び出し元を待たせない同期の変換。
    pub fn convert(&self, kana: &str, timeout: Duration) -> Result<Vec<Segment>, ClientError> {
        let shared = self.shared.as_ref().ok_or(ClientError::Unavailable)?;
        if !self.ensure_started(shared) {
            return Err(ClientError::Unavailable);
        }
        let now = Instant::now();
        let deadline = now.checked_add(timeout).unwrap_or(now + UNBOUNDED);
        let (reply, answer) = mpsc::sync_channel(1);
        shared.inbox.put_job(Job {
            kana: kana.to_owned(),
            deadline,
            reply,
        });
        match answer.recv_timeout(timeout) {
            Ok(result) => result,
            Err(RecvTimeoutError::Timeout) => Err(ClientError::Timeout),
            Err(RecvTimeoutError::Disconnected) => Err(ClientError::Unavailable),
        }
    }

    /// ワーカーが動いているか、今動かせたら `true`。
    fn ensure_started(&self, shared: &Arc<Shared>) -> bool {
        let mut worker = self.lock();
        let started = std::mem::replace(&mut *worker, Worker::Unavailable);
        *worker = match started {
            Worker::NotStarted {
                pipe_name,
                listener,
            } => {
                let shared = Arc::clone(shared);
                thread::Builder::new()
                    .name("lime-client".into())
                    .spawn(move || worker::run(pipe_name, shared, listener))
                    .map_or(Worker::Unavailable, Worker::Running)
            }
            other => other,
        };
        matches!(*worker, Worker::Running(_))
    }

    fn lock(&self) -> MutexGuard<'_, Worker> {
        self.worker.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Drop for Client {
    /// 戻るまでにワーカーは終わっている。I/O の途中でも、その待ちを中断するので、
    /// 要求の期限を待たない。DLL が外されたあとにスレッドが残らないための約束。
    fn drop(&mut self) {
        let Some(shared) = self.shared.as_ref() else {
            return;
        };
        shared.inbox.close();
        shared.cancel.set();
        let worker = std::mem::replace(&mut *self.lock(), Worker::Unavailable);
        if let Worker::Running(handle) = worker {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has_thread(client: &Client) -> bool {
        matches!(*client.lock(), Worker::Running(_))
    }

    #[test]
    fn no_thread_exists_until_the_first_request() {
        let client = Client::new(r"\\.\pipe\lime-client-lazy-test");
        assert!(!has_thread(&client));

        client.submit("あ");

        assert!(has_thread(&client));
    }

    #[test]
    fn dropping_a_client_nobody_used_has_nothing_to_wait_for() {
        let client = Client::new(r"\\.\pipe\lime-client-lazy-test");
        assert!(!has_thread(&client));
        drop(client);
    }
}
