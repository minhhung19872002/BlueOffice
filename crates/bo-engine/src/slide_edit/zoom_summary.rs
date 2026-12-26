//! Picking the sections of a summary zoom again (SLIDE-ZOOM-001, [MS-PPTX] §2.10
//! CT_SummaryZoom): sections it shows already keep their object (options, own picture,
//! unknown markup), new ones get a preview, and all are laid out as a grid.

use super::clip::rel_ids;
use super::ops::node_at;
use super::picture::{drop_if_unused, rel_part};
use super::zoom::{
    add_object_rels, bounds_of, edit_frame, emu_box, grid_boxes, grid_in, selected_zooms,
    zoom_props, Planned, EMU_PT,
};
use super::{next_shape_id, sections, slide_size, EditError, SlideSel, Tx, R};
use bo_pptx::zoom::{self as z, NewObject, SummaryItem, ZoomKind, ZoomTarget};

/// Show the sections `picked` (0-based) in the selected summary zoom.
pub(super) fn cmd_sections(
    tx: &mut Tx<'_>,
    sel: &SlideSel,
    picked: &[usize],
    fonts: &mut bo_text::FontManager,
) -> R<()> {
    let slide = sel.slide;
    let path = selected_zooms(tx.pres, sel, false)
        .into_iter()
        .find(|p| {
            node_at(tx.pres, slide, p)
                .and_then(z::node_zoom)
                .and_then(z::zoom_kind)
                == Some(ZoomKind::Summary)
        })
        .ok_or(EditError::Refused("noZoom"))?;
    let frame = node_at(tx.pres, slide, &path)
        .and_then(z::node_zoom)
        .ok_or(EditError::Refused("noZoom"))?
        .clone();
    let old = z::zoom_objects(&frame);
    let mut picked = picked.to_vec();
    picked.sort_unstable();
    picked.dedup();
    let secs: Vec<_> = sections::sections_out(tx.pres)
        .into_iter()
        .enumerate()
        .filter(|(i, s)| picked.contains(i) && s.count > 0)
        .map(|(_, s)| s)
        .collect();
    if secs.is_empty() {
        return Err(EditError::Refused("noTarget"));
    }

    // Where the grid goes: a zoom left where it was made takes the area of a new one, a
    // zoom that was moved or resized keeps its box.
    let (sw, sh) = slide_size(tx.pres);
    let made: Vec<[i64; 4]> = grid_boxes(sw, sh, old.len())
        .into_iter()
        .map(emu_box)
        .collect();
    let (off, ext) = (
        frame.xfrm.off.unwrap_or_default(),
        frame.xfrm.ext.unwrap_or_default(),
    );
    let now = [off.0, off.1, ext.0, ext.1];
    let unmoved = now
        .iter()
        .zip(bounds_of(&made))
        .all(|(a, b)| (a - b).abs() <= 2);
    let boxes: Vec<[i64; 4]> = if unmoved {
        grid_boxes(sw, sh, secs.len())
    } else {
        grid_in(now.map(|v| v as f64 / EMU_PT), sh / sw, secs.len())
    }
    .into_iter()
    .map(emu_box)
    .collect();
    let rect = if unmoved { bounds_of(&boxes) } else { now };

    let kept = |id: &str| {
        old.iter().position(
            |o| matches!(&o.target, ZoomTarget::Section { id: x } if x.eq_ignore_ascii_case(id)),
        )
    };
    let plan: Vec<Planned> = secs
        .iter()
        .zip(&boxes)
        .filter(|(s, _)| kept(&s.id).is_none())
        .map(|(s, b)| Planned {
            target: ZoomTarget::Section { id: s.id.clone() },
            rect: *b,
            preview: s.first,
            name: s.name.clone(),
        })
        .collect();
    let mut rids = add_object_rels(tx, slide, &plan, fonts)?.into_iter();
    let mut plan = plan.into_iter();
    let mut id =
        next_shape_id(tx.pres, slide).max(frame.alt.as_deref().map_or(0, z::max_fallback_id) + 1);
    // New objects behave like the ones beside them.
    let like = old.first().map(|o| o.props.clone()).unwrap_or_default();
    let mut ids: Vec<String> = Vec::new();
    let mut items = Vec::new();
    for (s, b) in secs.iter().zip(&boxes) {
        if let Some(index) = kept(&s.id) {
            items.push(SummaryItem::Keep { index, rect: *b });
            continue;
        }
        let (Some(p), Some((image_rid, link_rid))) = (plan.next(), rids.next()) else {
            break;
        };
        let mut props = zoom_props(tx, &format!("{}\u{0}{id}", p.name));
        if ids.contains(&props.id) {
            props.id = sections::new_id(&[props.id.as_str()], &id.to_string());
        }
        ids.push(props.id.clone());
        props.return_to_parent = like.return_to_parent;
        props.transition_ms = like.transition_ms;
        items.push(SummaryItem::New {
            object: Box::new(NewObject {
                target: p.target,
                props,
                rect: p.rect,
                image_rid,
                link_rid,
                name: p.name,
            }),
            id,
        });
        id += 1;
    }
    let mut done = false;
    edit_frame(tx, slide, &path, |f| {
        f.xfrm.off = Some((rect[0], rect[1]));
        f.xfrm.ext = Some((rect[2], rect[3]));
        done = z::set_summary_objects(f, &items);
    })?;
    if !done {
        return Err(EditError::Refused("noZoom"));
    }
    // Pictures and links of the sections taken out.
    let mut gone: Vec<String> = old.iter().filter_map(|o| o.image_rid.clone()).collect();
    gone.extend(
        frame
            .alt
            .as_deref()
            .map(z::fallback_rids)
            .unwrap_or_default(),
    );
    gone.sort_unstable();
    gone.dedup();
    // (As written: the frame as first read, kept with the zoom, still names the old ones.)
    let used: Vec<String> = tx
        .pres
        .slides
        .get(slide)
        .map(|s| s.data.shapes.iter().flat_map(rel_ids).collect())
        .unwrap_or_default();
    for rid in gone.into_iter().filter(|r| !used.contains(r)) {
        let part = rel_part(tx.pres, slide, &rid);
        tx.fields(slide, |f| f.rels.retain(|r| r.id != rid))?;
        if let Some(p) = part.filter(|p| p.contains("/media/")) {
            drop_if_unused(tx, &p)?;
        }
    }
    Ok(())
}
