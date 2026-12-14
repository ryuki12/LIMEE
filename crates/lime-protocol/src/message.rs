use serde::{Deserialize, Serialize};

/// 変換結果の 1 文節。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Segment {
    pub reading: String,
    pub surface: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Request {
    Convert { seq: u64, kana: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Response {
    Converted {
        seq: u64,
        segments: Vec<Segment>,
    },
    /// 変換エンジンが答えを出せなかった（読み込み中・推論の失敗・時間切れ）。
    /// 読みをそのまま `Converted` で返すと、本物の答えと区別できず、
    /// 呼び出し側が良い変換をかなで上書きしてしまうので、答えがないことを別に言う。
    NoAnswer {
        seq: u64,
    },
}
