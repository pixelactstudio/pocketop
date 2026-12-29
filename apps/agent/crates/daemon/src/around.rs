//! What happened around a moment in the past, from what the history has. `pocketop why --at` puts
//! it into words. It puts facts next to each other in time, and does not say that one caused
//! another.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use pocketop_alerts::clock;
use pocketop_core::{
    Change, Event, EventKind, LeftOut, Often, ProgramChange, Severity, TimeRange, WhyAt,
};
use pocketop_store::{Error, Gap, Lived, Store};

use crate::why;

const SECOND: i64 = 1000;
const MINUTE: i64 = 60 * SECOND;
/// Before and after the moment. Together as long as what `why` calls now, so that the load can be
/// compared in the same way, and a time that somebody remembers can be a few minutes off.
const AROUND: i64 = why::RECENT / 2;
const WEEK: i64 = 7 * 24 * 60 * MINUTE;
/// A program that ran this often in the week before is not worth a line.
const OFTEN: u32 = 20;
/// With single processes of less than this from before, it is not known what is usual.
const ENOUGH: i64 = 24 * 60 * MINUTE;
/// Starts this close to each other are one line.
const TOGETHER: i64 = 10 * SECOND;
/// A new process of a program this soon after the one before is told in one line with it.
const AGAIN: i64 = MINUTE;
/// What starts this soon after the machine came up belongs to that.
const BOOT: i64 = 2 * MINUTE;
/// The first process of the system. When it is new, the machine has just come up.
const FIRST: u32 = if cfg!(windows) { 4 } else { 1 };
/// The lines of an answer, so that it stays small however busy the machine was.
const MOST_PROGRAMS: usize = 15;
const MOST_EVENTS: usize = 100;
const MOST_OFTEN: usize = 5;
const NAMES: usize = 3;
/// A new container is named by what runs in it, which takes more than a few names.
const NAMES_OF_NEW: usize = 8;
/// What is read for one question, so that it cannot take any amount of memory.
/// shortcut: more in ten minutes are left out without a word; say so if a machine ever gets there.
const MOST_PROCESSES: usize = 100_000;

/// The inner error is what to tell the user.
pub(crate) fn explain(store: &Store, time: i64, now: i64) -> Result<Result<WhyAt, String>, Error> {
    if time > now {
        return Ok(Err("That time is in the future.".into()));
    }
    let Some(oldest) = store.oldest()? else {
        return Ok(Err("Nothing is recorded yet.".into()));
    };
    let to = (time.max(0) + AROUND).min(now);
    let range = TimeRange {
        from: to - 2 * AROUND,
        to,
    };
    if to <= oldest || time < oldest - AROUND {
        let oldest = clock(oldest, now);
        return Ok(Err(format!(
            "Nothing was recorded then. The history begins at {oldest}."
        )));
    }
    let processes_since = store.processes_since()?.filter(|since| *since < to);
    let (lived, before) = match processes_since {
        Some(_) => {
            let week = TimeRange {
                from: range.from - WEEK,
                to: range.from,
            };
            (store.lived(range, MOST_PROCESSES)?, store.starts(week)?)
        }
        None => Default::default(),
    };
    let knows_usual = processes_since.is_some_and(|since| range.from - since >= ENOUGH);
    let gaps = store.gaps(range)?;

    let kinds = [
        EventKind::Agent,
        EventKind::Container,
        EventKind::AlertFiring,
        EventKind::Action,
        EventKind::Crash,
        EventKind::OutOfMemory,
    ];
    let mut events = store.events(range, &kinds, 1000)?;
    // Apart, because there can be so many of these that the others would not fit.
    let services = store.events(range, &[EventKind::Service], 1000)?;
    events.extend(services.into_iter().filter(is_news));
    // The most severe, and of those the ones closest to the moment.
    events.sort_by_key(|event| (Reverse(event.severity), event.time.abs_diff(time)));
    let more_events = events.len().saturating_sub(MOST_EVENTS) as u32;
    events.truncate(MOST_EVENTS);
    events.sort_by_key(|event| event.time);
    // The agent says how a gap ended when it starts again, which can be much later.
    if let Some(gap) = gaps.last().filter(|gap| gap.range.to >= to) {
        let later = TimeRange {
            from: to + 1,
            to: now,
        };
        let later = store.events(later, &[EventKind::Agent], 1000)?;
        // All that the agent recorded at its next start. They are about this gap if nothing at
        // all was recorded until then.
        if let Some(first) = later.last().map(|event| event.time) {
            let off = store.gaps(TimeRange {
                from: gap.range.from,
                to: first,
            })?;
            if off
                .first()
                .is_some_and(|off| off.range.to >= first - MINUTE)
            {
                let then = later.into_iter().rev().filter(|event| event.time == first);
                events.extend(then);
            }
        }
    }

    let (programs, mut left_out) = changes(range, time, &lived, &before, knows_usual, &gaps);
    left_out.events = more_events;
    Ok(Ok(WhyAt {
        range,
        processes_since,
        gaps: gaps.iter().map(|gap| gap.range).collect(),
        events,
        programs,
        left_out,
        why: why::explain(store, to)?,
    }))
}

/// Services start and stop all the time. Which ones did is in the processes.
fn is_news(service: &Event) -> bool {
    service.severity >= Severity::Warning || service.message.ends_with(" was restarted")
}

/// Text without its numbers, so that lines that only differ in those count as the same.
pub fn alike(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for word in text.split_inclusive(|c: char| !c.is_ascii_alphanumeric()) {
        let end = word.trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
        let has_digit = end.bytes().any(|byte| byte.is_ascii_digit());
        // Such as the ID of a container.
        let is_id = end.len() >= 8 && has_digit && end.bytes().all(|byte| byte.is_ascii_hexdigit());
        if is_id {
            result.push('#');
        } else {
            let mut last = false;
            for c in end.chars() {
                if !c.is_ascii_digit() {
                    result.push(c);
                } else if !last {
                    result.push('#');
                }
                last = c.is_ascii_digit();
            }
        }
        result.push_str(&word[end.len()..]);
    }
    result
}

/// Which processes belong to one line.
type Group = (String, String);

fn group(process: &Lived) -> Group {
    match (&process.container, &process.service) {
        (Some(container), _) => (container.clone(), String::new()),
        (None, Some(service)) => (String::new(), alike(service)),
        (None, None) => (String::new(), alike(&process.name)),
    }
}

/// Threads of the kernel come and go by themselves, and say little about what happened.
fn is_of_the_kernel(process: &Lived) -> bool {
    cfg!(target_os = "linux") && (process.pid == 2 || process.parent == Some(2))
}

struct Line<'a> {
    change: ProgramChange,
    processes: Vec<&'a Lived>,
}

/// The lines about programs, and what is not in them.
fn changes(
    range: TimeRange,
    moment: i64,
    lived: &[Lived],
    before: &HashMap<(String, String), u32>,
    knows_usual: bool,
    gaps: &[Gap],
) -> (Vec<ProgramChange>, LeftOut) {
    let mut runs = HashMap::<&str, u32>::new();
    let mut containers = HashSet::new();
    for ((name, container), count) in before {
        *runs.entry(name).or_default() += count;
        containers.insert(container.as_str());
    }
    let is_rare = |process: &Lived| runs.get(process.name.as_str()).copied().unwrap_or(0) < OFTEN;
    let is_new = |process: &Lived| {
        let container = process.container.as_deref();
        knows_usual && container.is_some_and(|container| !containers.contains(container))
    };
    let inside = |time: i64| time >= range.from && time < range.to;
    // Whoever ran until nothing was recorded any more, ended at some later time or not at all.
    let is_lost = |process: &Lived, ended: i64| {
        !process.exact
            && gaps
                .iter()
                .any(|gap| gap.scanned > 0 && ended >= gap.scanned && ended <= gap.range.from)
    };

    let own: Vec<&Lived> = lived.iter().filter(|one| !is_of_the_kernel(one)).collect();
    let boot = own
        .iter()
        .find(|one| one.pid == FIRST && inside(one.started) && one.container.is_none())
        .map(|one| one.started);
    let (booted, mut starts): (Vec<&Lived>, Vec<&Lived>) = own
        .iter()
        .filter(|one| inside(one.started))
        .partition(|one| {
            boot.is_some_and(|boot| one.started >= boot - 5 * SECOND && one.started <= boot + BOOT)
        });
    let ends: Vec<(&Lived, i64)> = own
        .iter()
        .filter_map(|one| Some((*one, one.ended?)))
        .filter(|(one, ended)| inside(*ended) && !is_lost(one, *ended))
        .collect();

    let mut lines = Vec::new();
    let mut left_out = LeftOut::default();
    let mut often = BTreeMap::<&str, u32>::new();
    if let Some(boot) = boot {
        lines.push(Line {
            change: ProgramChange {
                time: boot,
                change: Change::Booted,
                names: Vec::new(),
                count: booted.len() as u32,
                service: None,
                container: None,
                new_container: false,
                before: None,
            },
            processes: booted,
        });
    }

    // Ends that are told with the start of the next one.
    let mut told = HashSet::new();
    let mut told_new = HashSet::new();
    let mut ran_out = HashMap::<(&str, Group), BTreeSet<(i64, u32, i64)>>::new();
    for (one, ended) in &ends {
        let program = (one.name.as_str(), group(one));
        let of_it = ran_out.entry(program).or_default();
        of_it.insert((*ended, one.pid, one.started));
    }
    let mut starts: Vec<(Group, &Lived)> = starts.drain(..).map(|one| (group(one), one)).collect();
    starts.sort_by(|a, b| (&a.0, a.1.started, a.1.pid).cmp(&(&b.0, b.1.started, b.1.pid)));
    let clusters = starts.chunk_by(|a, b| a.0 == b.0 && b.1.started - a.1.started <= TOGETHER);
    for of_group in clusters {
        let key = &of_group[0].0;
        let cluster: Vec<&Lived> = of_group.iter().map(|(_, one)| *one).collect();
        // Only the first line of a new container says so, and is kept for that.
        let new_container = is_new(cluster[0]) && told_new.insert(&cluster[0].container);
        if !new_container && !cluster.iter().any(|one| is_rare(one)) {
            for one in &cluster {
                *often.entry(&one.name).or_default() += 1;
            }
            left_out.starts += cluster.len() as u32;
            continue;
        }
        let most_names = if new_container { NAMES_OF_NEW } else { NAMES };
        let started = cluster[0].started;
        let mut line = line(Change::Started, started, cluster.clone(), &runs, most_names);
        line.change.new_container = new_container;
        // Only for processes of one program. Among several, it is not clear which one is meant.
        let replaced: &[&Lived] = match line.change.names.len() {
            1 => &cluster,
            _ => &[],
        };
        for one in replaced.iter().filter(|one| is_rare(one)) {
            let Some(earlier) = ran_out.get_mut(&(one.name.as_str(), key.clone())) else {
                break;
            };
            let window = (one.started - AGAIN, 0, 0)..=(one.started + SECOND, u32::MAX, i64::MAX);
            let last = earlier
                .range(window)
                .rev()
                .find(|(_, pid, _)| *pid != one.pid);
            if let Some(found @ (ended, pid, started)) = last.copied() {
                earlier.remove(&found);
                told.insert((pid, started));
                line.change.before = line.change.before.max(Some(ended));
            }
        }
        lines.push(line);
    }

    let mut ends: Vec<(&Lived, i64)> = ends
        .into_iter()
        .filter(|(one, _)| !told.contains(&(one.pid, one.started)))
        .collect();
    ends.sort_by_cached_key(|(one, ended)| (group(one), *ended, one.pid));
    let clusters = ends.chunk_by(|a, b| group(a.0) == group(b.0) && b.1 - a.1 <= TOGETHER);
    for cluster in clusters {
        if !cluster.iter().any(|(one, _)| is_rare(one)) {
            left_out.ends += cluster.len() as u32;
            continue;
        }
        let change = match cluster.iter().all(|(one, _)| one.exact) {
            true => Change::Ended,
            false => Change::LastSeen,
        };
        let processes = cluster.iter().map(|(one, _)| *one).collect();
        lines.push(line(change, cluster[0].1, processes, &runs, NAMES));
    }

    // Those that say the most, then those closest to the moment.
    lines.sort_by_key(|line| {
        let change = &line.change;
        let is_telling =
            change.change == Change::Booted || change.before.is_some() || change.new_container;
        (!is_telling, change.time.abs_diff(moment), change.time)
    });
    for line in lines.drain(lines.len().min(MOST_PROGRAMS)..) {
        let count = line.processes.len() as u32;
        match line.change.change {
            Change::Started | Change::Booted => left_out.starts += count,
            Change::Ended | Change::LastSeen => left_out.ends += count,
        }
    }
    let mut often: Vec<_> = often
        .into_iter()
        .map(|(name, starts)| Often {
            name: name.to_owned(),
            starts,
        })
        .collect();
    often.sort_by_key(|often| std::cmp::Reverse(often.starts));
    often.truncate(MOST_OFTEN);
    left_out.often = often;
    let mut lines: Vec<ProgramChange> = lines.into_iter().map(|line| line.change).collect();
    lines.sort_by_key(|line| line.time);
    (lines, left_out)
}

fn line<'a>(
    change: Change,
    time: i64,
    processes: Vec<&'a Lived>,
    runs: &HashMap<&str, u32>,
    most_names: usize,
) -> Line<'a> {
    let mut by_rarity = processes.clone();
    by_rarity.sort_by_key(|one| {
        let runs = runs.get(one.name.as_str()).copied().unwrap_or(0);
        (runs >= OFTEN, one.started, one.pid)
    });
    let mut names: Vec<String> = Vec::new();
    for one in by_rarity {
        if names.len() < most_names && !names.contains(&one.name) {
            names.push(one.name.clone());
        }
    }
    let service = processes[0].service.clone();
    Line {
        change: ProgramChange {
            time,
            change,
            names,
            count: processes.len() as u32,
            service: service.filter(|name| {
                let same = |one: &&Lived| one.service.as_ref() == Some(name);
                processes.iter().all(same)
            }),
            container: processes[0].container.clone(),
            new_container: false,
            before: None,
        },
        processes,
    }
}

#[cfg(test)]
mod tests {
    use pocketop_core::{Sample, Scan};

    use super::*;

    const AT: i64 = 1_800_000_000_000;
    const RANGE: TimeRange = TimeRange {
        from: AT - AROUND,
        to: AT + AROUND,
    };

    /// Started long before, and still runs.
    fn process(pid: u32, name: &str) -> Lived {
        Lived {
            pid,
            name: name.into(),
            started: AT - WEEK,
            ..Lived::default()
        }
    }

    fn started(pid: u32, name: &str, after: i64) -> Lived {
        Lived {
            started: AT + after * SECOND,
            ..process(pid, name)
        }
    }

    fn last_seen(pid: u32, name: &str, after: i64) -> Lived {
        Lived {
            ended: Some(AT + after * SECOND),
            ..process(pid, name)
        }
    }

    fn of(service: &str, one: Lived) -> Lived {
        Lived {
            service: Some(service.into()),
            ..one
        }
    }

    fn inside(container: &str, one: Lived) -> Lived {
        Lived {
            container: Some(container.into()),
            ..one
        }
    }

    fn usual(programs: &[(&str, u32)]) -> HashMap<(String, String), u32> {
        let key = |(name, count): &(&str, u32)| (((*name).into(), String::new()), *count);
        programs.iter().map(key).collect()
    }

    fn says(lines: &[ProgramChange]) -> Vec<String> {
        lines
            .iter()
            .map(|line| {
                let after = (line.time - AT) / SECOND;
                let names = line.names.join(",");
                format!("{after} {:?} {names} x{}", line.change, line.count)
            })
            .collect()
    }

    #[test]
    fn a_new_container_and_a_replaced_program_are_told() {
        let mut lived = vec![
            of("display.service", last_seen(100, "xserver", -30)),
            of("display.service", started(200, "xserver", 12)),
            inside("abc", started(300, "init", 10)),
            inside("abc", started(301, "devd", 11)),
            inside("abc", started(302, "cc", 11)),
        ];
        // A compiler at work, in a scope of its own.
        lived.extend((0..500).map(|at| of("build", started(1000 + at, "cc", at.into()))));
        let before = usual(&[("cc", 9000), ("xserver", 3)]);
        let (lines, left_out) = changes(RANGE, AT, &lived, &before, true, &[]);
        assert_eq!(
            says(&lines),
            ["10 Started init,devd,cc x3", "12 Started xserver x1"]
        );
        // Later starts in the same container are not of a new one any more.
        lived.push(inside("abc", started(303, "cc", 120)));
        let (lines, _) = changes(RANGE, AT, &lived, &before, true, &[]);
        assert_eq!(lines.len(), 2);
        assert!(lines[0].new_container);
        assert_eq!(lines[1].before, Some(AT - 30 * SECOND));
        assert_eq!(lines[1].service.as_deref(), Some("display.service"));
        assert_eq!(left_out.starts, 300);
        assert_eq!(left_out.ends, 0);
        assert_eq!(left_out.often[0].name, "cc");
    }

    #[test]
    fn what_ran_until_nothing_was_recorded_has_no_end() {
        let gap = Gap {
            range: TimeRange {
                from: AT + 100 * SECOND,
                to: AT + 200 * SECOND,
            },
            scanned: AT + 90 * SECOND,
        };
        let exact = Lived {
            exact: true,
            ..last_seen(3, "daemon", 95)
        };
        let lived = [last_seen(1, "editor", 30), last_seen(2, "shell", 90), exact];
        let (lines, left_out) = changes(RANGE, AT, &lived, &HashMap::new(), true, &[gap]);
        assert_eq!(
            says(&lines),
            ["30 LastSeen editor x1", "95 Ended daemon x1"]
        );
        assert_eq!(left_out.ends, 0);
    }

    #[test]
    fn a_start_of_the_machine_is_one_line() {
        let mut lived = vec![started(FIRST, "init", 20)];
        lived.extend((100..300).map(|pid| started(pid, &format!("service{pid}"), 30)));
        let (lines, left_out) = changes(RANGE, AT, &lived, &HashMap::new(), true, &[]);
        assert_eq!(says(&lines), ["20 Booted  x201"]);
        assert_eq!(left_out.starts, 0);
    }

    #[test]
    fn only_so_many_lines_and_the_closest_first() {
        let lived: Vec<_> = (0..40)
            .map(|at| {
                started(
                    100 + at,
                    &format!("tool-{}", "a".repeat(at as usize + 1)),
                    i64::from(at) * 5,
                )
            })
            .collect();
        let (lines, left_out) = changes(RANGE, AT, &lived, &HashMap::new(), true, &[]);
        assert_eq!(lines.len(), MOST_PROGRAMS);
        assert_eq!(lines[0].time, AT);
        assert_eq!(left_out.starts, 25);
    }

    #[test]
    fn numbers_do_not_make_lines_differ() {
        assert_eq!(
            alike("Process 4242 (editor) of user 1000 dumped core."),
            alike("Process 3 (editor) of user 0 dumped core.")
        );
        assert_eq!(alike("dump@7-120.service"), "dump@#-#.service");
        assert_eq!(alike("container 0a1b2c3d4e5f"), "container #");
        assert_ne!(alike("disk full"), alike("disk fine"));
    }

    #[test]
    fn a_shutdown_that_was_not_clean_is_told_although_it_was_noticed_much_later() {
        let path = std::env::temp_dir().join(format!("pocketop-around-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut store = Store::open(&path, &pocketop_config::History::default()).unwrap();
        let scan = |start: i64| Sample {
            start,
            end: start + 30 * SECOND,
            scan: Some(Scan {
                start,
                end: start + 30 * SECOND,
                ..Scan::default()
            }),
            ..Sample::default()
        };
        let event = |time, kind, severity, message: &str| Event {
            time,
            kind,
            severity,
            subject: "it".into(),
            message: message.into(),
            about: None,
        };
        let back = AT + 60 * MINUTE;
        store.record(scan(AT - MINUTE));
        for attempt in 0..200 {
            let at = AT - attempt * SECOND;
            let message = format!("worker-{attempt} was restarted");
            store.record_event(event(at, EventKind::Service, Severity::Info, &message));
        }
        store.record(scan(back));
        let gap = "Nothing was recorded for 1 h: the machine was off or restarted";
        for (severity, message) in [
            (Severity::Info, gap),
            (
                Severity::Warning,
                "The machine went down without a clean shutdown",
            ),
            (Severity::Info, "The agent started"),
        ] {
            store.record_event(event(back, EventKind::Agent, severity, message));
        }
        // A later start says nothing about that time.
        store.record(scan(back + 60 * MINUTE));
        let later = back + 60 * MINUTE;
        store.record_event(event(
            later,
            EventKind::Agent,
            Severity::Info,
            "The agent started",
        ));
        store.flush().unwrap();

        let found = explain(&store, AT, back + 120 * MINUTE).unwrap().unwrap();
        let after: Vec<&str> = found
            .events
            .iter()
            .filter(|event| event.time > AT)
            .map(|event| event.message.as_str())
            .collect();
        assert_eq!(
            after,
            [
                gap,
                "The machine went down without a clean shutdown",
                "The agent started"
            ]
        );
        assert_eq!(found.events.len(), MOST_EVENTS + 3);
        assert_eq!(found.left_out.events, 100);
        assert_eq!(found.gaps.len(), 2, "{:?}", found.gaps);
        drop(store);
        let _ = std::fs::remove_file(&path);
    }
}
