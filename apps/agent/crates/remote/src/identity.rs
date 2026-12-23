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
