//! A workbook as it was at one moment, written while the engine goes on: a recovery copy of a
//! million cells takes seconds, and typing must not wait for it.

use super::SheetEngine;
use crate::{EngineError, Result};
use bo_model::sheet::Workbook;
use std::sync::Arc;

/// What a `.xlsx` file is made of ([`SheetEngine::save_later`]). The cells are shared with the
/// engine: only a change made before this is written or dropped copies them, once.
pub struct PendingSave {
    wb: Arc<Workbook>,
    app: Option<Vec<u8>>,
    file_variant: Option<crate::variant::Variant>,
    save_variant: Option<crate::variant::Variant>,
    legacy_vba: Option<bo_binary::vba::LegacyProject>,
    props: crate::props::PropsState,
    scrub: crate::inspect::package::Scrub,
    sec: crate::security::FileSecurity,
    password: Option<String>,
}

impl PendingSave {
    /// The bytes of the `.xlsx` file; `flat`: as Flat OPC, not encrypted.
    pub fn write(self, flat: bool) -> Result<Vec<u8>> {
        let bytes = bo_xlsx::write_xlsx_with_app(&self.wb, self.app)
            .map_err(|e| EngineError::Sheet(e.to_string()))?;
        // The cells are not needed any more: a change made from now on copies nothing.
        drop(self.wb);
        let bytes = match (&self.legacy_vba, self.save_variant.or(self.file_variant)) {
            // A project from a legacy file: added to a macro-enabled target.
            (Some(p), Some(v)) => {
                let bytes = if v.macros() {
                    crate::variant::attach_vba(&bytes, &p.bin)?
                } else {
                    bytes
                };
                crate::variant::convert(&bytes, v)?.bytes
            }
            _ => match self.save_variant {
                Some(v) if Some(v) != self.file_variant => {
                    crate::variant::convert(&bytes, v)?.bytes
                }
                _ => bytes,
            },
        };
        let bytes = self.props.apply(bytes)?;
        let bytes = crate::inspect::package::scrub(&bytes, &self.scrub)?;
        let bytes = self.sec.apply(bytes)?;
        if flat {
            return bo_opc::flat::zip_to_flat(&bytes)
                .map_err(|e| EngineError::Format(e.to_string()));
        }
        match &self.password {
            // [MS-OFFCRYPTO] §2.3.4.10 Agile Encryption (AES-256 / SHA-512).
            Some(pw) => {
                bo_crypto::encrypt(&bytes, pw).map_err(|e| EngineError::Crypto(e.to_string()))
            }
            None => Ok(bytes),
        }
    }
}

impl SheetEngine {
    /// The workbook as [`SheetEngine::save`] would write it now, to be written on another
    /// thread while this engine is used.
    pub fn save_later(&mut self) -> Result<PendingSave> {
        self.with_shared_views(|e| {
            e.refresh_for_file();
            e.shared()
        })
    }

    pub(super) fn shared(&self) -> Result<PendingSave> {
        let wb = self.wb.as_ref().ok_or(EngineError::NoDocument)?;
        Ok(PendingSave {
            app: super::saved_results::app_to_save(wb, &self.live),
            wb: wb.share(),
            file_variant: self.file_variant,
            save_variant: self.save_variant,
            legacy_vba: self.legacy_vba.clone(),
            props: self.props.clone(),
            scrub: self.scrub.clone(),
            sec: self.sec.clone(),
            password: self.save_password.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> SheetEngine {
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("a.xlsx").expect("new");
        e.set_input(0, 0, 0, "before").expect("typed");
        e
    }

    #[test]
    fn what_is_typed_while_a_file_is_written_is_not_in_it() {
        let mut e = engine();
        let at_once = e.save("xlsx", 0).expect("saved");
        let later = e.save_later().expect("shared");
        e.set_input(0, 0, 0, "after").expect("typed");
        let bytes = std::thread::spawn(move || later.write(false))
            .join()
            .expect("thread")
            .expect("written");
        assert_eq!(bytes, at_once);
        assert_eq!(e.cell(0, 0, 0).expect("cell").input, "after");
        assert!(e.undo().expect("undo"));
        assert_eq!(e.cell(0, 0, 0).expect("cell").input, "before");
        assert_eq!(e.save("xlsx", 0).expect("saved"), at_once);
    }

    #[test]
    fn cells_are_copied_only_for_a_change_meanwhile() {
        let mut e = engine();
        let same = |e: &SheetEngine, l: &PendingSave| {
            Arc::ptr_eq(&e.wb.as_ref().expect("open").share(), &l.wb)
        };
        let later = e.save_later().expect("shared");
        assert!(same(&e, &later));
        e.set_input(0, 1, 0, "x").expect("typed");
        assert!(!same(&e, &later));
    }

    #[test]
    fn nothing_open_is_an_error() {
        assert!(SheetEngine::with_bundled_fonts().save_later().is_err());
    }
}
