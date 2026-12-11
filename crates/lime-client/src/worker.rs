use std::io;
use std::sync::mpsc::{Receiver, SyncSender};
use std::time::{Duration, Instant};

use lime_protocol::{ProtocolError, Request, Response, Segment, read_frame, write_frame};

use crate::error::ClientError;
use crate::pipe::PipeConnection;

/// サーバーにつながらなかったあと、次に接続を試すまで待つ時間。
/// 死んだサーバーを打鍵のたびに叩かないための間隔。
const CONNECT_BACKOFF: Duration = Duration::from_millis(250);

pub struct Job {
    pub kana: String,
    pub deadline: Instant,
    pub reply: SyncSender<Result<Vec<Segment>, ClientError>>,
}

/// すべての要求が閉じる（`Client` が落ちる）まで、届いた順に 1 つずつ処理する。
pub fn run(pipe_name: String, jobs: Receiver<Job>) {
    let mut worker = Worker {
        pipe_name,
        conn: None,
        next_seq: 1,
        last_connect_failure: None,
    };
    while let Ok(job) = jobs.recv() {
        let result = if Instant::now() >= job.deadline {
            // 呼び出し側はもう諦めている。古い打鍵の分をサーバーに送らない。
            Err(ClientError::Timeout)
        } else {
            worker.handle(&job.kana, job.deadline)
        };
        let _ = job.reply.send(result);
    }
}

struct Worker {
    pipe_name: String,
    conn: Option<PipeConnection>,
    next_seq: u64,
    last_connect_failure: Option<Instant>,
}

impl Worker {
    fn handle(&mut self, kana: &str, deadline: Instant) -> Result<Vec<Segment>, ClientError> {
        let reused = self.conn.is_some();
        match self.exchange(kana, deadline) {
            // サーバーが再起動すると、持っていた接続は切れている。1 回だけ張り直して送り直す。
            Err(ClientError::Unavailable) if reused => self.exchange(kana, deadline),
            other => other,
        }
    }

    /// 失敗した接続は捨てる。タイムアウトの後に残った応答が、次の要求に混ざらないようにするため。
    fn exchange(&mut self, kana: &str, deadline: Instant) -> Result<Vec<Segment>, ClientError> {
        let result = self.try_exchange(kana, deadline);
        if result.is_err() {
            self.conn = None;
        }
        result
    }

    fn try_exchange(&mut self, kana: &str, deadline: Instant) -> Result<Vec<Segment>, ClientError> {
        self.ensure_connected(deadline)?;
        let seq = self.next_seq;
        self.next_seq += 1;
        let conn = self.conn.as_mut().ok_or(ClientError::Unavailable)?;
        round_trip(conn, seq, kana, deadline)
    }

    fn ensure_connected(&mut self, deadline: Instant) -> Result<(), ClientError> {
        if self.conn.is_some() {
            return Ok(());
        }
        if self
            .last_connect_failure
            .is_some_and(|at| at.elapsed() < CONNECT_BACKOFF)
        {
            return Err(ClientError::Unavailable);
        }
        match PipeConnection::connect(&self.pipe_name, deadline) {
            Ok(conn) => {
                self.conn = Some(conn);
                self.last_connect_failure = None;
                Ok(())
            }
            Err(e) => {
                self.last_connect_failure = Some(Instant::now());
                Err(classify_io(&e))
            }
        }
    }
}

fn round_trip(
    conn: &mut PipeConnection,
    seq: u64,
    kana: &str,
    deadline: Instant,
) -> Result<Vec<Segment>, ClientError> {
    let mut io = conn.with_deadline(deadline);
    let request = Request::Convert {
        seq,
        kana: kana.to_owned(),
    };
    write_frame(&mut io, &request).map_err(classify)?;
    loop {
        let Response::Converted { seq: got, segments } = read_frame(&mut io).map_err(classify)?;
        // 通常は起きない（タイムアウトで接続を捨てるため）が、番号が違う応答は返さない。
        if got == seq {
            return Ok(segments);
        }
    }
}

fn classify(e: ProtocolError) -> ClientError {
    match e {
        ProtocolError::Io(e) => classify_io(&e),
        ProtocolError::Closed | ProtocolError::Truncated => ClientError::Unavailable,
        other => ClientError::Protocol(other),
    }
}

fn classify_io(e: &io::Error) -> ClientError {
    if e.kind() == io::ErrorKind::TimedOut {
        ClientError::Timeout
    } else {
        ClientError::Unavailable
    }
}
