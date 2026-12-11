use std::io::{self, Read, Write};

use serde::{Serialize, de::DeserializeOwned};

use crate::error::ProtocolError;

pub const HEADER_LEN: usize = 4;
/// 1 つのフレームのペイロード長の上限。長さヘッダーは信用できない入力なので、確保の前に検査する。
pub const MAX_FRAME_BYTES: usize = 1024 * 1024;

/// 長さヘッダーを読み取り、上限を超えていれば拒否する。
pub fn frame_len(header: [u8; HEADER_LEN]) -> Result<usize, ProtocolError> {
    let len = u32::from_le_bytes(header) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(ProtocolError::FrameTooLarge {
            len,
            max: MAX_FRAME_BYTES,
        });
    }
    Ok(len)
}

pub fn encode_payload<T: Serialize>(msg: &T) -> Result<Vec<u8>, ProtocolError> {
    let payload = postcard::to_stdvec(msg).map_err(ProtocolError::Malformed)?;
    if payload.len() > MAX_FRAME_BYTES {
        return Err(ProtocolError::FrameTooLarge {
            len: payload.len(),
            max: MAX_FRAME_BYTES,
        });
    }
    Ok(payload)
}

/// ペイロード全体が 1 つのメッセージで、余りがないことを求める。
pub fn decode_payload<T: DeserializeOwned>(payload: &[u8]) -> Result<T, ProtocolError> {
    let (msg, rest) = postcard::take_from_bytes(payload).map_err(ProtocolError::Malformed)?;
    if !rest.is_empty() {
        return Err(ProtocolError::TrailingBytes);
    }
    Ok(msg)
}

/// 長さヘッダー付きのフレーム 1 つ分のバイト列を作る。
pub fn encode<T: Serialize>(msg: &T) -> Result<Vec<u8>, ProtocolError> {
    let payload = encode_payload(msg)?;
    let mut frame = Vec::with_capacity(HEADER_LEN + payload.len());
    frame.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    frame.extend_from_slice(&payload);
    Ok(frame)
}

/// `encode` が作ったフレーム 1 つ分のバイト列を読む。
pub fn decode<T: DeserializeOwned>(frame: &[u8]) -> Result<T, ProtocolError> {
    let (header, body) = frame
        .split_first_chunk::<HEADER_LEN>()
        .ok_or(ProtocolError::Truncated)?;
    let len = frame_len(*header)?;
    if body.len() < len {
        return Err(ProtocolError::Truncated);
    }
    decode_payload(&body[..len])
}

pub fn write_frame<W: Write, T: Serialize>(w: &mut W, msg: &T) -> Result<(), ProtocolError> {
    let frame = encode(msg)?;
    w.write_all(&frame)?;
    w.flush()?;
    Ok(())
}

pub fn read_frame<R: Read, T: DeserializeOwned>(r: &mut R) -> Result<T, ProtocolError> {
    let mut header = [0u8; HEADER_LEN];
    read_exact_or(r, &mut header, true)?;
    let len = frame_len(header)?;
    let mut payload = vec![0u8; len];
    read_exact_or(r, &mut payload, false)?;
    decode_payload(&payload)
}

/// `at_boundary` が真で 1 バイトも読めないまま終われば `Closed`、途中で終われば `Truncated`。
fn read_exact_or<R: Read>(
    r: &mut R,
    buf: &mut [u8],
    at_boundary: bool,
) -> Result<(), ProtocolError> {
    let mut filled = 0;
    while filled < buf.len() {
        match r.read(&mut buf[filled..]) {
            Ok(0) if filled == 0 && at_boundary => return Err(ProtocolError::Closed),
            Ok(0) => return Err(ProtocolError::Truncated),
            Ok(n) => filled += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}
