//! Digital IDs and trusted certificates of the signed-in user, shared by BlueReader and
//! BlueEditor (round 25). Kept in one text file per user. An ID is where its key is — a
//! `.p12` / `.pfx` file, or a certificate on a token behind a PKCS#11 driver — and its public
//! certificate: private keys, passwords and PINs are never stored. Trusted certificates only
//! matter to the validation of these apps; the Windows certificate stores are not read or
//! written, and the list starts empty.
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Where the private key of an ID is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A PKCS#12 file.
    File(PathBuf),
    /// A token: PKCS#11 driver, token serial number, `CKA_ID` (hexadecimal), token label.
    Token {
        /// The driver (`.dll`).
        module: PathBuf,
        /// `CK_TOKEN_INFO.serialNumber`.
        serial: String,
        /// `CKA_ID` of the key pair.
        id: String,
        /// `CK_TOKEN_INFO.label`, for people.
        label: String,
    },
}

/// A digital ID of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DigitalId {
    /// Where its key is.
    pub source: Source,
    /// Its public certificate (DER).
    pub cert: Vec<u8>,
}

/// A certificate the user added to the trusted ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trusted {
    /// The certificate (DER).
    pub cert: Vec<u8>,
    /// Used when signatures are validated (Edit switches it off without removing the entry).
    pub signatures: bool,
}

/// Both lists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IdStore {
    /// Digital IDs.
    pub ids: Vec<DigitalId>,
    /// Trusted certificates.
    pub trusted: Vec<Trusted>,
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let d: Option<Vec<u8>> = s
        .chars()
        .map(|c| c.to_digit(16).and_then(|d| u8::try_from(d).ok()))
        .collect();
    let d = d?;
    (d.len() % 2 == 0).then(|| d.chunks_exact(2).map(|p| p[0] * 16 + p[1]).collect())
}

/// Text for one tab-separated cell.
fn cell(s: &str) -> String {
    s.replace(['\t', '\r', '\n'], " ")
}

impl IdStore {
    /// The file's text: one entry a line, cells separated by tabs.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut out = String::from("# BlueOffice digital IDs and trusted certificates\n");
        for i in &self.ids {
            let _ = match &i.source {
                Source::File(p) => writeln!(
                    out,
                    "id\tfile\t{}\t{}",
                    cell(&p.to_string_lossy()),
                    hex(&i.cert)
                ),
                Source::Token {
                    module,
                    serial,
                    id,
                    label,
                } => writeln!(
                    out,
                    "id\ttoken\t{}\t{}\t{}\t{}\t{}",
                    cell(&module.to_string_lossy()),
                    cell(serial),
                    cell(id),
                    cell(label),
                    hex(&i.cert)
                ),
            };
        }
        for t in &self.trusted {
            let on = if t.signatures { "signatures" } else { "none" };
            let _ = writeln!(out, "trust\t{on}\t{}", hex(&t.cert));
        }
        out
    }

    /// Reads [`Self::to_text`]; lines that do not hold a certificate are left out.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut out = Self::default();
        let der =
            |s: &str| unhex(s.trim()).filter(|d| bo_sign::trust::certificate_subject(d).is_some());
        for line in text.lines() {
            let c: Vec<&str> = line.split('\t').collect();
            match c.as_slice() {
                ["id", "file", path, cert] => {
                    if let Some(cert) = der(cert) {
                        out.ids.push(DigitalId {
                            source: Source::File(PathBuf::from(path)),
                            cert,
                        });
                    }
                }
                ["id", "token", module, serial, id, label, cert] => {
                    if let Some(cert) = der(cert) {
                        out.ids.push(DigitalId {
                            source: Source::Token {
                                module: PathBuf::from(module),
                                serial: (*serial).to_owned(),
                                id: (*id).to_owned(),
                                label: (*label).to_owned(),
                            },
                            cert,
                        });
                    }
                }
                ["trust", on, cert] => {
                    if let Some(cert) = der(cert) {
                        out.trusted.push(Trusted {
                            cert,
                            signatures: *on == "signatures",
                        });
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// Reads the user's file; empty when there is none.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .map(|t| Self::from_text(&t))
            .unwrap_or_default()
    }

    /// Writes the user's file.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        std::fs::write(path, self.to_text()).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Adds an ID; one with the same certificate takes its place.
    pub fn add_id(&mut self, id: DigitalId) -> usize {
        if let Some(k) = self.ids.iter().position(|i| i.cert == id.cert) {
            self.ids[k] = id;
            return k;
        }
        self.ids.push(id);
        self.ids.len() - 1
    }

    /// Whether `cert` is on the trusted list.
    #[must_use]
    pub fn trusts(&self, cert: &[u8]) -> bool {
        self.trusted.iter().any(|t| t.cert == cert)
    }

    /// Trust anchors for validating signatures.
    #[must_use]
    pub fn trust_store(&self) -> bo_sign::trust::TrustStore {
        let mut s = bo_sign::trust::TrustStore::new();
        for t in self.trusted.iter().filter(|t| t.signatures) {
            let _ = s.add_der(&t.cert);
        }
        s
    }
}

/// Overwrites a password before its memory is given back.
pub fn wipe(s: String) {
    let mut b = s.into_bytes();
    b.fill(0);
    std::hint::black_box(&b);
}

/// Opens the key of `id` with its password or PIN.
pub fn signer(id: &DigitalId, password: &str) -> Result<Box<dyn bo_sign::Signer>, String> {
    match &id.source {
        Source::File(p) => {
            let data = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
            let s =
                bo_sign::SoftwareSigner::from_pkcs12(&data, password).map_err(|e| e.to_string())?;
            Ok(Box::new(s))
        }
        Source::Token {
            module, serial, id, ..
        } => token_signer(module, serial, id, password),
    }
}

/// A certificate found behind a PKCS#11 driver.
pub struct OnToken {
    /// Token serial number.
    pub serial: String,
    /// `CKA_ID`.
    pub id: String,
    /// Token label.
    pub label: String,
    /// The certificate (DER).
    pub cert: Vec<u8>,
}

/// Certificates on the tokens of a driver (no PIN needed).
#[cfg(not(target_arch = "wasm32"))]
pub fn token_certificates(module: &Path) -> Result<Vec<OnToken>, String> {
    Ok(bo_sign::pkcs11::list_certificates(module)
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|c| OnToken {
            serial: c.token_serial,
            id: c.id,
            label: c.token_label,
            cert: c.der,
        })
        .collect())
}

#[cfg(not(target_arch = "wasm32"))]
fn token_signer(
    module: &Path,
    serial: &str,
    id: &str,
    pin: &str,
) -> Result<Box<dyn bo_sign::Signer>, String> {
    use bo_sign::pkcs11::{list_certificates, Pkcs11Signer, TokenSelection};
    // Slot numbers change with the port the token is plugged into: find it by its number.
    let slot = list_certificates(module)
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|c| c.token_serial == serial && c.id == id)
        .ok_or("the token with this digital ID is not plugged in")?
        .slot;
    let sel = TokenSelection {
        slot: Some(slot),
        id: Some(id.to_owned()),
    };
    let s = Pkcs11Signer::open(module, &sel, pin).map_err(|e| e.to_string())?;
    Ok(Box::new(s))
}

/// No PKCS#11 in the browser.
#[cfg(target_arch = "wasm32")]
pub fn token_certificates(_module: &Path) -> Result<Vec<OnToken>, String> {
    Err("tokens are not available here".into())
}

#[cfg(target_arch = "wasm32")]
fn token_signer(_: &Path, _: &str, _: &str, _: &str) -> Result<Box<dyn bo_sign::Signer>, String> {
    Err("tokens are not available here".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_holds_references_and_public_certificates_only() {
        let s = bo_sign::testing::self_signed(&mut rand::thread_rng(), "Test Signer");
        let cert = {
            use bo_sign::Signer as _;
            s.certificate_der().to_vec()
        };
        let mut store = IdStore::default();
        store.add_id(DigitalId {
            source: Source::File(PathBuf::from("D:/ids/chữ ký.p12")),
            cert: cert.clone(),
        });
        store.trusted.push(Trusted {
            cert: cert.clone(),
            signatures: true,
        });
        let text = store.to_text();
        assert_eq!(IdStore::from_text(&text), store);
        let key = hex(&bo_sign::testing::key_pkcs8_der(&s));
        assert!(!text.contains(&key[60..200]), "no private key");
        // The same certificate from a token takes the entry's place.
        store.add_id(DigitalId {
            source: Source::Token {
                module: "C:/x/driver.dll".into(),
                serial: "0042".into(),
                id: "a1".into(),
                label: "My\ttoken".into(),
            },
            cert,
        });
        assert_eq!(store.ids.len(), 1);
        let back = IdStore::from_text(&store.to_text());
        let Source::Token { label, serial, .. } = &back.ids[0].source else {
            panic!("token");
        };
        assert_eq!((label.as_str(), serial.as_str()), ("My token", "0042"));
        // Damaged lines are left out; nothing is trusted to begin with.
        assert_eq!(
            IdStore::from_text("trust\tsignatures\tzz\nid\tfile\tx\t00"),
            IdStore::default()
        );
        assert!(IdStore::default().trust_store().is_empty());
        // A switched-off entry is no anchor.
        assert_eq!(back.trust_store().len(), 1);
        let mut off = back;
        off.trusted[0].signatures = false;
        assert!(off.trust_store().is_empty());
    }

    #[test]
    fn a_missing_driver_or_file_is_an_error() {
        assert!(token_certificates(Path::new("Z:/none/driver.dll")).is_err());
        let id = DigitalId {
            source: Source::File("Z:/none/id.p12".into()),
            cert: Vec::new(),
        };
        assert!(signer(&id, "x").is_err());
    }
}
