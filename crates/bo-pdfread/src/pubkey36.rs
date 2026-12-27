//! Files protected for the holders of certificates (public-key security handler, ISO 32000-1
//! §7.6.4; ISO 32000-2 §7.6.5): `/Filter /Adobe.PubSec`. Each recipient list is a CMS envelope
//! with a 20-byte seed, the same in all of them, and the permissions of those recipients; the
//! file key is a hash over the seed and the envelopes. Opening and making envelopes takes keys
//! and certificates (`bo-sign`): here only what was inside one is used, given in the place of a
//! password ([`certificate_password`]).
use crate::source::Bytes;
use crate::store::Document;
use crate::{sound36, Cipher, PdfDocument, Permissions};
use lopdf::encryption::crypt_filters::{
    Aes128CryptFilter, Aes256CryptFilter, CryptFilter, IdentityCryptFilter, Rc4CryptFilter,
};
use lopdf::encryption::DecryptionError;
use lopdf::{Dictionary, EncryptionState, EncryptionVersion, Object, ObjectId, StringFormat};
use sha2::Digest as _;
use std::collections::BTreeMap;
use std::sync::Arc;

/// The handler, and the entry of the crypt filters that keeps the encryption dictionary.
const HANDLER: &[u8] = b"Adobe.PubSec";
/// The crypt filter written.
const FILTER: &[u8] = b"DefaultCryptFilter";
/// How the content of an envelope starts in the place of a password.
const PASSWORD: &str = "cert:";
/// Deepest nesting of arrays and dictionaries in the encryption dictionary.
const DEEP: u32 = 8;

/// Seed and permissions, the content of an envelope.
pub type Secret = [u8; 24];

/// What to give as the password of a file whose envelope had `content` in it. `None`: not the
/// content of such an envelope.
#[must_use]
pub fn certificate_password(content: &[u8]) -> Option<String> {
    use std::fmt::Write as _;
    let content: &Secret = content.try_into().ok()?;
    // Not moved while it is written: that would leave copies behind.
    let mut out = String::with_capacity(PASSWORD.len() + 2 * content.len());
    out.push_str(PASSWORD);
    for b in content {
        let _ = write!(out, "{b:02x}");
    }
    Some(out)
}

/// The content of an envelope for recipients who may do what `allow` says (`None`: everything,
/// the protection included).
#[must_use]
pub fn certificate_secret(seed: &[u8; 20], allow: Option<Permissions>) -> Secret {
    // Bit 1 is set; bit 2: everything is allowed (Table 24).
    let bits = allow.map_or(u32::MAX, |a| a.flags().bits() as u32 | 0xFFFF_F0C0);
    let bits = if allow.is_some() { bits & !3 | 1 } else { bits };
    let mut out = [0; 24];
    out[..20].copy_from_slice(seed);
    out[20..].copy_from_slice(&bits.to_be_bytes());
    out
}

fn secret_of(password: &str) -> Option<Secret> {
    let hex = password.strip_prefix(PASSWORD)?.as_bytes();
    let mut out = [0; 24];
    if hex.len() != 2 * out.len() {
        return None;
    }
    for (o, h) in out.iter_mut().zip(hex.chunks(2)) {
        *o = u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()?;
    }
    Some(out)
}

/// The permissions in `secret`: high byte first, as writers do; where the unused high bits say
/// that it is the other way round, low byte first.
fn bits_of(secret: &Secret) -> i32 {
    let b = [secret[20], secret[21], secret[22], secret[23]];
    if b[..2] != [0xFF; 2] && b[2..] == [0xFF; 2] {
        i32::from_le_bytes(b)
    } else {
        i32::from_be_bytes(b)
    }
}

/// What the recipient whose envelope gave `password` may do (`/P` bits, Table 24): `None`:
/// everything. The outer `None`: not such a password.
pub(crate) fn held(password: &str) -> Option<Option<i32>> {
    let bits = bits_of(&secret_of(password)?);
    Some((bits & 2 == 0).then_some(bits))
}

/// Whether `d` is an encryption dictionary of this handler.
pub(crate) fn is_ours(d: &Dictionary) -> bool {
    let name = |k: &[u8]| d.get(k).and_then(Object::as_name).unwrap_or_default();
    name(b"Filter") == HANDLER || name(b"SubFilter").starts_with(b"adbe.pkcs7.s")
}

/// `o` with what it refers to in the place of the references.
pub(crate) fn inlined<'a>(
    o: &Object,
    get: &dyn Fn(ObjectId) -> Option<&'a Object>,
    deep: u32,
) -> Object {
    if deep > DEEP {
        return Object::Null;
    }
    match o {
        Object::Reference(r) => get(*r).map_or(Object::Null, |o| inlined(o, get, deep + 1)),
        Object::Array(a) => Object::Array(a.iter().map(|o| inlined(o, get, deep + 1)).collect()),
        Object::Dictionary(d) => {
            let mut out = Dictionary::new();
            for (k, v) in d {
                out.set(k.clone(), inlined(v, get, deep + 1));
            }
            Object::Dictionary(out)
        }
        o => o.clone(),
    }
}

/// A cipher with its own key: lopdf only makes keys of passwords.
struct Keyed {
    cipher: Arc<dyn CryptFilter>,
    key: Vec<u8>,
}

impl std::fmt::Debug for Keyed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The key stays out of logs.
        f.debug_struct("Keyed").finish_non_exhaustive()
    }
}

impl CryptFilter for Keyed {
    fn method(&self) -> &[u8] {
        self.cipher.method()
    }

    fn compute_key(&self, _: &[u8], id: ObjectId) -> Result<Vec<u8>, DecryptionError> {
        self.cipher.compute_key(&self.key, id)
    }

    fn encrypt(&self, key: &[u8], data: &[u8]) -> Result<Vec<u8>, DecryptionError> {
        self.cipher.encrypt(key, data)
    }

    fn decrypt(&self, key: &[u8], data: &[u8]) -> Result<Vec<u8>, DecryptionError> {
        self.cipher.decrypt(key, data)
    }
}

/// The encryption dictionary, which lopdf only writes for passwords, as a crypt filter no name
/// in the file asks for.
#[derive(Debug)]
struct Written(Vec<u8>);

impl CryptFilter for Written {
    fn method(&self) -> &[u8] {
        &self.0
    }

    fn compute_key(&self, _: &[u8], _: ObjectId) -> Result<Vec<u8>, DecryptionError> {
        Ok(Vec::new())
    }

    fn encrypt(&self, _: &[u8], data: &[u8]) -> Result<Vec<u8>, DecryptionError> {
        Ok(data.to_vec())
    }

    fn decrypt(&self, _: &[u8], data: &[u8]) -> Result<Vec<u8>, DecryptionError> {
        Ok(data.to_vec())
    }
}

/// The encryption dictionary to write for `state`.
pub(crate) fn dictionary(state: &EncryptionState) -> Result<Dictionary, String> {
    match state.crypt_filters().get(HANDLER) {
        Some(w) => crate::store::dictionary_of(w.method()).ok_or_else(|| "bad /Encrypt".into()),
        None => state.encode().map_err(|e| e.to_string()),
    }
}

/// `lopdf::Document::encrypt` with [`dictionary`].
pub(crate) fn encrypt(doc: &mut lopdf::Document, state: &EncryptionState) -> Result<(), String> {
    let d = dictionary(state)?;
    for (&id, o) in &mut doc.objects {
        lopdf::encryption::encrypt_object(state, id, o).map_err(|e| format!("encrypt: {e}"))?;
    }
    let id = doc.add_object(d);
    doc.trailer.set("Encrypt", Object::Reference(id));
    doc.encryption_state = None;
    Ok(())
}

fn strings(d: &Dictionary, key: &[u8]) -> Vec<Vec<u8>> {
    match d.get(key) {
        Ok(Object::String(s, _)) => vec![s.clone()],
        Ok(Object::Array(a)) => (a.iter())
            .filter_map(|o| o.as_str().ok().map(<[u8]>::to_vec))
            .collect(),
        _ => Vec::new(),
    }
}

/// The crypt filters of `d`: name and dictionary.
fn filters(d: &Dictionary) -> impl Iterator<Item = (&Vec<u8>, &Dictionary)> {
    let cf = d.get(b"CF").and_then(Object::as_dict).ok();
    cf.into_iter()
        .flat_map(Dictionary::iter)
        .filter_map(|(k, v)| Some((k, v.as_dict().ok()?)))
}

/// Every envelope of the encryption dictionary `d` (without references).
pub(crate) fn envelopes_in(d: &Dictionary) -> Vec<Vec<u8>> {
    let mut out = strings(d, b"Recipients");
    for (_, f) in filters(d) {
        out.extend(strings(f, b"Recipients"));
    }
    out
}

/// The first `n` bytes of the hash over the seed and the envelopes (§7.6.4.3.3).
fn key(seed: &[u8], envelopes: &[Vec<u8>], metadata: bool, n: usize, long: bool) -> Vec<u8> {
    fn hash<H: sha2::Digest>(seed: &[u8], envelopes: &[Vec<u8>], metadata: bool) -> Vec<u8> {
        let mut h = H::new();
        h.update(seed);
        for e in envelopes {
            h.update(e);
        }
        if !metadata {
            h.update([0xFF; 4]);
        }
        h.finalize().to_vec()
    }
    let mut k = if long {
        hash::<sha2::Sha256>(seed, envelopes, metadata)
    } else {
        hash::<sha1::Sha1>(seed, envelopes, metadata)
    };
    k.truncate(n);
    k
}

/// The key of a file whose encryption dictionary is `d` (without references).
pub(crate) fn unlock(d: &Dictionary, password: &str) -> Result<EncryptionState, String> {
    let secret = secret_of(password).ok_or(crate::crypt::WRONG)?;
    state(d, &secret[..20])
}

fn state(d: &Dictionary, seed: &[u8]) -> Result<EncryptionState, String> {
    let int = |d: &Dictionary, k: &[u8]| d.get(k).and_then(Object::as_i64).ok();
    let name = |k: &[u8]| {
        d.get(k)
            .and_then(Object::as_name)
            .unwrap_or(b"Identity")
            .to_vec()
    };
    let version = int(d, b"V").unwrap_or(0);
    let whole = |d: &Dictionary| d.get(b"EncryptMetadata").and_then(Object::as_bool).ok();
    let mut metadata = whole(d).unwrap_or(true);
    let mut all: BTreeMap<Vec<u8>, Arc<dyn CryptFilter>> = BTreeMap::new();
    let (streams, texts);
    let mut main = Vec::new();
    if version >= 4 {
        (streams, texts) = (name(b"StmF"), name(b"StrF"));
        for (n, f) in filters(d) {
            let method = f.get(b"CFM").and_then(Object::as_name).unwrap_or_default();
            let cipher: Arc<dyn CryptFilter> = match method {
                b"AESV3" => Arc::new(Aes256CryptFilter),
                b"AESV2" => Arc::new(Aes128CryptFilter),
                b"V2" => Arc::new(Rc4CryptFilter),
                _ => Arc::new(IdentityCryptFilter),
            };
            // In bits here, in bytes for some writers.
            let bits = int(f, b"Length").or_else(|| int(d, b"Length"));
            let len = match (method, bits) {
                (b"AESV3", _) => 32,
                (b"V2", Some(n @ 40..=128)) => n as usize / 8,
                (b"V2", Some(n @ 5..=16)) => n as usize,
                _ => 16,
            };
            let meta = whole(f).unwrap_or(metadata);
            let to = strings(f, b"Recipients");
            let key = key(seed, &to, meta, len, method == b"AESV3");
            if *n == streams {
                metadata = meta;
                main.clone_from(&key);
            }
            all.insert(n.clone(), Arc::new(Keyed { cipher, key }));
        }
        for n in [&streams, &texts] {
            if n == b"Identity" {
                all.insert(n.clone(), Arc::new(IdentityCryptFilter));
            } else if !all.contains_key(n) {
                return Err("bad /Encrypt".into());
            }
        }
    } else {
        // One key for the whole file, RC4.
        let bits = if version == 1 {
            None
        } else {
            int(d, b"Length")
        };
        let len = bits.filter(|n| (40..=128).contains(n)).unwrap_or(40) / 8;
        let to = strings(d, b"Recipients");
        main = key(seed, &to, true, len as usize, false);
        (streams, texts) = (FILTER.to_vec(), FILTER.to_vec());
        all.insert(
            FILTER.to_vec(),
            Arc::new(Keyed {
                cipher: Arc::new(Rc4CryptFilter),
                key: main.clone(),
            }),
        );
    }
    let mut text = Vec::new();
    crate::write::object(&mut text, &Object::Dictionary(d.clone()));
    all.insert(HANDLER.to_vec(), Arc::new(Written(text)));
    // Tells one key from another (`Document::as_it_stands`).
    main.resize(32, 0);
    EncryptionState::try_from(EncryptionVersion::V5 {
        encrypt_metadata: metadata,
        crypt_filters: all,
        file_encryption_key: &main,
        stream_filter: streams,
        string_filter: texts,
        owner_password: "",
        user_password: "",
        permissions: lopdf::Permissions::all(),
    })
    .map_err(|e| e.to_string())
}

impl PdfDocument {
    /// Protect the document for the recipients of `envelopes`, which all have `seed` in them
    /// ([`certificate_secret`]). With one of the AES ciphers.
    pub fn set_certificate_protection(
        &mut self,
        seed: &[u8; 20],
        envelopes: &[Vec<u8>],
        cipher: Cipher,
        encrypt_metadata: bool,
    ) -> Result<(), String> {
        if envelopes.is_empty() {
            return Err("no recipients".into());
        }
        let (v, method, bits) = match cipher {
            Cipher::Aes256 => (5, "AESV3", 256),
            Cipher::Aes128 => (4, "AESV2", 128),
            Cipher::Rc4 => return Err("RC4 is not used for certificates".into()),
        };
        let name = |n: &[u8]| Object::Name(n.to_vec());
        let to = (envelopes.iter())
            .map(|e| Object::String(e.clone(), StringFormat::Hexadecimal))
            .collect();
        let mut f = Dictionary::new();
        f.set("Type", name(b"CryptFilter"));
        f.set("CFM", name(method.as_bytes()));
        f.set("AuthEvent", name(b"DocOpen"));
        f.set("Length", bits);
        f.set("Recipients", Object::Array(to));
        f.set("EncryptMetadata", encrypt_metadata);
        let mut cf = Dictionary::new();
        cf.set(FILTER, f);
        let mut d = Dictionary::new();
        d.set("Filter", name(HANDLER));
        d.set("SubFilter", name(b"adbe.pkcs7.s5"));
        d.set("V", v);
        d.set("Length", bits);
        d.set("CF", cf);
        d.set("StmF", name(FILTER));
        d.set("StrF", name(FILTER));
        d.set("EncryptMetadata", encrypt_metadata);
        let state = state(&d, seed)?;
        // What a password protected so far.
        self.set_protection_with("", "", Permissions::default(), cipher, true)?;
        self.doc.encryption_state = Some(state);
        Ok(())
    }

    /// The envelopes of a file protected for certificates; none for any other file.
    #[must_use]
    pub fn envelopes(path: &std::path::Path) -> Vec<Vec<u8>> {
        #[cfg(not(target_arch = "wasm32"))]
        let bytes = match crate::FileSource::open(path) {
            Ok(f) => Bytes::from_source(Box::new(f)),
            Err(_) => std::fs::read(path).ok().map(Bytes::from),
        };
        // A page in the browser has no files.
        #[cfg(target_arch = "wasm32")]
        let bytes = std::fs::read(path).ok().map(Bytes::from);
        let read = |b: Bytes| {
            let start = sound36::header(&b).ok()?;
            Document::encryption_of(&b, start)
        };
        bytes
            .and_then(read)
            .filter(is_ours)
            .map_or_else(Vec::new, |d| envelopes_in(&d))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{standard_fonts, RenderOptions, SaveOptions};

    const SEED: [u8; 20] = [9; 20];

    fn plain() -> PdfDocument {
        let bytes = crate::edit_tests::pages_pdf(3);
        PdfDocument::open(bytes, standard_fonts()).expect("pdf")
    }

    fn open(bytes: &[u8], password: &str) -> Result<PdfDocument, String> {
        PdfDocument::open_with_password(bytes.to_vec(), standard_fonts(), password)
    }

    fn text(d: &mut PdfDocument) -> String {
        let p = d.render(1, RenderOptions::default()).expect("page");
        p.chars.iter().map(|c| c.text.as_str()).collect()
    }

    fn password(allow: Option<Permissions>) -> String {
        certificate_password(&certificate_secret(&SEED, allow)).expect("password")
    }

    /// Opening an envelope is for `bo-sign`: any bytes stand for one here.
    #[test]
    fn a_file_for_certificates_opens_with_what_was_in_an_envelope() {
        let to = [b"for the owner".to_vec(), b"(for others)\\".to_vec()];
        let some = Permissions {
            print: true,
            modify: false,
            copy: false,
            annotate: false,
            assemble: false,
        };
        let shown = text(&mut plain());
        assert!(!shown.is_empty());
        for (cipher, metadata) in [
            (Cipher::Aes256, true),
            (Cipher::Aes256, false),
            (Cipher::Aes128, true),
            (Cipher::Aes128, false),
        ] {
            let mut d = plain();
            d.set_certificate_protection(&SEED, &to, cipher, metadata)
                .expect("protects");
            let saved = d.save().expect("saves");
            assert_eq!(open(&saved, "").err().as_deref(), Some(crate::LOCKED));
            for wrong in ["", "x", "cert:", "cert:00", &password(None)[..52]] {
                assert!(open(&saved, wrong).is_err(), "{wrong}");
            }
            let mut a = open(&saved, &password(None)).expect("opens");
            assert_eq!(text(&mut a), shown);
            assert!(!a.owner_needed() && a.for_certificates());
            let info = a.security_info().expect("protected");
            assert_eq!(info.filter, "Adobe.PubSec");
            let bits = if cipher == Cipher::Aes256 {
                "256"
            } else {
                "128"
            };
            assert_eq!(info.algorithm, format!("{bits}-bit AES"));
            // An update, and the whole file anew: for the same recipients.
            a.add_caret(0, [50.0, 40.0, 58.0, 52.0], [0, 0, 255], "Me", "seen")
                .expect("comment");
            let update = a.save().expect("saves");
            assert!(update.starts_with(&saved));
            a.delete_pages(&[2]).expect("deletes");
            for (bytes, pages) in [
                (update, 3),
                (a.save().expect("saves"), 2),
                (
                    a.save_full(SaveOptions {
                        object_streams: true,
                        ..SaveOptions::default()
                    })
                    .expect("packs"),
                    2,
                ),
            ] {
                assert!(open(&bytes, "").is_err());
                let mut b = open(&bytes, &password(Some(some))).expect("opens");
                assert_eq!((b.page_count(), text(&mut b)), (pages, shown.clone()));
                assert_eq!(b.annotations().len(), 1);
                let r = b.rights();
                assert!(r.print && !(r.modify || r.copy || r.fill || r.assemble));
                assert!(b.owner_needed() && !b.unlock_rights(&password(None)));
            }
        }
    }

    #[test]
    fn permissions_are_read_in_either_order() {
        let none = Permissions {
            print: false,
            modify: false,
            copy: false,
            annotate: false,
            assemble: false,
        };
        let s = certificate_secret(&SEED, Some(none));
        let mut turned = s;
        turned[20..].reverse();
        assert_eq!(bits_of(&s), bits_of(&turned));
        assert_eq!(bits_of(&s) & 0b1111_1111, 0b1100_0001);
        assert_eq!(held(&password(None)), Some(None));
        assert_eq!(held("secret"), None);
        assert_eq!(certificate_password(b"short"), None);
        // A key does not show in what is printed for debugging.
        let key = Keyed {
            cipher: Arc::new(IdentityCryptFilter),
            key: vec![77; 32],
        };
        assert!(!format!("{key:?}").contains("77"));
    }

    #[test]
    fn the_envelopes_are_found_without_a_key() {
        let mut d = plain();
        let to = [b"one".to_vec(), b"two".to_vec()];
        d.set_certificate_protection(&SEED, &to, Cipher::Aes256, true)
            .expect("protects");
        let p = std::env::temp_dir().join(format!("bo-pubkey36-{}.pdf", std::process::id()));
        std::fs::write(&p, d.save().expect("saves")).expect("written");
        assert_eq!(PdfDocument::envelopes(&p), to);
        std::fs::write(&p, plain().save().expect("saves")).expect("written");
        assert!(PdfDocument::envelopes(&p).is_empty());
        std::fs::remove_file(&p).expect("removed");
    }
}
