//! 手動リセットの Win32 イベント。ワーカーの I/O 待ちを、別のスレッドから中断するために使う。

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};
use windows::core::PCWSTR;

pub struct Event(HANDLE);

// SAFETY: イベントのハンドルはカーネルオブジェクトへの参照で、どのスレッドから
// `SetEvent` / 待ちをしてもよい。閉じるのは `Drop` だけ。
unsafe impl Send for Event {}
// SAFETY: 同上。
unsafe impl Sync for Event {}

impl Event {
    pub fn new() -> windows::core::Result<Self> {
        // SAFETY: 引数はすべて省略か定数。
        unsafe { CreateEventW(None, true, false, PCWSTR::null()) }.map(Self)
    }

    pub fn handle(&self) -> HANDLE {
        self.0
    }

    pub fn set(&self) {
        // SAFETY: `self.0` は自分が作った有効なイベント。失敗しても待ちが期限で終わるだけ。
        let _ = unsafe { SetEvent(self.0) };
    }

    pub fn is_set(&self) -> bool {
        // SAFETY: `self.0` は自分が作った有効なイベント。待ち時間 0 は状態を見るだけ。
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        // SAFETY: 自分が作ったハンドルで、ここで 1 度だけ閉じる。
        let _ = unsafe { CloseHandle(self.0) };
    }
}
