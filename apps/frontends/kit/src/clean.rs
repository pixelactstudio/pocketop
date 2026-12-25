/// Removes what could give commands to a terminal, or change how the text around it reads, from a line
/// of JSON before anything looks at it. Anyone can name a process as they like.
///
/// Works on the raw text, so that no text can be forgotten later. Line breaks and tabs become spaces.
pub fn clean(line: &str) -> String {
    let mut clean = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find(|c: char| c == '\\' || is_unsafe(c)) {
        clean.push_str(&rest[..at]);
        rest = &rest[at..];
        let mut letters = rest.chars();
        let first = letters.next().unwrap_or_default();
        if first != '\\' {
            clean.push(' ');
            rest = letters.as_str();
            continue;
        }
        match letters.next() {
            Some('n' | 'r' | 't' | 'b' | 'f') => {
                clean.push(' ');
                rest = letters.as_str();
            }
            Some('u') => {
                let code = rest
                    .get(2..6)
                    .and_then(|hex| u32::from_str_radix(hex, 16).ok());
                let end = rest.len().min(6);
                if code.and_then(char::from_u32).is_some_and(is_unsafe) {
                    clean.push(' ');
                    rest = rest.get(end..).unwrap_or_default();
                } else {
                    // Half of a pair, a normal letter, or a mistake that the parser will find.
                    clean.push_str("\\u");
                    rest = letters.as_str();
                }
            }
            Some(other) => {
                clean.push('\\');
                clean.push(other);
                rest = letters.as_str();
            }
            None => {
                clean.push('\\');
                rest = "";
            }
        }
    }
    clean.push_str(rest);
    clean
}

fn is_unsafe(c: char) -> bool {
    c.is_control()
        // Changes of direction, which can make a text look like another one.
        || matches!(c, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        // Take no space, so names that differ would look the same.
        || matches!(c, '\u{200b}' | '\u{2028}' | '\u{2029}' | '\u{2060}' | '\u{feff}')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(json: &str) -> String {
        serde_json::from_str(&clean(json)).unwrap()
    }

    #[test]
    fn nothing_gives_commands_to_the_terminal() {
        for nasty in [
            "a\u{1b}[2Jb",
            "a\u{9b}2Jb",
            "a\nb\tc\r",
            "a\u{202e}b",
            "a\u{0}\u{7}b",
            "\u{7f}",
        ] {
            let json = serde_json::to_string(nasty).unwrap();
            let read = text(&json);
            assert!(!read.chars().any(is_unsafe), "{nasty:?} became {read:?}");
        }
        assert_eq!(text(r#""a\u001b[31mb""#), "a [31mb");
        assert_eq!(text(r#""a\u009Bb""#), "a b");
    }

    #[test]
    fn everything_else_stays() {
        for fine in [
            "",
            "C:\\Program Files\\new\\u001b",
            "say \"hi\"",
            "größer 日本 🦀",
            "\\",
            "\\\\n",
        ] {
            assert_eq!(text(&serde_json::to_string(fine).unwrap()), fine);
        }
        assert_eq!(text(r#""\ud83e\udd80 \u00e9 \/""#), "🦀 é /");
        for broken in ["\"\\", "\\u", "\\u00", "\\u1é"] {
            clean(broken);
        }
    }
}
