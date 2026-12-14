use std::sync::Arc;
use std::sync::atomic::Ordering;

use lime_protocol::{
    HEADER_LEN, ProtocolError, Request, Response, decode_payload, encode, frame_len,
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::converter::{Converter, Outcome};
use crate::inbox::{Inbox, Pending};

/// 1 つの接続の要求を読み続け、最新の要求にだけ答える。不正なフレームを受けたらその接続だけ閉じる。
///
/// 答える前に新しい要求が届いた要求や、接続が閉じたあとの要求には答えない（`Inbox` を参照）。
/// 呼び出し側（`lime-client`）は 1 本の接続で 1 要求ずつしか送らず、時間切れで接続を捨てるので、
/// 実際に起きるのは「待ちきれずに閉じられた要求の変換をやめる」ほうだけ。
pub async fn handle_connection<S>(stream: S, converter: Arc<dyn Converter>)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (mut reader, mut writer) = tokio::io::split(stream);
    let inbox = Inbox::default();
    // どちらが先に終わっても、残りの要求は答える相手がいない。切断・不正なフレーム・
    // 書き込みの失敗はどれも「この接続を閉じる」で同じ扱いなので、理由は捨てる。
    tokio::select! {
        _ = receive_requests(&mut reader, &inbox) => {}
        _ = answer_requests(&mut writer, &inbox, &converter) => {}
    }
    inbox.close();
}

async fn receive_requests<R: AsyncRead + Unpin>(
    reader: &mut R,
    inbox: &Inbox,
) -> Result<(), ProtocolError> {
    loop {
        let Request::Convert { seq, kana } = match read_request(reader).await {
            Ok(req) => req,
            Err(ProtocolError::Closed) => return Ok(()),
            Err(e) => return Err(e),
        };
        inbox.submit(seq, kana);
    }
}

async fn answer_requests<W: AsyncWrite + Unpin>(
    writer: &mut W,
    inbox: &Inbox,
    converter: &Arc<dyn Converter>,
) -> Result<(), ProtocolError> {
    while let Some(Pending { seq, kana, stale }) = inbox.next().await {
        let converter = Arc::clone(converter);
        let flag = Arc::clone(&stale);
        let outcome = tokio::task::spawn_blocking(move || converter.answer(&kana, &flag))
            .await
            .map_err(std::io::Error::other)?;
        // 変換している間に古くなった答えは、新しい要求の答えに先を越されるので出さない。
        if stale.load(Ordering::Acquire) {
            continue;
        }
        let response = match outcome {
            Outcome::Stale => continue,
            Outcome::NoAnswer => Response::NoAnswer { seq },
            Outcome::Answer(segments) => Response::Converted { seq, segments },
        };
        let frame = encode(&response)?;
        writer.write_all(&frame).await?;
    }
    Ok(())
}

async fn read_request<R: AsyncRead + Unpin>(r: &mut R) -> Result<Request, ProtocolError> {
    let mut header = [0u8; HEADER_LEN];
    read_exact(r, &mut header, true).await?;
    let mut payload = vec![0u8; frame_len(header)?];
    read_exact(r, &mut payload, false).await?;
    decode_payload(&payload)
}

async fn read_exact<R: AsyncRead + Unpin>(
    r: &mut R,
    buf: &mut [u8],
    at_boundary: bool,
) -> Result<(), ProtocolError> {
    let mut filled = 0;
    while filled < buf.len() {
        match r.read(&mut buf[filled..]).await? {
            0 if filled == 0 && at_boundary => return Err(ProtocolError::Closed),
            0 => return Err(ProtocolError::Truncated),
            n => filled += n,
        }
    }
    Ok(())
}
