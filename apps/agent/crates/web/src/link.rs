//! The pairing link of `pocketop pair`, as docs/protocol.md describes it, read with the same rules
//! as `packages/client/src/link.ts`. It comes from whoever typed it, so nothing of it is trusted.

use data_encoding::BASE64URL_NOPAD;

use crate::dial::Reason;

/// Addresses in one link, and those of one machine.
pub const MAX_HOSTS: usize = 8;

pub struct PairingLink {
    /// `host:port`, in the order to try them.
    pub hosts: Vec<String>,
    /// SHA-256 of the certificate of the machine.
    pub fingerprint: [u8; 32],
    pub code: String,
    pub name: String,
}

pub fn parse(text: &str) -> Result<PairingLink, Reason> {
    let text = text.trim();
    let start = "pocketop://pair";
    let query = text
        .get(..start.len())
        .filter(|head| head.eq_ignore_ascii_case(start))
        .map(|_| &text[start.len()..])
        .and_then(|rest| rest.strip_prefix('/').unwrap_or(rest).strip_prefix('?'))
        .filter(|query| !query.is_empty() && query.len() <= 4096)
        .ok_or(Reason::Link)?;
    let parts: Vec<(String, String)> = query
        .split('&')
        .map(|part| part.split_once('=').unwrap_or((part, "")))
        .map(|(name, value)| (decode(name), decode(value)))
        .collect();
    let all = |wanted| {
        parts
            .iter()
            .filter(move |(name, _)| name == wanted)
            .map(|(_, value)| value.as_str())
    };
    let first = |wanted| all(wanted).next().unwrap_or_default();

    match first("v") {
        "1" => {}
        "" => return Err(Reason::Link),
        _ => return Err(Reason::Version),
    }
    let hosts: Vec<String> = all("h").map(str::to_owned).collect();
    let is_text = |value: &str| {
        value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
    };
    let (fingerprint, code) = (first("f"), first("c"));
    if hosts.is_empty()
        || hosts.len() > MAX_HOSTS
        || !hosts.iter().all(|host| is_host(host))
        || !(code.len() == 22 && is_text(code))
    {
        return Err(Reason::Link);
    }
    let fingerprint = BASE64URL_NOPAD
        .decode(fingerprint.as_bytes())
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or(Reason::Link)?;
    let name = Some(clean(first("n"))).filter(|name| !name.is_empty());
    Ok(PairingLink {
        name: name.unwrap_or_else(|| clean(&hosts[0])),
        fingerprint,
        code: code.to_owned(),
        hosts,
    })
}

/// A name or an IP address, the latter of IPv6 in brackets, and a port.
pub fn is_host(text: &str) -> bool {
    let Some((host, port)) = text.rsplit_once(':') else {
        return false;
    };
    let is_port = port.bytes().all(|byte| byte.is_ascii_digit())
        && port.len() <= 5
        && port.parse::<u16>().is_ok_and(|port| port > 0);
    let only = |text: &str, also: &[u8], is: fn(&u8) -> bool| {
        text.bytes().all(|byte| is(&byte) || also.contains(&byte))
    };
    let is_name = match host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
    {
        Some(inner) => (2..=45).contains(&inner.len()) && only(inner, b":.", u8::is_ascii_hexdigit),
        None => (1..=253).contains(&host.len()) && only(host, b".-", u8::is_ascii_alphanumeric),
    };
    is_port && is_name
}

/// A part of a query, as browsers read it.
fn decode(text: &str) -> String {
    let text = text.replace('+', " ");
    let mut parts = text.split('%');
    let mut bytes = parts.next().unwrap_or_default().as_bytes().to_vec();
    for part in parts {
        match part
            .get(..2)
            .and_then(|hex| u8::from_str_radix(hex, 16).ok())
        {
            Some(byte) => {
                bytes.push(byte);
                bytes.extend(&part.as_bytes()[2..]);
            }
            None => {
                bytes.push(b'%');
                bytes.extend(part.as_bytes());
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// A name from another machine, or from the page: without what controls a terminal or the
/// direction of text, or cannot be seen, and at most 64 characters. Like `clean` of the app.
pub fn clean(text: &str) -> String {
    clean_to(text, 64)
}

/// [`clean`] for text that may be longer than a name.
pub fn clean_to(text: &str, most: usize) -> String {
    let is_hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}')
            || matches!(c, '\u{2060}'..='\u{206f}' | '\u{feff}')
    };
    let seen: String = text.chars().filter(|&c| !is_hidden(c)).collect();
    seen.trim().chars().take(most).collect()
}
