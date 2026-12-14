//! オーバーラップ I/O で開いた名前付きパイプ。待ち時間に期限を付けるための薄い包み。
//!
//! 同期 I/O のままだと、固まったサーバーを相手に `ReadFile` がいつまでも戻らず、
//! 呼び出し元が期限を守れない。待ちはもう 1 つのイベント（`cancel`）でも中断できる。
//! この crate の `unsafe` はここと `event.rs` に閉じ込めてある。

use std::io::{self, Read, Write};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_PIPE_BUSY, GENERIC_READ, GENERIC_WRITE,
    HANDLE, WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_MODE, OPEN_EXISTING, ReadFile,
    SECURITY_ANONYMOUS, SECURITY_SQOS_PRESENT, WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::WaitNamedPipeW;
use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForMultipleObjects};
use windows::core::PCWSTR;

use crate::event::Event;

/// 全インスタンスが使用中（`ERROR_PIPE_BUSY`）のとき、1 回に待つ最長の時間。
const BUSY_WAIT_SLICE: Duration = Duration::from_millis(10);

pub struct PipeConnection {
    handle: HANDLE,
    /// すべての I/O で使い回すイベント。I/O は常に完了を待ってから戻るので、1 つで足りる。
    event: HANDLE,
}

impl PipeConnection {
    /// 中断を `Interrupted` にしないのは、`read_exact` と `write_all` が `Interrupted` を
    /// 再試行してしまい、中断が効かなくなるため。
    ///
    /// `deadline` までに開けなければ `TimedOut`、`cancel` が立てば `ConnectionAborted`。
    /// サーバーがいなければ `NotFound`。
    pub fn connect(name: &str, deadline: Instant, cancel: &Event) -> io::Result<Self> {
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        loop {
            // SAFETY: `wide` は NUL 終端で、呼び出しの間だけ生きていれば足りる。
            let opened = unsafe {
                CreateFileW(
                    PCWSTR(wide.as_ptr()),
                    (GENERIC_READ | GENERIC_WRITE).0,
                    FILE_SHARE_MODE(0),
                    None,
                    OPEN_EXISTING,
                    // サーバーがこちらの権限でなりすませないよう、匿名の偽装レベルで開く。
                    FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_ANONYMOUS,
                    None,
                )
            };
            match opened {
                Ok(handle) => return Self::with_event(handle),
                Err(e) if win32_code(&e) == Some(ERROR_PIPE_BUSY.0) => {
                    wait_for_free_instance(&wide, deadline, cancel)?;
                }
                Err(e) => return Err(to_io(e)),
            }
        }
    }

    fn with_event(handle: HANDLE) -> io::Result<Self> {
        // SAFETY: 引数はすべて省略か定数。
        match unsafe { CreateEventW(None, true, false, PCWSTR::null()) } {
            Ok(event) => Ok(Self { handle, event }),
            Err(e) => {
                // SAFETY: `handle` は直前に開いた、まだ誰にも渡していないハンドル。
                let _ = unsafe { CloseHandle(handle) };
                Err(to_io(e))
            }
        }
    }

    /// `deadline` を過ぎると `TimedOut`、`cancel` が立つと `ConnectionAborted` を返す `Read` / `Write` として使う。
    pub fn with_deadline<'a>(&'a mut self, deadline: Instant, cancel: &'a Event) -> Deadlined<'a> {
        Deadlined {
            conn: self,
            deadline,
            cancel,
        }
    }

    /// 1 回の I/O を始めて、`deadline` までその完了を待つ。戻る時点で I/O は必ず終わっている。
    fn transfer(
        &mut self,
        deadline: Instant,
        cancel: &Event,
        start: impl FnOnce(*mut OVERLAPPED) -> windows::core::Result<()>,
    ) -> io::Result<usize> {
        let mut overlapped = OVERLAPPED {
            hEvent: self.event,
            ..Default::default()
        };
        match start(&mut overlapped) {
            Ok(()) => {}
            Err(e) if win32_code(&e) == Some(ERROR_IO_PENDING.0) => {
                let outcome = self.wait(deadline, cancel);
                if outcome != Wait::Done {
                    return self.cancel_and_drain(&overlapped, outcome);
                }
            }
            Err(e) => return Err(to_io(e)),
        }
        self.result(&overlapped, false)
    }

    fn wait(&self, deadline: Instant, cancel: &Event) -> Wait {
        let remaining = deadline.saturating_duration_since(Instant::now());
        // INFINITE は「期限なし」の意味なので、あふれた分はその 1 つ手前に丸める。
        let millis =
            u32::try_from(remaining.as_millis()).map_or(INFINITE - 1, |m| m.min(INFINITE - 1));
        let handles = [self.event, cancel.handle()];
        // SAFETY: 2 つとも有効なイベントで、呼び出しの間は生きている。
        let signaled = unsafe { WaitForMultipleObjects(&handles, false, millis) };
        match signaled.0.wrapping_sub(WAIT_OBJECT_0.0) {
            0 => Wait::Done,
            1 => Wait::Cancelled,
            _ => Wait::TimedOut,
        }
    }

    /// 期限切れや中断された I/O を取り消す。バッファーを OS が触り終えるまで、必ず完了を待つ。
    fn cancel_and_drain(&self, overlapped: &OVERLAPPED, why: Wait) -> io::Result<usize> {
        // SAFETY: `overlapped` は未完了の I/O を始めたもの。
        let _ = unsafe { CancelIoEx(self.handle, Some(overlapped)) };
        // 取り消しの直前に完了していたなら、その結果を捨てずに返す。
        self.result(overlapped, true).map_err(|_| {
            let kind = match why {
                Wait::Cancelled => io::ErrorKind::ConnectionAborted,
                _ => io::ErrorKind::TimedOut,
            };
            io::Error::from(kind)
        })
    }

    fn result(&self, overlapped: &OVERLAPPED, wait: bool) -> io::Result<usize> {
        let mut transferred = 0u32;
        // SAFETY: `overlapped` はこの接続で始めた I/O のもの。
        unsafe { GetOverlappedResult(self.handle, overlapped, &mut transferred, wait) }
            .map(|()| transferred as usize)
            .map_err(to_io)
    }
}

impl Drop for PipeConnection {
    fn drop(&mut self) {
        // SAFETY: どちらも自分が作ったハンドルで、ここで 1 度だけ閉じる。
        unsafe {
            let _ = CloseHandle(self.handle);
            let _ = CloseHandle(self.event);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Wait {
    Done,
    TimedOut,
    Cancelled,
}

pub struct Deadlined<'a> {
    conn: &'a mut PipeConnection,
    deadline: Instant,
    cancel: &'a Event,
}

impl Read for Deadlined<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let handle = self.conn.handle;
        let result = self.conn.transfer(self.deadline, self.cancel, |ov| {
            // SAFETY: `buf` と `ov` は `transfer` が I/O の完了まで生かす。
            unsafe { ReadFile(handle, Some(&mut *buf), None, Some(ov)) }
        });
        match result {
            // 相手が閉じたパイプの読み出しは、EOF として扱う。
            Err(e) if e.raw_os_error() == Some(ERROR_BROKEN_PIPE.0 as i32) => Ok(0),
            other => other,
        }
    }
}

impl Write for Deadlined<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let handle = self.conn.handle;
        self.conn.transfer(self.deadline, self.cancel, |ov| {
            // SAFETY: `buf` と `ov` は `transfer` が I/O の完了まで生かす。
            unsafe { WriteFile(handle, Some(buf), None, Some(ov)) }
        })
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn wait_for_free_instance(wide_name: &[u16], deadline: Instant, cancel: &Event) -> io::Result<()> {
    if cancel.is_set() {
        return Err(io::ErrorKind::ConnectionAborted.into());
    }
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(io::ErrorKind::TimedOut.into());
    }
    let slice = remaining.min(BUSY_WAIT_SLICE);
    // SAFETY: `wide_name` は NUL 終端。待ちが失敗しても、呼び出し側が再試行か期限切れで判断する。
    let _ = unsafe { WaitNamedPipeW(PCWSTR(wide_name.as_ptr()), slice.as_millis() as u32) };
    Ok(())
}

/// windows crate のエラーが Win32 エラー（HRESULT_FROM_WIN32）なら、そのコードを返す。
fn win32_code(e: &windows::core::Error) -> Option<u32> {
    let hr = e.code().0 as u32;
    (hr >> 16 == 0x8007).then_some(hr & 0xFFFF)
}

fn to_io(e: windows::core::Error) -> io::Error {
    match win32_code(&e) {
        Some(code) => io::Error::from_raw_os_error(code as i32),
        None => io::Error::other(e),
    }
}
