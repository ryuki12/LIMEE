use std::fs::File;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use lime_protocol::{Request, Response, Segment, read_frame, write_frame};
use windows::Win32::Foundation::{ERROR_PIPE_CONNECTED, GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_MODE, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::IO::CancelIoEx;
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows::core::PCWSTR;

const BUFFER_BYTES: u32 = 64 * 1024;
/// 眠っている返事が、止める合図を見に起きる間隔。
const POLL: Duration = Duration::from_millis(5);

/// 1 つの要求に対する返事。
#[derive(Clone, Debug)]
pub enum Script {
    /// 読みの全体を 1 文節にして、この表記で返す。
    Answer(String),
    Segments(Vec<Segment>),
    NoAnswer,
    /// 返事をしない。サーバーが固まった状態。
    Silent,
    /// 返事をせずに接続を切る。
    Disconnect,
    /// この時間だけ待ってから返す。
    After(Duration, Box<Script>),
}

type Handler = dyn Fn(&str) -> Script + Send + Sync + 'static;

struct State {
    handler: Box<Handler>,
    stopping: AtomicBool,
    requests: Mutex<Vec<String>>,
    connections: AtomicUsize,
    replies: AtomicUsize,
    /// つながっている接続の生のハンドル。止めるとき、読み待ちを取り消すのに使う。
    live: Mutex<Vec<isize>>,
    handlers: Mutex<Vec<JoinHandle<()>>>,
}

pub struct FakeServer {
    name: String,
    state: Arc<State>,
    acceptor: Option<JoinHandle<()>>,
}

pub fn unique_pipe_name() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    format!(
        r"\\.\pipe\lime-fake-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

impl FakeServer {
    /// `name` のパイプを開いて、要求ごとに `handler` の台本で答える。
    pub fn start(name: &str, handler: impl Fn(&str) -> Script + Send + Sync + 'static) -> Self {
        let state = Arc::new(State {
            handler: Box::new(handler),
            stopping: AtomicBool::new(false),
            requests: Mutex::new(Vec::new()),
            connections: AtomicUsize::new(0),
            replies: AtomicUsize::new(0),
            live: Mutex::new(Vec::new()),
            handlers: Mutex::new(Vec::new()),
        });
        // 最初のインスタンスは呼び出しの中で作る。戻った時点で、クライアントはつなげる。
        let first = create_instance(name).expect("create the pipe");
        let acceptor = {
            let (state, name) = (Arc::clone(&state), name.to_owned());
            thread::spawn(move || accept_loop(&name, first, &state))
        };
        Self {
            name: name.to_owned(),
            state,
            acceptor: Some(acceptor),
        }
    }

    /// これまでに受けた読み。届いた順。
    pub fn requests(&self) -> Vec<String> {
        lock(&self.state.requests).clone()
    }

    /// 返事を書き終えた数（`Answer` / `Segments` / `NoAnswer`）。
    pub fn replies(&self) -> usize {
        self.state.replies.load(Ordering::Acquire)
    }

    /// 受け付けた接続の数。
    pub fn connections(&self) -> usize {
        self.state.connections.load(Ordering::Acquire)
    }

    /// パイプを閉じて、つながっていた接続も切る。戻ったときは何も動いていない。
    pub fn stop(mut self) {
        self.shut_down();
    }

    fn shut_down(&mut self) {
        let Some(acceptor) = self.acceptor.take() else {
            return;
        };
        self.state.stopping.store(true, Ordering::Release);
        // 接続待ちを起こすために、自分でつなぐ。
        drop(open_client(&self.name));
        let _ = acceptor.join();
        while !lock(&self.state.live).is_empty() {
            cancel_reads(&self.state);
            thread::sleep(POLL / 5);
        }
        let handlers = std::mem::take(&mut *lock(&self.state.handlers));
        for handler in handlers {
            let _ = handler.join();
        }
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        self.shut_down();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn wide(name: &str) -> Vec<u16> {
    name.encode_utf16().chain(std::iter::once(0)).collect()
}

fn create_instance(name: &str) -> io::Result<File> {
    let wide = wide(name);
    // SAFETY: `wide` は NUL 終端で、呼び出しの間だけ生きていれば足りる。
    let handle = unsafe {
        CreateNamedPipeW(
            PCWSTR(wide.as_ptr()),
            PIPE_ACCESS_DUPLEX,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            BUFFER_BYTES,
            BUFFER_BYTES,
            0,
            None,
        )
    };
    if handle.is_invalid() {
        return Err(io::Error::last_os_error());
    }
    Ok(file_of(handle))
}

fn open_client(name: &str) -> io::Result<File> {
    let wide = wide(name);
    // SAFETY: `wide` は NUL 終端で、呼び出しの間だけ生きていれば足りる。
    let handle = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            (GENERIC_READ | GENERIC_WRITE).0,
            FILE_SHARE_MODE(0),
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    }
    .map_err(io::Error::other)?;
    Ok(file_of(handle))
}

fn file_of(handle: HANDLE) -> File {
    // SAFETY: `handle` は開いたばかりで、誰とも共有していない。`File` が閉じる。
    File::from(unsafe { OwnedHandle::from_raw_handle(handle.0 as RawHandle) })
}

fn accept_loop(name: &str, mut listener: File, state: &Arc<State>) {
    loop {
        // SAFETY: `listener` は `create_instance` が返した有効なパイプで、この間は生きている。
        let connected = unsafe { ConnectNamedPipe(HANDLE(listener.as_raw_handle()), None) };
        let already = connected
            .as_ref()
            .err()
            .is_some_and(|e| e.code() == ERROR_PIPE_CONNECTED.to_hresult());
        if state.stopping.load(Ordering::Acquire) || (connected.is_err() && !already) {
            break;
        }
        state.connections.fetch_add(1, Ordering::AcqRel);
        lock(&state.live).push(raw_of(&listener));
        let Ok(next) = create_instance(name) else {
            break;
        };
        let connection = std::mem::replace(&mut listener, next);
        let handler = thread::spawn({
            let state = Arc::clone(state);
            move || serve_connection(connection, &state)
        });
        lock(&state.handlers).push(handler);
    }
}

fn raw_of(file: &File) -> isize {
    file.as_raw_handle() as isize
}

fn cancel_reads(state: &State) {
    for raw in lock(&state.live).iter() {
        // SAFETY: `live` にある間、そのハンドルは持ち主のスレッドが閉じない。
        let _ = unsafe { CancelIoEx(HANDLE(*raw as *mut _), None) };
    }
}

fn serve_connection(mut pipe: File, state: &State) {
    let raw = raw_of(&pipe);
    while !state.stopping.load(Ordering::Acquire) {
        let Ok(Request::Convert { seq, kana }) = read_frame(&mut pipe) else {
            break;
        };
        lock(&state.requests).push(kana.clone());
        let script = (state.handler)(&kana);
        if !play(&mut pipe, state, seq, &kana, script) {
            break;
        }
    }
    // 閉じる前に一覧から外す。`cancel_reads` が閉じたあとのハンドルを触らないため。
    lock(&state.live).retain(|r| *r != raw);
}

/// 返事を実行する。接続を続けてよければ `true`。
fn play(pipe: &mut File, state: &State, seq: u64, kana: &str, script: Script) -> bool {
    match script {
        Script::Answer(surface) => {
            let segments = vec![Segment {
                reading: kana.to_owned(),
                surface,
            }];
            reply(pipe, state, &Response::Converted { seq, segments })
        }
        Script::Segments(segments) => reply(pipe, state, &Response::Converted { seq, segments }),
        Script::NoAnswer => reply(pipe, state, &Response::NoAnswer { seq }),
        Script::Silent => {
            while !state.stopping.load(Ordering::Acquire) {
                thread::sleep(POLL);
            }
            false
        }
        Script::Disconnect => false,
        Script::After(delay, next) => {
            thread::sleep(delay);
            play(pipe, state, seq, kana, *next)
        }
    }
}

fn reply(pipe: &mut File, state: &State, response: &Response) -> bool {
    let written = write_frame(pipe, response).is_ok();
    if written {
        state.replies.fetch_add(1, Ordering::AcqRel);
    }
    written
}
