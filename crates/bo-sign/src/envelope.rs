//! Secrets for the holders of certificates: CMS `EnvelopedData` (RFC 5652 §6) with RSA key
//! transport (RFC 3370 §4.2.1) and AES-256-CBC (RFC 3565). PDF files protected for
//! certificates keep the seed of their key this way (ISO 32000-1 §7.6.4.2).

use crate::{Result, SignError, Signer};
use cbc::cipher::{
    block_padding::Pkcs7, BlockCipherDecrypt, BlockModeDecrypt as _, BlockModeEncrypt as _,
    KeyInit, KeyIvInit as _,
};
use cms::cert::IssuerAndSerialNumber;
use cms::content_info::{CmsVersion, ContentInfo};
use cms::enveloped_data::{
    EncryptedContentInfo, EnvelopedData, KeyTransRecipientInfo, RecipientIdentifier, RecipientInfo,
    RecipientInfos,
};
use const_oid::ObjectIdentifier;
use der::asn1::{Any, OctetString, SetOfVec};
use der::{Decode, Encode};
use rsa::pkcs8::DecodePublicKey as _;
use rsa::rand_core::{OsRng, RngCore as _};
use rsa::{Pkcs1v15Encrypt, RsaPublicKey};
use spki::AlgorithmIdentifierOwned;
use x509_cert::ext::pkix::{KeyUsage, SubjectKeyIdentifier};
use x509_cert::Certificate;

const DATA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.7.1");
const ENVELOPED: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.7.3");
const RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.1");
const TRIPLE_DES: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.3.7");
const AES128: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.1.2");
const AES192: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.1.22");
const AES256: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.1.42");

fn bad(what: &str, e: impl std::fmt::Display) -> SignError {
    SignError::Malformed(format!("{what}: {e}"))
}

/// `N` random bytes from the operating system.
pub fn random<const N: usize>() -> Result<[u8; N]> {
    let mut b = [0; N];
    OsRng
        .try_fill_bytes(&mut b)
        .map_err(|e| SignError::Signer(format!("random numbers: {e}")))?;
    Ok(b)
}

/// The RSA key of a certificate secrets can be sealed for: its key usage, when it names any
/// (RFC 5280 §4.2.1.3), has to allow key encipherment.
fn key_of(cert: &Certificate) -> Result<RsaPublicKey> {
    let usage = cert.tbs_certificate.get::<KeyUsage>()?;
    if usage.is_some_and(|(_, u)| !u.key_encipherment()) {
        return Err(SignError::Unsupported(
            "the certificate is not meant for encryption".into(),
        ));
    }
    let spki = cert.tbs_certificate.subject_public_key_info.to_der()?;
    RsaPublicKey::from_public_key_der(&spki)
        .map_err(|_| SignError::Unsupported("encryption needs an RSA certificate".into()))
}

/// Whether secrets can be sealed for the holder of `cert_der`.
#[must_use]
pub fn can_receive(cert_der: &[u8]) -> bool {
    Certificate::from_der(cert_der).is_ok_and(|c| key_of(&c).is_ok())
}

/// `secret` for the holders of `certs` (DER) and nobody else: a DER `ContentInfo`.
pub fn seal(secret: &[u8], certs: &[Vec<u8>]) -> Result<Vec<u8>> {
    if certs.is_empty() {
        return Err(SignError::Unsupported("no certificate".into()));
    }
    let (key, iv) = (random::<32>()?, random::<16>()?);
    let mut to = Vec::with_capacity(certs.len());
    for der in certs {
        let cert = Certificate::from_der(der)?;
        let wrapped = key_of(&cert)?
            .encrypt(&mut OsRng, Pkcs1v15Encrypt, &key)
            .map_err(|e| bad("key transport", e))?;
        to.push(RecipientInfo::Ktri(KeyTransRecipientInfo {
            version: CmsVersion::V0,
            rid: RecipientIdentifier::IssuerAndSerialNumber(IssuerAndSerialNumber {
                issuer: cert.tbs_certificate.issuer.clone(),
                serial_number: cert.tbs_certificate.serial_number.clone(),
            }),
            key_enc_alg: AlgorithmIdentifierOwned {
                oid: RSA,
                parameters: Some(Any::null()),
            },
            enc_key: OctetString::new(wrapped)?,
        }));
    }
    let hidden = cbc::Encryptor::<aes::Aes256>::new_from_slices(&key, &iv)
        .map_err(|e| bad("AES", e))?
        .encrypt_padded_vec::<Pkcs7>(secret);
    let data = EnvelopedData {
        version: CmsVersion::V0,
        originator_info: None,
        recip_infos: RecipientInfos(SetOfVec::try_from(to)?),
        encrypted_content: EncryptedContentInfo {
            content_type: DATA,
            content_enc_alg: AlgorithmIdentifierOwned {
                oid: AES256,
                parameters: Some(Any::encode_from(&OctetString::new(iv.to_vec())?)?),
            },
            encrypted_content: Some(OctetString::new(hidden)?),
        },
        unprotected_attrs: None,
    };
    Ok(ContentInfo {
        content_type: ENVELOPED,
        content: Any::encode_from(&data)?,
    }
    .to_der()?)
}

fn parse(envelope: &[u8]) -> Result<EnvelopedData> {
    let info = ContentInfo::from_der(envelope)?;
    if info.content_type != ENVELOPED {
        return Err(SignError::Unsupported("not enveloped data".into()));
    }
    Ok(info.content.decode_as()?)
}

/// The wrapped key `cert` can open.
fn wrapped_for<'a>(data: &'a EnvelopedData, cert: &Certificate) -> Option<&'a [u8]> {
    let tbs = &cert.tbs_certificate;
    let id = tbs.get::<SubjectKeyIdentifier>().ok().flatten();
    data.recip_infos.0.iter().find_map(|r| {
        let RecipientInfo::Ktri(k) = r else {
            return None;
        };
        let mine = match &k.rid {
            RecipientIdentifier::IssuerAndSerialNumber(i) => {
                i.issuer == tbs.issuer && i.serial_number == tbs.serial_number
            }
            RecipientIdentifier::SubjectKeyIdentifier(s) => {
                id.as_ref().is_some_and(|(_, own)| own == s)
            }
        };
        (mine && k.key_enc_alg.oid == RSA).then(|| k.enc_key.as_bytes())
    })
}

/// Whether the holder of `cert_der` can open `envelope`.
#[must_use]
pub fn addressed_to(envelope: &[u8], cert_der: &[u8]) -> bool {
    match (parse(envelope), Certificate::from_der(cert_der)) {
        (Ok(d), Ok(c)) => wrapped_for(&d, &c).is_some(),
        _ => false,
    }
}

fn unhide<C>(key: &[u8], iv: &[u8], data: &[u8]) -> Result<Vec<u8>>
where
    C: BlockCipherDecrypt + KeyInit,
{
    cbc::Decryptor::<C>::new_from_slices(key, iv)
        .map_err(|e| bad("content key", e))?
        .decrypt_padded_vec::<Pkcs7>(data)
        .map_err(|e| bad("content", e))
}

/// The secret in `envelope`, with the key of one of its recipients.
pub fn open(envelope: &[u8], holder: &dyn Signer) -> Result<Vec<u8>> {
    let data = parse(envelope)?;
    let cert = Certificate::from_der(holder.certificate_der())?;
    let wrapped = wrapped_for(&data, &cert)
        .ok_or_else(|| SignError::Unsupported("not meant for this certificate".into()))?;
    let key = holder.unwrap_key(wrapped)?;
    let c = &data.encrypted_content;
    let iv: OctetString = c
        .content_enc_alg
        .parameters
        .as_ref()
        .ok_or_else(|| bad("content", "no initialization vector"))?
        .decode_as()?;
    let hidden = c
        .encrypted_content
        .as_ref()
        .ok_or_else(|| bad("content", "nothing in it"))?
        .as_bytes();
    let iv = iv.as_bytes();
    match c.content_enc_alg.oid {
        AES256 => unhide::<aes::Aes256>(&key, iv, hidden),
        AES192 => unhide::<aes::Aes192>(&key, iv, hidden),
        AES128 => unhide::<aes::Aes128>(&key, iv, hidden),
        TRIPLE_DES => unhide::<des::TdesEde3>(&key, iv, hidden),
        other => Err(SignError::Unsupported(format!("content cipher {other}"))),
    }
}

#[cfg(all(test, feature = "pkcs12"))]
mod tests {
    use super::*;
    use crate::create::{self_signed, NewId};

    fn holder(name: &str) -> crate::SoftwareSigner {
        self_signed(&NewId {
            name: name.into(),
            years: 1,
            ..NewId::default()
        })
        .expect("id")
    }

    #[test]
    fn only_the_recipients_open_an_envelope() {
        let (a, b, c) = (holder("A"), holder("B"), holder("C"));
        let certs = [&a, &b].map(|s| s.certificate_der().to_vec());
        let secret = [7_u8; 24];
        let e = seal(&secret, &certs).expect("sealed");
        for s in [&a, &b] {
            assert!(addressed_to(&e, s.certificate_der()));
            assert_eq!(open(&e, s).expect("open"), secret);
        }
        assert!(!addressed_to(&e, c.certificate_der()));
        assert!(open(&e, &c).is_err());
        assert!(!e.windows(8).any(|w| w == [7; 8]), "not in clear");
        assert_ne!(
            e,
            seal(&secret, &certs).expect("again"),
            "a new key each time"
        );
        // Cut or damaged: an error, never a panic.
        for n in 0..e.len() {
            assert!(open(&e[..n], &a).is_err());
        }
    }

    #[test]
    fn a_certificate_for_signatures_only_receives_nothing() {
        let (_, _, signs) = crate::testing::weak_certificates(
            &mut rand::thread_rng(),
            crate::testing::validity_around(
                std::time::SystemTime::now(),
                std::time::Duration::from_secs(60),
                std::time::Duration::from_secs(60),
            ),
        );
        assert!(!can_receive(&signs) && seal(b"x", &[signs]).is_err());
        assert!(!can_receive(b"") && seal(b"x", &[]).is_err());
    }
}
