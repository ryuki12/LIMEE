//! GUI サブシステムの exe は、ターミナルから起動しても標準エラーの出力先を持たない。
//! 開発者が見られるように、親のコンソールにつなぎ直す。

use std::ffi::c_void;
use std::fs::OpenOptions;
use std::os::windows::io::IntoRawHandle;

const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
const STD_ERROR_HANDLE: u32 = -12_i32 as u32;
const INVALID_HANDLE_VALUE: isize = -1;
const CONSOLE_OUTPUT: &str = "CONOUT$";

// windows crate を足すほどの量ではないので、kernel32 の 3 関数だけ宣言する。
unsafe extern "system" {
    fn AttachConsole(process_id: u32) -> i32;
    fn GetStdHandle(std_handle: u32) -> *mut c_void;
    fn SetStdHandle(std_handle: u32, handle: *mut c_void) -> i32;
}

/// サインイン時の起動（親にコンソールがない）では何も起きず、ウィンドウも開かない。
pub fn attach_parent_console() {
    // リダイレクトされているなら、その先を尊重する。
    // SAFETY: 引数は定数で、ポインターは読むだけ。
    let current = unsafe { GetStdHandle(STD_ERROR_HANDLE) };
    if !current.is_null() && current as isize != INVALID_HANDLE_VALUE {
        return;
    }
    // SAFETY: 引数は定数。親にコンソールがなければ 0 が返るだけ。
    if unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } == 0 {
        return;
    }
    let Ok(console) = OpenOptions::new().write(true).open(CONSOLE_OUTPUT) else {
        return;
    };
    // 失敗しても出力が出ないだけで、サーバーの動作には関係しない。
    // ハンドルは終了まで開いたままにしたいので、閉じずに渡す。
    // SAFETY: `into_raw_handle` は有効なハンドルで、所有権をここで手放す。
    unsafe { SetStdHandle(STD_ERROR_HANDLE, console.into_raw_handle()) };
}
