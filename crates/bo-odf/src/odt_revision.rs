//! Tracked changes that ODF 1.3 Part 3, §5.5 has no form for. A `text:format-change` says who
//! and when but not what was there before, and paragraph marks, rows and cells have no regions
//! at all: BlueOffice's `bo:` attributes say it, which other programs pass over.

use crate::dom::{escape, Element};
use crate::ns::BO;
use crate::units::{fmt_pt, parse_text_length as parse_length};
use bo_model::{
    CellMerge, HeightRule, RevMark, RevisionInfo, RowProps, RowPropsChange, TableWidth, VMerge,
};
use std::fmt::Write as _;

/// `bo:<what>-by`, `bo:<what>-date`: who made a change and when.
pub(crate) fn write_info(out: &mut String, what: &str, i: &RevisionInfo) {
    let _ = write!(out, r#" bo:{what}-by="{}""#, escape(&i.author));
    if let Some(d) = &i.date {
        let _ = write!(out, r#" bo:{what}-date="{}""#, escape(d));
    }
}

/// [`write_info`] of an insertion or deletion, with `bo:<what>-moved` for a side of a move.
pub(crate) fn write_mark(out: &mut String, what: &str, m: Option<&RevMark>) {
    if let Some(m) = m {
        write_info(out, what, &m.info);
        if m.moved {
            let _ = write!(out, r#" bo:{what}-moved="true""#);
        }
    }
}

/// The inverse of [`write_info`]; `id` is the revision's.
pub(crate) fn read_info(e: &Element, what: &str, id: &mut i32) -> Option<RevisionInfo> {
    let author = e.attr(BO, &format!("{what}-by"))?.to_owned();
    *id = id.saturating_add(1);
    Some(RevisionInfo {
        id: *id,
        author,
        date: e.attr(BO, &format!("{what}-date")).map(str::to_owned),
    })
}

/// The inverse of [`write_mark`].
pub(crate) fn read_mark(e: &Element, what: &str, id: &mut i32) -> Option<RevMark> {
    Some(RevMark {
        info: read_info(e, what, id)?,
        moved: e.attr(BO, &format!("{what}-moved")) == Some("true"),
    })
}

/// The tracked changes of a row (ECMA-376 Part 1, §17.13.5.19 ins, §17.13.5.12 del,
/// §17.13.5.37 trPrChange) on its `table:table-row`.
pub(crate) fn write_row(out: &mut String, p: &RowProps) {
    write_mark(out, "inserted", p.ins.as_ref());
    write_mark(out, "deleted", p.del.as_ref());
    let Some(c) = &p.change else { return };
    write_info(out, "changed", &c.info);
    if c.header {
        out.push_str(r#" bo:old-header="true""#);
    }
    if c.cant_split {
        out.push_str(r#" bo:old-keep-together="always""#);
    }
    if let Some((h, rule)) = c.height {
        let name = match rule {
            HeightRule::AtLeast => "min-row-height",
            HeightRule::Exact => "row-height",
        };
        let _ = write!(out, r#" bo:old-{name}="{}""#, fmt_pt(h));
    }
}

/// The inverse of [`write_row`].
pub(crate) fn read_row(e: &Element, p: &mut RowProps, id: &mut i32) {
    p.ins = read_mark(e, "inserted", id);
    p.del = read_mark(e, "deleted", id);
    p.change = read_info(e, "changed", id).map(|info| {
        let height = |n: &str, rule| Some((e.attr(BO, n).and_then(parse_length)?, rule));
        Box::new(RowPropsChange {
            info,
            header: e.attr(BO, "old-header") == Some("true"),
            cant_split: e.attr(BO, "old-keep-together") == Some("always"),
            height: height("old-row-height", HeightRule::Exact)
                .or_else(|| height("old-min-row-height", HeightRule::AtLeast)),
        })
    });
}

fn merge_name(m: Option<VMerge>) -> &'static str {
    match m {
        Some(VMerge::Restart) => "start",
        Some(VMerge::Continue) => "covered",
        None => "none",
    }
}

pub(crate) fn merge_named(name: Option<&str>) -> Option<VMerge> {
    match name {
        Some("start") => Some(VMerge::Restart),
        Some("covered") => Some(VMerge::Continue),
        _ => None,
    }
}

/// The insertion, deletion and merge of a cell (ECMA-376 Part 1, §17.13.5.4 cellIns, §17.13.5.3
/// cellDel, §17.13.5.6 cellMerge) and what a change of its properties (§17.13.5.36 tcPrChange)
/// says beside its former style `style`.
pub(crate) fn write_cell(out: &mut String, p: &bo_model::CellProps, style: Option<&str>) {
    write_mark(out, "inserted", p.ins.as_ref());
    write_mark(out, "deleted", p.del.as_ref());
    if let Some(m) = &p.merge {
        write_info(out, "merged", &m.info);
        let _ = write!(
            out,
            r#" bo:merge="{}" bo:old-merge="{}""#,
            merge_name(m.v_merge),
            merge_name(m.v_merge_orig)
        );
    }
    let (Some(c), Some(style)) = (&p.change, style) else {
        return;
    };
    write_info(out, "changed", &c.info);
    let _ = write!(out, r#" bo:old-style-name="{}""#, escape(style));
    if c.old.borders.is_none() {
        out.push_str(r#" bo:old-borders="table""#);
    } else if c.old.borders == p.borders {
        out.push_str(r#" bo:old-borders="same""#);
    }
    if c.old.grid_span > 1 {
        let _ = write!(out, r#" bo:old-columns-spanned="{}""#, c.old.grid_span);
    }
    if c.old.v_merge.is_some() {
        let _ = write!(
            out,
            r#" bo:old-rows-spanned="{}""#,
            merge_name(c.old.v_merge)
        );
    }
    if c.old.width != p.width {
        let w = match c.old.width {
            Some(TableWidth::Dxa(w)) => fmt_pt(w),
            Some(TableWidth::Pct(p)) => format!("{}%", f64::from(p) / 50.0),
            _ => "auto".to_owned(),
        };
        let _ = write!(out, r#" bo:old-width="{w}""#);
    }
}

/// The inverse of [`write_cell`]; `old` turns the former style into properties.
pub(crate) fn read_cell(
    e: &Element,
    p: &mut bo_model::CellProps,
    id: &mut i32,
    old: impl FnOnce(&str) -> bo_model::CellProps,
) {
    p.ins = read_mark(e, "inserted", id);
    p.del = read_mark(e, "deleted", id);
    p.merge = read_info(e, "merged", id).map(|info| {
        Box::new(CellMerge {
            info,
            v_merge: merge_named(e.attr(BO, "merge")),
            v_merge_orig: merge_named(e.attr(BO, "old-merge")),
        })
    });
    let Some(style) = e.attr(BO, "old-style-name") else {
        return;
    };
    p.change = read_info(e, "changed", id).map(|info| {
        let mut o = old(style);
        match e.attr(BO, "old-borders") {
            Some("table") => o.borders = None,
            Some("same") => o.borders.clone_from(&p.borders),
            _ => {}
        }
        o.grid_span = e
            .attr(BO, "old-columns-spanned")
            .and_then(|n| n.parse().ok())
            .unwrap_or(1)
            .clamp(1, 64);
        o.v_merge = merge_named(e.attr(BO, "old-rows-spanned"));
        o.width = e.attr(BO, "old-width").and_then(|w| {
            if let Some(p) = w.strip_suffix('%') {
                let p = p
                    .parse::<f64>()
                    .ok()
                    .filter(|p| (0.0..=1000.0).contains(p))?;
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                return Some(TableWidth::Pct((p * 50.0).round() as u32));
            }
            Some(parse_length(w).map_or(TableWidth::Auto, TableWidth::Dxa))
        });
        Box::new(bo_model::CellPropsChange { info, old: o })
    });
}
