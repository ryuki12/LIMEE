use std::io::Cursor;

use lime_protocol::{
    HEADER_LEN, MAX_FRAME_BYTES, ProtocolError, Request, Response, Segment, decode, encode,
    frame_len, read_frame, write_frame,
};

fn sample_request() -> Request {
    Request::Convert {
        seq: 42,
        kana: "きょうはいいてんき".to_string(),
    }
}

fn sample_response() -> Response {
    Response::Converted {
        seq: u64::MAX,
        segments: vec![
            Segment {
                reading: "きょう".into(),
                surface: "今日".into(),
            },
            Segment {
                reading: "は".into(),
                surface: "は".into(),
            },
        ],
    }
}

#[test]
fn encode_then_decode_returns_the_same_messages() {
    assert_eq!(
        decode::<Request>(&encode(&sample_request()).unwrap()).unwrap(),
        sample_request()
    );
    assert_eq!(
        decode::<Response>(&encode(&sample_response()).unwrap()).unwrap(),
        sample_response()
    );
}

#[test]
fn empty_segments_and_empty_kana_roundtrip() {
    let req = Request::Convert {
        seq: 0,
        kana: String::new(),
    };
    let res = Response::Converted {
        seq: 0,
        segments: vec![],
    };
    assert_eq!(decode::<Request>(&encode(&req).unwrap()).unwrap(), req);
    assert_eq!(decode::<Response>(&encode(&res).unwrap()).unwrap(), res);
}

#[test]
fn no_answer_roundtrips_and_differs_from_an_answer_that_equals_the_kana() {
    let none = Response::NoAnswer { seq: 7 };
    let same = Response::Converted {
        seq: 7,
        segments: vec![Segment {
            reading: "かな".into(),
            surface: "かな".into(),
        }],
    };

    assert_eq!(decode::<Response>(&encode(&none).unwrap()).unwrap(), none);
    assert_ne!(none, same);
    assert_ne!(encode(&none).unwrap(), encode(&same).unwrap());
}

#[test]
fn frames_roundtrip_over_a_stream_in_order() {
    let mut wire = Vec::new();
    write_frame(&mut wire, &sample_request()).unwrap();
    write_frame(&mut wire, &sample_response()).unwrap();

    let mut r = Cursor::new(wire);
    assert_eq!(read_frame::<_, Request>(&mut r).unwrap(), sample_request());
    assert_eq!(
        read_frame::<_, Response>(&mut r).unwrap(),
        sample_response()
    );
    assert!(matches!(
        read_frame::<_, Request>(&mut r),
        Err(ProtocolError::Closed)
    ));
}

#[test]
fn oversized_length_is_rejected_from_the_header_alone() {
    let header = ((MAX_FRAME_BYTES + 1) as u32).to_le_bytes();
    assert!(matches!(
        frame_len(header),
        Err(ProtocolError::FrameTooLarge { .. })
    ));

    // 本体が 1 バイトもなくても、長さだけで拒否される（巨大な確保をしない）。
    let mut r = Cursor::new(u32::MAX.to_le_bytes().to_vec());
    assert!(matches!(
        read_frame::<_, Request>(&mut r),
        Err(ProtocolError::FrameTooLarge { .. })
    ));
}

#[test]
fn frame_at_the_limit_is_accepted_by_the_header_check() {
    let header = (MAX_FRAME_BYTES as u32).to_le_bytes();
    assert_eq!(frame_len(header).unwrap(), MAX_FRAME_BYTES);
}

#[test]
fn encoding_a_message_over_the_limit_fails() {
    let req = Request::Convert {
        seq: 1,
        kana: "あ".repeat(MAX_FRAME_BYTES),
    };
    assert!(matches!(
        encode(&req),
        Err(ProtocolError::FrameTooLarge { .. })
    ));
}

#[test]
fn truncated_header_or_body_is_reported_as_truncated() {
    let frame = encode(&sample_request()).unwrap();

    assert!(matches!(
        decode::<Request>(&frame[..HEADER_LEN - 1]),
        Err(ProtocolError::Truncated)
    ));
    assert!(matches!(
        decode::<Request>(&frame[..frame.len() - 1]),
        Err(ProtocolError::Truncated)
    ));

    let mut r = Cursor::new(frame[..HEADER_LEN - 1].to_vec());
    assert!(matches!(
        read_frame::<_, Request>(&mut r),
        Err(ProtocolError::Truncated)
    ));
    let mut r = Cursor::new(frame[..frame.len() - 1].to_vec());
    assert!(matches!(
        read_frame::<_, Request>(&mut r),
        Err(ProtocolError::Truncated)
    ));
}

#[test]
fn garbage_payload_is_malformed() {
    let payload = [0xFFu8; 16];
    let mut frame = (payload.len() as u32).to_le_bytes().to_vec();
    frame.extend_from_slice(&payload);

    assert!(matches!(
        decode::<Request>(&frame),
        Err(ProtocolError::Malformed(_))
    ));
    let mut r = Cursor::new(frame);
    assert!(matches!(
        read_frame::<_, Request>(&mut r),
        Err(ProtocolError::Malformed(_))
    ));
}

#[test]
fn bytes_left_after_the_message_are_rejected() {
    let mut payload = postcard::to_stdvec(&sample_request()).unwrap();
    payload.push(0);
    let mut frame = (payload.len() as u32).to_le_bytes().to_vec();
    frame.extend_from_slice(&payload);

    assert!(matches!(
        decode::<Request>(&frame),
        Err(ProtocolError::TrailingBytes)
    ));
}

#[test]
fn empty_payload_is_malformed() {
    let frame = 0u32.to_le_bytes().to_vec();
    assert!(matches!(
        decode::<Request>(&frame),
        Err(ProtocolError::Malformed(_))
    ));
}
