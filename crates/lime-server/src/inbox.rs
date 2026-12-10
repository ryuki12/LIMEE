use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tokio::sync::Notify;

/// 1 つの接続に届いた、まだ答えていない要求。
pub struct Pending {
    pub seq: u64,
    pub kana: String,
    /// 新しい要求が届くか接続が閉じると立つ。立った要求の答えは誰も待っていない。
    pub stale: Arc<AtomicBool>,
}

/// 接続ごとの受付。答えを待つのは最新の要求だけなので、未処理の要求は 1 件しか持たない。
///
/// ライブ変換では打鍵のたびに要求が出るので、変換が追いつかないときに
/// 古い読みの変換を積み上げても、画面に出す前に次の打鍵で上書きされる。
#[derive(Default)]
pub struct Inbox {
    state: Mutex<State>,
    wake: Notify,
}

#[derive(Default)]
struct State {
    waiting: Option<Pending>,
    running: Option<Arc<AtomicBool>>,
    closed: bool,
}

impl Inbox {
    /// 未処理の要求と処理中の要求を古いものとして、`kana` の要求を受け付ける。
    pub fn submit(&self, seq: u64, kana: String) {
        let mut state = self.lock();
        state.mark_all_stale();
        state.waiting = Some(Pending {
            seq,
            kana,
            stale: Arc::new(AtomicBool::new(false)),
        });
        drop(state);
        self.wake.notify_one();
    }

    /// 接続が閉じた。未処理の要求は捨て、処理中の要求は古いものにする。
    pub fn close(&self) {
        let mut state = self.lock();
        state.mark_all_stale();
        state.waiting = None;
        state.closed = true;
        drop(state);
        self.wake.notify_one();
    }

    /// 次に処理する要求。閉じたあとは `None`。
    pub async fn next(&self) -> Option<Pending> {
        loop {
            {
                let mut state = self.lock();
                if state.closed {
                    return None;
                }
                if let Some(pending) = state.waiting.take() {
                    state.running = Some(Arc::clone(&pending.stale));
                    return Some(pending);
                }
            }
            self.wake.notified().await;
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        // 中の更新はどれも途中で panic しないので、毒化していても状態は整っている。
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl State {
    fn mark_all_stale(&mut self) {
        let waiting = self.waiting.as_ref().map(|p| &p.stale);
        for flag in waiting.into_iter().chain(self.running.as_ref()) {
            flag.store(true, Ordering::Release);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_stale(pending: &Pending) -> bool {
        pending.stale.load(Ordering::Acquire)
    }

    #[tokio::test]
    async fn requests_come_out_one_at_a_time_in_order() {
        let inbox = Inbox::default();

        inbox.submit(1, "あ".into());
        let first = inbox.next().await.unwrap();
        inbox.submit(2, "い".into());
        let second = inbox.next().await.unwrap();

        assert_eq!((first.seq, second.seq), (1, 2));
    }

    #[tokio::test]
    async fn only_the_newest_waiting_request_is_kept() {
        let inbox = Inbox::default();

        inbox.submit(1, "あ".into());
        inbox.submit(2, "あい".into());
        inbox.submit(3, "あいう".into());

        let next = inbox.next().await.unwrap();
        assert_eq!((next.seq, next.kana.as_str()), (3, "あいう"));
        assert!(!is_stale(&next));
    }

    #[tokio::test]
    async fn a_newer_request_makes_the_one_being_converted_stale() {
        let inbox = Inbox::default();
        inbox.submit(1, "あ".into());
        let running = inbox.next().await.unwrap();

        inbox.submit(2, "あい".into());

        assert!(is_stale(&running));
        assert!(!is_stale(&inbox.next().await.unwrap()));
    }

    #[tokio::test]
    async fn closing_makes_the_running_request_stale_and_ends_the_stream() {
        let inbox = Inbox::default();
        inbox.submit(1, "あ".into());
        let running = inbox.next().await.unwrap();
        inbox.submit(2, "あい".into());

        inbox.close();

        assert!(is_stale(&running));
        assert!(inbox.next().await.is_none());
    }

    #[tokio::test]
    async fn next_waits_for_a_request_that_arrives_later() {
        let inbox = Arc::new(Inbox::default());
        let waiter = tokio::spawn({
            let inbox = Arc::clone(&inbox);
            async move { inbox.next().await.map(|p| p.seq) }
        });
        tokio::task::yield_now().await;

        inbox.submit(7, "あ".into());

        assert_eq!(waiter.await.unwrap(), Some(7));
    }
}
