//! Faces in a terminal that was opened as administrator.
//!
//! Programs without these rights can change a face, so it must not get them. It must not get this
//! terminal either, because a program can type into its own terminal, and what it types would run as
//! administrator later. So it opens in a window of its own, with the rights of the desktop.

use std::ffi::c_void;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};

use windows::Win32::Foundation::{HANDLE, STATUS_CONTROL_C_EXIT};
use windows::Win32::Security::{
    DuplicateTokenEx, EqualSid, GetTokenInformation, SecurityImpersonation, TOKEN_ACCESS_MASK,
    TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE,
    TOKEN_ELEVATION, TOKEN_INFORMATION_CLASS, TOKEN_QUERY, TOKEN_USER, TokenElevation,
    TokenPrimary, TokenUser,
};
use windows::Win32::System::Threading::{
    CREATE_NEW_CONSOLE, CreateProcessWithTokenW, GetCurrentProcess, GetExitCodeProcess, INFINITE,
    LOGON_WITH_PROFILE, OpenProcess, OpenProcessToken, PROCESS_INFORMATION,
    PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ASFW_ANY, AllowSetForegroundWindow, GetShellWindow, GetWindowThreadProcessId,
};
use windows::core::{HSTRING, PWSTR};

use crate::Result;

/// Runs `pocketop --face <name>` there, and waits for its end.
pub fn open(name: &str) -> Result {
    let token = desktop_token().map_err(|reason| {
        format!(
            "a face does not get the rights of an administrator, and {reason}. Open it in a \
             terminal that was not opened as administrator"
        )
    })?;
    let program = std::env::current_exe()?;
    // A name has only letters, digits, - and _.
    let command = format!("\"{}\" --face {name}", program.display());
    let mut command: Vec<u16> = command.encode_utf16().chain([0]).collect();
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut started = PROCESS_INFORMATION::default();
    // SAFETY: all of it outlives the call, and the command line can be written to.
    let process = unsafe {
        // Or the window opens behind this one.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        CreateProcessWithTokenW(
            raw(&token),
            LOGON_WITH_PROFILE,
            &HSTRING::from(program.as_os_str()),
            Some(PWSTR(command.as_mut_ptr())),
            CREATE_NEW_CONSOLE,
            None,
            None,
            &startup,
            &mut started,
        )
        .map_err(|error| format!("cannot open a window for the face `{name}`: {error}"))?;
        drop(owned(started.hThread));
        owned(started.hProcess)
    };
    println!(
        "Opened `{name}` in a window of its own, because a face does not get the rights of an \
         administrator."
    );
    let mut code = 0;
    // SAFETY: the process is open.
    unsafe {
        WaitForSingleObject(raw(&process), INFINITE);
        GetExitCodeProcess(raw(&process), &mut code)?;
    }
    // Closing the window is a way to end it.
    if code != 0 && code != STATUS_CONTROL_C_EXIT.0 as u32 {
        return Err(format!(
            "the face `{name}` could not start or has failed. `pocketop --face {name}` says why in \
             a terminal that was not opened as administrator"
        )
        .into());
    }
    Ok(())
}

/// What the taskbar runs with, so what the user starts there. Only if it is the same user without
/// the rights of an administrator.
fn desktop_token() -> std::result::Result<OwnedHandle, String> {
    let failed =
        |error: windows::core::Error| format!("Windows does not say whose desktop it is: {error}");
    let mut id = 0;
    // SAFETY: the window can be missing, and then there is no process. All handles are closed.
    unsafe {
        GetWindowThreadProcessId(GetShellWindow(), Some(&mut id));
        if id == 0 {
            return Err("there is no desktop here to open a window".into());
        }
        let shell = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).map_err(failed)?;
        let shell = owned(shell);
        let theirs = token_of(raw(&shell), TOKEN_DUPLICATE | TOKEN_QUERY).map_err(failed)?;
        let own = token_of(GetCurrentProcess(), TOKEN_QUERY).map_err(failed)?;
        if !is_same_user(&own, &theirs).map_err(failed)? {
            return Err("the desktop belongs to another user".into());
        }
        let mut elevation = TOKEN_ELEVATION::default();
        read(
            &theirs,
            TokenElevation,
            (&raw mut elevation).cast(),
            size_of_val(&elevation),
        )
        .map_err(failed)?;
        if elevation.TokenIsElevated != 0 {
            return Err("the desktop has them too".into());
        }
        let mut token = HANDLE::default();
        let access = TOKEN_QUERY
            | TOKEN_ASSIGN_PRIMARY
            | TOKEN_DUPLICATE
            | TOKEN_ADJUST_DEFAULT
            | TOKEN_ADJUST_SESSIONID;
        DuplicateTokenEx(
            raw(&theirs),
            access,
            None,
            SecurityImpersonation,
            TokenPrimary,
            &mut token,
        )
        .map_err(failed)?;
        Ok(owned(token))
    }
}

fn is_same_user(one: &OwnedHandle, other: &OwnedHandle) -> windows::core::Result<bool> {
    // Aligned for the struct at its start. The SID behind it has at most 68 bytes.
    let mut users = [[0u64; 16]; 2];
    for (token, user) in [one, other].into_iter().zip(&mut users) {
        read(
            token,
            TokenUser,
            user.as_mut_ptr().cast(),
            size_of_val(user),
        )?;
    }
    // SAFETY: both were filled in, and the SIDs point into them.
    unsafe {
        let [one, other] = users
            .each_ref()
            .map(|user| (*user.as_ptr().cast::<TOKEN_USER>()).User.Sid);
        Ok(EqualSid(one, other).is_ok())
    }
}

fn read(
    token: &OwnedHandle,
    what: TOKEN_INFORMATION_CLASS,
    into: *mut c_void,
    size: usize,
) -> windows::core::Result<()> {
    let mut length = 0;
    // SAFETY: callers pass a place of this size.
    unsafe { GetTokenInformation(raw(token), what, Some(into), size as u32, &mut length) }
}

fn token_of(process: HANDLE, access: TOKEN_ACCESS_MASK) -> windows::core::Result<OwnedHandle> {
    let mut token = HANDLE::default();
    // SAFETY: the process is open, and the token has no other owner.
    unsafe {
        OpenProcessToken(process, access, &mut token)?;
        Ok(owned(token))
    }
}

fn raw(handle: &OwnedHandle) -> HANDLE {
    HANDLE(handle.as_raw_handle())
}

/// # Safety
/// The handle must be open and have no other owner.
unsafe fn owned(handle: HANDLE) -> OwnedHandle {
    // SAFETY: the caller vouches for it.
    unsafe { OwnedHandle::from_raw_handle(handle.0) }
}
