//! Digital signatures for BlueOffice output (prompt §6 Phase 6 "Ký số").
//!
//! * [`pdf`] — PAdES baseline B-B / B-T signatures (ETSI EN 319 142-1) added
//!   to a PDF as an incremental update (ISO 32000-1 §12.8).
//! * [`ooxml`] — package digital signatures for `.docx/.xlsx/.pptx`
//!   (ECMA-376 Part 2, §12 Digital Signatures, W3C XML-DSig) with XAdES
//!   qualifying properties (ETSI TS 101 903, [MS-OFFCRYPTO] §2.5.2).
//! * [`timestamp`] — RFC 3161 time-stamp requests, responses and tokens.
//! * [`trust`] — certificate path validation against configured trust
//!   anchors (RFC 5280 §6, simplified: no revocation checking).
//! * [`remote`] — remote signing service client (generic JSON protocol,
//!   `docs/deploy/remote-signing.md`), [`http`] — HTTP transport.
//! * `pkcs11` (feature `pkcs11`) — USB tokens through PKCS#11.
//!
//! Signing keys never need to live in this process: everything goes through
//! the [`Signer`] trait, which receives a SHA-256 digest. That is the
//! integration point for USB tokens (PKCS#11) and the remote-signing services
//! of Vietnamese CAs, which sign a hash and return a PKCS#1 v1.5 signature.
//! [`SoftwareSigner`] is the in-process implementation used by tests, by
//! certificate files (`.pem`, `.p12`) and by servers holding their own key.
//! The `prepare_*` / `finish` APIs split signing in two phases for callers
//! that obtain the signature asynchronously (the browser).
#![forbid(unsafe_code)]

pub(crate) mod c14n;
pub mod cms_sig;
#[cfg(feature = "pkcs12")]
pub mod create;
pub mod crl;
pub mod envelope;
pub mod http;
pub mod ocsp;
pub mod ooxml;
pub(crate) mod ooxml_verify;
pub mod pdf;
mod pdf_bytes;
#[cfg(feature = "pkcs11")]
pub mod pkcs11;
pub mod policy;
pub mod remote;
pub mod timestamp;
pub mod trust;

use const_oid::db::rfc5912;
use const_oid::ObjectIdentifier;
use rsa::pkcs1v15::Pkcs1v15Sign;
use rsa::RsaPrivateKey;
use sha2::{Digest, Sha256, Sha384, Sha512};

/// Errors from signing or verification.
#[derive(Debug, thiserror::Error)]
pub enum SignError {
    /// The signer (key, token or remote service) failed.
    #[error("signer failed: {0}")]
    Signer(String),
    /// The input format or algorithm is not supported.
    #[error("unsupported input: {0}")]
    Unsupported(String),
    /// The input is not well formed.
    #[error("malformed input: {0}")]
    Malformed(String),
    /// A signature did not verify.
    #[error("verification failed: {0}")]
    Invalid(String),
    /// A network request (timestamp authority, remote signing service) failed.
    #[error("network error: {0}")]
    Network(String),
    /// Error from the OPC package layer.
    #[error("package error: {0}")]
    Opc(#[from] bo_opc::OpcError),
    /// DER encoding or decoding failed.
    #[error("DER error: {0}")]
    Der(#[from] der::Error),
}

/// Result alias for this crate.
pub type Result<T> = std::result::Result<T, SignError>;

/// Signs SHA-256 digests with an RSA key (PKCS#1 v1.5, `sha256WithRSAEncryption`).
pub trait Signer {
    /// DER-encoded X.509 signing certificate.
    fn certificate_der(&self) -> &[u8];
    /// Further DER certificates to embed (intermediate CAs), may be empty.
    fn chain_der(&self) -> Vec<Vec<u8>> {
        Vec::new()
    }
    /// Signature of a 32-byte SHA-256 digest with the certificate's key: PKCS#1 v1.5 for an RSA
    /// certificate, DER `Ecdsa-Sig-Value` (RFC 5480 §2.2 / RFC 3279 §2.2.3) for a P-256 / P-384 one.
    fn sign_sha256(&self, digest: &[u8; 32]) -> Result<Vec<u8>>;
    /// The key somebody wrapped for this certificate (RSAES-PKCS1-v1_5, RFC 8017 §7.2;
    /// [`envelope`]).
    fn unwrap_key(&self, _wrapped: &[u8]) -> Result<Vec<u8>> {
        Err(SignError::Unsupported(
            "this key cannot open encrypted content".into(),
        ))
    }
}

/// Key type of a certificate (RFC 3279 rsaEncryption, RFC 5480 id-ecPublicKey named curves).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyKind {
    /// RSA.
    Rsa,
    /// ECDSA on P-256 (secp256r1).
    EcP256,
    /// ECDSA on P-384 (secp384r1).
    EcP384,
}

impl KeyKind {
    /// Key type of a DER certificate.
    pub fn of_cert(cert_der: &[u8]) -> Result<Self> {
        use der::Decode;
        let cert = x509_cert::Certificate::from_der(cert_der)?;
        let alg = &cert.tbs_certificate.subject_public_key_info.algorithm;
        if alg.oid == rfc5912::RSA_ENCRYPTION {
            return Ok(Self::Rsa);
        }
        if alg.oid == rfc5912::ID_EC_PUBLIC_KEY {
            let curve = alg
                .parameters
                .as_ref()
                .and_then(|p| p.decode_as::<ObjectIdentifier>().ok());
            if curve == Some(rfc5912::SECP_256_R_1) {
                return Ok(Self::EcP256);
            }
            if curve == Some(rfc5912::SECP_384_R_1) {
                return Ok(Self::EcP384);
            }
        }
        Err(SignError::Unsupported(format!(
            "certificate key {}",
            alg.oid
        )))
    }

    /// Size of one ECDSA integer (r or s) in bytes; 0 for RSA.
    #[must_use]
    pub fn field_bytes(self) -> usize {
        match self {
            Self::Rsa => 0,
            Self::EcP256 => 32,
            Self::EcP384 => 48,
        }
    }
}

/// DER `Ecdsa-Sig-Value` -> fixed-size `r || s` (XML-DSig 1.1 §6.4.3 / RFC 4050, PKCS#11 CKM_ECDSA form).
pub fn ecdsa_der_to_raw(der_sig: &[u8], kind: KeyKind) -> Result<Vec<u8>> {
    let bad = |e: p256::ecdsa::Error| SignError::Malformed(format!("ECDSA signature: {e}"));
    match kind {
        KeyKind::EcP256 => Ok(p256::ecdsa::Signature::from_der(der_sig)
            .map_err(bad)?
            .to_vec()),
        KeyKind::EcP384 => Ok(p384::ecdsa::Signature::from_der(der_sig)
            .map_err(bad)?
            .to_vec()),
        KeyKind::Rsa => Ok(der_sig.to_vec()),
    }
}

/// Fixed-size `r || s` -> DER `Ecdsa-Sig-Value`.
pub fn ecdsa_raw_to_der(raw: &[u8], kind: KeyKind) -> Result<Vec<u8>> {
    let bad = |e: p256::ecdsa::Error| SignError::Malformed(format!("ECDSA signature: {e}"));
    match kind {
        KeyKind::EcP256 => Ok(p256::ecdsa::Signature::from_slice(raw)
            .map_err(bad)?
            .to_der()
            .as_bytes()
            .to_vec()),
        KeyKind::EcP384 => Ok(p384::ecdsa::Signature::from_slice(raw)
            .map_err(bad)?
            .to_der()
            .as_bytes()
            .to_vec()),
        KeyKind::Rsa => Ok(raw.to_vec()),
    }
}

/// A signature returned by a token or service, in the form this crate embeds: DER for ECDSA (a
/// fixed-size `r || s` answer is converted), unchanged for RSA.
pub fn normalize_signature(cert_der: &[u8], sig: &[u8]) -> Result<Vec<u8>> {
    let kind = KeyKind::of_cert(cert_der)?;
    if kind != KeyKind::Rsa && sig.len() == 2 * kind.field_bytes() {
        return ecdsa_raw_to_der(sig, kind);
    }
    Ok(sig.to_vec())
}

/// Private key of a [`SoftwareSigner`].
enum SoftKey {
    Rsa(RsaPrivateKey),
    P256(p256::ecdsa::SigningKey),
    P384(p384::ecdsa::SigningKey),
}

/// In-process signer (RSA or ECDSA P-256 / P-384).
pub struct SoftwareSigner {
    key: SoftKey,
    cert_der: Vec<u8>,
    chain: Vec<Vec<u8>>,
}

impl SoftwareSigner {
    /// Signer from an RSA private key and its DER-encoded certificate.
    #[must_use]
    pub fn new(key: RsaPrivateKey, cert_der: Vec<u8>) -> Self {
        Self {
            key: SoftKey::Rsa(key),
            cert_der,
            chain: Vec::new(),
        }
    }

    /// Signer from an ECDSA P-256 key and its certificate.
    #[must_use]
    pub fn new_p256(key: p256::ecdsa::SigningKey, cert_der: Vec<u8>) -> Self {
        Self {
            key: SoftKey::P256(key),
            cert_der,
            chain: Vec::new(),
        }
    }

    /// Signer from an ECDSA P-384 key and its certificate.
    #[must_use]
    pub fn new_p384(key: p384::ecdsa::SigningKey, cert_der: Vec<u8>) -> Self {
        Self {
            key: SoftKey::P384(key),
            cert_der,
            chain: Vec::new(),
        }
    }

    /// The RSA key, if this is an RSA signer.
    #[must_use]
    pub fn rsa_key(&self) -> Option<&RsaPrivateKey> {
        match &self.key {
            SoftKey::Rsa(k) => Some(k),
            _ => None,
        }
    }

    /// The private key as PKCS#8 DER (RFC 5208; RFC 5915 inside for EC keys).
    pub fn key_pkcs8_der(&self) -> Result<Vec<u8>> {
        use p256::pkcs8::EncodePrivateKey as _;
        let doc = match &self.key {
            SoftKey::Rsa(k) => rsa::pkcs8::EncodePrivateKey::to_pkcs8_der(k),
            SoftKey::P256(k) => k.to_pkcs8_der(),
            SoftKey::P384(k) => k.to_pkcs8_der(),
        }
        .map_err(|e| SignError::Malformed(format!("private key: {e}")))?;
        Ok(doc.as_bytes().to_vec())
    }

    /// Key from PKCS#8 DER: RSA, or EC on P-256 / P-384.
    fn key_from_pkcs8_der(der: &[u8]) -> Result<SoftKey> {
        use p256::pkcs8::DecodePrivateKey as _;
        if let Ok(k) = <RsaPrivateKey as rsa::pkcs8::DecodePrivateKey>::from_pkcs8_der(der) {
            return Ok(SoftKey::Rsa(k));
        }
        if let Ok(k) = p256::ecdsa::SigningKey::from_pkcs8_der(der) {
            return Ok(SoftKey::P256(k));
        }
        if let Ok(k) = p384::ecdsa::SigningKey::from_pkcs8_der(der) {
            return Ok(SoftKey::P384(k));
        }
        Err(SignError::Unsupported(
            "private key (RSA, EC P-256 or P-384 expected)".into(),
        ))
    }

    /// Adds intermediate CA certificates (DER) to embed in signatures.
    #[must_use]
    pub fn with_chain(mut self, chain: Vec<Vec<u8>>) -> Self {
        self.chain = chain;
        self
    }

    /// Loads a key (PEM: PKCS#8 `PRIVATE KEY` (RSA or EC), PKCS#1 `RSA PRIVATE KEY` or SEC1
    /// `EC PRIVATE KEY`) and a certificate (DER, or PEM `CERTIFICATE`; further PEM blocks after
    /// the first are taken as the intermediate chain).
    pub fn from_pem(key_pem: &str, cert: &[u8]) -> Result<Self> {
        use rsa::pkcs1::DecodeRsaPrivateKey;
        let key = if let Ok(der) = pem_blocks(key_pem, "PRIVATE KEY") {
            Self::key_from_pkcs8_der(&der[0])?
        } else if let Ok(k) = RsaPrivateKey::from_pkcs1_pem(key_pem) {
            SoftKey::Rsa(k)
        } else if let Ok(der) = pem_blocks(key_pem, "EC PRIVATE KEY") {
            // RFC 5915 ECPrivateKey (SEC1): the curve decides P-256 or P-384.
            if let Ok(k) = p256::SecretKey::from_sec1_der(&der[0]) {
                SoftKey::P256(k.into())
            } else {
                let k = p384::SecretKey::from_sec1_der(&der[0])
                    .map_err(|e| SignError::Malformed(format!("EC private key: {e}")))?;
                SoftKey::P384(k.into())
            }
        } else {
            return Err(SignError::Malformed(
                "private key: no supported PEM block".into(),
            ));
        };
        let mut certs = match std::str::from_utf8(cert) {
            Ok(text) if text.contains("-----BEGIN CERTIFICATE-----") => {
                pem_blocks(text, "CERTIFICATE")?
            }
            _ => vec![cert.to_vec()],
        };
        let cert_der = certs.remove(0);
        Self::checked(key, cert_der, certs)
    }

    /// Loads the first private key + certificate chain of a PKCS#12 file
    /// (`.p12` / `.pfx`, RFC 7292): PBES2/AES or legacy 3DES/RC2 encryption.
    #[cfg(feature = "pkcs12")]
    pub fn from_pkcs12(data: &[u8], password: &str) -> Result<Self> {
        let store = p12_keystore::KeyStore::from_pkcs12(
            data,
            password,
            p12_keystore::Pkcs12ImportPolicy::Relaxed,
        )
        .map_err(|e| SignError::Malformed(format!("PKCS#12: {e}")))?;
        let (_, chain) = store
            .private_key_chain()
            .ok_or_else(|| SignError::Malformed("PKCS#12 has no private key".into()))?;
        let key = Self::key_from_pkcs8_der(chain.key().as_der())?;
        let mut certs: Vec<Vec<u8>> = chain.certs().iter().map(|c| c.as_der().to_vec()).collect();
        if certs.is_empty() {
            return Err(SignError::Malformed("PKCS#12 has no certificate".into()));
        }
        let cert_der = certs.remove(0);
        Self::checked(key, cert_der, certs)
    }

    /// Makes sure the key matches the certificate (rejects garbage early).
    fn checked(key: SoftKey, cert_der: Vec<u8>, chain: Vec<Vec<u8>>) -> Result<Self> {
        let probe = sha256(b"bo-sign key check");
        let signer = Self {
            key,
            cert_der,
            chain,
        };
        let sig = signer.sign_sha256(&probe)?;
        verify_with_cert(&signer.cert_der, &probe, &sig).map_err(|_| {
            SignError::Malformed("the private key does not match the certificate".into())
        })?;
        Ok(signer)
    }
}

/// Base64 bodies of every PEM block with the given label (RFC 7468).
pub fn pem_blocks(text: &str, label: &str) -> Result<Vec<Vec<u8>>> {
    use base64::Engine as _;
    let begin = format!("-----BEGIN {label}-----");
    let end = format!("-----END {label}-----");
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(a) = rest.find(&begin) {
        let start = a + begin.len();
        let stop = rest[start..]
            .find(&end)
            .ok_or_else(|| SignError::Malformed(format!("unterminated {label} PEM block")))?
            + start;
        let b64: String = rest[start..stop]
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        out.push(
            base64::engine::general_purpose::STANDARD
                .decode(b64)
                .map_err(|e| SignError::Malformed(format!("{label} PEM: {e}")))?,
        );
        rest = &rest[stop + end.len()..];
    }
    if out.is_empty() {
        return Err(SignError::Malformed(format!("no {label} PEM block")));
    }
    Ok(out)
}

/// PEM encoding of a DER certificate (RFC 7468 §5).
#[must_use]
pub fn cert_to_pem(der: &[u8]) -> String {
    use base64::Engine as _;
    let b64 = base64::engine::general_purpose::STANDARD.encode(der);
    let mut pem = String::from("-----BEGIN CERTIFICATE-----\n");
    for chunk in b64.as_bytes().chunks(64) {
        pem.push_str(std::str::from_utf8(chunk).unwrap_or_default());
        pem.push('\n');
    }
    pem.push_str("-----END CERTIFICATE-----\n");
    pem
}

impl Signer for SoftwareSigner {
    fn certificate_der(&self) -> &[u8] {
        &self.cert_der
    }

    fn chain_der(&self) -> Vec<Vec<u8>> {
        self.chain.clone()
    }

    fn sign_sha256(&self, digest: &[u8; 32]) -> Result<Vec<u8>> {
        use p256::ecdsa::signature::hazmat::PrehashSigner;
        let err = |e: p256::ecdsa::Error| SignError::Signer(e.to_string());
        match &self.key {
            SoftKey::Rsa(k) => k
                .sign(Pkcs1v15Sign::new::<Sha256>(), digest)
                .map_err(|e| SignError::Signer(e.to_string())),
            // FIPS 186-4 §6.4 with RFC 6979 deterministic nonces.
            SoftKey::P256(k) => {
                let s: p256::ecdsa::Signature = k.sign_prehash(digest).map_err(err)?;
                Ok(s.to_der().as_bytes().to_vec())
            }
            SoftKey::P384(k) => {
                let s: p384::ecdsa::Signature = k.sign_prehash(digest).map_err(err)?;
                Ok(s.to_der().as_bytes().to_vec())
            }
        }
    }

    fn unwrap_key(&self, wrapped: &[u8]) -> Result<Vec<u8>> {
        let SoftKey::Rsa(k) = &self.key else {
            return Err(SignError::Unsupported("encryption needs an RSA key".into()));
        };
        k.decrypt_blinded(
            &mut rsa::rand_core::OsRng,
            rsa::pkcs1v15::Pkcs1v15Encrypt,
            wrapped,
        )
        .map_err(|e| SignError::Signer(e.to_string()))
    }
}

pub(crate) fn sha256(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

/// `ecdsa-with-SHA1` (RFC 3279 §2.2.3).
const ECDSA_WITH_SHA1: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.4.1");

/// Hash algorithms accepted when verifying (RFC 5754 §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HashAlg {
    /// SHA-1 (FIPS 180-4): verification only, and only with proof of existence before its
    /// sunset ([`crate::policy`]); never used to sign.
    Sha1,
    /// SHA-256 (FIPS 180-4).
    Sha256,
    /// SHA-384 (FIPS 180-4).
    Sha384,
    /// SHA-512 (FIPS 180-4).
    Sha512,
}

impl HashAlg {
    /// From a digest algorithm OID (`id-sha256`, …).
    pub fn from_digest_oid(oid: ObjectIdentifier) -> Result<Self> {
        match oid {
            o if o == rfc5912::ID_SHA_1 => Ok(Self::Sha1),
            o if o == rfc5912::ID_SHA_256 => Ok(Self::Sha256),
            o if o == rfc5912::ID_SHA_384 => Ok(Self::Sha384),
            o if o == rfc5912::ID_SHA_512 => Ok(Self::Sha512),
            o => Err(SignError::Unsupported(format!("digest algorithm {o}"))),
        }
    }

    /// From an RSA (`sha256WithRSAEncryption`, …, RFC 4055) or ECDSA (`ecdsa-with-SHA256`, …,
    /// RFC 5758 §3.2) signature algorithm OID.
    pub fn from_signature_oid(oid: ObjectIdentifier) -> Result<Self> {
        match oid {
            o if o == rfc5912::ECDSA_WITH_SHA_256 => Ok(Self::Sha256),
            o if o == rfc5912::ECDSA_WITH_SHA_384 => Ok(Self::Sha384),
            o if o == rfc5912::ECDSA_WITH_SHA_512 => Ok(Self::Sha512),
            o if o == ECDSA_WITH_SHA1 => Ok(Self::Sha1),
            o if o == rfc5912::SHA_1_WITH_RSA_ENCRYPTION => Ok(Self::Sha1),
            o if o == rfc5912::SHA_256_WITH_RSA_ENCRYPTION => Ok(Self::Sha256),
            o if o == rfc5912::SHA_384_WITH_RSA_ENCRYPTION => Ok(Self::Sha384),
            o if o == rfc5912::SHA_512_WITH_RSA_ENCRYPTION => Ok(Self::Sha512),
            o => Err(SignError::Unsupported(format!("signature algorithm {o}"))),
        }
    }

    #[must_use]
    /// Hash of `data` with this algorithm.
    pub fn digest(self, data: &[u8]) -> Vec<u8> {
        match self {
            Self::Sha1 => sha1::Sha1::digest(data).to_vec(),
            Self::Sha256 => Sha256::digest(data).to_vec(),
            Self::Sha384 => Sha384::digest(data).to_vec(),
            Self::Sha512 => Sha512::digest(data).to_vec(),
        }
    }

    fn padding(self) -> Pkcs1v15Sign {
        match self {
            Self::Sha1 => Pkcs1v15Sign::new::<sha1::Sha1>(),
            Self::Sha256 => Pkcs1v15Sign::new::<Sha256>(),
            Self::Sha384 => Pkcs1v15Sign::new::<Sha384>(),
            Self::Sha512 => Pkcs1v15Sign::new::<Sha512>(),
        }
    }
}

/// RSA public key of a certificate (RFC 3279 §2.3.1 `rsaEncryption`).
pub(crate) fn rsa_key_of(cert: &x509_cert::Certificate) -> Result<rsa::RsaPublicKey> {
    use rsa::pkcs1::DecodeRsaPublicKey;
    let spki = &cert.tbs_certificate.subject_public_key_info;
    if spki.algorithm.oid != rfc5912::RSA_ENCRYPTION {
        return Err(SignError::Unsupported(
            "only RSA certificates are supported".into(),
        ));
    }
    let key_bytes = spki
        .subject_public_key
        .as_bytes()
        .ok_or_else(|| SignError::Malformed("public key bit string".into()))?;
    rsa::RsaPublicKey::from_pkcs1_der(key_bytes).map_err(|e| SignError::Malformed(e.to_string()))
}

/// Verifies a signature over an already computed `hashed` value with the certificate's key: PKCS#1 v1.5
/// for RSA keys, ECDSA (DER `Ecdsa-Sig-Value`, RFC 5480 / RFC 5758 §3.2) for P-256 and P-384 keys.
pub(crate) fn verify_sig(
    cert: &x509_cert::Certificate,
    alg: HashAlg,
    hashed: &[u8],
    sig: &[u8],
) -> Result<()> {
    let spki = &cert.tbs_certificate.subject_public_key_info;
    if spki.algorithm.oid == rfc5912::ID_EC_PUBLIC_KEY {
        return verify_ecdsa(spki, hashed, sig);
    }
    rsa_key_of(cert)?
        .verify(alg.padding(), hashed, sig)
        .map_err(|_| SignError::Invalid("RSA signature mismatch".into()))
}

/// ECDSA verification of a prehashed value (RFC 5480 §2.1.1 named curves).
fn verify_ecdsa(spki: &spki::SubjectPublicKeyInfoOwned, hashed: &[u8], sig: &[u8]) -> Result<()> {
    use p256::ecdsa::signature::hazmat::PrehashVerifier;
    let curve = spki
        .algorithm
        .parameters
        .as_ref()
        .and_then(|p| p.decode_as::<ObjectIdentifier>().ok())
        .ok_or_else(|| SignError::Malformed("EC key without a named curve".into()))?;
    let point = spki
        .subject_public_key
        .as_bytes()
        .ok_or_else(|| SignError::Malformed("public key bit string".into()))?;
    let bad = |_| SignError::Invalid("ECDSA signature mismatch".into());
    let malformed = |e: p256::ecdsa::Error| SignError::Malformed(e.to_string());
    if curve == rfc5912::SECP_256_R_1 {
        let key = p256::ecdsa::VerifyingKey::from_sec1_bytes(point).map_err(malformed)?;
        let s = p256::ecdsa::Signature::from_der(sig).map_err(malformed)?;
        key.verify_prehash(hashed, &s).map_err(bad)
    } else if curve == rfc5912::SECP_384_R_1 {
        let key = p384::ecdsa::VerifyingKey::from_sec1_bytes(point).map_err(malformed)?;
        let s = p384::ecdsa::Signature::from_der(sig).map_err(malformed)?;
        key.verify_prehash(hashed, &s).map_err(bad)
    } else {
        Err(SignError::Unsupported(format!("elliptic curve {curve}")))
    }
}

/// Verifies a PKCS#1 v1.5 SHA-256 signature with the certificate's RSA key.
pub(crate) fn verify_with_cert(cert_der: &[u8], digest: &[u8; 32], sig: &[u8]) -> Result<()> {
    use der::Decode;
    let cert = x509_cert::Certificate::from_der(cert_der)?;
    verify_sig(&cert, HashAlg::Sha256, digest, sig)
}

/// Seconds since the Unix epoch, 0 before it.
pub(crate) fn unix_secs(t: std::time::SystemTime) -> u64 {
    t.duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// `YYYY-MM-DDThh:mm:ssZ` (UTC) of a Unix time.
#[must_use]
pub fn iso_utc(secs: u64) -> String {
    let d = pdf::civil_from_unix(secs);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        d.0, d.1, d.2, d.3, d.4, d.5
    )
}

/// Kind of document being signed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentKind {
    /// PDF (PAdES).
    Pdf,
    /// `.docx/.xlsx/.pptx` package (ECMA-376 Part 2 §12).
    Ooxml,
}

impl DocumentKind {
    /// Sniffs the kind from the first bytes (`%PDF` / ZIP `PK`).
    #[must_use]
    pub fn sniff(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"%PDF") {
            Some(Self::Pdf)
        } else if bytes.starts_with(b"PK") {
            Some(Self::Ooxml)
        } else {
            None
        }
    }
}

/// A signature waiting for its value: phase 1 of two-phase signing
/// (browser + remote service, or any asynchronous signer).
#[allow(clippy::large_enum_variant)] // short-lived, one per signing
pub enum PreparedSignature {
    /// PDF with `/Contents` reserved (PAdES).
    Pdf(pdf::PreparedPdf),
    /// OOXML package with `SignedInfo` computed (ECMA-376 Part 2 §12).
    Ooxml(ooxml::PreparedOoxml),
}

impl PreparedSignature {
    /// Prepares a signature of `bytes` by `cert_der` (+ intermediates).
    pub fn prepare(
        bytes: &[u8],
        cert_der: &[u8],
        chain: &[Vec<u8>],
        opts: &pdf::SignOptions,
    ) -> Result<Self> {
        match DocumentKind::sniff(bytes) {
            Some(DocumentKind::Pdf) => {
                Ok(Self::Pdf(pdf::prepare_pdf(bytes, cert_der, chain, opts)?))
            }
            Some(DocumentKind::Ooxml) => Ok(Self::Ooxml(ooxml::prepare_ooxml_line(
                bytes,
                cert_der,
                chain,
                opts.time,
                opts.signature_line.as_ref(),
            )?)),
            None => Err(SignError::Unsupported(
                "only PDF and OOXML files can be signed".into(),
            )),
        }
    }

    /// SHA-256 digest to sign (PKCS#1 v1.5).
    pub fn digest(&self) -> Result<[u8; 32]> {
        match self {
            Self::Pdf(p) => p.digest(),
            Self::Ooxml(p) => Ok(p.digest()),
        }
    }

    /// Bytes an RFC 3161 time-stamp must cover for `signature`.
    #[must_use]
    pub fn timestamp_message(&self, signature: &[u8]) -> Vec<u8> {
        match self {
            Self::Pdf(_) => signature.to_vec(),
            Self::Ooxml(p) => p.timestamp_message(signature),
        }
    }

    /// Phase 2: embeds the signature value (and optional token).
    pub fn finish(self, signature: &[u8], timestamp_token: Option<&[u8]>) -> Result<Vec<u8>> {
        match self {
            Self::Pdf(p) => p.finish(signature, timestamp_token),
            Self::Ooxml(p) => p.finish(signature, timestamp_token),
        }
    }
}

/// Signs `bytes` (PDF or OOXML, sniffed) with `signer`, adding a signature
/// time-stamp when `tsa` is given.
pub fn sign_document(
    bytes: &[u8],
    signer: &dyn Signer,
    opts: &pdf::SignOptions,
    tsa: Option<&dyn timestamp::TimestampClient>,
) -> Result<Vec<u8>> {
    let prepared =
        PreparedSignature::prepare(bytes, signer.certificate_der(), &signer.chain_der(), opts)?;
    let signature = signer.sign_sha256(&prepared.digest()?)?;
    let token = match tsa {
        Some(client) => {
            let message = prepared.timestamp_message(&signature);
            Some(timestamp::timestamp(
                client,
                &message,
                timestamp::fresh_nonce(&message),
            )?)
        }
        None => None,
    };
    prepared.finish(&signature, token.as_deref())
}

pub mod report;
pub mod testing;
