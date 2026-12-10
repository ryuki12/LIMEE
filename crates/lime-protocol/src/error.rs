use std::io;

#[derive(Debug, thiserror::Error)]
pub enum ProtocolError {
    #[error("frame of {len} bytes exceeds the limit of {max} bytes")]
    FrameTooLarge { len: usize, max: usize },
    /// 長さヘッダーが示した分のバイトが届く前に、入力が終わった。
    #[error("frame is truncated")]
    Truncated,
    /// 1 バイトも読む前に、相手が接続を閉じた。通常の切断。
    #[error("connection closed")]
    Closed,
    #[error("malformed payload: {0}")]
    Malformed(postcard::Error),
    #[error("payload has bytes left over after the message")]
    TrailingBytes,
    #[error("i/o error: {0}")]
    Io(#[from] io::Error),
}
