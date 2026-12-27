//! Objects of other applications and clips on the slides of a `.ppt` ([MS-PPT] §2.10).

use crate::bytes::{i32_at, u16_at, u32_at, utf16};
use crate::ppt::children;
use crate::ppt_show::ShowCtx;
use std::collections::HashMap;

const RT_EXTERNAL_OBJECT_LIST: u16 = 0x0409;
const RT_EXTERNAL_OBJECT_REF_ATOM: u16 = 0x0BC1;
const RT_EXTERNAL_OLE_OBJECT_ATOM: u16 = 0x0FC3;
const RT_EXTERNAL_OLE_EMBED: u16 = 0x0FCC;
const RT_EXTERNAL_OLE_LINK: u16 = 0x0FCE;
const RT_EXTERNAL_OLE_CONTROL: u16 = 0x0FEE;
const RT_EXTERNAL_MEDIA_ATOM: u16 = 0x1004;
const RT_EXTERNAL_AVI_MOVIE: u16 = 0x1006;
const RT_EXTERNAL_MCI_MOVIE: u16 = 0x1007;
const RT_EXTERNAL_MIDI_AUDIO: u16 = 0x100D;
const RT_EXTERNAL_CD_AUDIO: u16 = 0x100E;
const RT_EXTERNAL_WAV_AUDIO_EMBEDDED: u16 = 0x100F;
const RT_EXTERNAL_WAV_AUDIO_LINK: u16 = 0x1010;
const RT_EXTERNAL_WAV_AUDIO_EMBEDDED_ATOM: u16 = 0x1013;
const RT_ANIMATION_INFO: u16 = 0x1014;
const RT_ANIMATION_INFO_ATOM: u16 = 0x0FF1;
const RT_BINARY_TAG_DATA_BLOB: u16 = 0x138B;
const RT_COMMENT_10: u16 = 0x2EE0;
const RT_COMMENT_10_ATOM: u16 = 0x2EE1;
const RT_CSTRING: u16 = 0x0FBA;
/// Charts whose data are kept.
const MAX_CHARTS: usize = 500;
/// Comments kept of a slide.
const MAX_COMMENTS: usize = 5000;

/// What a shape of a slide holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PptObject {
    /// A recorded or inserted sound: index into [`crate::PptDeck::sounds`].
    Sound(usize),
    /// A chart: index into [`crate::PptDeck::charts`].
    Chart(usize),
    /// An object of another application, of which only the picture is read.
    Other,
    /// A clip in a file beside the document.
    Clip,
}

/// The objects of a document by their ids.
#[derive(Debug, Clone, Default)]
pub(crate) struct ObjectCtx {
    by_id: HashMap<u32, PptObject>,
}

impl ObjectCtx {
    /// Reads the ExObjListContainer of the DocumentContainer `doc`. `storage` gives the compound
    /// file of a persist object. Returns the charts too, each a compound file with a workbook.
    pub fn read(
        doc: &[u8],
        show: &ShowCtx,
        mut storage: impl FnMut(u32) -> Option<Vec<u8>>,
    ) -> (Self, Vec<Vec<u8>>) {
        let (mut by_id, mut charts) = (HashMap::new(), Vec::new());
        let lists = children(doc);
        let lists = lists
            .iter()
            .filter(|(h, _)| h.typ == RT_EXTERNAL_OBJECT_LIST);
        for (h, body) in lists.flat_map(|(_, d)| children(d)) {
            let records = children(body);
            let atom = |typ: u16| records.iter().find(|(h, _)| h.typ == typ).map(|(_, d)| *d);
            let number = |typ: u16, at: usize| atom(typ).and_then(|d| u32_at(d, at).ok());
            let (id, object) = match h.typ {
                RT_EXTERNAL_OLE_EMBED => {
                    // ExOleObjAtom: exObjId at 8, persistIdRef at 16; strings: menu name,
                    // progId, name.
                    let id = number(RT_EXTERNAL_OLE_OBJECT_ATOM, 8);
                    let chart = records
                        .iter()
                        .find(|(h, _)| h.typ == RT_CSTRING && h.instance == 2)
                        .is_some_and(|(_, d)| is_chart(&utf16(d)));
                    let data = number(RT_EXTERNAL_OLE_OBJECT_ATOM, 16)
                        .filter(|_| chart && charts.len() < MAX_CHARTS)
                        .and_then(&mut storage);
                    (
                        id,
                        data.map_or(PptObject::Other, |d| {
                            charts.push(d);
                            PptObject::Chart(charts.len() - 1)
                        }),
                    )
                }
                RT_EXTERNAL_OLE_LINK | RT_EXTERNAL_OLE_CONTROL => {
                    (number(RT_EXTERNAL_OLE_OBJECT_ATOM, 8), PptObject::Other)
                }
                RT_EXTERNAL_WAV_AUDIO_EMBEDDED => {
                    let sound = number(RT_EXTERNAL_WAV_AUDIO_EMBEDDED_ATOM, 0)
                        .and_then(|id| show.sound(id));
                    (
                        number(RT_EXTERNAL_MEDIA_ATOM, 0),
                        sound.map_or(PptObject::Clip, PptObject::Sound),
                    )
                }
                RT_EXTERNAL_WAV_AUDIO_LINK | RT_EXTERNAL_MIDI_AUDIO | RT_EXTERNAL_CD_AUDIO => {
                    (number(RT_EXTERNAL_MEDIA_ATOM, 0), PptObject::Clip)
                }
                RT_EXTERNAL_AVI_MOVIE | RT_EXTERNAL_MCI_MOVIE => {
                    // The atom is in an ExVideoContainer.
                    let id = records.iter().find_map(|(_, d)| {
                        let list = children(d);
                        let (_, a) = list.iter().find(|(h, _)| h.typ == RT_EXTERNAL_MEDIA_ATOM)?;
                        u32_at(a, 0).ok()
                    });
                    (id, PptObject::Clip)
                }
                _ => continue,
            };
            if let Some(id) = id {
                by_id.entry(id).or_insert(object);
            }
        }
        (ObjectCtx { by_id }, charts)
    }

    /// The object of the shape with the OfficeArtClientData `data`.
    pub fn of(&self, data: &[u8]) -> Option<PptObject> {
        let list = children(data);
        let (_, d) = list
            .iter()
            .find(|(h, _)| h.typ == RT_EXTERNAL_OBJECT_REF_ATOM)?;
        self.by_id.get(&u32_at(d, 0).ok()?).copied()
    }
}

/// Programs whose objects are charts in a workbook.
fn is_chart(prog_id: &str) -> bool {
    let id = prog_id.trim_end_matches('\0').to_ascii_lowercase();
    id.starts_with("excel.chart") || id.starts_with("msgraph.chart")
}

/// A comment on a slide ([MS-PPT] §2.5.22 Comment10Container).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PptComment {
    /// Who wrote it.
    pub author: String,
    /// When: `2026-12-27T20:15:00.000`; empty when the file does not say.
    pub date: String,
    /// Its text, lines ended by `\n`.
    pub text: String,
    /// Where it is on the slide in EMU.
    pub pos: (i64, i64),
}

/// The records below `body` that `f` wants, those of the tags newer versions write
/// (BinaryTagDataBlob) too.
fn each<'a>(body: &'a [u8], depth: usize, f: &mut impl FnMut(u16, &'a [u8]) -> bool) {
    for (h, d) in children(body) {
        if f(h.typ, d) && depth < 24 && (h.ver == 0x0F || h.typ == RT_BINARY_TAG_DATA_BLOB) {
            each(d, depth + 1, f);
        }
    }
}

/// The comments of the SlideContainer `slide`, the oldest first.
pub(crate) fn comments(slide: &[u8]) -> Vec<PptComment> {
    let mut out = Vec::new();
    each(slide, 0, &mut |typ, d| {
        if typ == RT_COMMENT_10 && out.len() < MAX_COMMENTS {
            out.push(comment(d));
        }
        typ != RT_COMMENT_10
    });
    out
}

fn comment(body: &[u8]) -> PptComment {
    let mut c = PptComment::default();
    for (h, d) in children(body) {
        match (h.typ, h.instance) {
            (RT_CSTRING, 0) => c.author = utf16(d),
            (RT_CSTRING, 1) => c.text = utf16(d).replace(['\r', '\u{000B}'], "\n"),
            (RT_COMMENT_10_ATOM, _) => {
                // index, SYSTEMTIME, anchor in master units (576 per inch).
                let n = |i: usize| u16_at(d, 4 + i * 2).unwrap_or(0);
                let (year, month, day) = (n(0), n(1), n(3));
                if (1601..=9999).contains(&year)
                    && (1..=12).contains(&month)
                    && (1..=31).contains(&day)
                    && n(4) < 24
                    && n(5) < 60
                    && n(6) < 60
                {
                    c.date = format!(
                        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}",
                        n(4),
                        n(5),
                        n(6),
                        n(7).min(999)
                    );
                }
                let at = |o: usize| i64::from(i32_at(d, o).unwrap_or(0)) * 914_400 / 576;
                c.pos = (at(20), at(24));
            }
            _ => {}
        }
    }
    c
}

/// The clip of the shape with the OfficeArtClientData `data` starts by itself: fAutomatic and fPlay
/// of its AnimationInfoAtom ([MS-PPT] §2.8.2), which is where clips have this in all versions.
pub(crate) fn plays(data: &[u8]) -> bool {
    let list = children(data);
    let info = list.iter().find(|(h, _)| h.typ == RT_ANIMATION_INFO);
    info.is_some_and(|(_, d)| {
        let atoms = children(d);
        let atom = atoms.iter().find(|(h, _)| h.typ == RT_ANIMATION_INFO_ATOM);
        let flags = atom.and_then(|(_, a)| u32_at(a, 4).ok()).unwrap_or(0);
        flags & 0x0104 == 0x0104
    })
}

/// The slide has animations only versions before 2002 read (AnimationInfoContainer).
pub(crate) fn has_old_animations(slide: &[u8]) -> bool {
    let mut found = false;
    each(slide, 0, &mut |typ, d| {
        // Those of clips are read with them.
        let atoms = children(d);
        let clip = |(h, a): &(crate::ppt::Hdr, &[u8])| {
            h.typ == RT_ANIMATION_INFO_ATOM && u32_at(a, 4).unwrap_or(0) & 0x0100 != 0
        };
        found |= typ == RT_ANIMATION_INFO && !atoms.iter().any(clip);
        !found
    });
    found
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::ppt::tests::rec;

    fn words(v: &[u32]) -> Vec<u8> {
        v.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    fn text(instance: u16, s: &str) -> Vec<u8> {
        let b: Vec<u8> = s.encode_utf16().flat_map(u16::to_le_bytes).collect();
        rec(0, instance, RT_CSTRING, &b)
    }

    #[test]
    fn objects_by_their_ids() {
        let ole = |id: u32, persist: u32, prog: &str| {
            let atom = words(&[1, 0, id, 0xE, persist, 0]);
            let body = [
                rec(1, 0, RT_EXTERNAL_OLE_OBJECT_ATOM, &atom),
                text(1, "Chart"),
                text(2, prog),
            ];
            rec(0x0F, 0, RT_EXTERNAL_OLE_EMBED, &body.concat())
        };
        let media = rec(0, 0, RT_EXTERNAL_MEDIA_ATOM, &words(&[8, 0]));
        let video = rec(0x0F, 0, 0x1005, &media);
        let list = [
            ole(1, 7, "Excel.Chart.8"),
            ole(2, 8, "Excel.Chart.8"),
            ole(3, 7, "Word.Document.8"),
            rec(0x0F, 0, RT_EXTERNAL_AVI_MOVIE, &video),
        ]
        .concat();
        let doc = rec(0x0F, 0, RT_EXTERNAL_OBJECT_LIST, &list);
        let (ctx, charts) = ObjectCtx::read(&doc, &ShowCtx::default(), |id| {
            (id == 7).then(|| b"file".to_vec())
        });
        assert_eq!(charts, [b"file".to_vec()]);
        let of = |id: u32| ctx.of(&rec(0, 0, RT_EXTERNAL_OBJECT_REF_ATOM, &words(&[id])));
        assert_eq!(of(1), Some(PptObject::Chart(0)));
        assert_eq!(of(2), Some(PptObject::Other));
        assert_eq!(of(3), Some(PptObject::Other));
        assert_eq!(of(8), Some(PptObject::Clip));
        assert_eq!(of(9), None);
    }

    #[test]
    fn comments_are_read_from_the_newer_tags() {
        let mut atom = words(&[1]);
        for n in [2026u16, 12, 0, 27, 20, 15, 9, 7] {
            atom.extend(n.to_le_bytes());
        }
        atom.extend(words(&[576, 288]));
        let own = [
            text(0, "Lan"),
            text(1, "One\rTwo"),
            text(2, "L"),
            rec(0, 0, RT_COMMENT_10_ATOM, &atom),
        ]
        .concat();
        let own = rec(0x0F, 0, RT_COMMENT_10, &own);
        let tag = rec(0, 0, RT_BINARY_TAG_DATA_BLOB, &own);
        let slide = rec(0x0F, 0, 0x1388, &rec(0x0F, 0, 0x138A, &tag));
        assert_eq!(
            comments(&slide),
            [PptComment {
                author: "Lan".into(),
                date: "2026-12-27T20:15:09.007".into(),
                text: "One\nTwo".into(),
                pos: (914_400, 457_200),
            }]
        );
        assert!(!has_old_animations(&slide));
        // source: the atom of a recorded narration in a file of the reference application.
        let atom = words(&[0x0700_0000, 0x1104, 0, 0, 2, 0, 0]);
        let info = |a: &[u8]| {
            rec(
                0x0F,
                0,
                RT_ANIMATION_INFO,
                &rec(1, 0, RT_ANIMATION_INFO_ATOM, a),
            )
        };
        assert!(plays(&info(&atom)));
        assert!(!has_old_animations(&rec(0x0F, 0, 0xF004, &info(&atom))));
        assert!(!plays(&info(&words(&[0, 0x0004, 0, 0, 2, 0, 0]))));
        let old = rec(0x0F, 0, RT_ANIMATION_INFO, &[]);
        assert!(has_old_animations(&rec(0x0F, 0, 0xF004, &old)));
    }
}
