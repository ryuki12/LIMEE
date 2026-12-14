//! 呼び出し側のスレッドとワーカーが共有するもの。

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::event::Event;
use crate::inbox::Inbox;

/// `quiet_until` が「なし」であることを表す値。
const NOT_QUIET: u64 = 0;

pub struct Shared {
    pub inbox: Inbox,
    /// `Client` が落ちるときに立てる。立つと、待ち中の I/O もすぐ中断される。
    pub cancel: Event,
    epoch: Instant,
    /// ワーカーがつながらなかったあと、次に試すまでの間（`epoch` からのミリ秒）。
    quiet_until: AtomicU64,
}

impl Shared {
    pub fn new(cancel: Event) -> Self {
        Self {
            inbox: Inbox::default(),
            cancel,
            epoch: Instant::now(),
            quiet_until: AtomicU64::new(NOT_QUIET),
        }
    }

    /// サーバーが落ちている間、打鍵のたびにワーカーを起こして失敗させないための印。
    pub fn is_quiet(&self) -> bool {
        let until = self.quiet_until.load(Ordering::Relaxed);
        until != NOT_QUIET && self.now_ms() < until
    }

    pub fn stay_quiet_for(&self, span: Duration) {
        // 0 は「なし」の値なので、起動直後の 0 ミリ秒目に当たらないよう 1 足す。
        let until = self.now_ms() + span.as_millis() as u64 + 1;
        self.quiet_until.store(until, Ordering::Relaxed);
    }

    pub fn end_quiet(&self) {
        self.quiet_until.store(NOT_QUIET, Ordering::Relaxed);
    }

    fn now_ms(&self) -> u64 {
        self.epoch.elapsed().as_millis() as u64
    }
}
