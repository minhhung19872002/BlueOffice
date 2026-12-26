//! Quick looks of Table Design as real table styles (ECMA-376 Part 1, §17.7.6): the look's
//! lines and fills are a `w:style w:type="table"` of the document, the style options are the
//! table's own `w:tblLook` (§17.4.56). A style changed later (Modify Style) keeps its changes.

use crate::table_sets;
use crate::table_tools::{look, look_lines, LookOptions, LOOKS};
use bo_model::table_style::{TableLook, TablePart, TablePartKind as K};
use bo_model::{Color, Raw, Style, StyleKind, StyleSheet, Table, TableProps};

/// Id and name of the table style of quick look `preset`.
fn style_names(preset: &str) -> Option<(String, String)> {
    let i = LOOKS.iter().position(|l| *l == preset)?;
    let mut name = String::from("Bluestar");
    let mut id = String::from("Bluestar");
    let mut word = true;
    for c in LOOKS[i].chars() {
        if word || c.is_ascii_uppercase() {
            name.push(' ');
        }
        let c = if word { c.to_ascii_uppercase() } else { c };
        word = false;
        name.push(c);
        id.push(c);
    }
    Some((id, name))
}

/// The quick look whose table style is `id`.
pub fn preset_of(id: &str) -> Option<String> {
    LOOKS
        .into_iter()
        .find(|l| style_names(l).is_some_and(|n| n.0 == id))
        .map(str::to_owned)
        .or_else(|| table_sets::preset_of(id))
}

/// The table style of quick look `preset`.
fn look_style(preset: &str, sheet: &StyleSheet) -> Option<Style> {
    let lk = look(preset)?;
    let (id, name) = style_names(preset)?;
    let mut st = Style::new(&id, &name, StyleKind::Table);
    st.custom = true;
    st.quick = false;
    st.based_on = sheet.default_of(StyleKind::Table).map(|s| s.id.clone());
    let mut props = TableProps {
        borders: Some(look_lines(&lk)),
        ..TableProps::default()
    };
    // §17.7.6.7, §17.7.6.5: bands of one row and one column.
    for n in ["tblStyleRowBandSize", "tblStyleColBandSize"] {
        props
            .unknown
            .push(Raw::new(format!("<w:{n} w:val=\"1\"/>"), 0));
    }
    st.tblpr = Some(props);
    let mut fill = |kinds: &[K], hex: Option<&str>| {
        let Some(c) = hex.and_then(Color::from_hex) else {
            return;
        };
        for k in kinds {
            let mut p = TablePart::new(*k);
            p.cell.shading = Some(c);
            st.table_parts.push(p);
        }
    };
    fill(
        &[K::FirstRow, K::LastRow, K::FirstCol, K::LastCol],
        lk.header.or(lk.band),
    );
    fill(&[K::Band1Vert, K::Band1Horz], lk.band);
    Some(st)
}

/// `w:tblLook` (§17.4.56) of `t` from the style options.
pub(crate) fn set_look(t: &mut Table, o: LookOptions) {
    let bit = |on: bool, v: u32| if on { v } else { 0 };
    let n = |on: bool| u8::from(on);
    let bits = bit(o.header_row, 0x20)
        | bit(o.total_row, 0x40)
        | bit(o.first_column, 0x80)
        | bit(o.last_column, 0x100)
        | bit(!o.banded_rows, 0x200)
        | bit(!o.banded_columns, 0x400);
    let xml = format!(
        "<w:tblLook w:val=\"{bits:04X}\" w:firstRow=\"{}\" w:lastRow=\"{}\" w:firstColumn=\"{}\" \
         w:lastColumn=\"{}\" w:noHBand=\"{}\" w:noVBand=\"{}\"/>",
        n(o.header_row),
        n(o.total_row),
        n(o.first_column),
        n(o.last_column),
        n(!o.banded_rows),
        n(!o.banded_columns),
    );
    t.props.unknown.retain(|r| !r.xml.contains(":tblLook"));
    t.props.unknown.push(Raw::new(xml, 0));
}

/// The style options `t` asks for.
pub(crate) fn options_of(t: &Table) -> LookOptions {
    let l = TableLook::of(t);
    LookOptions {
        header_row: l.first_row,
        total_row: l.last_row,
        first_column: l.first_col,
        last_column: l.last_col,
        banded_rows: l.h_band,
        banded_columns: l.v_band,
    }
}

/// Gives `t` quick look `preset` (`""`: only the options change, for a table with a style):
/// its style, added to `sheet` when missing, and options, without lines and fills of its own.
/// `style:<id>` is a table style of the document, `clear` takes the style away. `slots` are the
/// theme colours. `false` for an unknown look.
pub(crate) fn apply(
    t: &mut Table,
    preset: &str,
    o: LookOptions,
    sheet: &mut StyleSheet,
    slots: &[(String, Color)],
) -> bool {
    if preset.is_empty() {
        if t.props.style.is_some() {
            set_look(t, o);
        }
        return t.props.style.is_some();
    }
    if preset == "clear" {
        t.props.style = None;
        t.props.borders = None;
        clear_cells(t);
        return true;
    }
    let own = preset.strip_prefix("style:");
    let names = style_names(preset).or_else(|| table_sets::names(preset));
    let Some(id) = own.map(str::to_owned).or(names.map(|n| n.0)) else {
        return false;
    };
    if own.is_some() {
        let table = |s: &Style| s.id == id && s.kind == StyleKind::Table;
        if !sheet.styles.iter().any(table) {
            return false;
        }
    } else if !sheet.styles.iter().any(|s| s.id == id) {
        let st = look_style(preset, sheet).or_else(|| table_sets::style(preset, sheet, slots));
        let Some(st) = st else {
            return false;
        };
        sheet.styles.push(st);
    }
    t.props.style = Some(id);
    t.props.borders = None;
    set_look(t, o);
    clear_cells(t);
    true
}

/// Takes the cells' own lines and fills away.
fn clear_cells(t: &mut Table) {
    for c in t.rows.iter_mut().flat_map(|r| &mut r.cells) {
        c.props.shading = None;
        c.props.shading_theme = None;
        c.props.shading_pattern = None;
        c.props.borders = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::TableEdit;
    use crate::table_tools::direct_fill;
    use crate::{Pos, Selection, Session};
    use bo_model::{Block, Document, ParaProps, Paragraph, Section};

    fn table(s: &Session) -> &Table {
        (s.doc().sections[0].blocks.iter())
            .find_map(|b| match b {
                Block::Table(t) => Some(t),
                _ => None,
            })
            .expect("a table")
    }

    fn with_table(rows: usize, cols: usize) -> Session {
        let mut s = Session::new(Document {
            sections: vec![Section {
                blocks: vec![Block::Paragraph(Paragraph::new(
                    ParaProps::default(),
                    Vec::new(),
                ))],
                ..Section::default()
            }],
            ..Document::default()
        });
        s.insert_table(rows, cols).expect("table");
        s.set_selection(Selection::caret(Pos::new(0, 0)));
        s
    }

    #[test]
    fn a_look_is_a_style_that_fills_the_same_cells() {
        for preset in LOOKS {
            for bits in 0..64u8 {
                let on = |i: u8| bits >> i & 1 == 1;
                let options = LookOptions {
                    header_row: on(0),
                    total_row: on(1),
                    first_column: on(2),
                    last_column: on(3),
                    banded_rows: on(4),
                    banded_columns: on(5),
                };
                let mut s = with_table(4, 4);
                s.edit_table(&TableEdit::Look {
                    preset: preset.into(),
                    options,
                })
                .expect("look");
                let t = table(&s);
                assert_eq!(options_of(t), options);
                assert_eq!(t.props.borders, None);
                let drawn = s.doc().styles.with_style_fills(t);
                let drawn = drawn.as_ref().unwrap_or(t);
                for r in 0..4 {
                    for c in 0..4 {
                        assert_eq!(
                            drawn.rows[r].cells[c].props.shading.map(Color::to_hex),
                            direct_fill(preset, options, (r, 4), (c, 4)).map(str::to_owned),
                            "{preset} {options:?} at {r},{c}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn options_change_the_table_and_a_changed_style_stays() {
        let mut s = with_table(3, 3);
        let before = s.doc().clone();
        let edit = |s: &mut Session, preset: &str, header_row: bool| {
            s.edit_table(&TableEdit::Look {
                preset: preset.into(),
                options: LookOptions {
                    header_row,
                    ..LookOptions::default()
                },
            })
        };
        // No style: options alone say nothing.
        assert!(edit(&mut s, "", true).is_err());
        edit(&mut s, "gridBlue", true).expect("look");
        let st = s.format_state().table.expect("in a table");
        assert_eq!(st.style.as_deref(), Some("BluestarGridBlue"));
        assert_eq!(st.look, "gridBlue");
        let mut parts = s.table_style_parts("BluestarGridBlue").expect("parts");
        parts[1].bold = Some(true);
        s.modify_table_style("BluestarGridBlue", &parts)
            .expect("modify");
        edit(&mut s, "", false).expect("options");
        assert!(
            !s.format_state()
                .table
                .expect("table")
                .look_options
                .header_row
        );
        // The look again: the style as it was changed.
        edit(&mut s, "gridBlue", true).expect("look");
        let now = s.table_style_parts("BluestarGridBlue").expect("parts");
        assert_eq!(now[1].bold, Some(true));
        for _ in 0..4 {
            s.undo();
        }
        assert_eq!(*s.doc(), before);
    }

    #[test]
    fn themed_designs_styles_of_the_document_and_clear() {
        let mut s = with_table(3, 3);
        let look = |s: &mut Session, preset: &str| {
            s.edit_table(&TableEdit::Look {
                preset: preset.into(),
                options: LookOptions::default(),
            })
        };
        look(&mut s, "banner-accent2").expect("design");
        let state = s.format_state().table.expect("in a table");
        assert_eq!(state.look, "banner-accent2");
        assert_eq!(state.style.as_deref(), Some("BluestarBannerAccent2"));
        let drawn = s.table_style_parts("BluestarGridBlue").is_err();
        assert!(drawn, "only the style in use is added");
        // A new style like it, with a name of its own; one step.
        let before = s.doc().clone();
        let parts = s.table_style_parts("BluestarBannerAccent2").expect("parts");
        let mut first = parts[1].clone();
        first.italic = Some(true);
        let id = s
            .new_table_style("Bảng giá", state.style.as_deref(), &[first])
            .expect("new");
        assert!(s.new_table_style("bảng giá", None, &[]).is_err());
        let made = s.table_style_parts(&id).expect("parts");
        assert_eq!(made[1].italic, Some(true));
        assert_eq!(made[1].fill, parts[1].fill);
        // The lines of the style itself are the whole table's.
        assert!(made[0].lines.is_some() && made[0].border.is_some());
        look(&mut s, &format!("style:{id}")).expect("own style");
        assert_eq!(table(&s).props.style, Some(id));
        assert!(look(&mut s, "style:Missing").is_err());
        assert!(s.undo() && s.undo());
        assert_eq!(*s.doc(), before);
        look(&mut s, "clear").expect("clear");
        assert_eq!(table(&s).props.style, None);
    }
}
