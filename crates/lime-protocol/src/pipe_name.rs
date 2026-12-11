use std::io;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::PWSTR;

const PIPE_PREFIX: &str = r"\\.\pipe\lime-";

/// 現在のユーザーの既定のパイプ名。ユーザーごとに別のサーバーを持たせるため、SID を含める。
pub fn pipe_name() -> io::Result<String> {
    let sid = current_user_sid_string()?;
    Ok(format!("{PIPE_PREFIX}{sid}"))
}

fn current_user_sid_string() -> io::Result<String> {
    // SAFETY: 各 API には、この関数内で確保した有効なポインターだけを渡す。
    // 開いたトークンのハンドルと ConvertSidToStringSidW が返した文字列は、戻る前に必ず解放する。
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).map_err(to_io)?;
        let result = sid_string_of_token(token);
        let _ = CloseHandle(token);
        result
    }
}

/// # Safety
/// `token` は `TOKEN_QUERY` 権限で開いた有効なトークンのハンドルであること。
unsafe fn sid_string_of_token(token: HANDLE) -> io::Result<String> {
    unsafe {
        let mut needed = 0u32;
        // 1 回目は必要なバイト数を知るためだけに呼ぶので、失敗（ERROR_INSUFFICIENT_BUFFER）が正常。
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut needed);
        if needed == 0 {
            return Err(io::Error::last_os_error());
        }
        // TOKEN_USER はポインターを含むので、u8 ではなく u64 のバッファーでアラインメントを満たす。
        let mut buf = vec![0u64; (needed as usize).div_ceil(8)];
        GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            needed,
            &mut needed,
        )
        .map_err(to_io)?;
        let user = &*(buf.as_ptr().cast::<TOKEN_USER>());
        let mut wide = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut wide).map_err(to_io)?;
        let text = wide.to_string();
        let _ = LocalFree(Some(HLOCAL(wide.0.cast())));
        text.map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }
}

fn to_io(e: windows::core::Error) -> io::Error {
    io::Error::other(e)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_is_a_pipe_path_with_the_user_sid() {
        let name = pipe_name().unwrap();
        let sid = name.strip_prefix(PIPE_PREFIX).expect("prefix");
        assert!(sid.starts_with("S-1-5-"), "{sid}");
    }

    #[test]
    fn name_is_stable_within_a_process() {
        assert_eq!(pipe_name().unwrap(), pipe_name().unwrap());
    }
}
