//! `web.json`: the codes and logins of the page, only as their SHA-256. The server and a second
//! `pocketop web` both write it, one at a time. Also how all files of the page are written.

use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind};
use std::net::IpAddr;
use std::path::PathBuf;
use std::time::Duration;

use data_encoding::{BASE64URL_NOPAD, HEXLOWER};
use pocketop_core::now;
use pocketop_remote::private;
use ring::digest::{SHA256, digest};
use ring::hmac;
use ring::rand::{SecureRandom, SystemRandom};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

pub const FILE: &str = "web.json";
/// The port and the process of the server that starts with the login.
pub const ALWAYS: &str = "web-always";
/// What [`Tailnet`] holds, a line each.
pub const ADDRESS: &str = "web-tailscale";
pub const MAX_LOGINS: usize = 50;

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    /// Only who can read this file can prove that to a second `pocketop web`.
    key: String,
    codes: Vec<Code>,
    /// The hashes of the tokens, the least recently used one first.
    logins: Vec<String>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Code {
    hash: String,
    expires: i64,
    /// The login from this code may change things, as long as the server that takes it runs.
    #[serde(default)]
    control: bool,
}

impl Data {
    /// The login that was used the longest ago goes when there are too many.
    fn keep(&mut self, token: &str) {
        self.logins.push(hash(token));
        if self.logins.len() > MAX_LOGINS {
            self.logins.remove(0);
        }
    }
}

/// What a code is traded for.
pub struct Login {
    pub token: String,
    pub control: bool,
}

/// What `--tailscale on` notes for the server.
pub struct Tailnet {
    /// Where Tailscale passes the page on with HTTPS.
    pub address: String,
    /// The login in Tailscale of the owner, who needs no sign-in. A computer with tags has none.
    pub owner: Option<String>,
    /// The addresses of this computer in the tailnet.
    pub own: Vec<IpAddr>,
}

pub struct Store {
    dir: PathBuf,
}

impl Store {
    pub fn open(dir: PathBuf) -> Result<Self, String> {
        private::directory(&dir)
            .map_err(|error| format!("cannot create {}: {error}", dir.display()))?;
        Ok(Self { dir })
    }

    /// Reads a file of the page, and writes it if `change` changed something. Nobody else is in
    /// between. `mend` is what to do after deleting a damaged one.
    pub fn change<D, T>(
        &self,
        name: &str,
        mend: &str,
        change: impl FnOnce(&mut D) -> T,
    ) -> Result<T, String>
    where
        D: Clone + Default + PartialEq + Serialize + DeserializeOwned,
    {
        let file = self.dir.join(name);
        let cannot = |what, error| format!("cannot {what} {}: {error}", file.display());
        // Free again when it is dropped.
        let _lock = self.lock().map_err(|error| cannot("lock", error))?;
        let before: D = match fs::read(&file) {
            // The mistake itself can quote the file.
            Ok(text) => serde_json::from_slice(&text)
                .map_err(|_| format!("{} is damaged. Delete it, and {mend}.", file.display()))?,
            Err(error) if error.kind() == ErrorKind::NotFound => D::default(),
            Err(error) => return Err(cannot("read", error)),
        };
        let mut data = before.clone();
        let result = change(&mut data);
        if data != before {
            serde_json::to_vec(&data)
                .map_err(io::Error::from)
                .and_then(|text| private::write(&file, &text))
                .map_err(|error| cannot("write", error))?;
        }
        Ok(result)
    }

    fn logins<T>(&self, change: impl FnOnce(&mut Data) -> T) -> Result<T, String> {
        self.change(FILE, "run `pocketop web` again", change)
    }

    fn lock(&self) -> io::Result<File> {
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(false);
        // Whoever can open it can hold the lock.
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let file = options.open(self.dir.join("web.lock"))?;
        file.lock()?;
        Ok(file)
    }

    /// Says where the server that starts with the login is. It stays behind when that one is
    /// killed, so whoever reads it asks who has the port.
    pub fn note_always(&self, port: u16) {
        let note = format!("{port} {}", std::process::id());
        if let Err(error) = fs::write(self.dir.join(ALWAYS), note) {
            eprintln!("pocketop: cannot write {ALWAYS}: {error}");
        }
    }

    /// The port and the process, as [`Store::note_always`] wrote them.
    pub fn noted_always(&self) -> Option<(u16, u32)> {
        let note = fs::read_to_string(self.dir.join(ALWAYS)).ok()?;
        let (port, process) = note.split_once(' ')?;
        Some((port.parse().ok()?, process.parse().ok()?))
    }

    pub fn note_tailnet(&self, tailnet: &Tailnet) -> Result<(), String> {
        let file = self.dir.join(ADDRESS);
        let owner = tailnet.owner.as_deref().unwrap_or_default();
        let own: Vec<String> = tailnet.own.iter().map(ToString::to_string).collect();
        let note = format!("{}\n{owner}\n{}\n", tailnet.address, own.join(" "));
        private::write(&file, note.as_bytes())
            .map_err(|error| format!("cannot write {}: {error}", file.display()))
    }

    /// As [`Store::note_tailnet`] wrote it. Only HTTPS, whatever is in the file.
    pub fn tailnet(&self) -> Option<Tailnet> {
        let note = fs::read_to_string(self.dir.join(ADDRESS)).ok()?;
        let mut lines = note.lines();
        let address = lines.next().filter(|line| line.starts_with("https://"))?;
        let owner = lines.next().filter(|line| !line.is_empty());
        let own = lines.next().unwrap_or_default().split_whitespace();
        Some(Tailnet {
            address: address.to_owned(),
            owner: owner.map(str::to_owned),
            own: own.filter_map(|one| one.parse().ok()).collect(),
        })
    }

    /// A new code, which works once. With `control`, its login may change things.
    pub fn add_code(&self, lifetime: Duration, control: bool) -> Result<String, String> {
        let code = random::<16>();
        let expires = now() + lifetime.as_millis() as i64;
        self.logins(|data| {
            data.codes.retain(|code| code.expires > now());
            data.codes.push(Code {
                hash: hash(&code),
                expires,
                control,
            });
        })?;
        Ok(code)
    }

    /// Trades a code for a token. Nothing when the code is wrong, used or old.
    pub fn login(&self, code: &str, lifetime: Duration) -> Result<Option<Login>, String> {
        let token = random::<32>();
        let code = hash(code);
        let control = self.logins(|data| {
            // A clock that was set back must not make a code live longer.
            let open = now() + 1..=now() + lifetime.as_millis() as i64;
            let found = data
                .codes
                .iter()
                .position(|other| other.hash == code && open.contains(&other.expires));
            let control = data.codes.remove(found?).control;
            data.keep(&token);
            Some(control)
        })?;
        Ok(control.map(|control| Login { token, control }))
    }

    /// A token without a code, for who needs none. It is a login like the others.
    pub fn sign_in(&self) -> Result<String, String> {
        let token = random::<32>();
        self.logins(|data| data.keep(&token))?;
        Ok(token)
    }

    /// Whether the token works. If so, it is the last one that has to go.
    pub fn knows(&self, token: &str) -> Result<bool, String> {
        let token = hash(token);
        self.logins(|data| {
            let found = data.logins.iter().position(|login| *login == token);
            found
                .map(|index| data.logins[index..].rotate_left(1))
                .is_some()
        })
    }

    pub fn logout(&self, token: &str) -> Result<(), String> {
        let token = hash(token);
        self.logins(|data| data.logins.retain(|login| *login != token))
    }

    /// What the server on `port` answers to `nonce`, to show that it reads the same file as the
    /// one who asks. So a code only goes to a server that can use it.
    pub fn proof(&self, port: u16, nonce: &str) -> Result<String, String> {
        let key = self.logins(|data| {
            if data.key.is_empty() {
                data.key = random::<32>();
            }
            data.key.clone()
        })?;
        let key = hmac::Key::new(hmac::HMAC_SHA256, key.as_bytes());
        let tag = hmac::sign(&key, format!("{port} {nonce}").as_bytes());
        Ok(BASE64URL_NOPAD.encode(tag.as_ref()))
    }
}

/// `N` random bytes as text.
pub fn random<const N: usize>() -> String {
    BASE64URL_NOPAD.encode(&bytes::<N>())
}

/// 16 letters and digits, so that it is never taken for an option or a path.
pub fn new_id() -> String {
    HEXLOWER.encode(&bytes::<8>())
}

fn bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    SystemRandom::new()
        .fill(&mut bytes)
        .expect("the system must have random numbers");
    bytes
}

pub fn hash(secret: &str) -> String {
    BASE64URL_NOPAD.encode(digest(&SHA256, secret.as_bytes()).as_ref())
}
