//! What a protected document allows whoever opened it (ISO 32000-1 §7.6.3.2, Table 22): the
//! `/P` bits hold until the permissions password is given (Algorithm 7). An edit that is not
//! allowed is taken back as soon as it is made, whatever asked for it, as in a document locked
//! by a signature (`seal32`).
use super::Step;
use crate::{crypt, resolve, PdfDocument};
use lopdf::{Dictionary, Object};

/// The permissions of Table 22.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct Rights {
    /// Print (bit 3).
    pub print: bool,
    /// Change the contents (bit 4).
    pub modify: bool,
    /// Copy text and graphics (bit 5).
    pub copy: bool,
    /// Add comments (bit 6).
    pub annotate: bool,
    /// Fill in form fields (bit 9; a right to comment includes it).
    pub fill: bool,
    /// Insert, delete and turn pages, make bookmarks (bit 11; a right to change includes it).
    pub assemble: bool,
}

impl Rights {
    /// Everything.
    pub const ALL: Self = Self {
        print: true,
        modify: true,
        copy: true,
        annotate: true,
        fill: true,
        assemble: true,
    };

    fn of(p: i32) -> Self {
        let bit = |n: u32| p & (1 << (n - 1)) != 0;
        Self {
            print: bit(3),
            modify: bit(4),
            copy: bit(5),
            annotate: bit(6),
            fill: bit(6) || bit(9),
            assemble: bit(4) || bit(11),
        }
    }
}

/// How far an edit reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Reach {
    /// Comments and form fields.
    Notes,
    /// The order and the turn of the pages, bookmarks.
    Pages,
    Contents,
}

impl PdfDocument {
    /// What may be done with the document without its permissions password.
    #[must_use]
    pub fn rights(&self) -> Rights {
        self.edit.held.map_or(Rights::ALL, Rights::of)
    }

    /// The document is protected and its permissions password was not given.
    #[must_use]
    pub fn owner_needed(&self) -> bool {
        self.edit.held.is_some()
    }

    /// The file is protected for certificates: no password allows more than its envelope does.
    #[must_use]
    pub fn for_certificates(&self) -> bool {
        let info = self.security_info();
        info.is_some_and(|i| i.filter != "Standard")
    }

    /// Everything is allowed from now on when `password` is the permissions password.
    pub fn unlock_rights(&mut self, password: &str) -> bool {
        if self.is_owner(password) {
            self.edit.held = None;
        }
        self.edit.held.is_none()
    }

    /// Right after opening with `password`: what the file allows.
    pub(crate) fn hold_rights(&mut self, password: &str) {
        if let Some(bits) = crate::pubkey36::allowed(password) {
            self.edit.held = (bits & 2 == 0).then_some(bits);
            return;
        }
        let allowed = self.security_info().map(|s| s.permissions);
        self.edit.held = allowed.filter(|_| password.is_empty() || !self.is_owner(password));
    }

    fn is_owner(&self, password: &str) -> bool {
        let Ok(e) = self.doc.trailer_ref().get(b"Encrypt") else {
            return false;
        };
        let Ok(d) = resolve(&self.doc, e).as_dict() else {
            return false;
        };
        // The dictionary and the file identifier are all it takes.
        let mut small = lopdf::Document::new();
        if let Ok(id) = self.doc.trailer_ref().get(b"ID") {
            small.trailer.set("ID", resolve(&self.doc, id).clone());
        }
        let id = small.add_object(d.clone());
        small.trailer.set("Encrypt", Object::Reference(id));
        crypt::is_owner(&mut small, id, password)
    }

    /// Whether the open document allows `step`, just made.
    pub(super) fn allows(&self, step: &Step) -> bool {
        let r = self.rights();
        if r.modify {
            return true;
        }
        match self.reach(step) {
            None => true,
            Some(Reach::Notes) => r.fill,
            Some(Reach::Pages) => r.assemble,
            Some(Reach::Contents) => false,
        }
    }

    fn reach(&self, step: &Step) -> Option<Reach> {
        let pages = step.structural.then_some(Reach::Pages);
        let taken = step.for_good.then_some(Reach::Contents);
        let changed = step.before.iter().filter_map(|(id, old)| {
            // What is new hangs on something that changed.
            let old = old.as_ref()?;
            Some(match (old, self.doc.objects.get(id)) {
                (Object::Dictionary(a), Some(Object::Dictionary(b))) => {
                    reach_of(a, b, &|k| self.was_inherited(step, a, k))
                }
                // The look of a comment or a field.
                (Object::Stream(s), _) if s.dict.get(b"Subtype").is_ok_and(is(b"Form")) => {
                    Reach::Notes
                }
                (Object::Stream(_), _) => Reach::Contents,
                // Lists of annotations and fields.
                _ => Reach::Notes,
            })
        });
        changed.chain(pages).chain(taken).max()
    }

    /// The value a page `d` had from its ancestors before `step` (§7.7.3.4).
    fn was_inherited(&self, step: &Step, d: &Dictionary, key: &[u8]) -> Option<Object> {
        let mut up = d.get(b"Parent").and_then(Object::as_reference).ok();
        // As deep as page trees are read.
        for _ in 0..256 {
            let id = up?;
            let old = step.before.iter().find(|b| b.0 == id);
            let node = match old {
                Some((_, o)) => o.as_ref()?,
                None => self.doc.objects.get(&id)?,
            };
            let node = node.as_dict().ok()?;
            if let Ok(v) = node.get(key) {
                return Some(v.clone());
            }
            up = node.get(b"Parent").and_then(Object::as_reference).ok();
        }
        None
    }
}

fn is(name: &'static [u8]) -> impl Fn(&Object) -> bool {
    move |o| o.as_name().is_ok_and(|n| n == name)
}

/// Reach of the change from `a` to `b`; `inherited`: what page `a` had from its ancestors.
fn reach_of(a: &Dictionary, b: &Dictionary, inherited: &dyn Fn(&[u8]) -> Option<Object>) -> Reach {
    let kind = a.get(b"Type").and_then(Object::as_name).unwrap_or_default();
    // Page tree edits write what a page inherited on the page itself.
    let own = |k: &[u8]| {
        let moved = matches!(k, b"Resources" | b"MediaBox" | b"CropBox") && !a.has(k);
        moved && b.get(k).ok() == inherited(k).as_ref()
    };
    let other = |key: &[u8]| a.get(key).ok() != b.get(key).ok();
    let keys = || a.iter().chain(b.iter()).map(|(k, _)| k.as_slice());
    let most = |of: &dyn Fn(&[u8]) -> Reach| {
        let each = keys().filter(|k| other(k)).map(of);
        each.max().unwrap_or(Reach::Notes)
    };
    match kind {
        b"Page" => most(&|k| match k {
            b"Annots" | b"Tabs" | b"StructParents" | b"LastModified" => Reach::Notes,
            b"Rotate" | b"Parent" => Reach::Pages,
            _ if own(k) => Reach::Pages,
            _ => Reach::Contents,
        }),
        b"Catalog" => most(&|k| match k {
            b"AcroForm" | b"Extensions" | b"Version" => Reach::Notes,
            b"Outlines" | b"PageLabels" | b"Pages" => Reach::Pages,
            _ => Reach::Contents,
        }),
        b"Pages" | b"Outlines" => Reach::Pages,
        _ if a.has(b"Title") && a.has(b"Parent") => Reach::Pages,
        // The document's description.
        _ if a.has(b"Producer") || a.has(b"CreationDate") && !a.has(b"Subtype") => Reach::Contents,
        _ => Reach::Notes,
    }
}

#[cfg(test)]
mod tests {
    use super::Rights;
    use crate::{standard_fonts, PdfDocument, Permissions};

    fn plain() -> PdfDocument {
        let bytes = crate::edit_tests::pages_pdf(2);
        PdfDocument::open(bytes, standard_fonts()).expect("pdf")
    }

    /// A file that allows `allow`, opened with `password`.
    fn opened(allow: Permissions, aes256: bool, password: &str) -> PdfDocument {
        let mut d = plain();
        d.set_protection("", "chu", allow, aes256).expect("set");
        assert_eq!(d.rights(), Rights::ALL, "whoever protects it may go on");
        let bytes = d.save().expect("save");
        PdfDocument::open_with_password(bytes, standard_fonts(), password).expect("open")
    }

    const NOTHING: Permissions = Permissions {
        print: false,
        modify: false,
        copy: false,
        annotate: false,
        assemble: false,
    };

    #[test]
    fn the_permissions_password_opens_everything() {
        for aes256 in [false, true] {
            let mut d = opened(NOTHING, aes256, "");
            let r = d.rights();
            assert!(!(r.print || r.modify || r.copy || r.annotate || r.fill || r.assemble));
            assert!(d.owner_needed());
            assert!(!d.unlock_rights("khac") && d.owner_needed());
            assert!(d.unlock_rights("chu") && !d.owner_needed());
            assert_eq!(d.rights(), Rights::ALL);
            let mut d = opened(NOTHING, aes256, "chu");
            assert_eq!(d.rights(), Rights::ALL);
            // It opens the contents too, also where it is not what they were locked with.
            let page = |d: &mut PdfDocument| {
                let p = d.render(0, crate::RenderOptions::default()).expect("page");
                p.chars.iter().map(|c| c.text.as_str()).collect::<String>()
            };
            assert_eq!(page(&mut d), page(&mut plain()));
            assert_ne!(page(&mut d).len(), 0);
        }
        assert_eq!(plain().rights(), Rights::ALL);
    }

    #[test]
    fn an_edit_that_is_not_allowed_is_taken_back() {
        let mut d = opened(NOTHING, true, "");
        d.insert_blank_page(1, 200.0, 200.0).expect("insert");
        assert_eq!(d.page_count(), 2);
        assert!(d.take_refused() && !d.can_undo());
        d.unlock_rights("chu");
        d.insert_blank_page(1, 200.0, 200.0).expect("insert");
        assert_eq!(d.page_count(), 3);
        assert!(!d.take_refused());
    }

    #[test]
    fn pages_may_turn_where_only_the_contents_are_held() {
        let allow = Permissions {
            assemble: true,
            ..NOTHING
        };
        let mut d = opened(allow, true, "");
        d.rotate_pages(&[0], 1).expect("rotate");
        assert!(d.can_undo() && !d.take_refused());
        d.crop_pages(&[0], [5.0; 4]).expect("crop");
        assert!(d.take_refused());
    }
}
