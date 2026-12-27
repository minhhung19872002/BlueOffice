//! A self-signed digital ID made on this computer: a 2048-bit RSA key (FIPS 186-4) and a
//! certificate (RFC 5280) signed with it, for people who have no certificate from an
//! authority. It is an end-entity certificate (`basicConstraints` cA false, key usage
//! `digitalSignature` and `nonRepudiation`), so trusting it never means trusting certificates
//! issued with it. The key leaves this module only inside a password-protected PKCS#12 file
//! (RFC 7292).
use crate::{Result, SignError, Signer as _, SoftwareSigner};
use const_oid::ObjectIdentifier;
use der::asn1::SetOfVec;
use der::{Any, Encode as _, Tag};
use rsa::pkcs1v15::SigningKey;
use rsa::rand_core::{OsRng, RngCore as _};
use rsa::RsaPrivateKey;
use sha2::Sha256;
use std::time::{Duration, SystemTime};
use x509_cert::attr::AttributeTypeAndValue;
use x509_cert::builder::{Builder as _, CertificateBuilder, Profile};
use x509_cert::name::{Name, RdnSequence, RelativeDistinguishedName};
use x509_cert::serial_number::SerialNumber;
use x509_cert::spki::EncodePublicKey as _;
use x509_cert::time::{Time, Validity};

/// Shortest password accepted for the file of a new ID.
pub const MIN_PASSWORD: usize = 8;

/// Who the new certificate names, and for how long.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewId {
    /// Common name (required).
    pub name: String,
    /// Organization, left out when empty.
    pub organization: String,
    /// E-mail address, left out when empty.
    pub email: String,
    /// Validity in years, 1 to 10.
    pub years: u32,
}

fn bad(what: &str, e: impl std::fmt::Display) -> SignError {
    SignError::Malformed(format!("{what}: {e}"))
}

/// The distinguished name; values are encoded as they are, never parsed.
fn subject(id: &NewId) -> Result<Name> {
    // X.520 organizationName and commonName, RFC 2985 §5.2.1 emailAddress.
    let parts = [
        ("2.5.4.10", id.organization.trim(), Tag::Utf8String),
        ("2.5.4.3", id.name.trim(), Tag::Utf8String),
        ("1.2.840.113549.1.9.1", id.email.trim(), Tag::Ia5String),
    ];
    let mut out = Vec::new();
    for (oid, value, tag) in parts {
        if value.is_empty() {
            continue;
        }
        if tag == Tag::Ia5String && !value.is_ascii() {
            return Err(SignError::Malformed("e-mail address: ASCII only".into()));
        }
        let mut set = SetOfVec::new();
        set.insert(AttributeTypeAndValue {
            oid: ObjectIdentifier::new(oid).map_err(|e| bad("name", e))?,
            value: Any::new(tag, value.as_bytes()).map_err(|e| bad("name", e))?,
        })
        .map_err(|e| bad("name", e))?;
        out.push(RelativeDistinguishedName(set));
    }
    Ok(RdnSequence(out))
}

/// Makes a key and its self-signed certificate.
pub fn self_signed(id: &NewId) -> Result<SoftwareSigner> {
    if id.name.trim().is_empty() {
        return Err(SignError::Malformed("a name is needed".into()));
    }
    let name = subject(id)?;
    let key = RsaPrivateKey::new(&mut OsRng, 2048).map_err(|e| bad("key", e))?;
    let public = key
        .to_public_key()
        .to_public_key_der()
        .map_err(|e| bad("key", e))?;
    let spki =
        spki::SubjectPublicKeyInfoOwned::try_from(public.as_bytes()).map_err(|e| bad("key", e))?;
    // RFC 5280 §4.1.2.2: a positive number of at most 20 octets.
    let mut serial = [0u8; 16];
    OsRng.fill_bytes(&mut serial);
    serial[0] = (serial[0] & 0x7f) | 0x40;
    let now = SystemTime::now();
    let days = u64::from(id.years.clamp(1, 10)) * 365;
    let time = |t| Time::try_from(t).map_err(|e| bad("time", e));
    let signer = SigningKey::<Sha256>::new(key.clone());
    let certificate = CertificateBuilder::new(
        Profile::Leaf {
            issuer: name.clone(),
            enable_key_agreement: false,
            // It also opens files protected for its holder.
            enable_key_encipherment: true,
        },
        SerialNumber::new(&serial).map_err(|e| bad("serial number", e))?,
        Validity {
            not_before: time(now)?,
            not_after: time(now + Duration::from_secs(days * 86_400))?,
        },
        name,
        spki,
        &signer,
    )
    .and_then(CertificateBuilder::build::<rsa::pkcs1v15::Signature>)
    .map_err(|e| bad("certificate", e))?;
    let der = certificate.to_der().map_err(|e| bad("certificate", e))?;
    Ok(SoftwareSigner::new(key, der))
}

/// The PKCS#12 file of `signer` under `password` (at least [`MIN_PASSWORD`] characters).
pub fn to_pkcs12(signer: &SoftwareSigner, password: &str) -> Result<Vec<u8>> {
    use p12_keystore::{Certificate, KeyStore, KeyStoreEntry, PrivateKey, PrivateKeyChain};
    if password.chars().count() < MIN_PASSWORD {
        return Err(SignError::Malformed("the password is too short".into()));
    }
    let key = PrivateKey::from_der(&signer.key_pkcs8_der()?).map_err(|e| bad("PKCS#12", e))?;
    let cert = Certificate::from_der(signer.certificate_der()).map_err(|e| bad("PKCS#12", e))?;
    let mut store = KeyStore::new();
    store.add_entry(
        "signer",
        KeyStoreEntry::PrivateKeyChain(PrivateKeyChain::new(b"id".to_vec(), key, vec![cert])),
    );
    store
        .writer(password)
        .write()
        .map_err(|e| bad("PKCS#12", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trust::{certificate_info, TrustStore};

    fn id() -> NewId {
        NewId {
            name: "Test, \"Signer\" + Co".into(),
            organization: "Tổ chức thử".into(),
            email: "test@example.org".into(),
            years: 3,
        }
    }

    #[test]
    fn new_id_round_trips_through_its_file() {
        let made = self_signed(&id()).expect("id");
        let file = to_pkcs12(&made, "test-only-26").expect("p12");
        let read = SoftwareSigner::from_pkcs12(&file, "test-only-26").expect("read");
        assert_eq!(read.certificate_der(), made.certificate_der());
        assert!(SoftwareSigner::from_pkcs12(&file, "test-only-27").is_err());
        // The key is not in the file in the clear.
        let key = made.key_pkcs8_der().expect("key");
        assert!(!file.windows(64).any(|w| key.windows(64).any(|k| k == w)));
    }

    #[test]
    fn certificate_names_the_person_and_is_no_authority() {
        let made = self_signed(&id()).expect("id");
        let info = certificate_info(made.certificate_der()).expect("info");
        assert_eq!(info.subject, info.issuer);
        assert!(info.subject.contains("Signer"), "{}", info.subject);
        let years = (info.not_after - info.not_before) / (365 * 86_400);
        assert_eq!(years, 3);
        let cert = <x509_cert::Certificate as der::Decode>::from_der(made.certificate_der())
            .expect("cert");
        let (_, basic) = cert
            .tbs_certificate
            .get::<x509_cert::ext::pkix::BasicConstraints>()
            .expect("ext")
            .expect("basicConstraints");
        assert!(!basic.ca);
        // Nobody trusts it until they add it.
        assert!(TrustStore::default().is_empty());
    }

    #[test]
    fn a_name_and_a_long_password_are_needed() {
        assert!(self_signed(&NewId::default()).is_err());
        let made = crate::testing::self_signed(&mut rand::thread_rng(), "Test");
        assert!(to_pkcs12(&made, "short").is_err());
    }
}
