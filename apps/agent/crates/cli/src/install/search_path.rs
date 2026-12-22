//! Changes one entry of a Windows search path and nothing else. The text stays UTF-16, because
//! it belongs to the user and does not have to be valid Unicode.

const SEPARATOR: u16 = b';' as u16;

fn is(entry: &[u16], directory: &str) -> bool {
    let entry = String::from_utf16_lossy(entry);
    let entry = entry.trim_matches('"').trim_end_matches('\\');
    entry.eq_ignore_ascii_case(directory)
}

/// Nothing when it is already there.
pub fn with(path: &[u16], directory: &str) -> Option<Vec<u16>> {
    if path
        .split(|unit| *unit == SEPARATOR)
        .any(|entry| is(entry, directory))
    {
        return None;
    }
    let mut path = path.to_vec();
    if path.last().is_some_and(|last| *last != SEPARATOR) {
        path.push(SEPARATOR);
    }
    path.extend(directory.encode_utf16());
    Some(path)
}

/// Nothing when it is not there.
pub fn without(path: &[u16], directory: &str) -> Option<Vec<u16>> {
    let entries = path.split(|unit| *unit == SEPARATOR);
    let kept: Vec<&[u16]> = entries
        .clone()
        .filter(|entry| !is(entry, directory))
        .collect();
    (kept.len() < entries.count()).then(|| kept.join(&SEPARATOR))
}

#[cfg(test)]
mod tests {
    use super::*;

    const OURS: &str = r"C:\Program Files\pocketop";

    fn change(change: impl Fn(&[u16], &str) -> Option<Vec<u16>>, path: &str) -> Option<String> {
        let path: Vec<u16> = path.encode_utf16().collect();
        change(&path, OURS).map(|path| String::from_utf16(&path).unwrap())
    }

    #[test]
    fn only_our_entry_changes() {
        let before = r#"%SystemRoot%\system32;;"C:\with;semicolon";C:\Ünïcode\"#;
        let after = change(with, before).unwrap();
        assert_eq!(after, format!("{before};{OURS}"));
        assert_eq!(change(with, &after), None, "it is there already");
        assert_eq!(change(without, &after).as_deref(), Some(before));
        assert_eq!(change(without, before), None);

        assert_eq!(
            change(with, r"C:\a;").as_deref(),
            Some(r"C:\a;C:\Program Files\pocketop")
        );
        assert_eq!(change(with, r"C:\a;c:\program files\POCKETOP\"), None);
        assert_eq!(
            change(without, &format!(r"{OURS}\;{OURS}2;C:\b")).as_deref(),
            Some(r"C:\Program Files\pocketop2;C:\b")
        );
    }
}
