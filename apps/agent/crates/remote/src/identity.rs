//! The certificate that devices recognize this machine by.

use std::path::Path;
use std::sync::Arc;
use std::{fs, io};

use rcgen::{CertificateParams, DistinguishedName, DnType, KeyPair};
use ring::digest;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::pki_types::pem::PemObject;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer};
use tokio_rustls::rustls::server::NoServerSessionStorage;
use tokio_rustls::rustls::{ServerConfig, crypto};

use crate::private;

pub const FILE: &str = "identity.pem";
/// Which machine the certificate was made for, as a digest of what the system calls it.
const MACHINE: &str = "machine";

pub struct Identity {
    pub tls: TlsAcceptor,
    /// SHA-256 of the certificate.
    pub fingerprint: [u8; 32],
}

type Problem = Box<dyn std::error::Error + Send + Sync>;

impl Identity {
    /// Reads the certificate and its key, or makes them on first use. Devices only trust this one
    /// certificate, so a file that is damaged or lost is never replaced without a word.
    pub fn open(dir: &Path, has_devices: bool) -> Result<Self, String> {
        let path = dir.join(FILE);
        let help = format!(
            "Restore it from a backup. Without one, delete {FILE} and {} in {}, and pair every \
             device again.",
            crate::gate::FILE,
            dir.display()
        );
        let pem = match fs::read(&path) {
            Ok(pem) => pem,
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                return Err(format!("cannot read {}: {error}", path.display()));
            }
            Err(_) if has_devices => {
                return Err(format!(
                    "{} is missing, and paired devices trust only this certificate. {help}",
                    path.display()
                ));
            }
            Err(_) => create(&path)
                .map_err(|error| format!("cannot create {}: {error}", path.display()))?,
        };
        Self::parse(&pem).map_err(|error| format!("{} is damaged: {error}. {help}", path.display()))
    }

    fn parse(pem: &[u8]) -> Result<Self, Problem> {
        let certificate = CertificateDer::from_pem_slice(pem)?;
        let key = PrivateKeyDer::from_pem_slice(pem)?;
        let fingerprint = digest::digest(&digest::SHA256, &certificate);
        #[expect(
            deprecated,
            reason = "it has no post-quantum key exchange. The one that does needs a second \
                      cryptography library, written in C"
        )]
        let provider = crypto::ring::default_provider();
        // This also checks that the key belongs to the certificate.
        let mut config = ServerConfig::builder_with_provider(Arc::new(provider))
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_single_cert(vec![certificate.clone()], key)?;
        // Devices keep one connection open, so there is nothing to gain from resuming.
        config.session_storage = Arc::new(NoServerSessionStorage {});
        config.send_tls13_tickets = 0;
        Ok(Self {
            tls: Arc::new(config).into(),
            fingerprint: fingerprint.as_ref().try_into()?,
        })
    }
}

/// Why this may be a copy of another machine, made with the certificate in it. Devices cannot tell
/// such machines apart. It only says so, because the ID of a machine can change for other reasons, as
/// when a backup is restored, and a new certificate would lock all devices out.
pub fn copy(dir: &Path) -> Option<String> {
    copy_of(dir, &machine_id()?)
}

fn copy_of(dir: &Path, id: &str) -> Option<String> {
    let path = dir.join(MACHINE);
    let id =
        data_encoding::HEXLOWER.encode(digest::digest(&digest::SHA256, id.as_bytes()).as_ref());
    match fs::read_to_string(&path) {
        Ok(known) if known.trim() == id => None,
        Ok(_) => Some(format!(
            "This machine has the certificate of another one, as after cloning it, so devices cannot \
             tell the two apart. If it is a clone, stop the agent, delete {FILE}, {} and {MACHINE} in \
             {}, start it and pair again. If it is the same machine as before, only delete {MACHINE}",
            crate::gate::FILE,
            dir.display()
        )),
        Err(error) => {
            // The next start tries again.
            if error.kind() == io::ErrorKind::NotFound {
                let _ = private::write(&path, id.as_bytes());
            }
            None
        }
    }
}

/// Nothing where the system has no ID, or a new one after each start, which it puts over the file.
#[cfg(target_os = "linux")]
fn machine_id() -> Option<String> {
    use std::os::unix::fs::MetadataExt;

    let device = |path| fs::metadata(path).ok().map(|found| found.dev());
    let id = fs::read_to_string("/etc/machine-id").ok()?;
    let is_lasting = device("/etc/machine-id") == device("/etc");
    let id = id.trim();
    (is_lasting && id.len() == 32).then(|| id.to_owned())
}

// shortcut: clones are only noticed on Linux. Add the ID of Windows when somebody clones those.
#[cfg(not(target_os = "linux"))]
fn machine_id() -> Option<String> {
    None
}

fn create(path: &Path) -> Result<Vec<u8>, Problem> {
    // ECDSA P-256 with SHA-256.
    let key = KeyPair::generate()?;
    let mut params = CertificateParams::default();
    // Everyone who connects can read the certificate, so it says nothing about the machine.
    params.distinguished_name = DistinguishedName::new();
    params
        .distinguished_name
        .push(DnType::CommonName, "pocketop");
    let pem = params.self_signed(&key)?.pem() + &key.serialize_pem();
    private::write(path, pem.as_bytes())?;
    Ok(pem.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Directory;

    #[test]
    fn notices_a_copy_until_somebody_decides() {
        let dir = Directory::new();
        assert_eq!(copy_of(&dir.0, "one"), None);
        assert_eq!(copy_of(&dir.0, "one"), None);
        for _ in 0..2 {
            assert!(copy_of(&dir.0, "two").unwrap().contains(FILE));
        }
        fs::remove_file(dir.0.join(MACHINE)).unwrap();
        assert_eq!(copy_of(&dir.0, "two"), None);
        assert_eq!(copy_of(&dir.0, "two"), None);
    }

    #[test]
    fn stays_the_same_and_is_never_replaced_silently() {
        let dir = Directory::new();
        let path = dir.0.join(FILE);
        let first = Identity::open(&dir.0, false).unwrap().fingerprint;
        assert_eq!(Identity::open(&dir.0, true).unwrap().fingerprint, first);
        let whole = fs::read_to_string(&path).unwrap();

        let other = Directory::new();
        Identity::open(&other.0, false).unwrap();
        let foreign = fs::read_to_string(other.0.join(FILE)).unwrap();
        let (certificate, _) = whole.split_once("-----BEGIN PRIVATE").unwrap();
        let (_, key) = foreign.split_once("-----BEGIN PRIVATE").unwrap();
        for damaged in [
            "",
            &whole[..whole.len() / 2],
            certificate,
            &whole[1..],
            &format!("{certificate}-----BEGIN PRIVATE{key}"),
        ] {
            fs::write(&path, damaged).unwrap();
            let error = Identity::open(&dir.0, false).err().unwrap();
            assert!(
                error.contains("is damaged") && error.contains("backup"),
                "{error}"
            );
            assert_eq!(fs::read_to_string(&path).unwrap(), damaged);
        }

        fs::remove_file(&path).unwrap();
        let error = Identity::open(&dir.0, true).err().unwrap();
        assert!(error.contains("is missing"), "{error}");
        assert!(!path.exists());
    }
}
