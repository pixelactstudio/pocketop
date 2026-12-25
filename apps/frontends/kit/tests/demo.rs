//! The whole way: requests, messages, the last minutes and the archive, with an invented computer.

use std::io::{BufRead, BufReader, Write, pipe};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::Duration;

use demo::{Kind, MOMENT};
use kit::clock::{DAY, HOUR, MINUTE};
use kit::{Machine, Need, News, Snapshot, Topic};
use pocketop_core::protocol::Call;

/// Lets only requests through that the service understands.
struct Checked<W>(W);

impl<W: Write> Write for Checked<W> {
    fn write(&mut self, line: &[u8]) -> std::io::Result<usize> {
        let call: Result<Call, _> = serde_json::from_slice(line);
        call.unwrap_or_else(|error| panic!("{error}: {}", String::from_utf8_lossy(line)));
        self.0.write(line)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

fn open(kind: Kind, change: impl FnOnce(&mut demo::Machine)) -> (Machine, Receiver<News>) {
    let mut machine = demo::Machine::new(kind, MOMENT);
    change(&mut machine);
    let (requests, messages) = demo::connect(machine).unwrap();
    Machine::connect(Checked(requests), messages, MOMENT).unwrap()
}

fn next(news: &Receiver<News>) -> Snapshot {
    loop {
        if let News::Snapshot(next) = news.recv_timeout(Duration::from_secs(20)).unwrap() {
            return *next;
        }
    }
}

#[test]
fn a_program_starts_with_everything() {
    let (machine, _news) = open(Kind::Busy, |_| {});
    assert_eq!(machine.extra.status.host_name, "atlas");
    assert!(machine.extra.source.agent);
    assert_eq!(machine.extra.alerts.len(), 2);
    assert!(!machine.extra.rules.is_empty() && !machine.extra.events.is_empty());
    assert!(!machine.extra.history.is_empty() && !machine.extra.usage.is_empty());
    assert!(machine.past.len() > 100 && machine.past.is_sorted_by_key(|at| at.time));
    assert!(machine.past.iter().all(|at| !at.processes.is_empty()));
    let last = machine.past.last().unwrap();
    assert_eq!(last.cpu.as_ref().unwrap().cores.len(), 32);
    assert!(last.services.len() > 20 && last.ports.len() > 10 && last.containers.len() > 4);
}

#[test]
fn a_program_works_without_an_agent() {
    let (machine, _news) = open(Kind::Quiet, |demo| demo.agent = false);
    assert!(!machine.extra.source.agent);
    assert!(!machine.extra.status.host_name.is_empty());
    assert_eq!(machine.past.len(), 1);
    assert!(
        machine.past[0]
            .processes
            .iter()
            .all(|p| p.down_rate.is_none())
    );
    let failure = machine
        .archive
        .window(MOMENT - DAY, MOMENT, 10)
        .unwrap_err();
    assert_eq!(failure, "The agent does not run.");
    assert!(
        !machine
            .archive
            .logs(MOMENT - HOUR, MOMENT, 10)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn the_archive_answers() {
    let (machine, _news) = open(Kind::Busy, |_| {});
    let archive = machine.archive;
    assert_eq!(archive.oldest().unwrap(), Some(MOMENT - 397 * DAY));

    let window = archive.window(MOMENT - 365 * DAY, MOMENT, 60).unwrap();
    assert!(window.series.iter().all(|one| one.points.len() <= 61));
    assert!(window.series.iter().any(|one| one.label == "wlp6s0"));
    assert!(
        window
            .usage
            .is_sorted_by_key(|one| std::cmp::Reverse(one.cpu_ms))
    );

    let parts = archive.who(MOMENT - HOUR, MOMENT, 6).unwrap();
    assert_eq!(
        (parts.len(), parts[0].from, parts[5].to),
        (6, MOMENT - HOUR, MOMENT)
    );
    let names: Vec<&str> = parts[5]
        .groups
        .iter()
        .map(|one| one.name.as_str())
        .collect();
    assert!(
        names.contains(&"jellyfin") && names.contains(&"photos"),
        "{names:?}"
    );
    assert_eq!(names.iter().filter(|name| **name == "other").count(), 1);

    let moment = archive.moment(MOMENT - DAY).unwrap();
    assert!(moment.exact && moment.processes.len() > 20);
    assert!(!archive.moment(MOMENT - 60 * DAY).unwrap().exact);

    let day_ago = MOMENT - DAY;
    let lines = archive.logs(day_ago - 10 * MINUTE, day_ago, 5).unwrap();
    assert_eq!(lines.len(), 5);
    assert!(
        lines.iter().all(|line| line.time <= day_ago) && lines.is_sorted_by_key(|line| line.time)
    );
}

#[test]
fn only_what_is_asked_for_is_new() {
    let (machine, news) = open(Kind::Quiet, |_| {});
    let mut now = next_after(&machine, &news, &[Need::Memory]);
    assert!(now.processes.is_empty() && now.memory.is_some());
    now = next_after(&machine, &news, &[Need::Memory, Need::Processes]);
    assert!(!now.processes.is_empty());
}

fn next_after(machine: &Machine, news: &Receiver<News>, needs: &[Need]) -> Snapshot {
    machine.api.watch(needs);
    next(news)
}

#[test]
fn actions_answer_and_refusals_say_why() {
    let (machine, news) = open(Kind::Busy, |_| {});
    let last = machine.past.last().unwrap();
    let process = last.processes.iter().find(|p| p.name == "cargo").unwrap();
    let answer = machine.api.end_process(process.pid, process.started, false);
    assert_eq!(
        answer.wait::<serde_json::Value>(),
        Ok(serde_json::Value::Null)
    );
    let now = next_after(&machine, &news, &[Need::Processes]);
    assert!(now.processes.iter().all(|p| p.pid != process.pid));

    let refused = machine
        .api
        .end_process(1, 0, true)
        .wait::<()>()
        .unwrap_err();
    assert_eq!(refused, "Operation not permitted.");
    let refused = machine
        .api
        .restart_service("nginx.service")
        .wait::<()>()
        .unwrap_err();
    assert_eq!(refused, "Interactive authentication required.");
}

#[test]
fn names_cannot_command_the_terminal() {
    let (machine, _news) = open(Kind::Busy, |demo| demo.nasty = true);
    let texts = machine
        .past
        .iter()
        .flat_map(|at| &at.processes)
        .flat_map(|p| [&p.name, &p.command]);
    let mut count = 0;
    for text in texts {
        assert!(!text.chars().any(char::is_control), "{text:?}");
        count += usize::from(text.contains("evil"));
    }
    assert!(count > 0);
}

#[test]
fn a_question_that_fails_is_not_an_empty_answer() {
    let (machine, _news) = open(Kind::Busy, |demo| {
        demo.broken = vec!["alertRules".into(), "events".into()];
    });
    let extra = &machine.extra;
    assert!(extra.rules.is_empty() && extra.events.is_empty() && !extra.usage.is_empty());
    assert!(extra.missing.why(Topic::Rules).is_some() && extra.missing.why(Topic::Usage).is_none());
    // It stands beside the two that are real.
    assert_eq!(extra.alerts.len(), 3);
    let text = "The alert rules and events are not available: The agent has another version";
    assert!(extra.alerts[2].message.starts_with(text), "{extra:?}");
    // The rest of the past is still there.
    let window = machine.archive.window(MOMENT - DAY, MOMENT, 60).unwrap();
    assert!(!window.series.is_empty() && !window.usage.is_empty());
    assert!(window.missing.say(Topic::Events).is_some());
}

/// A service that says that the agent came or went whenever somebody asks for the rules.
#[test]
fn a_restless_service_is_asked_only_now_and_then() {
    let (requests, to_us) = pipe().unwrap();
    let (messages, mut say) = pipe().unwrap();
    let asked = Arc::new(AtomicU32::new(0));
    let count = asked.clone();
    thread::spawn(move || {
        let mut agent = false;
        for line in BufReader::new(requests).lines().map_while(Result::ok) {
            let call: serde_json::Value = serde_json::from_str(&line).unwrap();
            let id = &call["id"];
            let mut text = format!(
                r#"{{"type":"reply","id":{id},"reply":{{"type":"failed","value":"No."}}}}"#
            );
            match call["request"]["type"].as_str() {
                Some("watch") => text += "\n{\"type\":\"update\",\"update\":{\"time\":1}}",
                Some("alertRules") => {
                    count.fetch_add(1, Relaxed);
                    for _ in 0..3 {
                        agent = !agent;
                        text += &format!("\n{{\"type\":\"source\",\"agent\":{agent}}}");
                    }
                }
                _ => {}
            }
            if writeln!(say, "{text}").is_err() {
                return;
            }
        }
    });
    let (_machine, news) = Machine::connect(to_us, messages, MOMENT).unwrap();
    thread::sleep(Duration::from_secs(2));
    // At the start, after the first change, and once more on a very slow computer.
    let asked = asked.load(Relaxed);
    assert!((2..=3).contains(&asked), "{asked}");
    assert!(news.try_iter().count() < 10);
}
