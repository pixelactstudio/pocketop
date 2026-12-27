//! What is known about a crash, and the report that is made of it.

use std::panic::PanicHookInfo;

use pocketop_core::protocol::Crash;
use serde_json::{Value, json};

use crate::scrub::scrub;

/// More than any stack that has not run into itself.
const MOST_FRAMES: usize = 64;

/// Call it in a hook, on the thread that panics. The message can still hold private things.
pub fn crash_of(info: &PanicHookInfo<'_>) -> Crash {
    let location = info.location();
    let (frames, image) = system::stack();
    Crash {
        message: info.payload_as_str().unwrap_or("unknown").to_owned(),
        file: location.map(|at| at.file().to_owned()).unwrap_or_default(),
        line: location.map_or(0, |at| at.line()),
        frames,
        image,
    }
}

/// The service was gone without a word, so all that is known is known at its next start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unclean {
    /// Such as by the system, because there was no memory left.
    Service,
    /// Together with the machine, such as by a power cut.
    Machine,
}

/// The properties of the event `$exception` that say what went wrong.
pub fn exception(crash: &Crash, host_name: &str) -> Value {
    let file = place(&crash.file);
    let is_ours = file.starts_with("crates/");
    let hex = |text: &&String| is_address(text);
    let image = crash.image.as_ref().filter(|image| {
        let is_id = |c: char| c.is_ascii_hexdigit() || c == '-';
        (1..=60).contains(&image.debug_id.len())
            && image.debug_id.chars().all(is_id)
            && is_address(&image.address)
            && is_address(&image.wanted)
    });
    let mut properties = json!({
        "$exception_level": "fatal",
        "$exception_panic_file": file,
        "$exception_panic_line": crash.line,
    });
    let frames: Vec<Value> = match image {
        // The outermost first, as PostHog wants it. It finds the names with the debug symbols.
        Some(image) => {
            properties["$debug_images"] = json!([{
                "type": "elf",
                "debug_id": image.debug_id,
                "image_addr": image.address,
                "image_vmaddr": image.wanted,
                "image_size": image.size,
                "arch": if cfg!(target_arch = "aarch64") { "arm64" } else { std::env::consts::ARCH },
            }]);
            let frames = crash.frames.iter().filter(hex).take(MOST_FRAMES);
            let frame = |address: &String| {
                json!({
                    "platform": "native", "lang": "rust", "in_app": true, "synthetic": false,
                    "client_resolved": false,
                    "instruction_addr": address, "image_addr": image.address,
                })
            };
            let mut frames: Vec<Value> = frames.map(frame).collect();
            frames.reverse();
            frames
        }
        None => vec![json!({
            "platform": "native", "lang": "rust", "in_app": is_ours, "synthetic": false,
            "client_resolved": true, "function": "panic", "filename": file, "lineno": crash.line,
        })],
    };
    properties["$exception_list"] = json!([{
        "type": "Panic",
        "value": scrub(&crash.message, host_name),
        "mechanism": { "type": "panic", "handled": false, "synthetic": false },
        "stacktrace": { "type": "raw", "frames": frames },
    }]);
    properties
}

impl Unclean {
    pub fn exception(self) -> Value {
        let (name, text) = match self {
            Self::Service => ("ServiceKilled", "The service did not stop cleanly"),
            Self::Machine => ("MachineStopped", "The machine did not stop cleanly"),
        };
        json!({
            "$exception_level": "error",
            "$exception_fingerprint": name,
            "$exception_list": [{
                "type": name,
                "value": text,
                "mechanism": { "type": "generic", "handled": true, "synthetic": true },
            }],
        })
    }
}

fn is_address(text: &str) -> bool {
    let digits = text.strip_prefix("0x").unwrap_or_default();
    (1..=16).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A path in the source, without the folders of whoever built it. It comes from any local program,
/// so only what looks like one gets through.
fn place(file: &str) -> String {
    let file = file.replace('\\', "/");
    // `/home/me/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/ureq-3.6.0/src/lib.rs`
    let inner = match file.split_once("/registry/src/") {
        Some((_, rest)) => rest.split_once('/').map_or(rest, |(_, rest)| rest),
        // `/rustc/<hash>/library/core/src/option.rs`
        None => match file.find("/library/") {
            Some(at) if file.starts_with("/rustc/") => &file[at + 1..],
            _ if file.starts_with("crates/") => &file,
            _ => file.rsplit('/').next().unwrap_or_default(),
        },
    };
    let is_plain = |c: &char| c.is_ascii_alphanumeric() || "/._-+".contains(*c);
    inner.chars().filter(is_plain).take(120).collect()
}

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod system {
    use pocketop_core::protocol::CrashImage;

    use super::MOST_FRAMES;

    /// Addresses in this program, the innermost first, and what they belong to. Nothing without an
    /// ID, because then nobody can find the symbols.
    pub fn stack() -> (Vec<String>, Option<CrashImage>) {
        let Some(image) = image() else {
            return Default::default();
        };
        let start = image.start;
        let own = start..start + image.size as usize;
        let mut frames = Vec::new();
        backtrace::trace(|frame| {
            let address = frame.ip() as usize;
            if own.contains(&address) {
                frames.push(format!("{address:#x}"));
            }
            frames.len() < MOST_FRAMES
        });
        let image = CrashImage {
            debug_id: image.id,
            address: format!("{start:#x}"),
            wanted: format!("{:#x}", image.wanted),
            size: image.size,
        };
        (frames, Some(image))
    }

    struct Image {
        id: String,
        start: usize,
        wanted: usize,
        size: u64,
    }

    /// PostHog reads the first 16 bytes of a build ID as a GUID, whose first three parts are turned
    /// around.
    fn guid(id: &[u8]) -> Option<String> {
        let id: [u8; 16] = id.get(..16)?.try_into().ok()?;
        let [a, b, c, d, e, f, g, h, ..] = id;
        let mut text = String::new();
        for (at, byte) in [d, c, b, a, f, e, h, g]
            .into_iter()
            .chain(id[8..].iter().copied())
            .enumerate()
        {
            if [4, 6, 8, 10].contains(&at) {
                text.push('-');
            }
            text.push_str(&format!("{byte:02x}"));
        }
        Some(text)
    }

    fn image() -> Option<Image> {
        use std::ffi::{c_int, c_void};

        /// The program itself always comes first, so one look is enough.
        unsafe extern "C" fn look(
            info: *mut libc::dl_phdr_info,
            _: libc::size_t,
            found: *mut c_void,
        ) -> c_int {
            // SAFETY: the system passes a valid description, whose segments are loaded and stay so.
            // `found` is the value that `image` waits for.
            unsafe {
                let info = &*info;
                let headers = std::slice::from_raw_parts(info.dlpi_phdr, info.dlpi_phnum.into());
                *found.cast::<Option<Image>>() = read(info.dlpi_addr as usize, headers);
            }
            1
        }

        let mut found = None;
        // SAFETY: `look` fits, and does not keep the pointer.
        unsafe { libc::dl_iterate_phdr(Some(look), (&raw mut found).cast()) };
        found
    }

    /// # Safety
    ///
    /// The segments must be loaded, moved by `moved`.
    unsafe fn read(moved: usize, headers: &[libc::Elf64_Phdr]) -> Option<Image> {
        let loaded = || {
            headers
                .iter()
                .filter(|header| header.p_type == libc::PT_LOAD)
        };
        let wanted = loaded().map(|header| header.p_vaddr).min()? as usize;
        let end = loaded()
            .map(|header| header.p_vaddr + header.p_memsz)
            .max()? as usize;
        let id = headers
            .iter()
            .filter(|header| header.p_type == libc::PT_NOTE)
            .find_map(|header| {
                // SAFETY: the caller says that this is loaded.
                let notes = unsafe {
                    let start = (moved + header.p_vaddr as usize) as *const u8;
                    std::slice::from_raw_parts(start, header.p_memsz as usize)
                };
                guid(build_id(notes)?)
            })?;
        Some(Image {
            id,
            start: moved + wanted,
            wanted,
            size: (end - wanted) as u64,
        })
    }

    /// Notes are lengths of name and content, a type, and then both, each filled up to four bytes.
    fn build_id(mut notes: &[u8]) -> Option<&[u8]> {
        const GNU_BUILD_ID: usize = 3;
        loop {
            let number = |at: usize| {
                let bytes = notes.get(at..at + 4)?.try_into().ok()?;
                Some(u32::from_ne_bytes(bytes) as usize)
            };
            let (name, content, kind) = (number(0)?, number(4)?, number(8)?);
            let start = 12 + name.next_multiple_of(4);
            if kind == GNU_BUILD_ID && notes.get(12..16) == Some(b"GNU\0") {
                return notes.get(start..start + content);
            }
            notes = notes.get(start + content.next_multiple_of(4)..)?;
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn the_stack_belongs_to_this_program() {
            let (frames, image) = super::stack();
            let image = image.expect("the linker leaves an ID");
            assert_eq!(image.debug_id.len(), 36, "{}", image.debug_id);
            assert!(frames.len() > 3, "{frames:?}");
            assert_eq!(
                super::guid(&(0..20).collect::<Vec<_>>()).unwrap(),
                "03020100-0504-0706-0809-0a0b0c0d0e0f"
            );
        }
    }
}

/// PostHog cannot find names for Windows, so there the place of the panic has to be enough.
///
/// shortcut: macOS sends no more either. Read `LC_UUID` when that is too little.
#[cfg(not(all(target_os = "linux", target_pointer_width = "64")))]
mod system {
    use pocketop_core::protocol::CrashImage;

    pub fn stack() -> (Vec<String>, Option<CrashImage>) {
        Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_have_no_folders_of_people() {
        for (file, expected) in [
            ("crates/store/src/lib.rs", "crates/store/src/lib.rs"),
            (r"crates\store\src\lib.rs", "crates/store/src/lib.rs"),
            (
                "/home/ann/.cargo/registry/src/index.crates.io-1/ureq-3.6.0/src/lib.rs",
                "ureq-3.6.0/src/lib.rs",
            ),
            (
                "/rustc/abc/library/core/src/option.rs",
                "library/core/src/option.rs",
            ),
            ("/home/ann/pocketop/x.rs", "x.rs"),
            ("a b\n\"c", "abc"),
        ] {
            assert_eq!(place(file), expected);
        }
    }

    #[test]
    fn a_report_only_has_what_it_should() {
        let mut crash = Crash {
            message: "cannot read /home/ann/x".into(),
            file: "crates/tui/src/app.rs".into(),
            line: 7,
            frames: vec!["0x10".into(), "0x20".into(), "rm -rf".into()],
            image: None,
        };
        let report = exception(&crash, "forge");
        let list = &report["$exception_list"][0];
        assert_eq!(list["value"], "cannot read <path>");
        assert_eq!(
            list["stacktrace"]["frames"][0]["filename"],
            "crates/tui/src/app.rs"
        );

        crash.image = Some(pocketop_core::protocol::CrashImage {
            debug_id: "03020100-0504-0706-0809-0a0b0c0d0e0f".into(),
            address: "0x0".into(),
            wanted: "0x0".into(),
            size: 100,
        });
        let report = exception(&crash, "forge");
        let frames = &report["$exception_list"][0]["stacktrace"]["frames"];
        let addresses: Vec<_> = frames
            .as_array()
            .unwrap()
            .iter()
            .map(|f| &f["instruction_addr"])
            .collect();
        assert_eq!(
            addresses,
            ["0x20", "0x10"],
            "the innermost last, and no other text"
        );
    }
}
