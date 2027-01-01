//! Programs that crashed on Windows. Its error reporting writes each one into the event log, also when
//! nobody asked at that moment.

#[cfg(windows)]
use windows::Win32::{
    Foundation::{ERROR_NO_MORE_ITEMS, ERROR_TIMEOUT},
    System::EventLog::{EVT_HANDLE, EvtNext, EvtSubscribe, EvtSubscribeToFutureEvents},
    System::Threading::CreateEventW,
};
#[cfg(windows)]
use windows::core::{Owned, w};

use crate::ProgramCrash;
#[cfg(windows)]
use crate::logs::event_log::{Event, Handle, fields, system_values, texts, user_values};

/// What the events have in common: their number says the kind.
const CRASH: u16 = 1000;
const HANG: u16 = 1002;

/// The events since the last look, which Windows keeps for this program.
#[cfg(windows)]
#[derive(Default)]
pub(crate) struct Crashes(Option<Events>);

#[cfg(windows)]
struct Events {
    /// Dropped before the signal that it uses.
    events: Handle,
    _signal: Owned<windows::Win32::Foundation::HANDLE>,
    system: Handle,
    user: Handle,
}

#[cfg(windows)]
impl Crashes {
    /// Those since the last call. The first one only begins to listen.
    pub(crate) fn take(&mut self) -> Vec<ProgramCrash> {
        let Some(events) = &self.0 else {
            self.0 = Events::open().ok();
            return Vec::new();
        };
        let (crashes, is_open) = events.take();
        if !is_open {
            self.0 = None;
        }
        crashes
    }
}

#[cfg(windows)]
impl Events {
    fn open() -> windows::core::Result<Self> {
        let filter = w!(
            "*[System[(Provider[@Name='Application Error'] and EventID=1000) or \
             (Provider[@Name='Application Hang'] and EventID=1002)]]"
        );
        // SAFETY: nothing else owns the new handles, and the signal is closed after the events.
        unsafe {
            // Nobody waits for it, but Windows wants one.
            let signal = Owned::new(CreateEventW(None, true, false, None)?);
            let from = EvtSubscribeToFutureEvents.0;
            let channel = w!("Application");
            let events = EvtSubscribe(None, Some(*signal), channel, filter, None, None, None, from);
            Ok(Self {
                events: Handle(events?),
                _signal: signal,
                system: system_values()?,
                user: user_values()?,
            })
        }
    }

    /// False when the events have to be opened again, such as after the event log was restarted.
    fn take(&self) -> (Vec<ProgramCrash>, bool) {
        let mut crashes = Vec::new();
        loop {
            let mut batch = [0_isize; 32];
            let mut count = 0;
            // SAFETY: the handle is open and the pointers are valid for the whole call.
            match unsafe { EvtNext(self.events.0, &mut batch, 0, 0, &mut count) } {
                Ok(()) => {}
                Err(error) => {
                    let is_done = [ERROR_NO_MORE_ITEMS, ERROR_TIMEOUT]
                        .iter()
                        .any(|code| error.code() == code.to_hresult());
                    return (crashes, is_done);
                }
            }
            let batch = batch[..count as usize].iter();
            // All of them first, so that every handle gets closed.
            let batch: Vec<_> = batch.map(|event| Handle(EVT_HANDLE(*event))).collect();
            crashes.extend(batch.into_iter().filter_map(|handle| {
                let event = Event {
                    handle,
                    context: &self.system,
                };
                let about = fields(&event)?;
                crash(about.id, about.time, &texts(&event, &self.user))
            }));
        }
    }
}

/// From the values that the event has beside its text. Numbers are in hexadecimal.
fn crash(id: u16, time: i64, values: &[String]) -> Option<ProgramCrash> {
    let (reason, pid) = match id {
        CRASH => (reason(number(values.get(6)?)?), values.get(8)?),
        HANG => ("it stopped answering and was closed", values.get(2)?),
        _ => return None,
    };
    let name = values.first().filter(|name| !name.is_empty())?;
    Some(ProgramCrash {
        name: name.as_str().into(),
        service: None,
        container: None,
        pid: number(pid)?,
        time,
        count: 1,
        reason: Some(reason),
    })
}

fn number(text: &str) -> Option<u32> {
    let text = text.trim();
    u32::from_str_radix(text.strip_prefix("0x").unwrap_or(text), 16).ok()
}

/// What the program did, by the code that Windows or the program itself ended it with.
fn reason(code: u32) -> &'static str {
    match code {
        0xC000_0005 => "it used memory that is not its own (0xC0000005)",
        0xC000_0006 => "it could not read its own file or memory from a disk (0xC0000006)",
        0xC000_0017 => "it got no more memory (0xC0000017)",
        0xC000_001D => "it ran an invalid instruction (0xC000001D)",
        0xC000_0094 => "it divided by zero (0xC0000094)",
        0xC000_00FD => "it called itself too many times (0xC00000FD)",
        0xC000_0374 => "it damaged its own memory (0xC0000374)",
        0xC000_0409 => "it gave up after an error (0xC0000409)",
        0xC000_0135 | 0xC06D_007E => "a part of it is missing",
        0x8000_0003 => "it stopped at a trap, often after an error (0x80000003)",
        // What .NET ends itself with when something is so wrong that it cannot go on.
        0x8013_1623 => "it gave up after an error (.NET, 0x80131623)",
        0xE043_4352 => "it did not handle an error (.NET, 0xE0434352)",
        0xE06D_7363 => "it did not handle an error (C++, 0xE06D7363)",
        _ => "it did not handle an error",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(text: &str) -> Vec<String> {
        text.split('|').map(str::to_owned).collect()
    }

    #[test]
    fn an_event_says_what_crashed_and_why() {
        let crashed = values(
            "game.exe|1.0.0.0|6712ab34|ntdll.dll|10.0.26100.1|11223344|c0000005|00021a3f|\
             0x1f3c|0x1db5c1|C:\\game.exe",
        );
        let found = crash(CRASH, 7, &crashed).unwrap();
        assert_eq!((&*found.name, found.pid, found.time), ("game.exe", 7996, 7));
        assert!(found.reason.unwrap().contains("not its own"));
        // Before Windows 11, the number had no `0x`.
        let mut older = crashed.clone();
        older[8] = "1f3c".into();
        assert_eq!(crash(CRASH, 7, &older), Some(found));

        let hung = values("winword.exe|16.0|2a4|1db5|15|C:\\winword.exe");
        let found = crash(HANG, 8, &hung).unwrap();
        assert_eq!(found.pid, 676);
        assert!(found.reason.unwrap().contains("stopped answering"));

        assert_eq!(crash(CRASH, 7, &hung), None, "values are missing");
        assert_eq!(crash(1001, 7, &crashed), None);
    }

    /// Only tells something about Windows, where the program above would be reported.
    #[cfg(windows)]
    #[test]
    #[ignore = "crashes a program, which takes the error reporting of Windows some seconds"]
    fn sees_a_program_that_crashes() {
        use std::time::{Duration, Instant};

        let mut crashes = Crashes::default();
        assert!(crashes.take().is_empty());
        let mut child = std::process::Command::new("powershell")
            .args([
                "-NoProfile",
                "-Command",
                "[Environment]::FailFast('a test of Pocketop')",
            ])
            .spawn()
            .unwrap();
        child.wait().unwrap();
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            if let Some(found) = crashes.take().iter().find(|found| found.pid == child.id()) {
                println!("{found:?}");
                assert_eq!(&*found.name, "powershell.exe");
                break;
            }
            assert!(Instant::now() < deadline, "no event about it");
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}
