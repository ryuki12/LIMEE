//! ワーカーに渡す仕事の受付。呼び出し側のスレッドは短くロックして置くだけで、I/O はしない。
//!
//! 打鍵のたびに要求が出るので、追いつかないときに古い読みを積み上げても意味がない。
//! `latest` は 1 件だけ持ち、新しいものが古いものを置き換える。

use std::collections::VecDeque;
use std::sync::mpsc::SyncSender;
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Instant;

use lime_protocol::Segment;

use crate::error::ClientError;

/// 同期の `convert` の 1 回分。呼び出し側が答えを待っている。
pub struct Job {
    pub kana: String,
    pub deadline: Instant,
    pub reply: SyncSender<Result<Vec<Segment>, ClientError>>,
}

pub enum Work {
    /// 答えを待つ人がいる同期の要求。
    Blocking(Job),
    /// 最新の読み。答えは聞き手に渡す。
    Latest(String),
}

#[derive(Default)]
struct State {
    latest: Option<String>,
    jobs: VecDeque<Job>,
    closing: bool,
    /// ワーカーが仕事待ちで眠っている。起こす必要があるときだけ通知するための印。
    sleeping: bool,
}

#[derive(Default)]
pub struct Inbox {
    state: Mutex<State>,
    wake: Condvar,
}

impl Inbox {
    /// 待っている読みがあれば置き換える。処理中の要求は止めない。
    pub fn put_latest(&self, kana: &str) {
        let mut state = self.lock();
        state.latest = Some(kana.to_owned());
        self.notify_if_sleeping(state);
    }

    pub fn put_job(&self, job: Job) {
        let mut state = self.lock();
        state.jobs.push_back(job);
        self.notify_if_sleeping(state);
    }

    /// 以後 `next` は `None` を返す。待っていた仕事は捨てる（同期の呼び出し側は切断で気づく）。
    pub fn close(&self) {
        let mut state = self.lock();
        state.closing = true;
        state.latest = None;
        state.jobs.clear();
        drop(state);
        self.wake.notify_all();
    }

    /// 次の仕事。同期の要求が先。閉じたら `None`。
    pub fn next(&self) -> Option<Work> {
        let mut state = self.lock();
        loop {
            if state.closing {
                return None;
            }
            if let Some(job) = state.jobs.pop_front() {
                return Some(Work::Blocking(job));
            }
            if let Some(kana) = state.latest.take() {
                return Some(Work::Latest(kana));
            }
            state.sleeping = true;
            state = self.wake.wait(state).unwrap_or_else(|e| e.into_inner());
            state.sleeping = false;
        }
    }

    fn notify_if_sleeping(&self, state: MutexGuard<'_, State>) {
        let sleeping = state.sleeping;
        drop(state);
        if sleeping {
            self.wake.notify_one();
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // 中の更新はどれも途中で panic しないので、毒化していても状態は整っている。
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use super::*;

    fn latest(work: Option<Work>) -> String {
        match work {
            Some(Work::Latest(kana)) => kana,
            _ => panic!("expected the latest kana"),
        }
    }

    fn job(kana: &str) -> Job {
        Job {
            kana: kana.to_owned(),
            deadline: Instant::now() + Duration::from_secs(1),
            reply: mpsc::sync_channel(1).0,
        }
    }

    #[test]
    fn a_newer_kana_replaces_the_one_waiting() {
        let inbox = Inbox::default();

        inbox.put_latest("あ");
        inbox.put_latest("あい");
        inbox.put_latest("あいう");

        assert_eq!(latest(inbox.next()), "あいう");
    }

    #[test]
    fn a_kana_taken_for_processing_is_not_replaced_only_followed() {
        let inbox = Inbox::default();
        inbox.put_latest("あ");
        let in_flight = latest(inbox.next());

        inbox.put_latest("あい");
        inbox.put_latest("あいう");

        assert_eq!(in_flight, "あ");
        assert_eq!(latest(inbox.next()), "あいう");
    }

    #[test]
    fn a_blocking_job_goes_before_the_latest_kana() {
        let inbox = Inbox::default();
        inbox.put_latest("あ");
        inbox.put_job(job("い"));

        assert!(matches!(inbox.next(), Some(Work::Blocking(j)) if j.kana == "い"));
        assert_eq!(latest(inbox.next()), "あ");
    }

    #[test]
    fn next_sleeps_until_something_arrives() {
        let inbox = Arc::new(Inbox::default());
        let waiter = thread::spawn({
            let inbox = Arc::clone(&inbox);
            move || latest(inbox.next())
        });
        thread::sleep(Duration::from_millis(50));

        inbox.put_latest("あ");

        assert_eq!(waiter.join().unwrap(), "あ");
    }

    #[test]
    fn closing_wakes_the_sleeper_and_drops_the_waiting_work() {
        let inbox = Arc::new(Inbox::default());
        let waiter = thread::spawn({
            let inbox = Arc::clone(&inbox);
            move || inbox.next().is_none()
        });
        thread::sleep(Duration::from_millis(50));

        inbox.close();
        inbox.put_latest("あ");

        assert!(waiter.join().unwrap());
        assert!(inbox.next().is_none());
    }
}
