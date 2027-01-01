//! Programs that crashed on a Mac. The system writes a report for each one into a folder, some seconds
//! later. Those of the system itself are only for administrators to read.

use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

use crate::ProgramCrash;

/// Mostly well below one megabyte.
const LONGEST: u64 = 32 << 20;
/// A report that makes no sense can still be written. After this time it is left alone.
const WRITTEN_IN: Duration = Duration::from_secs(60);

/// The reports that were there at the last look. Nothing before the first one.
#[derive(Default)]
pub(crate) struct Crashes(Option<HashSet<PathBuf>>);

impl Crashes {
    /// Those since the last call. The first one only looks what is there already.
    pub(crate) fn take(&mut self) -> Vec<ProgramCrash> {
        let own = std::env::home_dir().map(|home| home.join("Library/Logs/DiagnosticReports"));
        let all = PathBuf::from("/Library/Logs/DiagnosticReports");
        self.look(&[Some(all), own].into_iter().flatten().collect::<Vec<_>>())
    }

    fn look(&mut self, folders: &[PathBuf]) -> Vec<ProgramCrash> {
        let files = folders
            .iter()
            .filter_map(|folder| fs::read_dir(folder).ok());
        let mut files: HashSet<_> = files
            .flatten()
            .filter_map(|file| Some(file.ok()?.path()))
            .filter(|path| path.extension().is_some_and(|extension| extension == "ips"))
            .collect();
        let mut crashes = Vec::new();
        if let Some(known) = &self.0 {
            files.retain(|path| {
                if known.contains(path) {
                    return true;
                }
                match read(path) {
                    Some(text) => {
                        crashes.extend(crash(&text));
                        true
                    }
                    // Look at it again the next time.
                    None => is_old(path),
                }
            });
        }
        self.0 = Some(files);
        crashes
    }
}

/// Nothing while it is not complete.
fn read(path: &Path) -> Option<String> {
    let mut text = String::new();
    let file = fs::File::open(path).ok()?;
    file.take(LONGEST).read_to_string(&mut text).ok()?;
    text.trim_end().ends_with('}').then_some(text)
}

fn is_old(path: &Path) -> bool {
    let changed = fs::metadata(path).and_then(|file| file.modified());
    changed.is_ok_and(|time| time.elapsed().is_ok_and(|age| age > WRITTEN_IN))
}

/// The first line of a report. Other kinds are about memory, energy or a program that hung.
#[derive(Deserialize)]
struct Head {
    bug_type: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    proc_name: String,
    pid: u32,
    capture_time: String,
    exception: Option<Exception>,
}

#[derive(Deserialize)]
struct Exception {
    signal: Option<String>,
}

fn crash(text: &str) -> Option<ProgramCrash> {
    const CRASH: &str = "309";

    let (head, report) = text.split_once('\n')?;
    let head: Head = serde_json::from_str(head).ok()?;
    if head.bug_type != CRASH {
        return None;
    }
    let report: Report = serde_json::from_str(report).ok()?;
    let signal = report.exception.and_then(|exception| exception.signal);
    let reason = match signal.as_deref() {
        // Such as for a signature that is not valid.
        Some("SIGKILL") => "the system ended it for what it did (SIGKILL)",
        signal => signal
            .and_then(crate::crash_reasons::reason_by_name)
            .unwrap_or("it did not handle an error"),
    };
    Some(ProgramCrash {
        name: report.proc_name.as_str().into(),
        service: None,
        container: None,
        pid: report.pid,
        time: time(&report.capture_time)?,
        count: 1,
        reason: Some(reason),
    })
}

/// Unix milliseconds of `2027-01-01 13:04:31.9369 +0000`, as the system writes it in its reports.
pub(crate) fn time(text: &str) -> Option<i64> {
    let number = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hours, minutes, seconds) = (number(11..13)?, number(14..16)?, number(17..19)?);
    let rest = text.get(19..)?;
    let zone = rest.rfind(['+', '-'])?;
    let (fraction, zone) = rest.split_at(zone);
    let fraction = format!("{:0<3}", fraction.trim().trim_start_matches('.'));
    let milliseconds: i64 = fraction.get(..3)?.parse().ok()?;
    let ahead: i64 = zone.parse().ok()?;
    let ahead = ahead / 100 * 60 + ahead % 100;
    if !(1..=12).contains(&month) {
        return None;
    }
    // Years start in March here, so that the leap day is the last one.
    let year = if month <= 2 { year - 1 } else { year };
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = 365 * year + year / 4 - year / 100 + year / 400 + day_of_year - 719_468;
    let minutes = (days * 24 + hours) * 60 + minutes - ahead;
    Some((minutes * 60 + seconds) * 1000 + milliseconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(signal: &str) -> String {
        format!(
            "{{\"app_name\":\"app\",\"bug_type\":\"309\",\"name\":\"app\"}}\n{{\n  \"pid\" : 1772,\n  \
             \"captureTime\" : \"2027-01-01 14:04:31.9284 +0100\",\n  \"procName\" : \"app\",\n  \
             \"exception\" : {{\"codes\":\"0x1\",\"type\":\"EXC\",\"signal\":\"{signal}\"}},\n  \
             \"threads\" : []\n}}\n"
        )
    }

    #[test]
    fn a_report_says_what_crashed_and_why() {
        let found = crash(&report("SIGSEGV")).unwrap();
        assert_eq!((&*found.name, found.pid), ("app", 1772));
        assert_eq!(found.time, 1_798_808_671_928);
        assert!(found.reason.unwrap().contains("not its own"));
        let found = crash(&report("SIGKILL")).unwrap();
        assert!(found.reason.unwrap().contains("system ended it"));
        assert_eq!(crash(&report("SIGSEGV").replace("309", "288")), None);
        assert_eq!(crash(""), None);

        assert_eq!(time("1970-01-01 00:00:01+0000"), Some(1000));
        assert_eq!(time("1970-01-01 00:00:00.5 -0130"), Some(5_400_500));
        for text in [
            "",
            "now",
            "1970-01-01 00:00:00",
            "1970-00-01 00:00:00 +0000",
        ] {
            assert_eq!(time(text), None, "{text}");
        }
    }

    #[test]
    fn only_new_reports_count_and_only_when_they_are_complete() {
        let folder = std::env::temp_dir().join(format!("pocketop-crashes-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let folders = [folder.clone(), folder.join("missing")];
        let whole = report("SIGABRT");
        fs::write(folder.join("old.ips"), &whole).unwrap();
        let mut crashes = Crashes::default();
        assert!(crashes.look(&folders).is_empty());

        fs::write(folder.join("new.ips"), &whole[..whole.len() / 2]).unwrap();
        fs::write(folder.join("new.diag"), &whole).unwrap();
        assert!(crashes.look(&folders).is_empty());
        fs::write(folder.join("new.ips"), &whole).unwrap();
        assert_eq!(crashes.look(&folders).len(), 1);
        assert!(crashes.look(&folders).is_empty());
        fs::remove_dir_all(&folder).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "crashes a program, and the report about it takes some seconds"]
    fn sees_a_program_that_crashes() {
        let mut crashes = Crashes::default();
        crashes.take();
        let mut child = std::process::Command::new("/bin/sh")
            .args(["-c", "kill -ABRT $$"])
            .spawn()
            .unwrap();
        child.wait().unwrap();
        for _ in 0..120 {
            if let Some(found) = crashes.take().iter().find(|found| found.pid == child.id()) {
                println!("{found:?}");
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        panic!("no report about it");
    }
}
