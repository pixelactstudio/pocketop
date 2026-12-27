//! Takes everything private out of the message of a crash.

use std::net::{Ipv4Addr, Ipv6Addr};

/// What is between them can be anything, such as a command line that could not be cut.
const QUOTES: [char; 3] = ['"', '`', '\''];
const LONGEST: usize = 300;

/// Without paths, addresses, the name of the machine, and everything in quotation marks. Rather
/// too little than too much is left.
pub fn scrub(text: &str, host_name: &str) -> String {
    let text = without_paths(&without_quotes(text));
    let host_name = host_name.to_lowercase();
    // Also without its domain.
    let short = host_name.split('.').next().unwrap_or_default();
    let words = text.split_whitespace().map(|word| {
        let is_edge = |c: char| ",;:(){}<>=!?".contains(c) || c == '.';
        let core = word.trim_end_matches(is_edge);
        // An address can begin with a colon.
        let core = core.trim_start_matches(|c| c != ':' && is_edge(c));
        let hidden = if has_address(word) {
            "<address>"
        } else if core.contains('@') {
            "<hidden>"
        } else if !short.is_empty()
            && core
                .to_lowercase()
                .split(|c: char| !is_part(c))
                .any(|part| part == short)
        {
            "<machine>"
        } else {
            return word.to_owned();
        };
        // What stands around it, such as a comma, keeps the sentence readable.
        match word.find(core) {
            Some(start) if !core.is_empty() => {
                format!("{}{hidden}{}", &word[..start], &word[start + core.len()..])
            }
            _ => hidden.to_owned(),
        }
    });
    let text = words.collect::<Vec<_>>().join(" ");
    text.chars().take(LONGEST).collect()
}

fn is_part(c: char) -> bool {
    c.is_alphanumeric() || c == '-' || c == '_'
}

/// Also inside of a word, such as `Some(10.0.0.1)` or `peer:fe80::1`.
fn has_address(word: &str) -> bool {
    let is_v4 = |part: &str| part.trim_matches('.').parse::<Ipv4Addr>().is_ok();
    let is_v6 = |part: &str| {
        let part = part.trim_end_matches('.');
        let ends = [part, part.strip_suffix(':').unwrap_or(part)];
        ends.iter().any(|part| {
            let after_name = part.split_once(':').map_or("", |(_, rest)| rest);
            part.parse::<Ipv6Addr>().is_ok() || after_name.parse::<Ipv6Addr>().is_ok()
        })
    };
    word.split(|c: char| !c.is_ascii_digit() && c != '.')
        .any(is_v4)
        || word
            .split(|c: char| !is_part(c) && c != ':' && c != '.')
            .any(is_v6)
}

/// Names of files can have spaces, so each path goes up to the next colon, or to the end.
fn without_paths(text: &str) -> String {
    let mut clean = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(['/', '\\']) {
        let start = rest[..at].trim_end_matches(|c: char| !c.is_whitespace());
        clean += start;
        clean += "<path>";
        rest = rest[at..].find(": ").map_or("", |end| &rest[at + end..]);
    }
    clean + rest
}

/// From the first quotation mark to the last one, because what is quoted can have some of its own.
/// Without a second one, all of the rest goes. An apostrophe inside of a word is none.
fn without_quotes(text: &str) -> String {
    let is_quote = |(at, c): &(usize, char)| {
        QUOTES.contains(c) && !(*c == '\'' && text[..*at].ends_with(char::is_alphanumeric))
    };
    let Some((start, _)) = text.char_indices().find(is_quote) else {
        return text.to_owned();
    };
    let end = text.rfind(QUOTES).filter(|end| *end > start);
    let rest = end.map_or("", |end| &text[end + 1..]);
    format!("{}…{rest}", &text[..start])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_private_is_left() {
        for (text, expected) in [
            (
                "index out of bounds: the len is 3 but the index is 7",
                "index out of bounds: the len is 3 but the index is 7",
            ),
            (
                "called `Option::unwrap()` on a `None` value",
                "called … value",
            ),
            (
                "cannot open /home/ann/secret.txt: denied",
                "cannot open <path>: denied",
            ),
            (r"cannot open C:\Users\Ann\x.txt", "cannot open <path>"),
            (
                "no answer from 192.168.1.5:22, 10.0.0.1 and fe80::1%eth0",
                "no answer from <address>, <address> and <address>",
            ),
            (
                "connect to [2001:db8::1]:443 failed",
                "connect to <address> failed",
            ),
            ("peer=10.1.2.3", "<address>"),
            (
                "byte index 5 is not a boundary; it is inside 'é' of `mysql -phunter2 'x`",
                "byte index 5 is not a boundary; it is inside …",
            ),
            (
                "it's Forge.lan or forge, not forgery",
                "it's <machine> or <machine>, not forgery",
            ),
            ("mail to ann@example.com", "mail to <hidden>"),
            ("url https://example.com/x?token=1 is bad", "url <path>"),
            ("value was Some(192.168.1.5)", "value was <address>)"),
            ("peer V4(10.0.0.1:443) gone", "peer <address>) gone"),
            ("addr:192.168.1.5 refused", "<address> refused"),
            ("addr:fe80::1: refused", "<address>: refused"),
            ("bound to ::1, [::]:80", "bound to <address>, <address>"),
            (
                "in core::cell::tests at 10:20:30",
                "in core::cell::tests at 10:20:30",
            ),
            (
                "cannot open /home/ann/My Secret Plans/tax return 2026.pdf: denied for /root/a b",
                "cannot open <path>: denied for <path>",
            ),
            (
                r"cannot open C:\Users\Mary Jane Watson\file",
                "cannot open <path>",
            ),
            ("left \"open", "left …"),
        ] {
            assert_eq!(scrub(text, "forge"), expected, "{text}");
        }
        assert!(scrub(&"long ".repeat(500), "").len() <= LONGEST);
    }
}
