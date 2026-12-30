//! Machines over SSH, with a shell script in the place of `ssh`. It asks through the askpass
//! program as `ssh` does, and that runs the real client of `askpass.rs`.

use std::fs;
use std::sync::atomic::Ordering;

use serde_json::{Value, json};
use tokio::time::{sleep, timeout};

use crate::Times;
use crate::tests::*;
use crate::tests_of_machines::Far;

/// Before each script.
const SHELL: &str = r#"
dir='{DIR}'
printf '%s\n' "$*" >> "$dir/args"
echo $$ >> "$dir/pids"
ask() { sh "$SSH_ASKPASS" "$1"; }
refused() { echo "$1" >&2; exit 255; }
# As `pocketop api` answers.
there() {
  echo '{"type":"source","agent":true,"problem":null,"level":9}'
  read -r call
  started=$(cat "$dir/started" 2>/dev/null || echo null)
  echo '{"type":"reply","id":4294967295,"reply":{"type":"status","value":{"hostName":"over there","fingerprint":{FINGERPRINT},"started":'"$started"'}}}'
  while IFS= read -r line; do printf '%s\n' "$line"; done
}
"#;

/// The test program in the place of `pocketop`.
const ASKPASS: &str = r#"
answer=$(mktemp '{DIR}/answer.XXXXXX')
POCKETOP_TEST_PROMPT="$1" POCKETOP_TEST_ANSWER="$answer" '{TEST}' --exact askpass::tests::as_the_program >/dev/null 2>&1
code=$?
cat "$answer"
exit $code
"#;

/// Asks for the password in the file `password`, three times like `ssh`.
const PASSWORD: &str = r#"
want=$(cat "$dir/password")
for try in 1 2 3; do
  typed=$(ask "me@box's password: ") || refused 'me@box: Permission denied (publickey,password).'
  if [ "$typed" = "$want" ]; then there; exit 0; fi
done
refused 'me@box: Permission denied (publickey,password).'
"#;

/// A server whose `ssh` is `script`, and whose far side says `fingerprint`.
async fn with(times: Times, script: &str, fingerprint: Option<&str>) -> Machine {
    let script = format!("{SHELL}{script}");
    Machine::set_up(times, ECHO, |server, dir| {
        let path = dir.to_str().unwrap();
        let test = std::env::current_exe().unwrap();
        let write = |name: &str, text: &str| {
            let text = text
                .replace("{DIR}", path)
                .replace("{TEST}", test.to_str().unwrap())
                .replace("{FINGERPRINT}", &json!(fingerprint).to_string());
            fs::write(dir.join(name), text).unwrap();
        };
        write("ssh.sh", &script);
        write("askpass.sh", ASKPASS);
        write("password", "hunter2");
        // Run by `sh`, because a file that was just written cannot always be run at once.
        server.ssh = ("sh".into(), vec![format!("{path}/ssh.sh")]);
        server.askpass = dir.join("askpass.sh");
    })
    .await
}

async fn ssh(script: &str) -> Machine {
    with(PATIENT, script, None).await
}

/// Adds `me@box` and gives its ID.
async fn add(machine: &Machine, token: &str) -> String {
    let body = r#"{"ssh":"me@box"}"#;
    let (status, added) = machine.as_user("POST", "/api/machines", token, body).await;
    assert_eq!(status, 200, "{added}");
    added["id"].as_str().unwrap().to_owned()
}

/// A socket that has said hello.
async fn connect(machine: &Machine, token: &str, id: &str) -> Socket {
    let mut socket = machine.socket(id).await;
    say(&mut socket, &hello(token)).await;
    socket
}

async fn next(socket: &mut Socket) -> Value {
    read(socket).await.expect("a message")
}

/// Reads a question, and gives its number.
async fn asked(socket: &mut Socket, kind: &str, prompt: &str) -> u64 {
    let ask = next(socket).await;
    let id = ask["id"].as_u64().unwrap_or_else(|| panic!("{ask}"));
    assert_eq!(
        ask,
        json!({ "type": "ask", "id": id, "kind": kind, "prompt": prompt })
    );
    id
}

/// The question whether it is the machine that the list calls `far away`.
async fn asked_whether_same(socket: &mut Socket) -> u64 {
    let prompt = "This machine says that it is far away, which is in your list already. If you say \
                  yes, Pocketop also uses SSH to reach far away. If you say no, this one stays on its own.";
    asked(socket, "confirm", prompt).await
}

async fn answer(socket: &mut Socket, id: u64, text: Option<&str>) {
    let answer = json!({ "type": "answer", "id": id, "text": text });
    say(socket, &answer.to_string()).await;
}

async fn password(socket: &mut Socket, text: Option<&str>) {
    let id = asked(socket, "password", "me@box's password:").await;
    answer(socket, id, text).await;
}

async fn welcomed(socket: &mut Socket) {
    let welcome = next(socket).await;
    assert_eq!(welcome["type"], "welcome", "{welcome}");
}

fn lines(machine: &Machine, file: &str) -> Vec<String> {
    let text = fs::read_to_string(machine.dir.0.join(file)).unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}

/// The process of the last `ssh`, once it has said it.
async fn pid(machine: &Machine) -> i32 {
    timeout(LONG, async {
        loop {
            if let Some(pid) = lines(machine, "pids").last() {
                return pid.parse().unwrap();
            }
            sleep(SHORT / 100).await;
        }
    })
    .await
    .unwrap()
}

fn kept(machine: &Machine) -> usize {
    machine.server.passwords.lock().unwrap().len()
}

fn denied_by_ssh(reason: &str, detail: Option<&str>) -> Value {
    json!({ "type": "denied", "reason": reason, "detail": detail })
}

#[tokio::test]
async fn logs_in_and_passes_messages() {
    let machine = ssh("echo 'Welcome to box'\nthere").await;
    let token = machine.login().await;
    let body = r#"{"ssh":"me@box:2222"}"#;
    let post = async || machine.as_user("POST", "/api/machines", &token, body).await;
    let (status, added) = post().await;
    let id = added["id"].as_str().unwrap();
    let expected = json!({ "id": id, "name": "box", "ssh": "me@box:2222" });
    let mut waiting = expected.clone();
    waiting["waiting"] = json!(true);
    assert_eq!((status, &added), (200, &waiting));
    // The same destination again is the same entry.
    assert_eq!(post().await, (200, waiting));

    let (mut socket, welcome) = machine.welcome(&token, id).await;
    assert_eq!(post().await, (200, expected.clone()));
    assert_eq!(machine.machines(&token).await[1..], [expected]);
    assert_eq!(
        welcome,
        json!({
            "type": "welcome",
            "device": "ssh",
            "permissions": pocketop_core::protocol::Permissions::ALL,
            "hostName": "over there",
            "level": 9,
            "via": "me@box:2222"
        })
    );
    // What the shell said is left out, and the answer to the own call of the server.
    assert_eq!(next(&mut socket).await["type"], "source");
    say(&mut socket, r#"{"id":7,"request":{"type":"status"}}"#).await;
    let call = r#"{"id":7,"request":{"type":"status"}}"#;
    assert_eq!(read_text(&mut socket).await.unwrap(), call);
    let force = r#"{"id":8,"request":{"type":"forceKill","pid":1,"started":1}}"#;
    say(&mut socket, force).await;
    assert_eq!(next(&mut socket).await["reply"]["type"], "denied");
    assert_eq!(
        lines(&machine, "args"),
        [
            "-T -p 2222 -o ConnectTimeout=10 -o ServerAliveInterval=15 -o ServerAliveCountMax=3 \
          -o ClearAllForwardings=yes -- me@box pocketop api"
        ]
    );
    let pid = pid(&machine).await;
    drop(socket);
    is_gone(pid).await;
}

#[tokio::test]
async fn an_older_program_without_an_agent_works_too() {
    let script = r#"
echo '{"type":"source","agent":false,"problem":null}'
read -r call
echo '{"type":"reply","id":4294967295,"reply":{"type":"failed","value":"no agent"}}'
cat
"#;
    let machine = ssh(script).await;
    let token = machine.login().await;
    let id = add(&machine, &token).await;
    let (_, welcome) = machine.welcome(&token, &id).await;
    assert_eq!(
        (&welcome["hostName"], &welcome["level"]),
        (&json!("box"), &json!(8))
    );
}

#[tokio::test]
async fn a_password_that_worked_is_kept_in_memory() {
    let machine = ssh(PASSWORD).await;
    let token = machine.login().await;
    let id = add(&machine, &token).await;
    let mut socket = connect(&machine, &token, &id).await;
    password(&mut socket, Some("wrong")).await;
    assert_eq!(kept(&machine), 0);
    password(&mut socket, Some("hunter2")).await;
    welcomed(&mut socket).await;
    assert_eq!(kept(&machine), 1);

    // Not asked again.
    welcomed(&mut connect(&machine, &token, &id).await).await;
    // Until it is wrong.
    fs::write(machine.dir.0.join("password"), "swordfish").unwrap();
    let mut socket = connect(&machine, &token, &id).await;
    password(&mut socket, Some("swordfish")).await;
    welcomed(&mut socket).await;
    welcomed(&mut connect(&machine, &token, &id).await).await;

    let file = machine.file().to_string();
    assert!(
        !file.contains("hunter2") && !file.contains("swordfish"),
        "{file}"
    );
    let path = format!("/api/machines/{id}");
    assert_eq!(machine.as_user("DELETE", &path, &token, "").await.0, 204);
    assert_eq!(kept(&machine), 0);
}

#[tokio::test]
async fn a_login_that_fails_is_not_tried_again() {
    let machine = ssh(PASSWORD).await;
    let token = machine.login().await;
    let id = add(&machine, &token).await;
    let mut socket = connect(&machine, &token, &id).await;
    password(&mut socket, None).await;
    assert_eq!(next(&mut socket).await, denied_by_ssh("sshLogin", None));
    is_gone(pid(&machine).await).await;

    let mut socket = connect(&machine, &token, &id).await;
    for _ in 0..3 {
        password(&mut socket, Some("wrong")).await;
    }
    let refused = "me@box: Permission denied (publickey,password).";
    assert_eq!(
        next(&mut socket).await,
        denied_by_ssh("sshLogin", Some(refused))
    );
    assert_eq!((kept(&machine), lines(&machine, "args").len()), (0, 2));

    // Nobody answers.
    let times = Times {
        ask: SHORT,
        ..PATIENT
    };
    let machine = with(times, PASSWORD, None).await;
    let token = machine.login().await;
    let id = add(&machine, &token).await;
    let mut socket = connect(&machine, &token, &id).await;
    asked(&mut socket, "password", "me@box's password:").await;
    assert_eq!(next(&mut socket).await, denied_by_ssh("sshLogin", None));
}

#[tokio::test]
async fn a_new_host_key_and_a_code_are_asked_each_time() {
    let script = r#"
typed=$(ask "The authenticity of host 'box' can't be established.
ED25519 key fingerprint is SHA256:abc.
Are you sure you want to continue connecting (yes/no/[fingerprint])? ")
[ "$typed" = yes ] || refused 'Host key verification failed.'
code=$(ask 'Verification code: ') || refused 'me@box: Permission denied (keyboard-interactive).'
SSH_ASKPASS_PROMPT=confirm sh "$SSH_ASKPASS" 'Use the key?' >/dev/null || refused 'Host key verification failed.'
[ "$code" = 123456 ] && there
"#;
    let machine = ssh(script).await;
    let token = machine.login().await;
    let id = add(&machine, &token).await;
    let question = "The authenticity of host 'box' can't be established. ED25519 key fingerprint \
                    is SHA256:abc. Are you sure you want to continue connecting \
                    (yes/no/[fingerprint])?";
    for _ in 0..2 {
        let mut socket = connect(&machine, &token, &id).await;
        let number = asked(&mut socket, "confirm", question).await;
        // A ping of the page in the meantime, and an answer to nothing.
        say(&mut socket, r#"{"id":0,"request":{"type":"alerts"}}"#).await;
        answer(&mut socket, number + 7, Some("no")).await;
        answer(&mut socket, number, Some("yes")).await;
        let number = asked(&mut socket, "text", "Verification code:").await;
        answer(&mut socket, number, Some("123456")).await;
        let number = asked(&mut socket, "confirm", "Use the key?").await;
        answer(&mut socket, number, Some("yes")).await;
        welcomed(&mut socket).await;
        assert_eq!(kept(&machine), 0);
    }
    let mut socket = connect(&machine, &token, &id).await;
    let number = asked(&mut socket, "confirm", question).await;
    answer(&mut socket, number, Some("maybe")).await;
    let refused = "Host key verification failed.";
    assert_eq!(
        next(&mut socket).await,
        denied_by_ssh("sshLogin", Some(refused))
    );
}

#[tokio::test]
async fn says_why_ssh_did_not_work() {
    let missing = "bash: line 1: pocketop: command not found";
    let windows = "'pocketop' is not recognized as an internal or external command,";
    let unknown = "ssh: Could not resolve hostname box: Name or service not known";
    let long = "0".repeat(200);
    for (script, reason, detail) in [
        (
            format!("echo '{missing}' >&2; exit 127"),
            "sshMissing",
            Some(missing),
        ),
        (
            format!("echo \"{windows}\" >&2; exit 1"),
            "sshMissing",
            Some(windows),
        ),
        (format!("refused '{unknown}'"), "ssh", Some(unknown)),
        (
            "echo 'Too many authentication failures' >&2; refused 'Disconnected from box'".into(),
            "sshLogin",
            Some("Too many authentication failures"),
        ),
        (
            "echo 'Warning: Permanently added it.' >&2; exit 0".into(),
            "ssh",
            None,
        ),
        (
            "printf '%0300d\\n' 0 >&2; exit 3".into(),
            "ssh",
            Some(long.as_str()),
        ),
        // A line that does not end.
        (
            "head -c 9000000 /dev/zero | tr '\\0' a; exec sleep 600".into(),
            "ssh",
            None,
        ),
    ] {
        let machine = ssh(&script).await;
        let token = machine.login().await;
        let id = add(&machine, &token).await;
        let mut socket = connect(&machine, &token, &id).await;
        assert_eq!(
            next(&mut socket).await,
            denied_by_ssh(reason, detail),
            "{script}"
        );
        is_gone(pid(&machine).await).await;
    }

    let machine = Machine::set_up(PATIENT, ECHO, |server, _| {
        server.ssh = ("/none/ssh".into(), Vec::new());
    })
    .await;
    let token = machine.login().await;
    let id = add(&machine, &token).await;
    let answer = next(&mut connect(&machine, &token, &id).await).await;
    let detail = answer["detail"].as_str().unwrap();
    assert!(detail.starts_with("cannot run ssh: "), "{detail}");
}

#[tokio::test]
async fn a_machine_is_kept_once_pocketop_has_answered_there() {
    let machine = ssh("echo 'sh: pocketop: not found' >&2; exit 127").await;
    let token = machine.login().await;
    let id = add(&machine, &token).await;
    let failed = next(&mut connect(&machine, &token, &id).await).await;
    assert_eq!(failed["reason"], "sshMissing");
    assert_eq!(machine.machines(&token).await.len(), 1);

    // Installed there now. The same entry can be tried again.
    fs::write(
        machine.dir.0.join("ssh.sh"),
        SHELL
            .replace("{DIR}", machine.dir.0.to_str().unwrap())
            .replace("{FINGERPRINT}", "null")
            + "there",
    )
    .unwrap();
    assert_eq!(add(&machine, &token).await, id);
    let mut socket = connect(&machine, &token, &id).await;
    welcomed(&mut socket).await;
    assert_eq!(machine.machines(&token).await[1]["id"], json!(id));
    assert_eq!(add(&machine, &token).await, id, "it is there already");
}

#[tokio::test]
async fn ssh_ends_when_it_hangs_or_the_page_leaves() {
    let times = Times {
        ssh: SHORT,
        ..PATIENT
    };
    let machine = with(times, "exec sleep 600", None).await;
    let token = machine.login().await;
    let id = add(&machine, &token).await;
    let mut socket = connect(&machine, &token, &id).await;
    let late = denied_by_ssh("ssh", Some("no answer in time"));
    assert_eq!(next(&mut socket).await, late);
    is_gone(pid(&machine).await).await;

    // While it hangs.
    let machine = ssh("exec sleep 600").await;
    let token = machine.login().await;
    let id = add(&machine, &token).await;
    let socket = connect(&machine, &token, &id).await;
    let child = pid(&machine).await;
    drop(socket);
    is_gone(child).await;

    // While it asks, and when the machine is removed.
    let machine = ssh(PASSWORD).await;
    let token = machine.login().await;
    let id = add(&machine, &token).await;
    let mut socket = connect(&machine, &token, &id).await;
    asked(&mut socket, "password", "me@box's password:").await;
    let child = pid(&machine).await;
    drop(socket);
    is_gone(child).await;
    let mut socket = connect(&machine, &token, &id).await;
    asked(&mut socket, "password", "me@box's password:").await;
    let path = format!("/api/machines/{id}");
    assert_eq!(machine.as_user("DELETE", &path, &token, "").await.0, 204);
    assert_eq!(read(&mut socket).await, None);
    is_gone(pid(&machine).await).await;
}

#[tokio::test]
async fn two_connections_do_not_both_ask() {
    let machine = ssh(PASSWORD).await;
    let token = machine.login().await;
    let id = add(&machine, &token).await;
    let mut first = connect(&machine, &token, &id).await;
    let number = asked(&mut first, "password", "me@box's password:").await;
    let mut second = connect(&machine, &token, &id).await;
    assert!(timeout(SHORT, read(&mut second)).await.is_err());
    assert_eq!(lines(&machine, "args").len(), 1);
    answer(&mut first, number, Some("hunter2")).await;
    welcomed(&mut first).await;
    welcomed(&mut second).await;
}

#[tokio::test]
async fn nothing_from_the_page_becomes_an_option() {
    let machine = ssh("there").await;
    let token = machine.login().await;
    for destination in [
        "-oProxyCommand=touch x",
        "-F/tmp/x",
        "me@-oProxyCommand=x",
        "box;reboot",
        "a b",
        "",
    ] {
        let body = json!({ "ssh": destination }).to_string();
        let answer = machine
            .as_user("POST", "/api/machines", &token, &body)
            .await;
        assert_eq!(
            answer,
            (400, json!({ "error": "destination" })),
            "{destination}"
        );
    }
    assert_eq!(machine.machines(&token).await.len(), 1);

    // Also not through the file.
    let id = add(&machine, &token).await;
    welcomed(&mut connect(&machine, &token, &id).await).await;
    machine.change_file("ssh", json!("-oProxyCommand=x"));
    let (_, answer) = machine.welcome(&token, &id).await;
    assert_eq!(Some(answer), denied("failed"));
    assert_eq!(lines(&machine, "args").len(), 1);
}

#[tokio::test]
async fn the_same_machine_is_listed_once_and_ssh_is_the_second_way() {
    let far = Far::new().await;
    let fingerprint = far.remote.fingerprint();
    let machine = with(PATIENT, "there", Some(&fingerprint)).await;
    let token = machine.login().await;
    let over_ssh = add(&machine, &token).await;
    let paired = machine
        .pair(
            &token,
            &far,
            pocketop_core::protocol::Permissions::default(),
        )
        .await;
    assert_ne!(over_ssh, paired);

    // What it says proves nothing, so without a yes it does not take the place of the other one.
    let mut socket = connect(&machine, &token, &over_ssh).await;
    let id = asked_whether_same(&mut socket).await;
    answer(&mut socket, id, None).await;
    welcomed(&mut socket).await;
    assert_eq!(machine.machines(&token).await.len(), 3);
    // Nobody is asked twice.
    welcomed(&mut connect(&machine, &token, &over_ssh).await).await;

    // Added again, it is asked anew.
    machine
        .as_user("DELETE", &format!("/api/machines/{over_ssh}"), &token, "")
        .await;
    let over_ssh = add(&machine, &token).await;
    let mut socket = connect(&machine, &token, &over_ssh).await;
    let id = asked_whether_same(&mut socket).await;
    answer(&mut socket, id, Some("yes")).await;
    assert_eq!(
        next(&mut socket).await,
        json!({ "type": "denied", "reason": "moved", "machine": paired })
    );
    let listed = machine.machines(&token).await;
    assert_eq!(listed.len(), 2, "{listed:?}");
    assert_eq!(
        (&listed[1]["id"], &listed[1]["name"], &listed[1]["ssh"]),
        (&json!(paired), &json!("far away"), &json!("me@box"))
    );
    // What a program over SSH says does not replace a certificate that is pinned.
    let store = &machine.server.store;
    store.seen_over_ssh(&paired, "another", true).unwrap();
    assert_eq!(
        machine.file()["machines"][0]["fingerprint"],
        json!(fingerprint)
    );

    // Its address first.
    let device = far.remote.devices()[0].id.clone();
    let (_, welcome) = machine.welcome(&token, &paired).await;
    assert_eq!(welcome["device"], json!(device));
    assert_eq!(lines(&machine, "args").len(), 3);

    // SSH when it does not let this key in any more, and when nothing answers.
    far.remote.revoke(&device).unwrap();
    let (_, welcome) = machine.welcome(&token, &paired).await;
    assert_eq!(
        (&welcome["hostName"], &welcome["device"]),
        (&json!("over there"), &json!("ssh"))
    );
    drop(far);
    let (_, welcome) = machine.welcome(&token, &paired).await;
    assert_eq!(welcome["hostName"], "over there", "{welcome}");
    assert_eq!(lines(&machine, "args").len(), 5);
}

#[tokio::test]
async fn pairing_does_not_take_over_what_only_ssh_has_said() {
    let far = Far::new().await;
    let fingerprint = far.remote.fingerprint();
    let machine = with(PATIENT, "there", Some(&fingerprint)).await;
    let token = machine.login().await;
    let id = add(&machine, &token).await;
    welcomed(&mut connect(&machine, &token, &id).await).await;
    // It has said which one it is.
    assert_eq!(
        machine.file()["machines"][0]["fingerprint"],
        json!(fingerprint)
    );
    let all = pocketop_core::protocol::Permissions::ALL;
    let paired = machine.pair(&token, &far, all).await;
    assert_ne!(paired, id);

    // The next login asks, and then the two are one.
    let mut socket = connect(&machine, &token, &id).await;
    let question = asked_whether_same(&mut socket).await;
    answer(&mut socket, question, Some("yes")).await;
    assert_eq!(next(&mut socket).await["machine"], json!(paired));

    // Pairing again keeps the entry and its way over SSH.
    assert_eq!(machine.pair(&token, &far, all).await, paired);
    let saved = machine.file()["machines"][0].clone();
    assert_eq!(
        (&saved["name"], &saved["ssh"]),
        (&json!("far away"), &json!("me@box"))
    );
}

/// A machine at an address and a server that reaches it over SSH too, where both say the same start.
async fn both_ways(times: Times) -> (Far, Machine, String) {
    let far = Far::new().await;
    let machine = with(times, "there", Some(&far.remote.fingerprint())).await;
    far.started.store(1_798_658_816_170, Ordering::Relaxed);
    fs::write(machine.dir.0.join("started"), "1798658816170").unwrap();
    let token = machine.login().await;
    (far, machine, token)
}

const LOOK: pocketop_core::protocol::Permissions = pocketop_core::protocol::Permissions {
    kill: false,
    services: false,
    alerts: false,
    logs: false,
    settings: false,
    invite: false,
};

#[tokio::test]
async fn a_machine_of_ssh_that_gets_an_address_stays_one_entry() {
    let (far, machine, token) = both_ways(PATIENT).await;
    let id = add(&machine, &token).await;
    let (_socket, welcome) = machine.welcome(&token, &id).await;
    assert_eq!(welcome["via"], "me@box");

    assert_eq!(machine.pair(&token, &far, LOOK).await, id);
    let host = far.remote.address().unwrap();
    let both = json!({ "id": id, "name": "box", "hosts": [host], "ssh": "me@box" });
    assert_eq!(machine.machines(&token).await[1..], [both]);
    let (_, welcome) = machine.welcome(&token, &id).await;
    assert_eq!(welcome["via"], json!(host));
}

#[tokio::test]
async fn ssh_to_a_machine_of_the_list_joins_it_without_a_question() {
    let (far, machine, token) = both_ways(PATIENT).await;
    let paired = machine.pair(&token, &far, LOOK).await;
    let moved = json!({ "type": "denied", "reason": "moved", "machine": paired });

    // Another start: it only says that it is that machine.
    let started = machine.dir.0.join("started");
    fs::write(&started, "1798658816171").unwrap();
    let id = add(&machine, &token).await;
    let mut socket = connect(&machine, &token, &id).await;
    let question = asked_whether_same(&mut socket).await;
    answer(&mut socket, question, None).await;
    welcomed(&mut socket).await;
    assert_eq!(machine.machines(&token).await.len(), 3);

    // Proven, also after a no.
    fs::write(&started, "1798658816170").unwrap();
    let mut socket = connect(&machine, &token, &id).await;
    assert_eq!(next(&mut socket).await, moved);
    let listed = machine.machines(&token).await;
    assert_eq!((listed.len(), &listed[1]["ssh"]), (2, &json!("me@box")));
}

#[tokio::test]
async fn an_address_that_answers_again_takes_over_from_ssh() {
    let times = Times {
        direct: SHORT / 10,
        ..PATIENT
    };
    let (far, machine, token) = both_ways(times).await;
    let id = add(&machine, &token).await;
    welcomed(&mut connect(&machine, &token, &id).await).await;
    assert_eq!(machine.pair(&token, &far, LOOK).await, id);
    let hosts = machine.file()["machines"][0]["hosts"].clone();
    // Nothing listens on port 1.
    machine.change_file("last", Value::Null);
    machine.change_file("hosts", json!(["127.0.0.1:1"]));
    let (mut socket, welcome) = machine.welcome(&token, &id).await;
    assert_eq!(welcome["via"], "me@box");

    machine.change_file("hosts", hosts.clone());
    while read(&mut socket).await.is_some() {}
    let (_, welcome) = machine.welcome(&token, &id).await;
    assert_eq!(welcome["via"], hosts[0]);
}
