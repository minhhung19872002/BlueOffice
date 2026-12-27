//! Saving takes time (a file dialog, a slow disk) and editing goes on meanwhile. What becomes
//! clean is the state whose bytes were written, not the one on screen when the file is there.

use bo_model::{change::BlockChanges, Document};

use crate::Engine;

/// The state of the open file when its bytes were taken.
pub(crate) struct SavePoint {
    id: u32,
    doc: Option<Document>,
    /// Blocks changed since then.
    pub(crate) changes: BlockChanges,
    security: crate::security::SecurityPoint,
}

impl Engine {
    /// The current state goes into a file now. Call it before the bytes are taken, and
    /// [`Engine::finish_save`] with the result once they are stored.
    pub fn begin_save(&mut self) -> u32 {
        self.save_count = self.save_count.wrapping_add(1);
        self.slides.begin_save();
        self.saving = Some(Box::new(SavePoint {
            id: self.save_count,
            doc: self.session.as_ref().map(|s| s.doc().clone()),
            changes: BlockChanges::default(),
            security: self.sec.save_point(),
        }));
        self.save_count
    }

    /// The file has the state of the [`Engine::begin_save`] that returned `id`: later edits
    /// stay unsaved. A save overtaken by a newer one, or of a file closed since, changes nothing.
    pub fn finish_save(&mut self, id: u32) {
        let Some(at) = self.saving.take_if(|p| p.id == id) else {
            return;
        };
        let at = *at;
        self.saved_doc = at.doc;
        self.unsaved = at.changes;
        self.slides.finish_save();
        self.sec.saved_at(at.security);
    }
}
