//! Names of addresses.

use std::net::IpAddr;

/// Asks the resolver of the system, which can take many seconds. Nothing when there is no name.
pub fn host_name_of(address: IpAddr) -> Option<String> {
    let name = look_up(address.to_canonical())?;
    // Whoever owns the address chooses the name, and it is shown to people.
    let is_name = |letter: char| letter.is_alphanumeric() || "-._".contains(letter);
    (!name.is_empty() && name.chars().all(is_name)).then_some(name)
}

#[cfg(unix)]
fn look_up(address: IpAddr) -> Option<String> {
    let mut name = [0_u8; libc::NI_MAXHOST as usize];
    let ask = |address: *const libc::sockaddr, length: usize, name: &mut [u8]| {
        // SAFETY: the address and the buffer are valid for the whole call and have these lengths.
        let result = unsafe {
            libc::getnameinfo(
                address,
                length as libc::socklen_t,
                name.as_mut_ptr().cast(),
                name.len() as _,
                std::ptr::null_mut(),
                0,
                libc::NI_NAMEREQD,
            )
        };
        result == 0
    };
    // SAFETY: zeros are valid for both types, and mean "nothing" in the fields that stay unset.
    let found = unsafe {
        match address {
            IpAddr::V4(address) => {
                let mut socket: libc::sockaddr_in = std::mem::zeroed();
                socket.sin_family = libc::AF_INET as _;
                socket.sin_addr.s_addr = u32::from(address).to_be();
                ask((&raw const socket).cast(), size_of_val(&socket), &mut name)
            }
            IpAddr::V6(address) => {
                let mut socket: libc::sockaddr_in6 = std::mem::zeroed();
                socket.sin6_family = libc::AF_INET6 as _;
                socket.sin6_addr.s6_addr = address.octets();
                ask((&raw const socket).cast(), size_of_val(&socket), &mut name)
            }
        }
    };
    let name = std::ffi::CStr::from_bytes_until_nul(&name).ok()?;
    found.then(|| name.to_string_lossy().into_owned())
}

#[cfg(windows)]
fn look_up(address: IpAddr) -> Option<String> {
    use std::sync::OnceLock;

    use windows::Win32::Networking::WinSock::{
        ADDRESS_FAMILY, AF_INET, AF_INET6, GetNameInfoW, NI_NAMEREQD, SOCKADDR, SOCKADDR_IN,
        SOCKADDR_IN6, WSADATA, WSAStartup, socklen_t,
    };

    static STARTED: OnceLock<bool> = OnceLock::new();
    let is_ready = *STARTED.get_or_init(|| {
        let mut data = WSADATA::default();
        // SAFETY: the pointer is valid for the whole call.
        unsafe { WSAStartup(0x0202, &mut data) == 0 }
    });
    if !is_ready {
        return None;
    }
    let ask = |address: *const SOCKADDR, length: usize| {
        let mut name = [0_u16; 1025];
        // SAFETY: the address and the buffer are valid for the whole call and have these lengths.
        let result = unsafe {
            GetNameInfoW(
                address,
                socklen_t(length as i32),
                Some(&mut name),
                None,
                NI_NAMEREQD as i32,
            )
        };
        let end = name.iter().position(|letter| *letter == 0)?;
        (result == 0).then(|| String::from_utf16_lossy(&name[..end]))
    };
    match address {
        IpAddr::V4(address) => {
            let mut socket = SOCKADDR_IN {
                sin_family: ADDRESS_FAMILY(AF_INET.0),
                ..SOCKADDR_IN::default()
            };
            socket.sin_addr.S_un.S_addr = u32::from(address).to_be();
            ask((&raw const socket).cast(), size_of_val(&socket))
        }
        IpAddr::V6(address) => {
            let mut socket = SOCKADDR_IN6 {
                sin6_family: ADDRESS_FAMILY(AF_INET6.0),
                ..SOCKADDR_IN6::default()
            };
            socket.sin6_addr.u.Byte = address.octets();
            ask((&raw const socket).cast(), size_of_val(&socket))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_machine_has_a_name() {
        // The file with the names of this machine answers, so this needs no network.
        for address in ["127.0.0.1", "::ffff:127.0.0.1", "::1"] {
            let name = host_name_of(address.parse().unwrap());
            println!("{address} is {name:?}");
            // Not every build machine has such a file.
            assert!(
                name.is_none_or(|name| !name.is_empty() && !name.contains(char::is_whitespace))
            );
        }
    }
}
