use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::{Duration, Instant};

use lime_protocol::{ProtocolError, Request, Response, Segment, read_frame, write_frame};

use crate::error::ClientError;
use crate::inbox::{Job, Work};
use crate::pipe::PipeConnection;
use crate::shared::Shared;
use crate::{Answer, Listener};

/// サーバーにつながらなかったあと、次に接続を試すまで待つ時間。
/// 死んだサーバーを打鍵のたびに叩かないための間隔。
const CONNECT_BACKOFF: Duration = Duration::from_millis(250);

/// 最新の読みの 1 回の要求にかける時間。
///
/// サーバーは 1 回の推論を 250 ms で諦めて `NoAnswer` を返す（実測は p50 17 ms、p99 62 ms）。
/// それより短いと、サーバーが諦めの返事を出す前に接続を捨てて、次の要求で繋ぎ直すことになる。
/// 250 ms にパイプの往復と CPU の取り合いの余裕を足して 400 ms。
/// 打鍵は誰もこの答えを待たないので、この値は固まったサーバーに付き合う長さの上限でしかない。
pub const REQUEST_DEADLINE: Duration = Duration::from_millis(400);

/// 1 つの要求の結果。
pub enum Reply {
    Converted(Vec<Segment>),
    NoAnswer,
}

/// `Client` が落ちる（`inbox` が閉じる）まで、届いた順に 1 つずつ処理する。
/// 同期の要求を先に、そのあと最新の読みを 1 つ。
pub fn run(pipe_name: String, shared: Arc<Shared>, listener: Listener) {
    let mut worker = Worker {
        pipe_name,
        shared,
        conn: None,
        next_seq: 1,
        last_connect_failure: None,
    };
    while let Some(work) = worker.shared.inbox.next() {
        match work {
            Work::Blocking(job) => worker.run_blocking(job),
            Work::Latest(kana) => worker.run_latest(kana, &listener),
        }
    }
}

struct Worker {
    pipe_name: String,
    shared: Arc<Shared>,
    conn: Option<PipeConnection>,
    next_seq: u64,
    last_connect_failure: Option<Instant>,
}

impl Worker {
    fn run_blocking(&mut self, job: Job) {
        let result = if Instant::now() >= job.deadline {
            // 呼び出し側はもう諦めている。古い打鍵の分をサーバーに送らない。
            Err(ClientError::Timeout)
        } else {
            match self.handle(&job.kana, job.deadline) {
                Ok(Reply::Converted(segments)) => Ok(segments),
                Ok(Reply::NoAnswer) => Err(ClientError::NoAnswer),
                Err(e) => Err(e),
            }
        };
        let _ = job.reply.send(result);
    }

    /// 失敗は黙って捨てる。次の打鍵がまた新しい読みを出す。
    fn run_latest(&mut self, kana: String, listener: &Listener) {
        let deadline = Instant::now() + REQUEST_DEADLINE;
        let Ok(Reply::Converted(segments)) = self.handle(&kana, deadline) else {
            return;
        };
        let surface = segments.into_iter().map(|s| s.surface).collect();
        // 聞き手の panic でワーカーを失わない。
        let _ = catch_unwind(AssertUnwindSafe(|| listener(Answer { kana, surface })));
    }

    fn handle(&mut self, kana: &str, deadline: Instant) -> Result<Reply, ClientError> {
        let reused = self.conn.is_some();
        match self.exchange(kana, deadline) {
            // サーバーが再起動すると、持っていた接続は切れている。1 回だけ張り直して送り直す。
            Err(ClientError::Unavailable) if reused && !self.shared.cancel.is_set() => {
                self.exchange(kana, deadline)
            }
            other => other,
        }
    }

    /// 失敗した接続は捨てる。タイムアウトの後に残った応答が、次の要求に混ざらないようにするため。
    fn exchange(&mut self, kana: &str, deadline: Instant) -> Result<Reply, ClientError> {
        let result = self.try_exchange(kana, deadline);
        if result.is_err() {
            self.conn = None;
        }
        result
    }

    fn try_exchange(&mut self, kana: &str, deadline: Instant) -> Result<Reply, ClientError> {
        self.ensure_connected(deadline)?;
        let seq = self.next_seq;
        self.next_seq += 1;
        let conn = self.conn.as_mut().ok_or(ClientError::Unavailable)?;
        round_trip(conn, &self.shared, seq, kana, deadline)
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
        match PipeConnection::connect(&self.pipe_name, deadline, &self.shared.cancel) {
            Ok(conn) => {
                self.conn = Some(conn);
                self.last_connect_failure = None;
                self.shared.end_quiet();
                Ok(())
            }
            Err(e) => {
                self.last_connect_failure = Some(Instant::now());
                self.shared.stay_quiet_for(CONNECT_BACKOFF);
                Err(classify_io(&e))
            }
        }
    }
}

fn round_trip(
    conn: &mut PipeConnection,
    shared: &Shared,
    seq: u64,
    kana: &str,
    deadline: Instant,
) -> Result<Reply, ClientError> {
    let mut io = conn.with_deadline(deadline, &shared.cancel);
    let request = Request::Convert {
        seq,
        kana: kana.to_owned(),
    };
    write_frame(&mut io, &request).map_err(classify)?;
    loop {
        match read_frame(&mut io).map_err(classify)? {
            Response::Converted { seq: got, segments } if got == seq => {
                return Ok(Reply::Converted(segments));
            }
            Response::NoAnswer { seq: got } if got == seq => return Ok(Reply::NoAnswer),
            // 通常は起きない（タイムアウトで接続を捨てるため）が、番号が違う応答は返さない。
            _ => {}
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
