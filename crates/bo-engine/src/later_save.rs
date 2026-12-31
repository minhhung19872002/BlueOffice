//! An open file as it was at one moment, written while the engine goes on: a recovery copy of
//! a big file takes seconds, and typing must not wait for it.

use std::sync::Arc;

use bo_model::sheet::Workbook;
use bo_model::slide::Presentation;
use bo_model::Document;

use crate::{inspect, variant, EngineError, Result};

/// What is done to a package once its parts are written.
pub(crate) struct Packing {
    pub(crate) file_variant: Option<variant::Variant>,
    pub(crate) save_variant: Option<variant::Variant>,
    pub(crate) legacy_vba: Option<bo_binary::vba::LegacyProject>,
    pub(crate) props: crate::props::PropsState,
    pub(crate) scrub: inspect::package::Scrub,
    pub(crate) sec: crate::security::FileSecurity,
    pub(crate) signed: Option<crate::signed_file::SignedFile>,
    pub(crate) password: Option<String>,
    /// A recovery copy: what the original has that was not read.
    pub(crate) losses: Option<String>,
}

impl Packing {
    pub(crate) fn finish(&self, bytes: Vec<u8>) -> Result<Vec<u8>> {
        let bytes = match (&self.legacy_vba, self.save_variant.or(self.file_variant)) {
            // A project from a legacy file: the writer's package has none; it is added to a
            // macro-enabled target, then the package is re-typed as the target.
            (Some(p), Some(v)) => {
                let bytes = if v.macros() {
                    variant::attach_vba(&bytes, &p.bin)?
                } else {
                    bytes
                };
                variant::convert(&bytes, v)?.bytes
            }
            _ => match self.save_variant {
                Some(v) if Some(v) != self.file_variant => variant::convert(&bytes, v)?.bytes,
                _ => bytes,
            },
        };
        let bytes = self.props.apply(bytes)?;
        let bytes = inspect::package::scrub(&bytes, &self.scrub)?;
        crate::signed_file::settle(self.sec.apply(bytes)?, self.signed.as_ref())
    }

    /// [MS-OFFCRYPTO] §2.3.4.10 Agile Encryption (AES-256 / SHA-512) with the save password.
    pub(crate) fn lock(&self, bytes: Vec<u8>) -> Result<Vec<u8>> {
        match &self.password {
            Some(pw) => {
                bo_crypto::encrypt(&bytes, pw).map_err(|e| EngineError::Crypto(e.to_string()))
            }
            None => Ok(bytes),
        }
    }

    /// The `.docx` package of `doc`, not encrypted.
    pub(crate) fn document(&mut self, doc: &Document) -> Result<Vec<u8>> {
        // Round 28: copies drawn with baked picture effects, as the reference saves them.
        let baked = crate::fxbake28::with_copies(doc);
        let doc = baked.as_ref().unwrap_or(doc);
        // Comment parts go only once the comments are gone.
        self.scrub.comments &= doc.comments.is_empty();
        self.finish(bo_docx::write_docx(doc)?)
    }
}

enum Content {
    Document(Box<Document>),
    Slides(Box<Presentation>),
    /// Shared with the engine: only a change made before this is written or dropped copies
    /// the cells, once.
    Workbook(Arc<Workbook>, Option<Vec<u8>>),
}

/// What a file is made of ([`crate::Engine::save_docx_later`] and the like).
pub struct PendingSave {
    content: Content,
    packing: Packing,
}

impl PendingSave {
    pub(crate) fn workbook(wb: Arc<Workbook>, app: Option<Vec<u8>>, packing: Packing) -> Self {
        Self {
            content: Content::Workbook(wb, app),
            packing,
        }
    }

    /// The bytes of the file.
    pub fn write(self) -> Result<Vec<u8>> {
        self.package().and_then(|(bytes, p)| p.lock(bytes))
    }

    /// The package not encrypted, and what is left to do to it.
    pub(crate) fn package(self) -> Result<(Vec<u8>, Packing)> {
        let mut p = self.packing;
        let bytes = match self.content {
            Content::Document(doc) => p.document(&doc)?,
            Content::Slides(pres) => p.finish(bo_pptx::write_pptx(&pres)?)?,
            Content::Workbook(wb, app) => {
                let bytes = bo_xlsx::write_xlsx_with_app(&wb, app)
                    .map_err(|e| EngineError::Sheet(e.to_string()))?;
                // From now on a change copies nothing.
                drop(wb);
                let bytes = match &p.losses {
                    Some(list) => crate::sheet::recovery::with_list(&bytes, list)?,
                    None => bytes,
                };
                p.finish(bytes)?
            }
        };
        Ok((bytes, p))
    }
}

impl crate::Engine {
    pub(crate) fn packing(&self) -> Packing {
        Packing {
            file_variant: self.file_variant,
            save_variant: self.save_variant,
            legacy_vba: self.legacy_vba.clone(),
            props: self.props.clone(),
            scrub: self.scrub.clone(),
            sec: self.sec.clone(),
            signed: self.signed.clone(),
            password: self.save_password.clone(),
            losses: None,
        }
    }

    /// The document as [`crate::Engine::save_docx`] would write it now, to be written on
    /// another thread while this engine is used.
    pub fn save_docx_later(&self) -> Result<PendingSave> {
        let doc = self.document_to_save()?.into_owned();
        Ok(PendingSave {
            content: Content::Document(Box::new(doc)),
            packing: self.packing(),
        })
    }

    /// The same for [`crate::Engine::save_pptx`].
    pub fn save_pptx_later(&self) -> Result<PendingSave> {
        let pres = self.slides_to_save(&std::collections::BTreeMap::new())?;
        Ok(PendingSave {
            content: Content::Slides(Box::new(pres.into_owned())),
            packing: self.packing(),
        })
    }
}

impl crate::SheetEngine {
    /// The workbook as [`crate::SheetEngine::save`] would write it as `.xlsx` now, to be
    /// written on another thread while this engine is used.
    pub fn save_later(&mut self) -> Result<PendingSave> {
        self.with_shared_views(|e| {
            e.refresh_for_file();
            e.shared()
        })
    }

    /// The same as a recovery copy, which knows what the original has that was not read
    /// (`save("recovery")`).
    pub fn save_recovery_later(&mut self) -> Result<PendingSave> {
        let mut later = self.save_later()?;
        later.packing.losses = self.unread_list();
        Ok(later)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Engine, SheetEngine};

    fn on_the_side(later: PendingSave) -> Vec<u8> {
        let written = std::thread::spawn(move || later.write()).join();
        written.expect("thread").expect("written")
    }

    fn book() -> SheetEngine {
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("a.xlsx").expect("new");
        e.set_input(0, 0, 0, "before").expect("typed");
        e
    }

    #[test]
    fn a_workbook_is_written_as_it_was() {
        let mut e = book();
        let at_once = e.save("xlsx", 0).expect("saved");
        let later = e.save_later().expect("open");
        e.set_input(0, 0, 0, "after").expect("typed");
        assert_eq!(on_the_side(later), at_once);
        assert_ne!(e.save("xlsx", 0).expect("saved"), at_once);
        assert!(e.undo().expect("undo"));
        assert_eq!(e.save("xlsx", 0).expect("saved"), at_once);
    }

    #[test]
    fn cells_are_copied_only_for_a_change_meanwhile() {
        let mut e = book();
        let later = e.save_later().expect("open");
        let Content::Workbook(held, _) = &later.content else {
            panic!("a workbook");
        };
        // The engine and the pending file.
        assert_eq!(Arc::strong_count(held), 2);
        e.set_input(0, 1, 0, "x").expect("typed");
        assert_eq!(Arc::strong_count(held), 1);
    }

    #[test]
    fn a_document_is_written_as_it_was() {
        let mut e = Engine::with_bundled_fonts();
        e.new_document("a.docx").expect("new");
        let typed = r#"{"cmd":"insertText","text":"before"}"#;
        e.command_json(typed).expect("typed");
        let at_once = e.save_docx().expect("saved");
        let later = e.save_docx_later().expect("open");
        e.command_json(&typed.replace("before", "after"))
            .expect("typed");
        assert_eq!(on_the_side(later), at_once);
        assert_ne!(e.save_docx().expect("saved"), at_once);
    }

    #[test]
    fn a_presentation_is_written_as_it_was() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/corpus/slide/slide-action-links.pptx"
        );
        let mut e = Engine::with_bundled_fonts();
        e.open(&std::fs::read(path).expect("file"), "a.pptx")
            .expect("opens");
        let at_once = e.save_pptx().expect("saved");
        let later = e.save_pptx_later().expect("open");
        e.slide_command_json(r#"{"cmd":"deleteSlide","index":0}"#)
            .expect("deleted");
        assert_eq!(on_the_side(later), at_once);
        assert_ne!(e.save_pptx().expect("saved"), at_once);
    }

    #[test]
    fn nothing_open_is_an_error() {
        let e = Engine::with_bundled_fonts();
        assert!(e.save_docx_later().is_err());
        assert!(e.save_pptx_later().is_err());
        assert!(SheetEngine::with_bundled_fonts().save_later().is_err());
    }
}
