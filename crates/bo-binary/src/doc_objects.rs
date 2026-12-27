//! Objects of other programs in a `.doc` ([MS-DOC] §2.1.4 ObjectPool Storage, §2.9.165 ODT) →
//! the embedded packages of `w:object` (ECMA-376 Part 1, §17.3.3.19).

use crate::bytes::u16_at;
use crate::doc::Reader;
use crate::doc_lost::DocLost;
use crate::{Cfb, Result};
use bo_model::ole::{parse_link_instr, OleLink, OleObject};
use bo_model::{Image, RunContent};
use std::collections::HashMap;
use std::io::Write as _;
use std::ops::Range;
use std::sync::Arc;

/// Most bytes and objects of a document.
const MAX_BYTES: u64 = 512 << 20;
const MAX_OBJECTS: usize = 10_000;

/// An object: its file and what it is told to look like.
#[derive(Debug, Default)]
pub(crate) struct Object {
    /// The bytes, as a file of the program (`package`) or a compound file.
    data: Vec<u8>,
    package: bool,
    icon: bool,
    /// A link that is not updated by itself.
    manual: bool,
}

/// The objects by the number their storage is named after.
pub(crate) fn read(cfb: &mut Cfb<'_>) -> HashMap<u32, Object> {
    let mut out = HashMap::new();
    let mut left = MAX_BYTES;
    for (name, streams) in cfb.storages("/ObjectPool").into_iter().take(MAX_OBJECTS) {
        // The number may be negative, §2.6.1 sprmCPicLocation.
        let id = name.strip_prefix('_').and_then(|n| n.parse::<i64>().ok());
        let Some(id) = id.and_then(|n| u32::try_from(n & 0xFFFF_FFFF).ok()) else {
            continue;
        };
        if let Ok(o) = object(cfb, &format!("/ObjectPool/{name}"), &streams, &mut left) {
            out.insert(id, o);
        }
    }
    out
}

fn object(cfb: &mut Cfb<'_>, root: &str, streams: &[String], left: &mut u64) -> Result<Object> {
    let mut read = |cfb: &mut Cfb<'_>, name: &str| -> Result<Vec<u8>> {
        let d = cfb.read_capped(&format!("{root}/{name}"), *left)?;
        *left -= d.len() as u64;
        Ok(d)
    };
    let mut out = Object::default();
    // §2.9.166 ODTPersist1: fIcon, fManual
    if let Ok(flags) = read(cfb, "\u{3}ObjInfo").and_then(|d| u16_at(&d, 0)) {
        out.icon = flags & 0x40 != 0;
        out.manual = flags & 0x100 != 0;
    }
    if streams.iter().any(|s| s == "Package") {
        out.data = read(cfb, "Package")?;
        out.package = true;
        return Ok(out);
    }
    let mut file = cfb::CompoundFile::create(std::io::Cursor::new(Vec::new()))?;
    cfb.copy_class(root, &mut file)?;
    for name in streams {
        // What the document has of its own about the object.
        if name.starts_with('\u{3}') {
            continue;
        }
        let d = read(cfb, name)?;
        for (k, _) in name.match_indices('/') {
            let storage = format!("/{}", &name[..k]);
            if !file.is_storage(&storage) {
                file.create_storage(&storage)?;
            }
        }
        file.create_stream(format!("/{name}"))?.write_all(&d)?;
    }
    file.flush()?;
    out.data = file.into_inner().into_inner();
    Ok(out)
}

/// What the file of the program with `prog_id` is named.
fn extension(prog_id: &str) -> &'static str {
    let is = |start: &str| {
        prog_id
            .get(..start.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(start))
    };
    if is("Excel.SheetMacroEnabled") {
        "xlsm"
    } else if is("Excel.SheetBinary") {
        "xlsb"
    } else if is("Excel.") {
        "xlsx"
    } else if is("Word.DocumentMacroEnabled") {
        "docm"
    } else if is("Word.") {
        "docx"
    } else if is("PowerPoint.SlideMacroEnabled") {
        "sldm"
    } else if is("PowerPoint.ShowMacroEnabled") {
        "pptm"
    } else if is("PowerPoint.Slide.") {
        "sldx"
    } else if is("PowerPoint.") {
        "pptx"
    } else {
        "bin"
    }
}

impl Reader {
    /// The object of a field with this code whose separator tells of the storage `id`; the code
    /// of a link alone tells what it is.
    pub(crate) fn object(&mut self, code: &str, id: Option<u32>) -> Option<OleObject> {
        let object = id.and_then(|id| self.objects.remove(&id));
        let mut words = code.split_whitespace();
        if words.next()?.eq_ignore_ascii_case("LINK") {
            let (prog_id, source, item) = parse_link_instr(code)?;
            let manual = object.as_ref().is_some_and(|o| o.manual);
            return Some(OleObject {
                prog_id,
                link: Some(OleLink {
                    source,
                    item,
                    auto_update: !manual,
                }),
                icon: object.is_some_and(|o| o.icon),
                ..OleObject::default()
            });
        }
        // An ActiveX control is no package of a program.
        if code
            .trim_start()
            .get(..7)
            .is_some_and(|k| k.eq_ignore_ascii_case("CONTROL"))
        {
            return None;
        }
        let object = object?;
        let prog_id = words.next().unwrap_or("Package").trim_matches('"');
        let ext = if object.package {
            extension(prog_id)
        } else {
            "bin"
        };
        // A package of a program that is not known has no place in a part of its own.
        if object.package && ext == "bin" {
            return None;
        }
        let n = self.pictures.len() + 1;
        let package = format!("/word/embeddings/oleObject{n}.{ext}");
        self.pictures.insert(package.clone(), Arc::new(object.data));
        Some(OleObject {
            prog_id: prog_id.to_owned(),
            package,
            link: None,
            icon: object.icon,
        })
    }

    /// Gives the picture of a field with this code its object.
    pub(crate) fn show(&mut self, image: &mut Image, code: &str, id: Option<u32>) {
        match self.object(code, id) {
            Some(o) => image.ole = Some(Box::new(o)),
            None => {
                self.unread.insert(DocLost::Objects);
            }
        }
    }

    /// The field in the text of a shape that shows an object ([MS-ODRAW] §2.2.40 fOleShape):
    /// its code and the number of the storage.
    pub(crate) fn shape_field(
        &mut self,
        chars: &[(u16, u32)],
        at: Range<usize>,
    ) -> Option<(String, Option<u32>)> {
        let text = chars.get(at)?;
        let begin = text.iter().position(|c| c.0 == 0x13)? + 1;
        let sep = text
            .iter()
            .position(|c| c.0 == 0x14)
            .filter(|s| *s >= begin)?;
        let code: Vec<u16> = text[begin..sep].iter().map(|c| c.0).collect();
        let chp = self.run_props(text[sep].1, &bo_model::RunProps::default());
        Some((String::from_utf16_lossy(&code), chp.place))
    }
}

/// The picture of `item`, for its object.
pub(crate) fn picture_of(item: &mut RunContent) -> Option<&mut Image> {
    match item {
        RunContent::Image(i) if !i.media.is_empty() && i.ole.is_none() => Some(i),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storages_become_files_of_their_own() {
        let bytes = crate::test_util::cfb_file(
            &[
                ("/ObjectPool/_7/Contents", vec![1, 2, 3]),
                ("/ObjectPool/_7/Sub/More", vec![4]),
                ("/ObjectPool/_7/\u{3}ObjInfo", vec![0x40, 0, 3, 0]),
                ("/ObjectPool/_-2/Package", b"PK..".to_vec()),
                ("/ObjectPool/other/Package", vec![0]),
            ],
            &[],
        );
        let all = read(&mut Cfb::open(&bytes).unwrap());
        assert_eq!(all.len(), 2);
        assert!(all[&7].icon && !all[&7].package);
        let mut file = Cfb::open(&all[&7].data).unwrap();
        assert_eq!(file.read("/Contents").unwrap(), [1, 2, 3]);
        assert_eq!(file.read("/Sub/More").unwrap(), [4]);
        assert!(!file.has("/\u{3}ObjInfo"));
        let package = &all[&0xFFFF_FFFE];
        assert!(package.package);
        assert_eq!(package.data, b"PK..");
    }

    #[test]
    fn packages_are_named_after_their_program() {
        assert_eq!(extension("Excel.Sheet.12"), "xlsx");
        assert_eq!(extension("excel.sheetmacroenabled.12"), "xlsm");
        assert_eq!(extension("PowerPoint.Slide.12"), "sldx");
        assert_eq!(extension("PowerPoint.Show.12"), "pptx");
        assert_eq!(extension("Ê"), "bin");
    }
}
