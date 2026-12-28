//! Takes passwords and tokens out of command lines.
//!
//! A command line arrives as one text in which the arguments are separated by spaces, so where a
//! value with spaces ends can only be guessed. When in doubt, too much is hidden.

const HIDDEN: &str = "***";

/// Tools with short flags for passwords. The last part says whether the value can also be the
/// next word.
const TOOLS: &[(&[&str], &[&str], bool)] = &[
    (
        &[
            "mysql",
            "mysqldump",
            "mysqladmin",
            "mysqlimport",
            "mariadb",
            "mariadb-dump",
            "mariadb-admin",
            "mycli",
        ],
        &["-p"],
        false,
    ),
    (&["7z", "7za", "7zr", "7zz"], &["-p"], false),
    (&["rar", "unrar"], &["-p", "-hp"], false),
    (
        &["xfreerdp", "xfreerdp3", "wlfreerdp", "wfreerdp"],
        &["/p:"],
        false,
    ),
    (
        &[
            "sshpass",
            "mongo",
            "mongosh",
            "mongodump",
            "mongorestore",
            "psexec",
            "psexec64",
        ],
        &["-p"],
        true,
    ),
    // docker login, helm registry login
    (&["login"], &["-p", "-P"], true),
    (
        &[
            "zip",
            "unzip",
            "sqlcmd",
            "bcp",
            "ipmitool",
            "mosquitto_pub",
            "mosquitto_sub",
        ],
        &["-P"],
        true,
    ),
    (&["redis-cli", "valkey-cli"], &["-a"], true),
    (
        &[
            "ldapsearch",
            "ldapadd",
            "ldapmodify",
            "ldapdelete",
            "ldapwhoami",
            "ldappasswd",
        ],
        &["-w"],
        true,
    ),
    (&["curl"], &["-u", "-U", "--user", "--proxy-user"], true),
    (&["smbclient", "rpcclient"], &["-U"], true),
    (&["lftp"], &["-u"], true),
];

/// Names that end like this always mean a secret.
const SECRET: &[&str] = &[
    "password",
    "passwd",
    "passphrase",
    "passcode",
    "pass",
    "pwd",
    "psk",
    "secret",
    "token",
    "jwt",
    "apikey",
    "accesskey",
    "secretkey",
    "privatekey",
    "authkey",
    "masterkey",
    "encryptionkey",
    "sessionid",
    "mnemonic",
];
/// These can also stand for a file.
const MAYBE: &[&str] = &[
    "key",
    "auth",
    "authorization",
    "credential",
    "credentials",
    "cookie",
    "pw",
    "otp",
    "pin",
    "sig",
    "signature",
    "sas",
    "bearer",
];
/// `--no-password` and `--password-file` have no secret in them.
const HARMLESS_START: &[&str] = &["no", "ask", "skip", "without"];
const HARMLESS_END: &[&str] = &[
    "file", "path", "dir", "type", "method", "mode", "stdin", "ttl", "timeout", "expiry", "url",
    "uri", "name", "id", "sock", "socket", "length", "size",
];

const SCHEMES: &[&str] = &["bearer", "basic", "token", "digest", "negotiate", "apikey"];

/// How tokens of well-known services start.
const PREFIXES: &[&str] = &[
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "glpat-",
    "gldt-",
    "glrt-",
    "xoxa-",
    "xoxb-",
    "xoxe-",
    "xoxp-",
    "xoxs-",
    "xapp-",
    "sk-",
    "sk_live_",
    "sk_test_",
    "rk_live_",
    "rk_test_",
    "whsec_",
    "AKIA",
    "ASIA",
    "AIza",
    "ya29.",
    "npm_",
    "pypi-",
    "dckr_pat_",
    "dop_v1_",
    "hf_",
    "hvs.",
    "glsa_",
    "lin_api_",
    "ntn_",
    "shpat_",
    "shpss_",
    "tskey-",
    "xkeysib-",
    "SG.",
    "AGE-SECRET-KEY-",
    "eyJ",
];

/// Addresses whose path is the secret.
const WEBHOOKS: &[&str] = &[
    "hooks.slack.com/services/",
    "discord.com/api/webhooks/",
    "discordapp.com/api/webhooks/",
    "api.telegram.org/bot",
];

const PRIVATE_KEY: &str = "-----BEGIN";

/// What is somewhere in the command line. Looking for it once costs less than in each word.
#[derive(Clone, Copy)]
struct Has {
    key: bool,
    webhook: bool,
}

/// What to do with the next word.
#[derive(Clone, Copy, PartialEq)]
enum Next {
    Show,
    /// It is the value of a flag, unless it is a flag itself.
    Value,
    /// Like `Value`, but the name of a file is fine.
    ValueOrPath,
    /// It is a value, whatever it looks like. More can follow.
    First,
    /// The rest of a header, up to a flag or an address.
    Header,
    /// Up to this closing quote.
    Quoted(char),
    Rest,
}

pub fn redact(command: &str) -> String {
    let mut out = String::with_capacity(command.len());
    let mut next = Next::Show;
    let mut tool = None;
    // None of them has a space in it, so a word can only have one when the whole text does.
    let has = Has {
        key: command.contains(PRIVATE_KEY),
        webhook: WEBHOOKS.iter().any(|webhook| command.contains(webhook)),
    };
    for piece in command.split_inclusive(char::is_whitespace) {
        let word = piece.trim_end();
        let bare = word.trim_matches(['"', '\'']);
        let hide = match next {
            _ if word.is_empty() => {
                out.push_str(piece);
                continue;
            }
            Next::Show => false,
            Next::Value => !is_flag(word),
            Next::ValueOrPath => !is_flag(word) && !is_path(bare),
            Next::First | Next::Quoted(_) | Next::Rest => true,
            Next::Header => !word.starts_with('-') && !word.contains("://"),
        };
        if hide {
            let scheme = !matches!(next, Next::Quoted(_) | Next::Rest) && is_scheme(bare);
            out.push_str(if scheme { word } else { HIDDEN });
            next = match next {
                _ if scheme => Next::First,
                Next::Quoted(quote) if word.ends_with(quote) => Next::Show,
                Next::Quoted(_) | Next::Rest => next,
                Next::First | Next::Header => Next::Header,
                _ => open_quote(word),
            };
        } else {
            tool = find_tool(bare).or(tool);
            let (shown, then) = look(word, tool, has);
            out.push_str(&shown);
            next = then;
        }
        out.push_str(&piece[word.len()..]);
    }
    out
}

/// What to show of a word, and what it says about the next one.
fn look(word: &str, tool: Option<(&[&str], bool)>, has: Has) -> (String, Next) {
    if has.key && word.contains(PRIVATE_KEY) {
        return (HIDDEN.into(), Next::Rest);
    }
    if let Some((flags, separate)) = tool {
        for flag in flags {
            match word.strip_prefix(flag) {
                Some("") if separate => return (word.into(), Next::Value),
                Some(value) if !value.is_empty() && !(flag.starts_with("--")) => {
                    return (format!("{flag}{HIDDEN}"), open_quote(value));
                }
                _ => {}
            }
            // The last of several, such as `-sSu`.
            let letters = word.strip_prefix('-').unwrap_or_default();
            if separate
                && flag.len() == 2
                && letters.ends_with(&flag[1..])
                && letters.chars().all(|c| c.is_ascii_alphabetic())
            {
                return (word.into(), Next::Value);
            }
        }
    }

    for (index, separator) in word.match_indices(['=', ':']) {
        let (before, value) = (&word[..index], &word[index + 1..]);
        let (telling, path) = match kind(last_name(before)) {
            Kind::Harmless => (false, false),
            Kind::Maybe => (true, is_path(value.trim_matches(['"', '\'']))),
            Kind::Secret => (true, false),
        };
        // `://` is an address, not a value.
        if !telling || path || value.starts_with("//") {
            continue;
        }
        let shown = format!("{}{separator}", scrub(before, has));
        let bare = value.trim_matches(['"', '\'']);
        return if bare.is_empty() && separator == ":" {
            (format!("{shown}{value}"), Next::First)
        } else if bare.is_empty() {
            (format!("{shown}{value}"), open_quote(value))
        } else if is_scheme(bare) {
            (format!("{shown}{value}"), Next::First)
        } else {
            (format!("{shown}{HIDDEN}"), open_quote(value))
        };
    }

    let announces = word.starts_with('-') && !word.contains(['=', ':']);
    let next = match announces.then(|| kind(last_name(word))) {
        None | Some(Kind::Harmless) => Next::Show,
        Some(Kind::Maybe) => Next::ValueOrPath,
        Some(Kind::Secret) => Next::Value,
    };
    (scrub(word, has), next)
}

fn find_tool(word: &str) -> Option<(&'static [&'static str], bool)> {
    let name = word.rsplit(['/', '\\']).next()?;
    let name = name.strip_suffix(".exe").unwrap_or(name);
    TOOLS
        .iter()
        .find(|(names, ..)| names.iter().any(|known| name.eq_ignore_ascii_case(known)))
        .map(|(_, flags, separate)| (*flags, *separate))
}

fn is_flag(word: &str) -> bool {
    match word.strip_prefix("--") {
        Some(name) => {
            let name = name.split('=').next().unwrap_or_default();
            name.starts_with(|c: char| c.is_ascii_lowercase())
                && !name.contains(|c: char| !c.is_ascii_lowercase() && c != '-')
        }
        None => word.len() == 2 && word.starts_with('-'),
    }
}

fn is_path(word: &str) -> bool {
    let starts = ["/", "./", "../", "~", ".\\"];
    let drive = word.get(1..3) == Some(":\\");
    // Base64 can start with a slash as well.
    (drive || starts.iter().any(|start| word.starts_with(start))) && !word.contains(['+', '='])
}

fn is_scheme(word: &str) -> bool {
    SCHEMES
        .iter()
        .any(|scheme| word.eq_ignore_ascii_case(scheme))
}

/// Keeps hiding when a value starts with a quote that is not closed in the same word.
fn open_quote(value: &str) -> Next {
    match value.chars().next() {
        Some(quote @ ('"' | '\'')) if !value[1..].contains(quote) => Next::Quoted(quote),
        _ => Next::Show,
    }
}

/// The name right before a separator: `password` in `{"user":"x","password"`.
fn last_name(before: &str) -> &str {
    let before = before.trim_end_matches(['"', '\'', '\\', ']']);
    let start = before
        .rfind(|c: char| !c.is_alphanumeric() && !matches!(c, '-' | '_' | '.'))
        .map_or(0, |at| {
            at + before[at..].chars().next().map_or(1, char::len_utf8)
        });
    &before[start..]
}

enum Kind {
    Harmless,
    Maybe,
    Secret,
}

/// Splits `--my-apiKey` into `my`, `api` and `key`, and looks for telling parts.
fn kind(name: &str) -> Kind {
    let mut parts = vec![String::new()];
    let mut lower = false;
    for c in name.chars() {
        if !c.is_alphanumeric() || (lower && c.is_uppercase()) {
            parts.push(String::new());
        }
        if let (true, Some(part)) = (c.is_alphanumeric(), parts.last_mut()) {
            part.extend(c.to_lowercase());
        }
        lower = c.is_lowercase();
    }
    parts.retain(|part| !part.is_empty());
    let (Some(first), Some(last)) = (parts.first(), parts.last()) else {
        return Kind::Harmless;
    };
    if HARMLESS_START.contains(&first.as_str()) || HARMLESS_END.contains(&last.as_str()) {
        return Kind::Harmless;
    }
    if parts
        .iter()
        .any(|part| SECRET.iter().any(|end| part.ends_with(end)))
    {
        return Kind::Secret;
    }
    if parts.iter().any(|part| MAYBE.contains(&part.as_str())) {
        return Kind::Maybe;
    }
    Kind::Harmless
}

/// Hides credentials in addresses, and tokens that give themselves away.
fn scrub(word: &str, has: Has) -> String {
    for webhook in WEBHOOKS.iter().filter(|_| has.webhook) {
        if let Some(at) = word.find(webhook) {
            return format!("{}{HIDDEN}", &word[..at + webhook.len()]);
        }
    }
    let word = hide_credentials(word);
    let is_token_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
    let mut out = String::with_capacity(word.len());
    let mut rest = word.as_str();
    while !rest.is_empty() {
        let end = rest.find(|c| !is_token_char(c)).unwrap_or(rest.len());
        let (run, after) = rest.split_at(end);
        out.push_str(if is_token(run) { HIDDEN } else { run });
        let gap = after.find(is_token_char).unwrap_or(after.len());
        out.push_str(&after[..gap]);
        rest = &after[gap..];
    }
    out
}

fn is_plain(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '=')
}

/// `https://user:password@host`, also without the scheme.
fn hide_credentials(word: &str) -> String {
    let mut out = String::with_capacity(word.len());
    let mut rest = word;
    loop {
        let (start, scheme) = match rest.find("://") {
            Some(at) => (at + 3, true),
            None => (0, false),
        };
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find(['/', '?', '#', ',']).unwrap_or(rest.len());
        // A password can have a slash in it, although it should not.
        let at = rest[..end].rfind('@').or_else(|| {
            let port = rest[..end].split_once(':')?.1;
            let number = port.chars().all(|c| c.is_ascii_digit());
            rest.rfind('@').filter(|_| scheme && !number)
        });
        if let Some(at) = at
            && let Some(colon) = rest[..at].find(':')
            && (scheme || rest[..colon].chars().all(is_plain))
            // The digest of a container image is no host.
            && !rest[at..].starts_with("@sha256:")
        {
            out.push_str(&rest[..=colon]);
            out.push_str(HIDDEN);
            rest = &rest[at..];
        }
        if !rest.contains("://") {
            out.push_str(rest);
            return out;
        }
    }
}

fn is_token(run: &str) -> bool {
    let known = PREFIXES.iter().any(|prefix| {
        run.strip_prefix(prefix).is_some_and(|rest| {
            rest.len() >= 16
                && rest.contains(|c: char| c.is_ascii_digit() || c.is_ascii_uppercase())
        })
    });
    // Long and mixed. Hashes and IDs have only small letters, and are useful to see.
    let random = |part: &str| {
        let count = |class: fn(&char) -> bool| part.chars().filter(class).count();
        part.len() >= 32
            && count(char::is_ascii_digit) >= 3
            && count(char::is_ascii_uppercase) >= 3
            && count(char::is_ascii_lowercase) >= 3
    };
    known || run.split('.').any(random)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_replaced() {
        for (command, expected) in [
            // Flags and variables
            ("app --password=hunter2 -v", "app --password=*** -v"),
            ("app --password hunter2 -v", "app --password *** -v"),
            ("app --token hunter2", "app --token ***"),
            ("app -token hunter2", "app -token ***"),
            ("app --token -Ab3dEf9", "app --token ***"),
            ("app --db.password=a=b=c", "app --db.password=***"),
            ("app --api-key hunter2 run", "app --api-key *** run"),
            ("app --apiKey=hunter2", "app --apiKey=***"),
            ("env STRIPE_KEY=hunter2 app", "env STRIPE_KEY=*** app"),
            ("env PGPASSWORD=hunter2 psql", "env PGPASSWORD=*** psql"),
            (
                "docker run -e MYSQL_ROOT_PASSWORD=hunter2 mysql:8",
                "docker run -e MYSQL_ROOT_PASSWORD=*** mysql:8",
            ),
            (
                "java -Djavax.net.ssl.keyStorePassword=hunter2 -jar a.jar",
                "java -Djavax.net.ssl.keyStorePassword=*** -jar a.jar",
            ),
            (
                "app Server=db;User=sa;Password=hunter2;",
                "app Server=db;User=sa;Password=***",
            ),
            (
                "app AccountName=x;AccountKey=/unter2==;Suffix=y",
                "app AccountName=x;AccountKey=***",
            ),
            (r#"app {"token":"hunter2"}"#, r#"app {"token":***"#),
            (r#"app { "token": "hunter2" }"#, r#"app { "token": *** ***"#),
            (
                "sh -c app --password='hun ter 2' -v",
                "sh -c app --password=*** *** *** -v",
            ),
            (
                "sh -c app --password 'hun ter2' -v",
                "sh -c app --password *** *** -v",
            ),
            ("app --password=pässwörd ü", "app --password=*** ü"),
            // Short flags
            ("mysql -u root -phunter2 db", "mysql -u root -p*** db"),
            ("/usr/bin/mysqldump -phunter2", "/usr/bin/mysqldump -p***"),
            ("sudo sshpass -p hunter2 ssh h", "sudo sshpass -p *** ssh h"),
            (
                r"C:\bin\7z.exe a -phunter2 x.7z",
                r"C:\bin\7z.exe a -p*** x.7z",
            ),
            ("docker login -u me -p hunter2", "docker login -u me -p ***"),
            ("redis-cli -a hunter2 ping", "redis-cli -a *** ping"),
            ("curl -u me:hunter2 example.com", "curl -u *** example.com"),
            (
                "curl -sSu me:hunter2 example.com",
                "curl -sSu *** example.com",
            ),
            ("curl --user me:hunter2 a.b", "curl --user *** a.b"),
            ("xfreerdp /u:me /p:hunter2", "xfreerdp /u:me /p:***"),
            ("openssl enc -pass pass:hunter2", "openssl enc -pass ***"),
            // Addresses
            (
                "git clone https://me:hunter2@example.com/a.git",
                "git clone https://me:***@example.com/a.git",
            ),
            (
                "app postgres://me:hun/ter2@db:5432/x?a=b",
                "app postgres://me:***@db:5432/x?a=b",
            ),
            ("app redis://:hunter2@db:6379", "app redis://:***@db:6379"),
            (
                "app http://a:hunter2@x,http://b:hunter2@y",
                "app http://a:***@x,http://b:***@y",
            ),
            ("app -x me:hunter2@proxy:3128", "app -x me:***@proxy:3128"),
            ("app -x=me:hunter2@proxy", "app -x=me:***@proxy"),
            (
                "curl https://a.b/c?page=2&access_token=hunter2",
                "curl https://a.b/c?page=2&access_token=***",
            ),
            (
                "curl https://hooks.slack.com/services/T0/B0/hunter2",
                "curl https://hooks.slack.com/services/***",
            ),
            // Headers
            (
                "curl -H Authorization: Bearer hunter2 https://a.b",
                "curl -H Authorization: Bearer *** https://a.b",
            ),
            (
                "curl -H Authorization: Bearer -hunter2 https://a.b",
                "curl -H Authorization: Bearer *** https://a.b",
            ),
            (
                "curl --header=Authorization:Basic hunter2 -v",
                "curl --header=Authorization:Basic *** -v",
            ),
            ("curl -H X-Api-Key: hunter2 -v", "curl -H X-Api-Key: *** -v"),
            (
                "curl -H Cookie: a=hunter2; b=hunter2 -v",
                "curl -H Cookie: *** *** -v",
            ),
            (
                "app -----BEGIN PRIVATE KEY----- hunter2 hunter2",
                "app *** *** *** *** ***",
            ),
        ] {
            assert_eq!(redact(command), expected);
        }
    }

    #[test]
    fn tokens_of_known_services_are_found_anywhere() {
        // Put together here, so that scanners do not take this file for a leak.
        for (start, rest) in [
            ("ghp_", "16C7e42F292c6912E7710c838347Ae178B4a"),
            ("glpat-", "16C7e42F292c6912E771"),
            ("xoxb-", "123456789012-abcdefGHIJKL"),
            ("sk-", "ant-api03-abcdefGHIJKL0123"),
            ("AKIA", "IOSFODNN7EXAMPLE"),
            ("eyJ", "hbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.abc-DEF_123"),
            ("", "wJ4lrXUtnF3MIK7MD9NGbPxRfiCY3XAMPL3K3Y"),
        ] {
            let token = format!("{start}{rest}");
            for command in [
                format!("app {token}"),
                format!("app --value={token}"),
                format!("app 'x {token}'"),
                format!("git clone https://{token}@github.com/a/b"),
                format!("app https://example.com/{token}/path"),
            ] {
                let shown = redact(&command);
                assert!(shown.contains(HIDDEN), "{shown}");
                assert!(!shown.contains(rest), "{shown}");
            }
        }
    }

    #[test]
    fn everything_else_stays() {
        for command in [
            "",
            "  two  spaces ",
            "/usr/lib/systemd/systemd --switched-root --system --deserialize=42",
            "sshd: me@pts/0",
            "ssh -p 22 git@github.com:me/repo.git",
            "docker run -p 8080:80 --user 1000:1000 nginx:1.27@sha256:0123abcd",
            "psql -h db -p 5432",
            "app --password-file /run/secrets/db --no-password --key /etc/ssl/a.key -v",
            "app --private-key-path=/etc/a --auth=/etc/htpasswd --max-tokens=4096 --author=me",
            r#"electron --scope={"release":"App@19.1","name":"x"}"#,
            "tokenizer --monkey=1 --keyboard us --compose file.yml",
            "rustc --crate-name x -C metadata=0123456789abcdef0123456789abcdef -L dependency=/a/b",
            "/nix/store/0c7jvqgxmpyqxj5rgmn5hyqxkcqc6n5m-bash-5.2/bin/bash",
            "chrome --field-trial-handle=0,i,1234567890,262144 --enable-features=VaapiVideoDecoder",
            "app 550e8400-e29b-41d4-a716-446655440000 https://example.com:8443/a@b",
            "mysql -u root -p db --port=3306",
            "Tür --größe=5 日本語",
        ] {
            assert_eq!(redact(command), command);
        }
    }
}
