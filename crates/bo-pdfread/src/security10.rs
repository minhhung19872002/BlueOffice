//! The document's security for Secure Document › Security Properties (BlueEditor round 10):
//! the standard security handler's encryption dictionary (ISO 32000-1 §7.6.1 Table 20, §7.6.3
//! Table 21 and Table 22 user access permissions, §7.6.5 crypt filters; ISO 32000-2 §7.6.4.4
//! AES-256 with `/V 5 /R 6`).
use crate::PdfDocument;
use lopdf::Object;

/// How the file is encrypted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecurityInfo {
    /// Security handler (`Standard` for passwords).
    pub filter: String,
    /// "256-bit AES", "128-bit AES", "128-bit RC4", "40-bit RC4".
    pub algorithm: String,
    /// The `/P` user access permissions (bit 3 print, 4 modify, 5 copy, 6 annotate, 9 fill
    /// in forms, 11 assemble, 12 print in high quality).
    pub permissions: i32,
}

impl PdfDocument {
    /// The encryption of the file as opened, `None` when it is not encrypted.
    pub fn security_info(&self) -> Option<SecurityInfo> {
        let doc = &self.doc;
        let enc = doc.trailer_ref().get(b"Encrypt").ok()?;
        let d = crate::resolve(doc, enc).as_dict().ok()?;
        let int = |k: &[u8]| d.get(k).ok().and_then(|o| o.as_i64().ok());
        let v = int(b"V").unwrap_or(0);
        let length = int(b"Length").unwrap_or(40);
        // `StdCF` for passwords; the public-key handler has a name of its own.
        let filter = d.get(b"StmF").and_then(Object::as_name);
        let filter = filter.unwrap_or(b"StdCF");
        let cfm = d
            .get(b"CF")
            .ok()
            .map(|o| crate::resolve(doc, o))
            .and_then(|o| o.as_dict().ok())
            .and_then(|cf| cf.get(filter).ok())
            .map(|o| crate::resolve(doc, o))
            .and_then(|o| o.as_dict().ok())
            .and_then(|s| s.get(b"CFM").and_then(Object::as_name).ok())
            .map(<[u8]>::to_vec);
        let algorithm = match (v, cfm.as_deref()) {
            (5, _) | (_, Some(b"AESV3")) => "256-bit AES".to_owned(),
            (_, Some(b"AESV2")) => "128-bit AES".to_owned(),
            (1, _) => "40-bit RC4".to_owned(),
            _ => format!("{length}-bit RC4"),
        };
        Some(SecurityInfo {
            filter: d
                .get(b"Filter")
                .and_then(Object::as_name)
                .map(|n| String::from_utf8_lossy(n).into_owned())
                .unwrap_or_default(),
            algorithm,
            // Those of a certificate are in its envelope.
            permissions: (int(b"P").and_then(|p| i32::try_from(p).ok()))
                .or(self.edit.held)
                .unwrap_or(-1),
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::{standard_fonts, PdfDocument, Permissions};

    fn pdf() -> Vec<u8> {
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>",
        ];
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut offs = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offs.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
        }
        let x = out.len();
        out.extend_from_slice(b"xref\n0 4\n0000000000 65535 f \n");
        for o in offs {
            out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!("trailer\n<< /Size 4 /Root 1 0 R >>\nstartxref\n{x}\n%%EOF\n").as_bytes(),
        );
        out
    }

    #[test]
    fn security_properties_read_the_encryption() {
        let mut d = PdfDocument::open(pdf(), standard_fonts()).expect("opens");
        assert_eq!(d.security_info(), None);
        let allow = Permissions {
            print: true,
            modify: false,
            copy: false,
            annotate: true,
            assemble: false,
        };
        d.set_protection("u", "o", allow, true).expect("protects");
        let bytes = d.save().expect("saves");
        let e = PdfDocument::open_with_password(bytes, standard_fonts(), "u").expect("opens");
        let info = e.security_info().expect("encrypted");
        assert_eq!(info.algorithm, "256-bit AES");
        assert_eq!(info.filter, "Standard");
        assert!(
            info.permissions & (1 << 2) != 0,
            "print {:b}",
            info.permissions
        );
        assert!(
            info.permissions & (1 << 4) == 0,
            "copy {:b}",
            info.permissions
        );
    }

    #[test]
    fn forty_bit_files_open_on_demand_without_asking() {
        // As Adobe writes them: `/V 1 /R 3 /Length 40`, a key length that does not belong to
        // version 1 but does no harm; an owner password only.
        let made = |user: &str| {
            let mut d = lopdf::Document::load_mem(&pdf()).expect("loads");
            let id = lopdf::Object::string_literal("0123456789abcdef");
            d.trailer.set("ID", vec![id.clone(), id]);
            let mut info = lopdf::Dictionary::new();
            info.set("Title", lopdf::Object::string_literal("Secret title"));
            let title = d.add_object(info);
            d.trailer.set("Info", title);
            let v = lopdf::EncryptionVersion::V2 {
                document: &d,
                owner_password: "o",
                user_password: user,
                key_length: 40,
                permissions: lopdf::Permissions::all(),
            };
            let state = lopdf::EncryptionState::try_from(v).expect("key");
            d.encrypt(&state).expect("encrypts");
            let id = d
                .trailer
                .get(b"Encrypt")
                .and_then(lopdf::Object::as_reference);
            let e = d.get_object_mut(id.expect("indirect")).expect("dictionary");
            e.as_dict_mut().expect("dictionary").set("V", 1);
            let mut out = Vec::new();
            d.save_to(&mut out).expect("writes");
            out
        };
        let bytes = made("");
        assert!(!PdfDocument::needs_password(&bytes));
        let mut d = PdfDocument::open(bytes, standard_fonts()).expect("opens");
        assert_eq!(d.title().as_deref(), Some("Secret title"));
        assert!(d.is_encrypted() && !d.fully_loaded());
        // Edited and saved it stays encrypted, and reads back.
        d.set_info("Title", "Other").expect("edits");
        let saved = d.save().expect("saves");
        let e = PdfDocument::open(saved, standard_fonts()).expect("opens again");
        assert!(e.is_encrypted());
        assert_eq!(e.title().as_deref(), Some("Other"));
        // With a user password it asks, at once, and takes either password.
        let bytes = made("u");
        assert!(PdfDocument::needs_password(&bytes));
        let with = |p: &str| PdfDocument::open_with_password(bytes.clone(), standard_fonts(), p);
        assert!(with("x").is_err());
        assert_eq!(
            with("u").expect("opens").title().as_deref(),
            Some("Secret title")
        );
    }
}
