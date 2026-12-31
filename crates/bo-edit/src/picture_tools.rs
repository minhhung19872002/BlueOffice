//! Picture tools on document pictures (CORE-PIC-001): which picture the tools act
//! on and undoable edits of it — adjustments, crop, crop shape, size and its media
//! part (compress / change picture). Pictures are `w:drawing` objects (ECMA-376
//! Part 1, §17.3.3.9 drawing; §20.4.2.8 inline, §20.4.2.3 anchor).

use crate::ops::Op;
use crate::para::{self, Atom};
use crate::{EditError, Result, Selection, Session};
use bo_model::index::{body_paragraphs, para_at};
use bo_model::{Block, Image, RunContent, Section};
use std::sync::Arc;

/// Every picture of `blocks` (paragraphs and table cells, nested), mutably.
fn pictures_mut(blocks: &mut [Block], f: &mut dyn FnMut(&mut Image)) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                for r in &mut p.runs {
                    for c in &mut r.content {
                        if is_picture(c) {
                            if let RunContent::Image(img) = c {
                                f(img);
                            }
                        }
                    }
                }
            }
            Block::Table(t) => {
                for row in &mut t.rows {
                    for cell in &mut row.cells {
                        pictures_mut(&mut cell.blocks, f);
                    }
                }
            }
            Block::Opaque(_) => {}
        }
    }
}

/// The header and footer stories of a section (§17.10.5 default / first / even).
fn header_footer_blocks_mut(s: &mut Section) -> impl Iterator<Item = &mut Vec<Block>> {
    let h = &mut s.headers;
    let f = &mut s.footers;
    [
        h.default.as_mut(),
        h.first.as_mut(),
        h.even.as_mut(),
        f.default.as_mut(),
        f.first.as_mut(),
        f.even.as_mut(),
    ]
    .into_iter()
    .flatten()
}

/// Is the atom a picture the tools handle (not a shape, text box or SmartArt)?
pub(crate) fn is_picture(item: &RunContent) -> bool {
    matches!(item, RunContent::Image(img)
        if img.shape.is_none() && !img.media.is_empty() && !img.media.ends_with(".xml"))
}

/// Index of the picture the tools act on among a paragraph's atoms: the first one
/// inside a non-empty `range` (byte offsets); for a caret, the picture just before
/// it, else just after it, else the paragraph's first floating picture.
fn picture_index(atoms: &[Atom], range: (usize, usize)) -> Option<usize> {
    object_index(atoms, range, is_picture)
}

/// A drawn shape or text box (not a picture; BlueDoc round 18: Shape Format).
fn is_shape(item: &RunContent) -> bool {
    matches!(item, RunContent::Image(img) if img.shape.is_some())
}

/// A group of shapes (`bo_model::diagram::group_name`).
pub(crate) fn is_group(item: &RunContent) -> bool {
    matches!(item, RunContent::Image(img)
        if img.shape.is_none() && bo_model::diagram::is_group_name(&img.media))
}

/// Hand drawing ([`bo_model::ink`]).
fn is_ink(item: &RunContent) -> bool {
    matches!(item, RunContent::Image(img)
        if img.shape.is_none() && bo_model::ink::is_ink_name(&img.media))
}

/// What the Arrange commands act on: a picture, a shape, a text box, a group or ink.
fn is_object(item: &RunContent) -> bool {
    is_picture(item) || is_shape(item) || is_group(item) || is_ink(item)
}

/// [`picture_index`] for the objects `pick` accepts.
fn object_index(
    atoms: &[Atom],
    range: (usize, usize),
    pick: fn(&RunContent) -> bool,
) -> Option<usize> {
    let (a, b) = range;
    let mut off = 0;
    let mut before = None;
    let mut after = None;
    let mut floating = None;
    let mut other = false;
    for (i, (props, item)) in atoms.iter().enumerate() {
        let l = para::atom_len(item);
        // The selection is another object: not the paragraph's floating one either.
        other |= a == off && off + l == b && is_object(item) && !pick(item);
        if pick(item) && props.del.is_none() {
            if b > a && a <= off && off + l <= b {
                return Some(i);
            }
            if b == a {
                if off + l == a {
                    before = Some(i);
                }
                if off == a && after.is_none() {
                    after = Some(i);
                }
            }
            if let RunContent::Image(img) = item {
                if img.anchor.is_some() && floating.is_none() {
                    floating = Some(i);
                }
            }
        }
        off += l;
    }
    before.or(after).or(floating.filter(|_| !other))
}

/// The object the Arrange commands act on, for the ribbon.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawingState {
    /// Width in points.
    pub width: f32,
    /// Height in points.
    pub height: f32,
    /// Clockwise turn in degrees, 0 to 360.
    pub rotation: f32,
    /// It floats (§20.4.2.3 anchor): it has a layer and can be aligned.
    pub floating: bool,
    /// Lock aspect ratio: one side follows the other.
    pub lock_aspect: bool,
}

impl Session {
    /// (paragraph id, atom index) of the picture the tools act on.
    pub(crate) fn tools_target(&self) -> Option<(usize, usize)> {
        let (a, b) = self.selection.ordered();
        let p = bo_model::index::para_by_id(&self.doc, a.para)?;
        let atoms = para::flatten(p);
        let range = if a.para == b.para {
            (a.offset, b.offset)
        } else {
            (a.offset, usize::MAX)
        };
        picture_index(&atoms, range).map(|i| (a.para, i))
    }

    /// The picture the picture tools act on (a copy).
    pub fn tools_picture(&self) -> Option<Image> {
        let (id, k) = self.tools_target()?;
        let p = bo_model::index::para_by_id(&self.doc, id)?;
        match para::flatten(p).into_iter().nth(k)?.1 {
            RunContent::Image(img) => Some(*img),
            _ => None,
        }
    }

    /// (paragraph id, atom index) of the shape Shape Format acts on (round 18).
    pub(crate) fn shape_target(&self) -> Option<(usize, usize)> {
        self.object_target_of(is_shape)
    }

    /// A shape is the selected object (Shape Format is shown); a caret beside it is not enough.
    pub(crate) fn shape_selected(&self) -> bool {
        self.selected_is(is_shape)
    }

    /// The selection is exactly one object `pick` accepts. The tabs of an object are shown for
    /// this only: a caret beside a picture, or in the paragraph of a floating one, is text.
    pub(crate) fn selected_is(&self, pick: fn(&RunContent) -> bool) -> bool {
        self.selected_object().is_some_and(|sel| {
            let (a, b) = sel.ordered();
            let Some(p) = bo_model::index::para_by_id(&self.doc, a.para) else {
                return false;
            };
            let mut at = 0;
            (para::flatten(p).iter()).any(|(props, item)| {
                let start = at;
                at += para::atom_len(item);
                start == a.offset && at == b.offset && props.del.is_none() && pick(item)
            })
        })
    }

    /// (paragraph id, atom index) of the group of shapes at the selection.
    pub(crate) fn group_target(&self) -> Option<(usize, usize)> {
        self.object_target_of(is_group)
    }

    /// (paragraph id, index-text offset) of the group of shapes at the selection.
    pub fn group_position(&self) -> Option<(usize, usize)> {
        let (id, k) = self.group_target()?;
        let p = bo_model::index::para_by_id(&self.doc, id)?;
        let at = para::flatten(p)
            .iter()
            .take(k)
            .map(|a| para::atom_len(&a.1))
            .sum();
        Some((id, at))
    }

    fn object_target_of(&self, pick: fn(&RunContent) -> bool) -> Option<(usize, usize)> {
        let (a, b) = self.selection.ordered();
        let p = bo_model::index::para_by_id(&self.doc, a.para)?;
        let atoms = para::flatten(p);
        let range = if a.para == b.para {
            (a.offset, b.offset)
        } else {
            (a.offset, usize::MAX)
        };
        object_index(&atoms, range, pick).map(|i| (a.para, i))
    }

    /// The shape Shape Format acts on (a copy; round 18).
    pub fn tools_shape(&self) -> Option<Image> {
        let (id, k) = self.shape_target()?;
        let p = bo_model::index::para_by_id(&self.doc, id)?;
        match para::flatten(p).into_iter().nth(k)?.1 {
            RunContent::Image(img) => Some(*img),
            _ => None,
        }
    }

    /// The object the Arrange commands act on: a picture, shape, text box or group (a copy).
    pub fn tools_object(&self) -> Option<Image> {
        let (id, k) = self.object_target_of(is_object)?;
        let p = bo_model::index::para_by_id(&self.doc, id)?;
        match para::flatten(p).into_iter().nth(k)?.1 {
            RunContent::Image(img) => Some(*img),
            _ => None,
        }
    }

    /// (paragraph id, byte offset) of the object the Arrange commands act on.
    pub fn tools_object_position(&self) -> Option<(usize, usize)> {
        let (id, k) = self.object_target_of(is_object)?;
        let p = bo_model::index::para_by_id(&self.doc, id)?;
        // The spans are the content items in order, like the atoms.
        let (_, spans) = bo_model::index::para_index(p);
        Some((id, spans.get(k)?.start))
    }

    /// Size, turn and anchoring of the object the Arrange commands act on.
    pub fn drawing_state(&self) -> Option<DrawingState> {
        let (id, k) = self.object_target_of(is_object)?;
        let p = bo_model::index::para_by_id(&self.doc, id)?;
        // Atoms are the content items in order.
        match p.runs.iter().flat_map(|r| &r.content).nth(k)? {
            RunContent::Image(img) => Some(DrawingState {
                width: img.width.to_pt(),
                height: img.height.to_pt(),
                rotation: (f64::from(img.rotation) / 60_000.0).rem_euclid(360.0) as f32,
                floating: img.anchor.is_some(),
                lock_aspect: img.locks_aspect(),
            }),
            _ => None,
        }
    }

    /// Change the object the Arrange commands act on (one undo step).
    pub fn update_drawing_object(&mut self, f: impl FnOnce(&mut Image)) -> Result<Selection> {
        let target = self.object_target_of(is_object);
        self.update_at(target, f)
    }

    /// Change the shape Shape Format acts on (one undo step; round 18).
    pub fn update_shape(&mut self, f: impl FnOnce(&mut Image)) -> Result<Selection> {
        let target = self.shape_target();
        self.update_at(target, f)
    }

    fn update_at(
        &mut self,
        target: Option<(usize, usize)>,
        f: impl FnOnce(&mut Image),
    ) -> Result<Selection> {
        let (id, k) = target.ok_or_else(|| EditError::Unsupported("no object here".into()))?;
        self.edit(move |tx, sel| {
            let (path, p, mut atoms) = tx.atoms(id)?;
            let (props, item) = atoms[k].clone();
            let RunContent::Image(img) = item else {
                return Err(EditError::BadPosition);
            };
            let mut img = *img;
            f(&mut img);
            atoms[k] = (props, RunContent::Image(Box::new(img)));
            tx.replace_para(&path, para::with_atoms(&p, atoms))?;
            Ok(sel)
        })
    }

    /// Change the shape Shape Format acts on and add media parts `parts` (a picture or
    /// texture fill) in the same undo step (round 20).
    pub fn update_shape_parts(
        &mut self,
        parts: Vec<(String, Arc<Vec<u8>>)>,
        f: impl FnOnce(&mut Image),
    ) -> Result<Selection> {
        let (id, k) = self
            .shape_target()
            .ok_or_else(|| EditError::Unsupported("no shape here".into()))?;
        self.edit(move |tx, sel| {
            let (path, p, mut atoms) = tx.atoms(id)?;
            let (props, item) = atoms[k].clone();
            let RunContent::Image(img) = item else {
                return Err(EditError::BadPosition);
            };
            for (name, bytes) in parts {
                tx.push(Op::Media {
                    name,
                    old: None,
                    new: Some(bytes),
                })?;
            }
            let mut img = *img;
            f(&mut img);
            atoms[k] = (props, RunContent::Image(Box::new(img)));
            tx.replace_para(&path, para::with_atoms(&p, atoms))?;
            Ok(sel)
        })
    }

    /// Change the picture the tools act on (one undo step). With `media`, the
    /// picture's media part becomes the new bytes under that name; the old part is
    /// removed when no other drawing uses it.
    pub fn update_picture(
        &mut self,
        media: Option<(String, Arc<Vec<u8>>)>,
        f: impl FnOnce(&mut Image),
    ) -> Result<Selection> {
        self.update_picture_parts(media.into_iter().collect(), f)
    }

    /// [`Session::update_picture`] with more new media parts: the first one is what the
    /// picture shows, the others are added with it (e.g. the SVG version of a new picture).
    pub fn update_picture_parts(
        &mut self,
        parts: Vec<(String, Arc<Vec<u8>>)>,
        f: impl FnOnce(&mut Image),
    ) -> Result<Selection> {
        let (id, k) = self
            .tools_target()
            .ok_or_else(|| EditError::Unsupported("no picture here".into()))?;
        let old_media = self.tools_picture().map(|i| i.media).unwrap_or_default();
        self.edit(move |tx, sel| {
            let (path, p, mut atoms) = tx.atoms(id)?;
            let (props, item) = atoms[k].clone();
            let RunContent::Image(img) = item else {
                return Err(EditError::BadPosition);
            };
            let mut img = *img;
            for (i, (name, bytes)) in parts.into_iter().enumerate() {
                tx.push(Op::Media {
                    name: name.clone(),
                    old: None,
                    new: Some(bytes),
                })?;
                if i == 0 {
                    img.media = name;
                }
            }
            let old_svg = img.format.as_ref().and_then(|f| f.svg.clone());
            f(&mut img);
            let new_svg = img.format.as_ref().and_then(|f| f.svg.clone());
            let changed_media = img.media != old_media;
            atoms[k] = (props, RunContent::Image(Box::new(img)));
            if changed_media {
                // The picture of a picture control is its content now, not the placeholder
                // (§17.5.2.39 showingPlcHdr).
                let start = atoms[..k].iter_mut().rev().map(|a| &mut a.1).find(|c| {
                    matches!(
                        c,
                        RunContent::ControlStart(_) | RunContent::ControlEnd(false)
                    )
                });
                if let Some(RunContent::ControlStart(cc)) = start {
                    if cc.kind == bo_model::ControlKind::Picture {
                        cc.placeholder = false;
                    }
                }
            }
            tx.replace_para(&path, para::with_atoms(&p, atoms))?;
            if changed_media && !media_in_use(&*tx.doc, &old_media) {
                let old = tx.doc.media.get(&old_media).cloned();
                if old.is_some() {
                    tx.push(Op::Media {
                        name: old_media,
                        old,
                        new: None,
                    })?;
                }
            }
            // The SVG version of the picture goes with it ([MS-ODRAWXML] svgBlip).
            if let Some(svg) = old_svg.filter(|s| new_svg.as_ref() != Some(s)) {
                if !media_in_use(&*tx.doc, &svg) {
                    let old = tx.doc.media.get(&svg).cloned();
                    if old.is_some() {
                        tx.push(Op::Media {
                            name: svg,
                            old,
                            new: None,
                        })?;
                    }
                }
            }
            Ok(sel)
        })
    }

    /// The pictures of the headers and footers of every section (CORE-PIC-001: compress
    /// pictures there too).
    pub fn header_footer_pictures(&self) -> Vec<Image> {
        fn walk(blocks: &[Block], out: &mut Vec<Image>) {
            for b in blocks {
                match b {
                    Block::Paragraph(p) => out.extend(
                        p.runs
                            .iter()
                            .flat_map(|r| &r.content)
                            .filter(|c| is_picture(c))
                            .filter_map(|c| match c {
                                RunContent::Image(img) => Some((**img).clone()),
                                _ => None,
                            }),
                    ),
                    Block::Table(t) => {
                        for cell in t.rows.iter().flat_map(|r| &r.cells) {
                            walk(&cell.blocks, out);
                        }
                    }
                    Block::Opaque(_) => {}
                }
            }
        }
        let mut out = Vec::new();
        for s in &self.doc.sections {
            for hf in [&s.headers, &s.footers] {
                for blocks in [&hf.default, &hf.first, &hf.even].into_iter().flatten() {
                    walk(blocks, &mut out);
                }
            }
        }
        out
    }

    /// Selection of the picture showing image `media` (its media part or
    /// [`Image::display_id`]) in one of the body paragraphs `paras`, tried in order:
    /// the picture's atom from its start to its end (a click on a picture selects it).
    pub fn picture_selection(&self, paras: &[usize], media: &str) -> Option<Selection> {
        // Round 19: a picture drawn with in-place style tokens is still the picture.
        let media = &*bo_model::picture_style::strip_style(media);
        let paths = body_paragraphs(&self.doc);
        for &id in paras {
            let Some(p) = paths.get(id).and_then(|path| para_at(&self.doc, path)) else {
                continue;
            };
            let mut off = 0;
            for (props, item) in para::flatten(p) {
                let l = para::atom_len(&item);
                if let RunContent::Image(img) = &item {
                    if is_picture(&item)
                        && props.del.is_none()
                        && (img.media == media || img.display_id() == media)
                    {
                        return Some(Selection {
                            anchor: crate::Pos::new(id, off),
                            focus: crate::Pos::new(id, off + l),
                        });
                    }
                }
                off += l;
            }
        }
        None
    }

    /// Every picture of the main text the tools handle (copies).
    pub fn body_pictures(&self) -> Vec<Image> {
        let mut out = Vec::new();
        for path in body_paragraphs(&self.doc) {
            if let Some(p) = para_at(&self.doc, &path) {
                for (_, item) in para::flatten(p) {
                    if is_picture(&item) {
                        if let RunContent::Image(img) = item {
                            out.push(*img);
                        }
                    }
                }
            }
        }
        out
    }

    /// Give the main text's pictures new media parts (one undo step): every picture
    /// showing `old` shows `new` instead (its crop cleared when `clear_crop`); old
    /// parts no drawing uses any more are removed.
    pub fn replace_media(&mut self, swaps: Vec<MediaSwap>) -> Result<Selection> {
        if swaps.is_empty() {
            return Ok(self.selection);
        }
        let ids: Vec<usize> = (0..body_paragraphs(&self.doc).len()).collect();
        self.edit(move |tx, sel| {
            for sw in &swaps {
                tx.push(Op::Media {
                    name: sw.new.clone(),
                    old: None,
                    new: Some(sw.bytes.clone()),
                })?;
            }
            for &id in &ids {
                let (path, p, mut atoms) = tx.atoms(id)?;
                let mut changed = false;
                for (_, item) in &mut atoms {
                    if let RunContent::Image(img) = item {
                        if let Some(sw) = swaps.iter().find(|s| s.old == img.media) {
                            img.media = sw.new.clone();
                            if sw.clear_crop {
                                img.crop = None;
                            }
                            changed = true;
                        }
                    }
                }
                if changed {
                    tx.replace_para(&path, para::with_atoms(&p, atoms))?;
                }
            }
            // Headers and footers (one section op each that holds a swapped picture).
            for index in 0..tx.doc.sections.len() {
                let old = tx.doc.sections[index].clone();
                let mut new = old.clone();
                let mut changed = false;
                for blocks in header_footer_blocks_mut(&mut new) {
                    pictures_mut(blocks, &mut |img| {
                        if let Some(sw) = swaps.iter().find(|s| s.old == img.media) {
                            img.media = sw.new.clone();
                            if sw.clear_crop {
                                img.crop = None;
                            }
                            changed = true;
                        }
                    });
                }
                if changed {
                    tx.push(Op::Sections {
                        index,
                        remove: vec![old],
                        insert: vec![new],
                    })?;
                }
            }
            for sw in &swaps {
                if !media_in_use(&*tx.doc, &sw.old) {
                    let old = tx.doc.media.get(&sw.old).cloned();
                    if old.is_some() {
                        tx.push(Op::Media {
                            name: sw.old.clone(),
                            old,
                            new: None,
                        })?;
                    }
                }
            }
            Ok(sel)
        })
    }

    /// Change the stacking order of the floating picture or shape selected (one undo
    /// step): `forward` / `backward` one place among the main text's floating objects,
    /// `front` / `back` to the top / bottom. The objects' `relativeHeight` values
    /// (§20.4.2.3) are numbered again in steps of 1 024 from 251 658 240 (the range
    /// the reference writes) when the order changes. `Ok(false)`: nothing moved.
    pub fn restack_picture(&mut self, order: &str) -> Result<bool> {
        let (tid, tk) = self
            .object_target_of(is_object)
            .ok_or_else(|| EditError::Unsupported("no object here".into()))?;
        // (paragraph index, atom index, relativeHeight) of every floating object.
        let paths = body_paragraphs(&self.doc);
        let mut floats: Vec<(usize, usize, u32)> = Vec::new();
        for (i, path) in paths.iter().enumerate() {
            if let Some(p) = para_at(&self.doc, path) {
                for (k, (_, item)) in para::flatten(p).into_iter().enumerate() {
                    if let RunContent::Image(img) = item {
                        if let Some(a) = &img.anchor {
                            floats.push((i, k, a.relative_height));
                        }
                    }
                }
            }
        }
        // Paragraph ids count body paragraphs as `body_paragraphs` lists them.
        let target = floats
            .iter()
            .position(|f| f.0 == tid && f.1 == tk)
            .ok_or_else(|| EditError::Unsupported("not a floating picture".into()))?;
        // Current stacking order: by relativeHeight, equal values in document order.
        let mut stack: Vec<usize> = (0..floats.len()).collect();
        stack.sort_by_key(|&i| floats[i].2);
        let at = stack.iter().position(|&i| i == target).unwrap_or(0);
        let to = match order {
            "forward" => (at + 1).min(stack.len() - 1),
            "backward" => at.saturating_sub(1),
            "front" => stack.len() - 1,
            "back" => 0,
            _ => return Err(EditError::Unsupported(format!("order {order}"))),
        };
        if to == at {
            return Ok(false);
        }
        let moved = stack.remove(at);
        stack.insert(to, moved);
        let mut value = vec![0u32; floats.len()];
        for (rank, &i) in stack.iter().enumerate() {
            value[i] = 251_658_240 + 1_024 * u32::try_from(rank).unwrap_or(0);
        }
        let mut by_para: std::collections::BTreeMap<usize, Vec<(usize, u32)>> =
            std::collections::BTreeMap::new();
        for (i, f) in floats.iter().enumerate() {
            if f.2 != value[i] {
                by_para.entry(f.0).or_default().push((f.1, value[i]));
            }
        }
        self.edit(move |tx, sel| {
            for (pi, changes) in &by_para {
                let (path, p, mut atoms) = tx.atoms(*pi)?;
                for &(k, v) in changes {
                    if let Some((_, RunContent::Image(img))) = atoms.get_mut(k) {
                        if let Some(a) = img.anchor.as_mut() {
                            a.relative_height = v;
                        }
                    }
                }
                tx.replace_para(&path, para::with_atoms(&p, atoms))?;
            }
            Ok(sel)
        })?;
        Ok(true)
    }

    /// Put `new` drawing objects in the place of the first of the objects `at` (paragraph id,
    /// index-text offset) and take the others out, adding the media `parts` (one undo step):
    /// grouping and ungrouping. Media no drawing uses any more is removed. The new objects end up
    /// selected.
    pub fn replace_drawings(
        &mut self,
        at: &[(usize, usize)],
        new: Vec<Image>,
        parts: Vec<(String, Arc<Vec<u8>>)>,
    ) -> Result<Selection> {
        let mut at = at.to_vec();
        at.sort_unstable();
        at.dedup();
        let old: Vec<String> = at
            .iter()
            .filter_map(|&(p, o)| self.drawing(p, o))
            .map(|i| i.media.clone())
            .filter(|m| bo_model::diagram::is_group_name(m))
            .collect();
        let &(first, start) = at.first().ok_or(EditError::BadPosition)?;
        self.edit(move |tx, _| {
            for (name, bytes) in parts {
                tx.push(Op::Media {
                    name,
                    old: None,
                    new: Some(bytes),
                })?;
            }
            let mut new = Some(new);
            let mut end = start;
            let mut i = 0;
            while i < at.len() {
                let id = at[i].0;
                let (path, p, atoms) = tx.atoms(id)?;
                let mut out: Vec<Atom> = Vec::with_capacity(atoms.len());
                let mut off = 0;
                for (props, item) in atoms {
                    let l = para::atom_len(&item);
                    if i < at.len() && at[i] == (id, off) && matches!(item, RunContent::Image(_)) {
                        i += 1;
                        for img in new.take().into_iter().flatten() {
                            let item = RunContent::Image(Box::new(img));
                            end += para::atom_len(&item);
                            out.push((props.clone(), item));
                        }
                    } else {
                        out.push((props, item));
                    }
                    off += l;
                }
                if i < at.len() && at[i].0 == id {
                    return Err(EditError::BadPosition);
                }
                tx.replace_para(&path, para::with_atoms(&p, out))?;
            }
            for name in old {
                if !media_in_use(&*tx.doc, &name) {
                    let old = tx.doc.media.get(&name).cloned();
                    if old.is_some() {
                        tx.push(Op::Media {
                            name,
                            old,
                            new: None,
                        })?;
                    }
                }
            }
            Ok(Selection {
                anchor: crate::Pos::new(first, start),
                focus: crate::Pos::new(first, end),
            })
        })
    }

    /// A media part name not used yet, `/word/media/image<n>.<ext>`.
    pub fn new_media_name(&self, ext: &str) -> String {
        let mut n = self.part_number_start(self.doc.media.len() + 1);
        loop {
            let cand = format!("/word/media/image{n}.{ext}");
            if !self.doc.media.contains_key(&cand) {
                return cand;
            }
            n += 1;
        }
    }
}

/// A media part replaced by [`Session::replace_media`].
#[derive(Debug, Clone, PartialEq)]
pub struct MediaSwap {
    /// Media part shown now.
    pub old: String,
    /// New media part name.
    pub new: String,
    /// Its bytes.
    pub bytes: Arc<Vec<u8>>,
    /// Clear the crop of the pictures (the cropped areas were removed).
    pub clear_crop: bool,
}

/// Does any drawing of the document (body, headers, footers, notes, comments)
/// still show media part `name`?
pub fn media_in_use(doc: &bo_model::Document, name: &str) -> bool {
    let quoted = format!("{name:?}");
    format!(
        "{:?}{:?}{:?}{:?}{:?}",
        doc.sections, doc.footnotes, doc.endnotes, doc.comments, doc.continuation_notice
    )
    .contains(&quoted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Pos;
    use bo_model::picture::PictureFormat;
    use bo_model::{Block, Document, Emu, ParaProps, Paragraph, Run, RunProps, Section};

    fn picture() -> Image {
        Image {
            label: None,
            media: "/word/media/image1.png".into(),
            width: Emu(100),
            height: Emu(100),
            anchor: None,
            crop: None,
            rotation: 0,
            description: String::new(),
            shape: None,
            format: None,
            src: None,
            ole: None,
        }
    }

    fn doc_with_picture() -> Document {
        let p = Paragraph::new(
            ParaProps::default(),
            vec![Run {
                props: RunProps::default(),
                content: vec![
                    RunContent::Text("ab".into()),
                    RunContent::Image(Box::new(picture())),
                ],
            }],
        );
        let mut doc = Document {
            sections: vec![Section::new(vec![Block::Paragraph(p)])],
            ..Default::default()
        };
        doc.media
            .insert("/word/media/image1.png".into(), Arc::new(vec![1, 2, 3]));
        doc
    }

    #[test]
    fn picture_before_the_caret_is_edited_and_undone() {
        let mut s = Session::new(doc_with_picture());
        // Caret right after the picture (2 text bytes + the picture atom).
        let end = 2 + para::atom_len(&RunContent::Image(Box::new(picture())));
        s.set_selection(Selection::caret(Pos::new(0, end)));
        assert!(s.tools_picture().is_some());
        // A caret before the text has no picture next to it.
        s.set_selection(Selection::caret(Pos::new(0, 0)));
        assert!(s.tools_picture().is_none());
        s.set_selection(Selection::caret(Pos::new(0, end)));
        s.update_picture(None, |img| {
            img.crop = Some([10_000, 0, 10_000, 0]);
            img.format = Some(Box::new(PictureFormat {
                shape: Some("ellipse".into()),
                ..PictureFormat::default()
            }));
        })
        .unwrap();
        let img = s.tools_picture().unwrap();
        assert_eq!(img.crop, Some([10_000, 0, 10_000, 0]));
        // New media replaces the old part, which nothing else uses.
        s.update_picture(
            Some(("/word/media/image2.jpeg".into(), Arc::new(vec![9]))),
            |_| {},
        )
        .unwrap();
        assert!(!s.doc().media.contains_key("/word/media/image1.png"));
        assert_eq!(s.tools_picture().unwrap().media, "/word/media/image2.jpeg");
        assert!(s.undo());
        assert!(s.doc().media.contains_key("/word/media/image1.png"));
        assert!(!s.doc().media.contains_key("/word/media/image2.jpeg"));
        assert!(s.undo());
        assert_eq!(s.tools_picture().unwrap().crop, None);
    }

    #[test]
    fn compress_swaps_header_and_footer_pictures_too() {
        let mut doc = doc_with_picture();
        let hp = Paragraph::new(
            ParaProps::default(),
            vec![Run {
                props: RunProps::default(),
                content: vec![RunContent::Image(Box::new(picture()))],
            }],
        );
        doc.sections[0].headers.default = Some(vec![Block::Paragraph(hp.clone())]);
        // In a footer table cell.
        let cell = bo_model::Cell {
            blocks: vec![Block::Paragraph(hp)],
            ..Default::default()
        };
        doc.sections[0].footers.first = Some(vec![Block::Table(bo_model::Table {
            rows: vec![bo_model::Row {
                cells: vec![cell],
                ..Default::default()
            }],
            ..Default::default()
        })]);
        let mut s = Session::new(doc);
        assert_eq!(s.header_footer_pictures().len(), 2);
        s.replace_media(vec![MediaSwap {
            old: "/word/media/image1.png".into(),
            new: "/word/media/image9.png".into(),
            bytes: Arc::new(vec![7]),
            clear_crop: false,
        }])
        .unwrap();
        let hf = s.header_footer_pictures();
        assert!(
            hf.iter().all(|i| i.media == "/word/media/image9.png"),
            "{hf:?}"
        );
        assert_eq!(s.body_pictures()[0].media, "/word/media/image9.png");
        // Nothing shows the old part any more: it goes.
        assert!(!s.doc().media.contains_key("/word/media/image1.png"));
        // One undo step brings everything back.
        assert!(s.undo());
        assert!(s
            .header_footer_pictures()
            .iter()
            .all(|i| i.media == "/word/media/image1.png"));
        assert!(s.doc().media.contains_key("/word/media/image1.png"));
    }

    #[test]
    fn picture_selection_covers_the_picture_atom() {
        let s = Session::new(doc_with_picture());
        let sel = s.picture_selection(&[0], "/word/media/image1.png").unwrap();
        let len = para::atom_len(&RunContent::Image(Box::new(picture())));
        assert_eq!((sel.anchor.offset, sel.focus.offset), (2, 2 + len));
        assert!(s.picture_selection(&[0], "/word/media/other.png").is_none());
    }

    #[test]
    fn the_tools_of_a_picture_are_offered_for_the_selected_picture_only() {
        let mut s = Session::new(doc_with_picture());
        // "ab" and the picture: beside it is text.
        for at in [2, 5] {
            s.set_selection(Selection::caret(Pos::new(0, at)));
            assert!(!s.format_state().picture_tools, "{at}");
        }
        s.set_selection(Selection {
            anchor: Pos::new(0, 2),
            focus: Pos::new(0, 5),
        });
        assert!(s.format_state().picture_tools);
        s.set_selection(Selection {
            anchor: Pos::new(0, 1),
            focus: Pos::new(0, 5),
        });
        assert!(!s.format_state().picture_tools);
    }
}
