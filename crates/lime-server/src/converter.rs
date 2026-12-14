use std::sync::atomic::{AtomicBool, Ordering};

use lime_protocol::Segment;

/// 1 つの要求に対する変換エンジンの結果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// 答えを待つ人がもういない。何も返さない。
    Stale,
    /// 答えを出せなかった（読み込み中・推論の失敗・時間切れ）。出せなかったことを伝える。
    /// 読みをそのまま答えにすると、本物の答えと区別できない。
    NoAnswer,
    Answer(Vec<Segment>),
}

/// 変換エンジンの差し込み口。`spawn_blocking` 上で呼ばれるので、重い処理をしてよい。
pub trait Converter: Send + Sync + 'static {
    /// 直接呼ぶ側のための、常に何かを返す変換。
    fn convert(&self, kana: &str) -> Vec<Segment>;

    /// 接続から呼ばれる入口。`stale` が立っていたら、重い処理を始める前に `Stale` で手を引く。
    /// 待ち行列を持つ実装や、答えを出せない場合がある実装だけが上書きすればよい。
    fn answer(&self, kana: &str, stale: &AtomicBool) -> Outcome {
        if stale.load(Ordering::Acquire) {
            Outcome::Stale
        } else {
            Outcome::Answer(self.convert(kana))
        }
    }
}
