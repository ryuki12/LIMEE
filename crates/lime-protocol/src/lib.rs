//! LIME の DLL とサーバーの間で流れるメッセージと、そのワイヤ形式。
//!
//! ワイヤ形式は `u32` リトルエンディアンのペイロード長に続けて、
//! `postcard` でエンコードしたペイロードを置く。

mod error;
mod frame;
mod message;
#[cfg(windows)]
mod pipe_name;

pub use error::ProtocolError;
pub use frame::{
    decode, decode_payload, encode, encode_payload, frame_len, read_frame, write_frame, HEADER_LEN,
    MAX_FRAME_BYTES,
};
pub use message::{Request, Response, Segment};
#[cfg(windows)]
pub use pipe_name::pipe_name;
