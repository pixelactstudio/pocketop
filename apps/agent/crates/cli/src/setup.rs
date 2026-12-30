//! The questions for somebody who is new here. Package managers install without anybody to answer, so
//! they come when `pocketop` opens for the first time, however it was installed.

use std::collections::BTreeSet;
use std::process::Command;
use std::time::Duration;
use std::{env, fs, io};

use pocketop_config::{Face, Ui};
use pocketop_core::protocol::{ReceiverSettings, Recording, Reply, Request};
use pocketop_ipc::Client;
use pocketop_tui::prompt::{self, Choice};
use tokio::time::timeout;

use crate::client::{self, call, connect, unexpected};
use crate::install::{self, Docker};
use crate::{Result, face};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Question {
    Docker,
    Look,
    Alerts,
    /// The other devices of the same Tailscale account.
    Devices,
    Phone,
}

const ALL: [Question; 5] = [
    Question::Docker,
    Question::Look,
    Question::Alerts,
    Question::Devices,
    Question::Phone,
];

/// What is there already, and needs no question.
struct Known {
    /// In the config file.
    was_recorded: bool,
    /// With what was changed since.
    is_recorded: bool,
    has_own_look: bool,
    /// Their names.
    receivers: Vec<String>,
    has_devices: bool,
    /// Of Tailscale, when it is connected and none of the devices of this account get in yet.
    account: Option<String>,
}

/// Before the interface opens. Asks each question once, and never stands in the way of what comes next.
pub fn first_run() {
    offer(&ALL);
}

/// On a server, nobody may ever open the interface.
pub fn before_pairing() {
    offer(&[Question::Docker]);
}

fn offer(questions: &[Question]) {
    if !prompt::can_ask() || is_home_of_another() {
        return;
    }
    let asked = asked();
    let docker = install::docker();
    let mut left = questions.to_vec();
    left.retain(|question| !asked.contains(name(*question)));
    // Not asked and not marked, because it can still come.
    left.retain(|question| *question != Question::Docker || docker != Docker::Absent);
    if left.is_empty() {
        return;
    }
    // Without an agent there is nothing to set up yet.
    let Ok(known) = client::run(known()) else {
        return;
    };
    let (open, settled): (Vec<_>, Vec<_>) = left
        .into_iter()
        .partition(|question| is_open(*question, docker, &known));
    // When this cannot be written, the questions would come each time.
    if mark(&settled).is_err() {
        return;
    }
    if !open.is_empty() {
        let end = if questions == ALL {
            ", and then Pocketop opens"
        } else {
            " first"
        };
        ask(&open, &known, end);
    }
}

/// `pocketop setup`. With `docker`, only that, and without a question.
pub fn run(only_docker: bool) -> Result {
    let docker = install::docker();
    if only_docker {
        if docker == Docker::Absent {
            return Err(
                "there is no Docker here that the agent can get access to. See Containers in \
                        docs/install.md"
                    .into(),
            );
        }
        allow(docker)?;
        println!("Docker containers are recorded from now on.");
        return Ok(());
    }
    if !prompt::can_ask() {
        return Err("this asks questions, so it needs a terminal".into());
    }
    let known = client::run(async {
        connect().await?;
        known().await
    })?;
    let mut questions = ALL.to_vec();
    questions.retain(|question| {
        !matches!(question, Question::Docker | Question::Devices)
            || is_open(*question, docker, &known)
    });
    if ask(&questions, &known, "") {
        println!("\nThat is all. `pocketop` opens the interface.");
    }
    Ok(())
}

fn is_open(question: Question, docker: Docker, known: &Known) -> bool {
    // The config file of an installation from before these questions, whose user knows the rest.
    let is_older = !known.was_recorded;
    match question {
        Question::Docker => match docker {
            Docker::Absent => false,
            Docker::Closed => true,
            Docker::Open => !known.is_recorded,
        },
        Question::Look => !is_older && !known.has_own_look,
        Question::Alerts => !is_older && known.receivers.is_empty(),
        // Also after an update, because it is new and saves pairing every computer with every other.
        Question::Devices => known.account.is_some(),
        Question::Phone => !is_older && !known.has_devices,
    }
}

async fn known() -> Result<Known> {
    // systemd accepts connections even while the agent cannot start.
    timeout(Duration::from_secs(3), async {
        let mut agent = connect().await?;
        let recording = recording(&mut agent).await?;
        let Reply::Receivers(receivers) = call(&mut agent, Request::Receivers).await? else {
            return unexpected();
        };
        // It fails while access for devices is off, as in the config file of version 0.2.
        let devices = call(&mut agent, Request::Devices).await;
        Ok(Known {
            was_recorded: recording.before.containers,
            is_recorded: recording.values.containers,
            has_own_look: Ui::load().map_or(true, |ui| ui.face != Face::DEFAULT),
            receivers: receivers.into_iter().map(|one| one.name).collect(),
            has_devices: matches!(devices, Ok(Reply::Devices(all)) if !all.is_empty()),
            account: tokio::task::spawn_blocking(account).await?,
        })
    })
    .await
    .map_err(|_| "the agent does not answer")?
}

/// Whether all of them were asked.
fn ask(questions: &[Question], known: &Known, end: &str) -> bool {
    let count = match questions.len() {
        1 => "One question".into(),
        count => format!("{count} short questions"),
    };
    prompt::say(&format!(
        "\n{count}{end}.\n\
         Enter takes the marked answer, Esc skips the rest. `pocketop setup` asks again."
    ));
    for (index, question) in questions.iter().enumerate() {
        let title = match question {
            Question::Docker => "Docker",
            Question::Look => "Look",
            Question::Alerts => "Alerts",
            Question::Devices => "Your other computers",
            Question::Phone => "Phone",
        };
        println!();
        prompt::title(&match questions.len() {
            1 => title.into(),
            all => format!("{} of {all}: {title}", index + 1),
        });
        let answer = match question {
            Question::Docker => ask_docker(),
            Question::Look => ask_look(),
            Question::Alerts => ask_alerts(&known.receivers),
            Question::Devices => ask_devices(known.account.as_deref().unwrap_or_default()),
            Question::Phone => ask_phone(known.has_devices),
        };
        // Only now, so that the next start goes on here after Ctrl-C.
        let done = if matches!(answer, Ok(false)) {
            questions
        } else {
            &questions[index..=index]
        };
        let _ = mark(done);
        match answer {
            Ok(true) => {}
            Ok(false) => return false,
            Err(error) => {
                prompt::say(&format!("That did not work: {error}"));
                // The interface is about to take the whole screen.
                let _ = prompt::line("Press Enter to go on.");
            }
        }
    }
    true
}

// Each of these is false when the user wants no more questions.

fn ask_docker() -> Result<bool> {
    let docker = install::docker();
    prompt::say(
        "Pocketop can show your containers, also on your phone, and record when they start and stop.",
    );
    if docker == Docker::Closed {
        prompt::say(
            "This needs access to Docker, which amounts to full control of this machine. Pocketop \
             only uses it to read the list of containers.",
        );
    }
    println!();
    let mut choices = [choice("Not now", ""), choice("Yes", "")];
    let answer = prompt::one("Show Docker containers?", &mut choices)?;
    if answer == Some(1) {
        allow(docker)?;
    }
    Ok(answer.is_some())
}

fn allow(docker: Docker) -> Result {
    if docker == Docker::Closed {
        install::allow_docker()?;
    }
    client::run(async {
        let mut agent = connect().await?;
        let from = recording(&mut agent).await?.values;
        if from.containers {
            return Ok(());
        }
        let mut values = from.clone();
        values.containers = true;
        let request = Request::SetRecording {
            from: Box::new(from),
            values: Box::new(values),
        };
        call(&mut agent, request).await.map(drop)
    })
}

fn ask_look() -> Result<bool> {
    let current = Ui::load().map_or_else(|_| Face::DEFAULT.into(), |ui| ui.face);
    let built_in = (Face::DEFAULT, "simple, with everything on a few pages");
    let mut looks: Vec<_> = [built_in].into_iter().chain(face::READY_MADE).collect();
    // The first one is what Enter chooses.
    match looks.iter().position(|(name, _)| *name == current) {
        Some(at) => looks[..=at].rotate_right(1),
        None => looks.insert(0, (&current, "your own")),
    }
    prompt::say("All show the same data. Pictures: https://pocketop.damnlabs.com/faces");
    let to_choice = |(name, about): &(&str, &str)| match *name {
        Face::DEFAULT => choice("built-in", about),
        name => choice(name, about),
    };
    let mut choices: Vec<_> = looks.iter().map(to_choice).collect();
    println!();
    let Some(chosen) = prompt::one("How should Pocketop look?", &mut choices)? else {
        return Ok(false);
    };
    let name = looks[chosen].0;
    if name != current {
        if name != Face::DEFAULT {
            face::get(&[name.to_owned()])?;
        }
        face::choose(name)?;
    }
    Ok(true)
}

fn ask_alerts(receivers: &[String]) -> Result<bool> {
    let hint = if receivers.is_empty() {
        prompt::say("When something is wrong, Pocketop shows it. It can also send you a message.");
        ""
    } else {
        let names: Vec<_> = receivers.iter().map(|name| client::clean(name)).collect();
        prompt::say(&format!("Alerts already go to: {}.", names.join(", ")));
        "keeps what is there"
    };
    prompt::say("Telegram, email and others are in the Alerts tab of the interface.");
    let mut choices = [
        choice("Nowhere else", hint),
        choice("ntfy", "a free app for phones"),
        choice("Discord", ""),
        choice("Slack", ""),
    ];
    println!();
    let Some(chosen) = prompt::one("Where should alerts go as well?", &mut choices)? else {
        return Ok(false);
    };
    let (how, question) = match chosen {
        0 => return Ok(true),
        1 => (
            "Subscribe to a topic in the app. Give it a long name, because whoever knows the \
             name can read your alerts.",
            "Name or address of the topic:",
        ),
        2 => (
            "In Discord: Edit Channel, Integrations, Webhooks, New Webhook, Copy Webhook URL.",
            "Address of the webhook:",
        ),
        _ => (
            "In Slack, an app with an Incoming Webhook has it: https://api.slack.com/apps",
            "Address of the webhook:",
        ),
    };
    prompt::say(how);
    loop {
        let url = prompt::line(question)?;
        if url.is_empty() {
            return Ok(true);
        }
        let receiver = match chosen {
            1 => ReceiverSettings::Ntfy {
                url: topic(&url),
                token: None,
            },
            2 => ReceiverSettings::Discord { url },
            _ => ReceiverSettings::Slack { url },
        };
        match client::run(add_receiver(&choices[chosen].name.to_lowercase(), receiver)) {
            Ok(()) => return Ok(true),
            Err(error) => prompt::say(&format!(
                "That did not work: {error}\nTry again, or press Enter to skip."
            )),
        }
    }
}

/// People know the name of their topic, and not its address.
fn topic(text: &str) -> String {
    if text.contains("://") {
        text.to_owned()
    } else if text.contains('/') {
        format!("https://{text}")
    } else {
        format!("https://ntfy.sh/{text}")
    }
}

/// Only stays when the test message gets there.
async fn add_receiver(kind: &str, receiver: ReceiverSettings) -> Result {
    let mut agent = connect().await?;
    let Reply::Receivers(others) = call(&mut agent, Request::Receivers).await? else {
        return unexpected();
    };
    let name = free_name(kind, |name| others.iter().any(|other| other.name == name));
    let request = Request::SetReceiver {
        name: name.clone(),
        replace: false,
        receiver,
    };
    call(&mut agent, request).await?;
    let test = Request::TestReceiver { name: name.clone() };
    if let Err(error) = call(&mut agent, test).await {
        call(&mut agent, Request::RemoveReceiver { name }).await?;
        return Err(error);
    }
    prompt::say("Sent a test message. If it does not arrive, look at the address again.");
    Ok(())
}

fn free_name(kind: &str, is_taken: impl Fn(&str) -> bool) -> String {
    let mut name = kind.to_owned();
    let mut count = 1;
    while is_taken(&name) {
        count += 1;
        name = format!("{kind} {count}");
    }
    name
}

/// The Tailscale account whose devices do not get in yet.
fn account() -> Option<String> {
    let account = pocketop_remote::tailscale::me()?;
    // One that cannot be read says nothing about it.
    let config = pocketop_config::Config::load(&pocketop_config::path()).unwrap_or_default();
    let mut people = config.people.values();
    (!people.any(|person| person.is("tailscale", &account))).then_some(account)
}

fn ask_devices(account: &str) -> Result<bool> {
    prompt::say(&format!(
        "Your devices in Tailscale ({account}) can see this machine without pairing, such as in \
         `pocketop web` on another computer. They may only look. Every program on them can then \
         look too."
    ));
    println!();
    let mut choices = [
        choice("Not now", "`pocketop devices trust` does it later"),
        choice("Yes", "writes it into the config file"),
    ];
    let answer = prompt::one("Let your own devices look at this machine?", &mut choices)?;
    if answer == Some(1) {
        // On its own, because it can become a command of root.
        let mut command = Command::new(env::current_exe()?);
        if !command.args(["devices", "trust"]).status()?.success() {
            return Err("nothing was changed. `pocketop devices trust` tries it again".into());
        }
    }
    Ok(answer.is_some())
}

fn ask_phone(has_devices: bool) -> Result<bool> {
    prompt::say(
        "See this machine on your phone. Get the Android app first:\n\
         https://pocketop.damnlabs.com/download",
    );
    let question = if has_devices {
        "Connect another phone?"
    } else {
        "Connect a phone?"
    };
    let mut choices = [
        choice("Not now", "`pocketop pair` does it later"),
        choice("Yes", "shows a code to scan with the app"),
    ];
    println!();
    let answer = prompt::one(question, &mut choices)?;
    if answer == Some(1) {
        // On its own, because it can become a command of root, and Ctrl-C ends only that.
        let mut command = Command::new(env::current_exe()?);
        command.arg("pair");
        let paired = client::run(async move {
            let pairing = tokio::task::spawn_blocking(move || command.status());
            tokio::select! {
                biased;
                _ = tokio::signal::ctrl_c() => Ok(None),
                status = pairing => Ok(Some(status??.success())),
            }
        })?;
        match paired {
            Some(true) => {}
            Some(false) => {
                return Err("no phone is connected. `pocketop pair` tries it again".into());
            }
            None => println!("\nStopped. `pocketop pair` connects a phone later."),
        }
    }
    Ok(answer.is_some())
}

async fn recording(agent: &mut Client) -> Result<Recording> {
    match call(agent, Request::Recording).await? {
        Reply::Recording(recording) => Ok(*recording),
        _ => unexpected(),
    }
}

fn choice(name: &str, hint: &str) -> Choice {
    Choice {
        name: name.into(),
        hint: hint.into(),
        is_on: false,
    }
}

fn name(question: Question) -> &'static str {
    match question {
        Question::Docker => "docker",
        Question::Look => "look",
        Question::Alerts => "alerts",
        Question::Devices => "devices",
        Question::Phone => "phone",
    }
}

const FILE: &str = "setup-asked";

/// The names of the questions that this user has seen, one per line.
fn asked() -> BTreeSet<String> {
    let text = pocketop_tui::state_directory().map(|place| fs::read_to_string(place.join(FILE)));
    let text = text.and_then(io::Result::ok).unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}

fn mark(questions: &[Question]) -> io::Result<()> {
    let mut asked = asked();
    let directory = pocketop_tui::state_directory().ok_or(io::ErrorKind::NotFound)?;
    asked.extend(questions.iter().map(|question| name(*question).to_owned()));
    let lines: Vec<_> = asked.into_iter().collect();
    fs::create_dir_all(&directory)?;
    pocketop_alerts::write(&directory.join(FILE), &lines.join("\n"))
}

/// `sudo` can keep the home directory of the user. What root writes there, the user cannot change.
fn is_home_of_another() -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: geteuid cannot fail and touches no memory.
        let user = unsafe { libc::geteuid() };
        let home = env::home_dir().and_then(|home| fs::metadata(home).ok());
        home.is_some_and(|home| home.uid() != user)
    }
    #[cfg(not(unix))]
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(was_recorded: bool, is_recorded: bool, has_all: bool) -> Known {
        Known {
            was_recorded,
            is_recorded,
            has_own_look: has_all,
            receivers: vec!["phone".into(); usize::from(has_all)],
            has_devices: has_all,
            account: (was_recorded && !has_all).then(|| "maya@example.com".into()),
        }
    }

    #[test]
    fn asks_only_what_is_open() {
        let open = |docker, known: Known| {
            let mut questions = ALL.to_vec();
            questions.retain(|question| is_open(*question, docker, &known));
            questions
        };
        let only_docker = [Question::Docker];
        assert_eq!(open(Docker::Closed, known(true, true, false)), ALL);
        assert_eq!(open(Docker::Absent, known(true, true, false)), ALL[1..]);
        assert_eq!(open(Docker::Open, known(true, true, true)), []);
        // From before there were questions.
        assert_eq!(
            open(Docker::Closed, known(false, false, false)),
            only_docker
        );
        assert_eq!(open(Docker::Open, known(false, false, false)), only_docker);
        assert_eq!(open(Docker::Open, known(false, true, false)), []);
    }

    #[test]
    fn a_topic_needs_no_address() {
        assert_eq!(topic("my-topic"), "https://ntfy.sh/my-topic");
        assert_eq!(topic("ntfy.sh/my-topic"), "https://ntfy.sh/my-topic");
        assert_eq!(topic("http://10.0.0.2/a"), "http://10.0.0.2/a");
    }

    #[test]
    fn a_receiver_replaces_no_other() {
        let taken = ["ntfy", "ntfy 2"];
        assert_eq!(free_name("ntfy", |name| taken.contains(&name)), "ntfy 3");
        assert_eq!(free_name("slack", |name| taken.contains(&name)), "slack");
    }
}
