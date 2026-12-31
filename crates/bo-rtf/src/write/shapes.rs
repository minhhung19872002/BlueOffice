//! Floating pictures, shapes and text boxes: `\shp` groups, whose properties are those of the
//! drawing objects of office programs.

use super::{escape, hex, Member, Writer};
use bo_model::{Anchor, Image, Wrap, WrapText};

/// Groups in groups that are written.
const MAX_GROUPS: usize = 20;
/// Largest picture that is written a second time for readers without drawing objects.
const MAX_TWICE: usize = 4 << 20;

fn twips(emu: i64) -> i64 {
    (emu / 635).clamp(-31_680, 31_680)
}

impl Writer<'_> {
    fn property(&mut self, name: &str, value: impl std::fmt::Display) {
        self.out.push_str("{\\sp{\\sn ");
        self.out.push_str(name);
        self.out.push_str("}{\\sv ");
        escape(&value.to_string(), &mut self.out);
        self.out.push_str("}}");
    }

    /// `i` at its place `a`: a shape with the properties `shape`, the group of `members`, else a
    /// picture; `false` when
    /// there is nothing to show.
    pub(super) fn floating(
        &mut self,
        i: &Image,
        a: &Anchor,
        shape: Option<&[(&'static str, String)]>,
        members: &[Member],
    ) -> bool {
        let picture = self.blip(i);
        if shape.is_none() && members.is_empty() && picture.is_none() {
            return false;
        }
        self.shapes += 1;
        self.out.push_str(if members.is_empty() {
            "{\\shp{\\*\\shpinst"
        } else {
            "{\\shpgrp{\\*\\shpinst"
        });
        let (x, y) = (twips(a.x.0), twips(a.y.0));
        self.put("shpleft", x);
        self.put("shptop", y);
        self.put("shpright", x + twips(i.width.0));
        self.put("shpbottom", y + twips(i.height.0));
        self.put("shpfhdr", 0);
        let (h, word) = match a.h_relative.as_str() {
            "page" | "leftMargin" => (1, "\\shpbxpage"),
            "margin" | "rightMargin" | "insideMargin" | "outsideMargin" => (0, "\\shpbxmargin"),
            "character" => (3, "\\shpbxcolumn"),
            _ => (2, "\\shpbxcolumn"),
        };
        self.out.push_str(word);
        self.out.push_str("\\shpbxignore");
        let (v, word) = match a.v_relative.as_str() {
            "page" | "topMargin" => (1, "\\shpbypage"),
            "margin" | "bottomMargin" | "insideMargin" | "outsideMargin" => (0, "\\shpbymargin"),
            "line" => (3, "\\shpbypara"),
            _ => (2, "\\shpbypara"),
        };
        self.out.push_str(word);
        self.out.push_str("\\shpbyignore");
        self.put(
            "shpwr",
            match a.wrap {
                Wrap::TopAndBottom => 1,
                Wrap::Square => 2,
                Wrap::None => 3,
                Wrap::Tight => 4,
                Wrap::Through => 5,
            },
        );
        self.put(
            "shpwrk",
            match a.wrap_text {
                WrapText::BothSides => 0,
                WrapText::Left => 1,
                WrapText::Right => 2,
                WrapText::Largest => 3,
            },
        );
        self.put("shpfblwtxt", i32::from(a.behind));
        self.put("shpz", a.relative_height);
        self.put("shplid", 1024 + self.shapes);
        self.looks(i, shape, members);
        // [MS-ODRAW] §2.3.4.19 to §2.3.4.22: the alignment, and what the place is relative to.
        let align = |v: &Option<String>, all: [&str; 5]| {
            let at = all.iter().position(|x| Some(*x) == v.as_deref())?;
            Some(at + 1)
        };
        let across = ["left", "center", "right", "inside", "outside"];
        if let Some(n) = align(&a.h_align, across) {
            self.property("posh", n);
        }
        self.property("posrelh", h);
        let down = ["top", "center", "bottom", "inside", "outside"];
        if let Some(n) = align(&a.v_align, down) {
            self.property("posv", n);
        }
        self.property("posrelv", v);
        let [top, bottom, left, right] = a.dist;
        for (name, d) in [
            ("dxWrapDistLeft", left),
            ("dyWrapDistTop", top),
            ("dxWrapDistRight", right),
            ("dyWrapDistBottom", bottom),
        ] {
            self.property(name, d.0.max(0));
        }
        if !i.description.is_empty() {
            self.property("wzDescription", &i.description);
        }
        self.property("fBehindDocument", i32::from(a.behind));
        self.property("fLayoutInCell", 1);
        self.held(i, members, 0);
        self.out.push('}');
        let small = |m: &str| self.doc.media.get(m).is_some_and(|b| b.len() <= MAX_TWICE);
        if let Some(kind) = picture.filter(|_| small(&i.media)) {
            self.out.push_str("{\\shprslt ");
            self.pict(i, kind);
            self.out.push('}');
        }
        self.out.push('}');
        true
    }

    /// What `i` is and looks like.
    fn looks(&mut self, i: &Image, shape: Option<&[(&'static str, String)]>, members: &[Member]) {
        if let Some(all) = shape {
            for (name, value) in all {
                self.property(name, value);
            }
        } else if members.is_empty() {
            self.property("shapeType", 75);
            self.property("fFlipH", 0);
            self.property("fFlipV", 0);
            if let Some(kind) = self.blip(i) {
                self.out.push_str("{\\sp{\\sn pib}{\\sv ");
                self.pict(i, kind);
                self.out.push_str("}}");
            }
            self.property("fLine", 0);
        } else {
            self.property("groupLeft", 0);
            self.property("groupTop", 0);
            self.property("groupRight", twips(i.width.0));
            self.property("groupBottom", twips(i.height.0));
            if i.rotation != 0 {
                self.property("rotation", i64::from(i.rotation) * 65_536 / 60_000);
            }
        }
    }

    /// What is in `i`: its text or its shapes.
    fn held(&mut self, i: &Image, members: &[Member], depth: usize) {
        if let Some(text) = i.shape.as_ref().and_then(|s| s.text.as_ref()) {
            self.out.push_str("{\\shptxt ");
            self.aside(text);
            self.out.push_str("\\par}");
        }
        if depth > MAX_GROUPS {
            return;
        }
        for m in members {
            self.shapes += 1;
            self.out.push_str(if m.members.is_empty() {
                "{\\shp{\\*\\shpinst"
            } else {
                "{\\shpgrp{\\*\\shpinst"
            });
            self.put("shplid", 1024 + self.shapes);
            let (x, y) = (twips(m.at.0), twips(m.at.1));
            self.property("relLeft", x);
            self.property("relTop", y);
            self.property("relRight", x + twips(m.image.width.0));
            self.property("relBottom", y + twips(m.image.height.0));
            self.looks(&m.image, m.shape.as_deref(), &m.members);
            self.held(&m.image, &m.members, depth + 1);
            self.out.push_str("}}");
        }
    }

    /// The word for the kind of the picture of `i`, when RTF has it. One that is cropped is left
    /// out: the text would hand out what was cut off.
    pub(super) fn blip(&self, i: &Image) -> Option<&'static str> {
        let bytes = self.doc.media.get(&i.media).filter(|_| i.crop.is_none())?;
        Some(match bytes.as_slice() {
            [0x89, b'P', b'N', b'G', ..] => "\\pngblip",
            [0xFF, 0xD8, ..] => "\\jpegblip",
            [1, 0, 0, 0, ..] if i.media.to_ascii_lowercase().ends_with(".emf") => "\\emfblip",
            _ => return None,
        })
    }

    pub(super) fn pict(&mut self, i: &Image, kind: &str) {
        let doc = self.doc;
        let Some(bytes) = doc.media.get(&i.media) else {
            return;
        };
        self.out.push_str("{\\pict");
        if let Some(p) = doc.media.get(&crate::package_name(&i.media)) {
            // The drawing itself, as a property of the picture frame (shape type 75).
            self.out.push_str(
                "{\\*\\picprop{\\sp{\\sn shapeType}{\\sv 75}}{\\sp{\\sn metroBlob}{\\sv {\\*\\svb",
            );
            hex(p, &mut self.out);
            self.out.push_str("}}}}");
        }
        self.out.push_str(kind);
        self.put("picwgoal", (i.width.0 / 635).clamp(1, 31_680));
        self.put("pichgoal", (i.height.0 / 635).clamp(1, 31_680));
        hex(bytes, &mut self.out);
        self.out.push('}');
    }
}
