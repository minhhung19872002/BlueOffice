//! Opening files protected by a user password (standard security handler, ISO 32000-1
//! §7.6.3–7.6.4; ISO 32000-2 §7.6.4.4 for AES-256).
//!
//! `lopdf` decrypts only files whose user password is empty. For other passwords the bytes are
//! loaded as if unencrypted (the trailer's `/Encrypt` and the `/ObjStm` type names are renamed
//! in place, which keeps every offset valid), then every object is decrypted with the key the
//! password gives and the object streams are unpacked.
use lopdf::encryption::{decrypt_object, PasswordAlgorithm};
use lopdf::{Dictionary, Document, EncryptionState, Object, ObjectId};

const ENCRYPT: &[u8] = b"/Encrypt";
const ENCRYPT_HIDDEN: &[u8] = b"/Encryp_";
const OBJSTM: &[u8] = b"/ObjStm";
const OBJSTM_HIDDEN: &[u8] = b"/ObjSt_";

/// Rename `/Encrypt` when it is followed by a reference (the trailer key, not
/// `/EncryptMetadata`) and every `/ObjStm`.
fn disguise(bytes: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    let mut i = 0;
    while i + ENCRYPT.len() < out.len() {
        if out[i..].starts_with(ENCRYPT) {
            let next = out[i + ENCRYPT.len()];
            if next.is_ascii_whitespace() || next.is_ascii_digit() || next == b'<' {
                out[i..i + ENCRYPT.len()].copy_from_slice(ENCRYPT_HIDDEN);
            }
            i += ENCRYPT.len();
        } else if out[i..].starts_with(OBJSTM) {
            out[i..i + OBJSTM.len()].copy_from_slice(OBJSTM_HIDDEN);
            i += OBJSTM.len();
        } else {
            i += 1;
        }
    }
    out
}

/// Load `bytes` (starting at `%PDF-`) decrypted with `password`. The result looks like a file
/// `lopdf` opened with an empty user password: objects decrypted, `/Encrypt` kept in the
/// trailer and objects, `encryption_state` set.
pub(crate) fn load(bytes: &[u8], password: &str) -> Result<Document, String> {
    let (mut doc, enc_id) = raw(bytes)?;
    let state = unlock(&mut doc, enc_id, password)?;
    open_all(&mut doc, enc_id, state);
    Ok(doc)
}

/// [`load`] with the key already found (`store.rs`).
pub(crate) fn load_with(bytes: &[u8], state: EncryptionState) -> Result<Document, String> {
    let (mut doc, enc_id) = raw(bytes)?;
    open_all(&mut doc, enc_id, state);
    Ok(doc)
}

/// Every object as it stands in the file, and the encryption dictionary's id.
fn raw(bytes: &[u8]) -> Result<(Document, ObjectId), String> {
    let mut doc = crate::store::load_whole(&disguise(bytes))?;
    let hidden = ENCRYPT_HIDDEN[1..].to_vec();
    let enc = doc
        .trailer
        .remove(&hidden)
        .ok_or("the document is not encrypted")?;
    // A direct dictionary becomes an object of its own (lopdf reads it by reference).
    let enc_id = match enc {
        Object::Reference(id) => id,
        Object::Dictionary(d) => {
            let id = (doc.objects.keys().map(|k| k.0).max().unwrap_or(0) + 1, 0);
            doc.objects.insert(id, Object::Dictionary(d));
            id
        }
        _ => return Err("bad /Encrypt".into()),
    };
    doc.trailer.set("Encrypt", Object::Reference(enc_id));
    Ok((doc, enc_id))
}

/// The error of [`unlock`] when the dictionary is fine and the password is not.
pub(crate) const WRONG: &str = "the password is not correct";

/// The key `password` gives. `doc` needs its trailer and the encryption dictionary only.
pub(crate) fn unlock(
    doc: &mut Document,
    enc_id: ObjectId,
    password: &str,
) -> Result<EncryptionState, String> {
    if let Some(Object::Dictionary(d)) = doc.objects.get_mut(&enc_id) {
        settle(d);
    }
    let algorithm = PasswordAlgorithm::try_from(&*doc).map_err(|e| e.to_string())?;
    let pw = algorithm
        .sanitize_password(password)
        .map_err(|e| e.to_string())?;
    doc.authenticate_raw_password(&pw)
        .map_err(|_| WRONG.to_owned())?;
    EncryptionState::decode(doc, &pw).map_err(|e| e.to_string())
}

/// Whether `password` is the permissions password (§7.6.3.4 Algorithm 7); `doc` as for
/// [`unlock`].
pub(crate) fn is_owner(doc: &mut Document, enc_id: ObjectId, password: &str) -> bool {
    if let Some(Object::Dictionary(d)) = doc.objects.get_mut(&enc_id) {
        settle(d);
    }
    PasswordAlgorithm::try_from(&*doc)
        .ok()
        .and_then(|a| a.sanitize_password(password).ok())
        .is_some_and(|pw| doc.authenticate_raw_owner_password(&pw).is_ok())
}

/// What `lopdf` refuses although readers take it.
fn settle(d: &mut Dictionary) {
    let int = |d: &Dictionary, k: &[u8]| d.get(k).and_then(Object::as_i64).ok();
    // AES-256 (revision 5 and 6) hashes are 48 bytes; some writers pad /O and /U to 127.
    if int(d, b"R").is_some_and(|r| r >= 5) {
        for k in [&b"O"[..], b"U"] {
            if let Ok(Object::String(v, _)) = d.get_mut(k) {
                v.truncate(48);
            }
        }
    }
    // /Length says the key's length in bits for V 2 (some writers: in bytes) and is fixed for
    // the others (ISO 32000-1, Table 20), where files have it all the same: `/V 1 /Length 40`.
    let length = int(d, b"Length");
    match (int(d, b"V"), length) {
        (Some(1), Some(_)) => {
            d.remove(b"Length");
        }
        (Some(2), Some(n @ 5..=16)) => d.set("Length", n * 8),
        (Some(4), n) if n != Some(128) => d.set("Length", 128),
        (Some(5), n) if n != Some(256) => d.set("Length", 256),
        _ => {}
    }
}

/// Decrypt every object of `doc` and unpack its object streams.
fn open_all(doc: &mut Document, enc_id: ObjectId, state: EncryptionState) {
    let mut packed = Vec::new();
    for (&id, o) in &mut doc.objects {
        if id == enc_id {
            continue;
        }
        let _ = decrypt_object(&state, id, o);
        if let Object::Stream(s) = o {
            if s.dict.get(b"Type").and_then(Object::as_name).ok() == Some(&OBJSTM_HIDDEN[1..]) {
                s.dict.set("Type", Object::Name(OBJSTM[1..].to_vec()));
                packed.push(id);
            }
        }
    }
    for id in packed {
        let objects = match doc.objects.get(&id) {
            Some(Object::Stream(s)) => crate::store::unpack(s).map(|u| u.0),
            _ => None,
        };
        for (k, v) in objects.into_iter().flatten() {
            doc.objects.entry(k).or_insert(v);
        }
    }
    doc.max_id = doc.objects.keys().map(|k| k.0).max().unwrap_or(0);
    doc.encryption_state = Some(state);
}
