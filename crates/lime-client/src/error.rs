use lime_protocol::ProtocolError;

/// 同期の `convert` の失敗。どの場合も、呼び出し側（DLL）は今の表示を続けること。
#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    /// 指定した時間内に答えが来なかった。
    #[error("the server did not answer in time")]
    Timeout,
    /// サーバーにつながらない、またはつながっていた接続が切れた。
    #[error("the server is unavailable")]
    Unavailable,
    /// サーバーは生きているが、この読みの答えを出せなかった（読み込み中・推論の失敗・時間切れ）。
    #[error("the server had no answer for this reading")]
    NoAnswer,
    /// サーバーの答えが決まりに合わなかった。
    #[error("the server broke the protocol: {0}")]
    Protocol(ProtocolError),
}
