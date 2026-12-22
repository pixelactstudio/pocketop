//! A named pipe. Any program can create a pipe with any name, so both sides check that they talk
//! to the right one.

use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, IntoRawHandle};
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{env, io, mem, ptr};

use tokio::net::windows::named_pipe::{NamedPipeClient, NamedPipeServer, ServerOptions};
use tokio::time::sleep;
use windows::Win32::Foundation::{CloseHandle, ERROR_PIPE_BUSY, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
    SDDL_REVISION_1, SE_KERNEL_OBJECT,
};
use windows::Win32::Security::{
    GetTokenInformation, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_OVERLAPPED, SECURITY_IDENTIFICATION};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{HSTRING, PWSTR};

pub type Client = NamedPipeClient;

/// Read and write, without the right to create more instances of the pipe, which would let the
/// client pose as the agent.
const CLIENT_ACCESS: u32 = 0x0012_019b;

pub struct Listener {
    path: PathBuf,
    security: Security,
    /// Waits for the next client. There is always one, so nobody else can take the name.
    next: NamedPipeServer,
}

impl Listener {
    pub async fn open(address: &Path) -> io::Result<Self> {
        Self::bind(address).await
    }

    pub async fn bind(address: &Path) -> io::Result<Self> {
        let security = Security::new(env::var("POCKETOP_PIPE_SID").ok().as_deref())?;
        let next = create(address, &security, true).map_err(|error| {
            let text = format!("cannot create {}: {error}", address.display());
            // This is what Windows says when the pipe exists.
            if error.kind() == io::ErrorKind::PermissionDenied {
                let text = format!("{text} Another agent may be running.");
                return io::Error::new(io::ErrorKind::AddrInUse, text);
            }
            io::Error::new(error.kind(), text)
        })?;
        Ok(Self {
            path: address.to_owned(),
            security,
            next,
        })
    }

    pub async fn accept(&mut self) -> io::Result<NamedPipeServer> {
        if let Err(error) = self.next.connect().await {
            // Such as a client that already left. Without this, the pipe stays unusable.
            let _ = self.next.disconnect();
            return Err(error);
        }
        let next = create(&self.path, &self.security, false)?;
        Ok(mem::replace(&mut self.next, next))
    }
}

fn create(path: &Path, security: &Security, first: bool) -> io::Result<NamedPipeServer> {
    let mut attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: security.0.0,
        bInheritHandle: false.into(),
    };
    let mut options = ServerOptions::new();
    options
        .first_pipe_instance(first)
        .reject_remote_clients(true);
    // SAFETY: the attributes and the descriptor in them are valid until the call returns.
    unsafe { options.create_with_security_attributes_raw(path, (&raw mut attributes).cast()) }
}

/// Who may open the pipe.
struct Security(PSECURITY_DESCRIPTOR);

// SAFETY: nobody changes the memory it points to.
unsafe impl Send for Security {}

impl Security {
    /// For the system, administrators, the account of this process and `user`.
    fn new(user: Option<&str>) -> io::Result<Self> {
        let mut text = format!("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;{})", current_user()?);
        if let Some(user) = user {
            if !is_sid(user) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "POCKETOP_PIPE_SID is not the SID of a user",
                ));
            }
            text.push_str(&format!("(A;;{CLIENT_ACCESS:#x};;;{user})"));
        }
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: the text is valid during the call, which fills in the descriptor.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &HSTRING::from(text),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )?;
        }
        Ok(Self(descriptor))
    }
}

impl Drop for Security {
    fn drop(&mut self) {
        free(self.0.0);
    }
}

fn is_sid(text: &str) -> bool {
    text.strip_prefix("S-1-").is_some_and(|rest| {
        rest.split('-')
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
    })
}

pub async fn connect(address: &Path) -> io::Result<Client> {
    let mut tries = 0;
    let pipe = loop {
        let opened = OpenOptions::new()
            .access_mode(CLIENT_ACCESS)
            // The other end may see who this is, but not act as this user.
            .security_qos_flags(SECURITY_IDENTIFICATION.0)
            .custom_flags(FILE_FLAG_OVERLAPPED.0)
            .open(address);
        match opened {
            // All instances are taken for a moment.
            Err(error) if is_busy(&error) && tries < 40 => {
                tries += 1;
                sleep(Duration::from_millis(50)).await;
            }
            opened => break opened?,
        }
    };
    let owner = owner(&pipe)?;
    if !is_trusted(&owner, &current_user()?) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("{} belongs to {owner}, not to the agent", address.display()),
        ));
    }
    // SAFETY: the handle is an open pipe in overlapped mode, and nobody else has it.
    unsafe { NamedPipeClient::from_raw_handle(pipe.into_raw_handle()) }
}

fn is_busy(error: &io::Error) -> bool {
    error.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32)
}

/// Whether the agent can run as this account. Other people on this machine cannot use any of
/// them: the system, administrators, the accounts for services, and the user who asks.
fn is_trusted(owner: &str, user: &str) -> bool {
    owner == user
        || ["S-1-5-18", "S-1-5-19", "S-1-5-20", "S-1-5-32-544"].contains(&owner)
        || owner.starts_with("S-1-5-80-")
}

fn owner(pipe: &File) -> io::Result<String> {
    let mut owner = PSID::default();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: the handle is open. The owner points into the descriptor, which is freed after use.
    unsafe {
        GetSecurityInfo(
            HANDLE(pipe.as_raw_handle()),
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            None,
            None,
            Some(&mut descriptor),
        )
        .ok()?;
        let text = sid_text(owner);
        free(descriptor.0);
        text
    }
}

/// The SID of the account this process runs as.
fn current_user() -> io::Result<String> {
    // Aligned for the struct at its start. The SID behind it has at most 68 bytes.
    let mut buffer = [0u64; 16];
    let mut length = 0;
    let mut token = HANDLE::default();
    // SAFETY: the buffer is as long as said, and the SID in it is used while it exists.
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let read = GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(&buffer) as u32,
            &mut length,
        );
        let _ = CloseHandle(token);
        read?;
        sid_text((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid)
    }
}

/// # Safety
/// The SID must be valid.
unsafe fn sid_text(sid: PSID) -> io::Result<String> {
    let mut text = PWSTR(ptr::null_mut());
    // SAFETY: the caller vouches for the SID, and the text is copied before it is freed.
    unsafe {
        ConvertSidToStringSidW(sid, &mut text)?;
        let copy = text.to_string();
        free(text.0.cast());
        copy.map_err(io::Error::other)
    }
}

/// For memory that Windows allocated on behalf of the caller.
fn free(memory: *mut c_void) {
    // SAFETY: callers pass what they got from Windows, once.
    unsafe { LocalFree(Some(HLOCAL(memory))) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_sids_get_into_the_access_list() {
        assert!(is_sid("S-1-5-21-1004336348-1177238915-682003330-512"));
        for wrong in ["", "S-1-", "S-1-5-", "BA", "WD", "S-1-1-0)(A;;GA;;;WD"] {
            assert!(!is_sid(wrong), "{wrong}");
            assert!(Security::new(Some(wrong)).is_err());
        }
        assert!(Security::new(Some("S-1-5-32-545")).is_ok());
    }

    #[test]
    fn a_pipe_of_another_user_is_not_the_agent() {
        let user = current_user().unwrap();
        assert!(is_sid(&user), "{user}");
        assert!(is_trusted(&user, &user) && is_trusted("S-1-5-18", &user));
        assert!(!is_trusted("S-1-5-21-1-2-3-1001", "S-1-5-21-1-2-3-1002"));
        assert!(!is_trusted("S-1-5-21-1-2-3-1001", "S-1-5-21-1-2-3-100"));
    }
}
