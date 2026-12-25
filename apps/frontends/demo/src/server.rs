use std::io::{BufRead, Write};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::Machine;

/// Answers until the client has nothing more to say. With `is_alive`, the clock runs, and there is a new
/// reading every second.
pub fn serve(
    mut machine: Machine,
    requests: impl BufRead + Send + 'static,
    mut messages: impl Write,
    is_alive: bool,
) {
    let (to, inbox) = channel();
    thread::spawn(move || {
        for line in requests.lines().map_while(Result::ok) {
            if to.send(line).is_err() {
                return;
            }
        }
    });
    let mut say = |message: Value| {
        writeln!(messages, "{message}")
            .and_then(|()| messages.flush())
            .is_ok()
    };
    let agent = machine.agent;
    if !say(json!({"type": "source", "agent": agent, "problem": null}))
        || agent && !say(json!({"type": "alerts", "alerts": machine.alerts()}))
    {
        return;
    }
    let began = Instant::now();
    let mut needs = Value::Null;
    let mut next: Option<Instant> = None;
    loop {
        let wait = next.map_or(Duration::from_secs(3600), |at| {
            at.saturating_duration_since(Instant::now())
        });
        match inbox.recv_timeout(wait) {
            Ok(line) => {
                let Ok(call) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                let request = &call["request"];
                if request["type"] == "watch" {
                    needs = request["needs"].clone();
                    let is_empty = needs.as_object().is_none_or(serde_json::Map::is_empty);
                    next = (!is_empty).then(Instant::now);
                }
                let reply = answer(&mut machine, request);
                if !say(json!({"type": "reply", "id": call["id"], "reply": reply})) {
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) if next.is_some() => {
                let passed = if is_alive {
                    began.elapsed().as_millis() as i64
                } else {
                    0
                };
                let mut update = machine.snapshot(machine.start() + passed);
                if let Some(parts) = update.as_object_mut() {
                    for (name, part) in parts {
                        let is_asked =
                            name == "time" || name == "uptimeSecs" || needs[name] == true;
                        if !is_asked {
                            *part = Value::Null;
                        }
                    }
                }
                if !say(json!({"type": "update", "update": update})) {
                    return;
                }
                next = is_alive.then(|| Instant::now() + Duration::from_secs(1));
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn answer(machine: &mut Machine, request: &Value) -> Value {
    let done = || json!({"type": "done"});
    let failed = |why: &str| json!({"type": "failed", "value": why});
    let text = |name: &str| request[name].as_str().unwrap_or_default();
    let number = |value: &Value| value.as_i64().unwrap_or_default();
    let range = |value: &Value| (number(&value["from"]), number(&value["to"]));
    let pid = number(&request["pid"]) as u32;
    let kind = text("type");
    match kind {
        "watch" => return done(),
        _ if machine.broken.iter().any(|one| one == kind) => {
            return failed("The agent has another version and answers in another form.");
        }
        "logs" => {
            let query = &request["query"];
            let before = query["before"].as_i64().unwrap_or(i64::MAX);
            let after = query["after"].as_i64().unwrap_or(0);
            let limit = number(&query["limit"]) as usize;
            return json!({"type": kind, "value": machine.logs(query["service"].as_str(), after, before, limit)});
        }
        "processDetails" => {
            return machine.details(pid).map_or_else(
                || failed("There is no such process."),
                |details| json!({"type": kind, "value": details}),
            );
        }
        // Like for a normal user: what belongs to the system is refused.
        "kill" | "forceKill" => {
            if pid < 1000 {
                return failed("Operation not permitted.");
            }
            machine.gone.insert(pid);
            return done();
        }
        "restartService" if text("name").starts_with("jellyfin") => return done(),
        "restartService" => return failed("Interactive authentication required."),
        _ if !machine.agent => return failed("The agent does not run."),
        _ => {}
    }
    let value = match kind {
        "status" => json!({
            "version": "0.1.0", "hostName": "atlas", "system": "Arch Linux", "started": machine.start() - 86_400_000,
            "cpu": 0.3, "memory": 14_000_000, "databaseBytes": 48_000_000, "oldest": machine.oldest(),
            "clients": 1, "address": null, "problems": [],
        }),
        "history" => {
            let query = &request["query"];
            let (from, to) = range(&query["range"]);
            let metrics = query["metrics"].as_array();
            let metrics: Vec<&str> = metrics
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            machine.history(from, to, number(&query["points"]), &metrics)
        }
        "processesAt" => machine.moment(number(&request["time"])),
        "usage" => {
            let (from, to) = range(&request["range"]);
            machine.usage(from, to, text("by"))
        }
        "events" => {
            let (from, to) = range(&request["range"]);
            machine.events(from, to, number(&request["limit"]) as usize)
        }
        "alerts" => machine.alerts(),
        "alertRules" => machine.rules(),
        "receivers" => json!([{"name": "phone", "kind": "ntfy", "inFile": true}]),
        "devices" => json!([]),
        "switchRule" => {
            let name = text("name").to_owned();
            if request["on"] == true {
                machine.off.remove(&name);
            } else {
                machine.off.insert(name);
            }
            return done();
        }
        _ => return failed("The demo cannot do this."),
    };
    json!({"type": kind, "value": value})
}
