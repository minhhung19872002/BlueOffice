//! Sheet background picture (ECMA-376 Part 1, §18.3.1.67 `picture`): an image of the worksheet
//! tiled behind the cells on screen (never printed).
//!
//! The element and its image are kept with the workbook's other unmodelled parts, so the
//! writer saves them like any kept part; [`image_part`] names the image and [`set_image`]
//! adds, replaces or removes it.

use bo_model::sheet::{OpaqueRel, RawXml, Workbook, Worksheet};

use crate::formctl::{attr_of, tags, TagKind};
use crate::hfpicture::{fresh, fresh_rid, image_content_type, put, REL_IMAGE};

/// Relationship id of the worksheet's `picture` element.
fn rid(ws: &Worksheet) -> Option<String> {
    ws.unknown.iter().find_map(|u| {
        let ts = tags(&u.xml);
        let t = ts
            .iter()
            .find(|t| t.kind != TagKind::Close && t.local(&u.xml) == "picture")?;
        attr_of(t.text(&u.xml), "r:id")
    })
}

/// Absolute name of the image part drawn behind the cells of `ws`.
#[must_use]
pub fn image_part(ws: &Worksheet) -> Option<&str> {
    let id = rid(ws)?;
    ws.rels
        .iter()
        .find(|r| r.id == id && !r.external)
        .map(|r| r.target.as_str())
}

/// Puts `image` (bytes and file extension) behind the cells of sheet `sheet`, or removes the
/// background (`None`). `false` when there is no such sheet.
pub fn set_image(wb: &mut Workbook, sheet: usize, image: Option<(&[u8], &str)>) -> bool {
    let Some(ws) = wb.sheets.get_mut(sheet) else {
        return false;
    };
    if let Some(id) = rid(ws) {
        let old = ws
            .rels
            .iter()
            .position(|r| r.id == id)
            .map(|k| ws.rels.remove(k).target);
        ws.unknown.retain(|u| {
            let ts = tags(&u.xml);
            !ts.iter().any(|t| t.local(&u.xml) == "picture")
        });
        // The image part goes when no other sheet or part names it.
        if let Some(old) = old {
            let file = old.rsplit('/').next().unwrap_or(&old).to_owned();
            let used = wb
                .sheets
                .iter()
                .flat_map(|s| &s.rels)
                .any(|r| r.target.eq_ignore_ascii_case(&old))
                || wb.opaque.parts.iter().any(|p| {
                    p.name.ends_with(".rels") && String::from_utf8_lossy(&p.data).contains(&file)
                });
            if !used {
                wb.opaque
                    .parts
                    .retain(|p| !p.name.eq_ignore_ascii_case(&old));
            }
        }
    }
    let Some((data, ext)) = image else {
        return true;
    };
    let ext = if ext.eq_ignore_ascii_case("jpg") {
        "jpeg".to_owned()
    } else {
        ext.to_ascii_lowercase()
    };
    let name = fresh(&wb.opaque.parts, "/xl/media/background", &ext);
    put(
        &mut wb.opaque.parts,
        &name,
        Some(image_content_type(&ext)),
        data.to_vec(),
    );
    let ws = &mut wb.sheets[sheet];
    let ids: Vec<&str> = ws.rels.iter().map(|r| r.id.as_str()).collect();
    let id = fresh_rid(&ids);
    ws.rels.push(OpaqueRel {
        id: id.clone(),
        rel_type: REL_IMAGE.to_owned(),
        target: name,
        external: false,
    });
    ws.unknown.push(RawXml {
        after: "picture".into(),
        xml: format!("<picture r:id=\"{id}\"/>"),
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    // source: ECMA-376 Part 1, §18.3.1.67 (picture), §18.3.1.99 (order of worksheet children)
    #[test]
    fn a_background_is_saved_replaced_and_removed() {
        let mut wb = Workbook::new();
        assert!(set_image(&mut wb, 0, Some((b"\x89PNG1", "png"))));
        let bytes = crate::write_xlsx(&wb).unwrap();
        let mut back = crate::read_xlsx(&bytes).unwrap();
        let part = image_part(&back.sheets[0]).unwrap().to_owned();
        let data = |wb: &Workbook, n: &str| {
            wb.opaque
                .parts
                .iter()
                .find(|p| p.name == n)
                .map(|p| p.data.clone())
        };
        assert_eq!(data(&back, &part).unwrap(), b"\x89PNG1");
        assert!(set_image(&mut back, 0, Some((b"\xFF\xD8\xFF2", "jpg"))));
        let second = image_part(&back.sheets[0]).unwrap().to_owned();
        assert!(second.ends_with(".jpeg"));
        assert!(data(&back, &part).is_none(), "the old image goes");
        assert!(set_image(&mut back, 0, None));
        assert!(image_part(&back.sheets[0]).is_none());
        assert!(data(&back, &second).is_none());
        assert!(!set_image(&mut back, 9, None));
    }
}
