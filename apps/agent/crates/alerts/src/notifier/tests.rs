use std::path::PathBuf;

use super::*;
use crate::test_server::{Server, http};

const SECOND: Duration = Duration::from_secs(1);
const PATIENCE: Duration = Duration::from_secs(60);

fn notification(to: &[&str], message: &str) -> Notification {
    Notification {
        to: to.iter().map(|&name| name.to_owned()).collect(),
        alert: Alert {
            rule: "rule".into(),
            subject: String::new(),
            severity: Severity::Warning,
            message: message.into(),
            since: 1,
        },
        resolved: false,
        time: 1,
    }
}

fn config(receivers: &[(&str, &Server)]) -> Config {
    let mut text = String::new();
    for (name, server) in receivers {
        let url = server.url("/topic-s3cr3t");
        text += &format!("[receivers.{name}]\ntype = 'ntfy'\nurl = '{url}'\ntoken = 't0k3n'\n");
    }
    Config::parse(&text).unwrap()
}

struct Directory(PathBuf);

impl Directory {
    fn new(name: &str) -> Self {
        let name = format!("pocketop-notifier-{name}-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn queue(&self) -> String {
        std::fs::read_to_string(self.0.join("notifications.json")).unwrap_or_default()
    }

    fn wait_for(&self, is_done: impl Fn(&str) -> bool) {
        let start = Instant::now();
        while !is_done(&self.queue()) {
            assert!(start.elapsed() < PATIENCE, "{}", self.queue());
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A queue with one message per name.
fn queue(names: &[&str], now: Instant) -> Queue {
    let mut queue = Queue::new(Vec::new(), 0, now);
    for name in names {
        queue.add(&notification(&[name], name), 0, now);
    }
    queue
}

#[test]
fn waits_grow_and_differ() {
    assert_eq!(wait(1, 0.5), FIRST_WAIT);
    assert_eq!(wait(4, 0.5), FIRST_WAIT * 8);
    assert_eq!(wait(99, 0.5), LONGEST_WAIT);
    assert!(wait(1, 0.0) < wait(1, 1.0));
    let random: Vec<_> = (0..20).map(|_| random()).collect();
    assert!(random.iter().all(|random| (0.0..=1.0).contains(random)));
    assert!(random.iter().any(|other| *other != random[0]));
}

#[test]
fn receivers_get_one_message_at_a_time_in_order() {
    let now = Instant::now();
    let mut queue = queue(&["a", "a", "b"], now);
    let due = queue.due(now);
    assert_eq!(
        due.iter()
            .map(|(_, name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["a", "b"]
    );
    assert!(queue.due(now).is_empty() && queue.next().is_none());
    queue.done("a", due[0].0, None, now);
    let next = queue.due(now);
    assert_eq!((next.len(), next[0].1.as_str()), (1, "a"));
    assert_ne!(next[0].0, due[0].0);
}

#[test]
fn failures_wait_and_hold_up_nobody_else() {
    let now = Instant::now();
    let mut queue = queue(&["a", "b", "b"], now);
    let due = queue.due(now);
    queue.done("a", due[0].0, Some(Retry::Later), now);
    queue.done("b", due[1].0, None, now);
    assert_eq!(queue.due(now)[0].1, "b");
    assert!(queue.next().unwrap() > now + SECOND);
    let again = queue.due(now + 10 * SECOND);
    assert_eq!((again.len(), again[0].0), (1, due[0].0));

    queue.done("a", again[0].0, Some(Retry::After(100 * SECOND)), now);
    assert!(queue.due(now + 99 * SECOND).is_empty());
    let again = queue.due(now + 100 * SECOND);
    queue.done("a", again[0].0, Some(Retry::Never), now);
    assert!(queue.waiting.iter().all(|message| message.receiver == "b"));
}

#[test]
fn the_queue_forgets_what_is_old_or_too_much() {
    let now = Instant::now();
    let mut full = queue(&["b"], now);
    for count in 0..LONGEST_LINE + 5 {
        full.add(&notification(&["a"], &count.to_string()), 0, now);
    }
    assert_eq!(full.waiting.len(), LONGEST_LINE + 1);
    assert_eq!(full.waiting[1].notification.alert.message, "5");
    assert!(full.due(now + LONGEST_AGE).is_empty() && full.waiting.is_empty());

    // The age counts from before a restart. A clock that was wrong does no harm.
    let hour = 3_600_000;
    let mut waiting = queue(&["a", "b"], now).waiting;
    waiting[0].queued = 0;
    waiting[1].queued = 100 * hour;
    let mut queue = Queue::new(waiting, 23 * hour, now);
    assert_eq!(queue.due(now).len(), 2);
    queue.due(now + LONGEST_AGE / 12);
    assert_eq!(queue.waiting.len(), 1);
    assert_eq!(queue.waiting[0].receiver, "b");
}

#[test]
fn a_new_config_applies_to_what_is_waiting() {
    let now = Instant::now();
    let mut queue = queue(&["a", "b"], now);
    for (id, name, _) in queue.due(now) {
        queue.done(&name, id, Some(Retry::After(LONGEST_AGE)), now);
    }
    let receivers = config(&[("a", &http(&["200 OK"]))]).receivers;
    let receivers = receivers
        .into_iter()
        .map(|(name, receiver)| (name, receiver.kind));
    queue.config_changed(&receivers.collect(), now);
    let due = queue.due(now);
    assert_eq!((due.len(), due[0].1.as_str()), (1, "a"));
}

#[test]
fn sends_and_keeps_what_does_not_arrive_over_a_restart() {
    let directory = Directory::new("restart");
    let broken = http(&["503 Busy\r\nRetry-After: 3600"]);
    let notifier = Notifier::start(&config(&[("phone", &broken)]), "box", &directory.0);
    notifier.send(notification(&["phone"], "Disk /: 95% used"));
    broken.next();
    directory.wait_for(|queue| queue.contains("Disk /: 95% used"));
    let start = Instant::now();
    while notifier.problems().is_empty() {
        assert!(start.elapsed() < PATIENCE);
        thread::sleep(Duration::from_millis(10));
    }
    assert!(notifier.problems()[0].starts_with("receiver `phone`: the server answered 503"));
    drop(notifier);
    let queue = directory.queue();
    assert!(
        !queue.contains("s3cr3t") && !queue.contains("t0k3n"),
        "{queue}"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file = directory.0.join("notifications.json");
        let mode = std::fs::metadata(file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    let working = http(&["200 OK"]);
    let notifier = Notifier::start(&config(&[("phone", &working)]), "box", &directory.0);
    assert!(working.next().contains("Disk /: 95% used"));
    directory.wait_for(|queue| queue == "[]");
    assert!(notifier.problems().is_empty());
}

#[test]
fn a_slow_receiver_does_not_hold_up_the_others() {
    let directory = Directory::new("slow");
    let (answer, wait) = mpsc::channel::<()>();
    let slow = crate::test_server::listen(move |_, _stream| {
        let _ = wait.recv();
        None
    });
    let quick = http(&["200 OK"]);
    let config = config(&[("a-slow", &slow), ("quick", &quick)]);
    let notifier = Notifier::start(&config, "box", &directory.0);
    for text in ["first", "second"] {
        notifier.send(notification(&["a-slow", "quick"], text));
    }
    assert!(quick.next().contains("first"));
    assert!(quick.next().contains("second"));
    drop(notifier);
    assert_eq!(
        directory.queue().matches("a-slow").count(),
        2,
        "nothing is lost"
    );
    drop(answer);
}

#[test]
fn a_fixed_config_sends_what_was_waiting() {
    let directory = Directory::new("fixed");
    let broken = http(&["429 Slow\r\nRetry-After: 9999"]);
    let notifier = Notifier::start(&config(&[("phone", &broken)]), "box", &directory.0);
    notifier.send(notification(&["phone"], "hello"));
    broken.next();
    let working = http(&["200 OK"]);
    notifier.set_config(&config(&[("phone", &working)]));
    assert!(working.next().contains("hello"));
}

#[test]
fn a_test_says_what_is_wrong() {
    let directory = Directory::new("test");
    let good = http(&["200 OK"]);
    let bad = http(&["401 No\r\n\r\n{\"error\": \"unauthorized\"}"]);
    let config = config(&[("good", &good), ("bad", &bad)]);
    let notifier = Notifier::start(&config, "box", &directory.0);
    assert_eq!(notifier.test("good"), Ok(()));
    assert!(good.next().contains("box: test"));
    let problem = notifier.test("bad").unwrap_err();
    assert!(
        problem.contains("401") && problem.contains("(unauthorized)"),
        "{problem}"
    );
    let problem = notifier.test("bda").unwrap_err();
    assert_eq!(
        problem,
        "there is no receiver `bda`. Possible: `bad`, `good`"
    );
    assert_eq!(directory.queue(), "");
}

#[test]
fn the_heartbeat_keeps_going() {
    let directory = Directory::new("heartbeat");
    let server = http(&["500 Oh", "200 OK"]);
    let url = server.url("/ping");
    let text = format!("[alerting.heartbeat]\nurl = '{url}'\nevery = '50ms'");
    let _notifier = Notifier::start(&Config::parse(&text).unwrap(), "box", &directory.0);
    for _ in 0..3 {
        assert!(server.next().starts_with("GET /ping HTTP/1.1"));
    }
}

#[test]
fn the_heartbeat_stops_when_nobody_reads_the_machine() {
    let directory = Directory::new("silent");
    let server = http(&["200 OK"]);
    let url = server.url("/ping");
    let config = |interval: &str| {
        let text = format!(
            "[sampling]\nsystem = '{interval}'\n[alerting.heartbeat]\nurl = '{url}'\nevery = '1m'"
        );
        Config::parse(&text).unwrap()
    };
    // Not started, so the test decides what time it is.
    let (notifier, mut worker, _inbox) = Notifier::prepare(&config("10s"), "box", &directory.0);
    let start = Instant::now();
    let beats = |worker: &mut Worker, now| {
        worker.next_beat = Some(now);
        worker.is_beating = false;
        worker.start_beat(now);
        worker.is_beating
    };
    assert!(beats(&mut worker, start + 4 * 60 * SECOND));
    assert!(!beats(&mut worker, start + 6 * 60 * SECOND));
    assert_eq!(
        worker.next_beat,
        Some(start + 6 * 60 * SECOND + LOOK_AGAIN),
        "looks again soon"
    );

    lock(&notifier.shared).last_alive = start + 7 * 60 * SECOND;
    assert!(beats(&mut worker, start + 8 * 60 * SECOND));
    assert!(!worker.is_silent);
    notifier.alive();
    assert!(lock(&notifier.shared).last_alive < start + 60 * SECOND);

    notifier.set_config(&config("10m"));
    assert!(
        beats(&mut worker, start + 25 * 60 * SECOND),
        "readings are far apart on purpose"
    );
    assert!(!beats(&mut worker, start + 45 * 60 * SECOND));
}
