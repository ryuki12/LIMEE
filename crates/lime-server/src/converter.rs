use std::sync::atomic::{AtomicBool, Ordering};

use lime_protocol::Segment;

/// 変換エンジンの差し込み口。`spawn_blocking` 上で呼ばれるので、重い処理をしてよい。
pub trait Converter: Send + Sync + 'static {
    fn convert(&self, kana: &str) -> Vec<Segment>;

    /// `stale` が立っていたら、重い処理を始める前に `None` で手を引く。
    /// 待ち行列を持つ実装だけが上書きすればよい。
    fn convert_unless_stale(&self, kana: &str, stale: &AtomicBool) -> Option<Vec<Segment>> {
        if stale.load(Ordering::Acquire) {
            None
        } else {
            Some(self.convert(kana))
        }
    }
}
