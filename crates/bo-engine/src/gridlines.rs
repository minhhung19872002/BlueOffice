//! Table gridlines of the view (BlueDoc round 8, Table Layout › View Gridlines): the layout
//! marks cell edges without a border with view-only rules (`bo_layout::GRID_STYLE`, never
//! rendered into pages or exports); the view draws them dashed over the page, as the
//! desktop word processor does (1 px #939393, 3 on / 1 off at 125 %).
use crate::Engine;
use bo_layout::PageItem;

impl Engine {
    /// Lay out gridline rules from now on (BlueDoc native; the next layout is complete).
    pub fn set_table_grid(&mut self, on: bool) {
        self.table_grid = on;
        bo_layout::set_table_grid(on);
        self.cache.clear();
        self.layout.reset();
    }

    /// Text rectangles `[x, y, w, h]` (points) of the merge fields (§17.16.5.35 MERGEFIELD)
    /// on page `index`.
    pub fn merge_field_rects(&self, index: usize) -> Vec<[f32; 4]> {
        let Some(doc) = self.document() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (id, path) in bo_model::index::body_paragraphs(doc).iter().enumerate() {
            let Some(p) = bo_model::index::para_at(doc, path) else {
                continue;
            };
            let is_field = |c: &bo_model::RunContent| matches!(c, bo_model::RunContent::Field { instr, .. } if bo_edit::fields::field_kind(instr) == "MERGEFIELD");
            if !p.runs.iter().flat_map(|r| &r.content).any(is_field) {
                continue;
            }
            for sp in bo_model::index::para_index(p).1 {
                if is_field(&p.runs[sp.run].content[sp.item]) {
                    let at = |o| bo_edit::Pos::new(id, o);
                    out.extend(
                        self.range_text_rects(at(sp.start), at(sp.end))
                            .into_iter()
                            .filter(|r| r.page == index)
                            .map(|r| [r.x, r.y, r.w, r.h]),
                    );
                }
            }
        }
        out
    }

    /// The border or gridline of page `index` nearest to a point, within `reach` points, and the
    /// pen that draws it (`None`: a gridline).
    pub(crate) fn line_near(
        &self,
        index: usize,
        (x, y): (f32, f32),
        reach: f32,
    ) -> Option<(crate::nav::SelRect, Option<bo_edit::BorderPen>)> {
        let page = self.layout()?.pages.get(index)?;
        let mut best: Option<(f32, crate::nav::SelRect, &PageItem)> = None;
        for it in &page.items {
            let PageItem::Rule { x1, y1, x2, y2, .. } = it else {
                continue;
            };
            let (l, r) = (x1.min(*x2), x1.max(*x2));
            let (t, b) = (y1.min(*y2), y1.max(*y2));
            let away = (l - x)
                .max(x - r)
                .max(0.0)
                .hypot((t - y).max(y - b).max(0.0));
            if away <= reach && best.as_ref().is_none_or(|b| away < b.0) {
                best = Some((
                    away,
                    crate::nav::SelRect {
                        page: index,
                        x: l,
                        y: t,
                        w: r - l,
                        h: b - t,
                    },
                    it,
                ));
            }
        }
        let (_, rect, it) = best?;
        let pen = match it {
            PageItem::Rule {
                width,
                color,
                style,
                ..
            } if style != bo_layout::GRID_STYLE => Some(bo_edit::BorderPen {
                style: style.clone(),
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                size: (width * 8.0).round() as u32,
                color: Some(color.to_hex()).filter(|c| c != "000000"),
                shadow: false,
                frame: false,
            }),
            _ => None,
        };
        Some((rect, pen))
    }

    /// Gridline segments (x1, y1, x2, y2 in points) of page `index`, without those that lie
    /// on a drawn border.
    pub fn table_gridlines(&self, index: usize) -> Vec<[f32; 4]> {
        let Some(page) = self.layout().and_then(|l| l.pages.get(index)) else {
            return Vec::new();
        };
        let mut grid = Vec::new();
        let mut drawn = Vec::new();
        for it in &page.items {
            if let PageItem::Rule {
                x1,
                y1,
                x2,
                y2,
                style,
                ..
            } = it
            {
                let seg = [*x1, *y1, *x2, *y2];
                if style == bo_layout::GRID_STYLE {
                    grid.push(seg);
                } else {
                    drawn.push(seg);
                }
            }
        }
        grid.retain(|g| !drawn.iter().any(|d| covers(d, g)));
        grid.dedup();
        grid
    }
}

/// `d` lies on the same horizontal / vertical line as `g` and spans most of it.
fn covers(d: &[f32; 4], g: &[f32; 4]) -> bool {
    const TOL: f32 = 1.0;
    let horizontal = |s: &[f32; 4]| (s[1] - s[3]).abs() < 0.01;
    if horizontal(g) != horizontal(d) {
        return false;
    }
    let (a, b, c, e) = if horizontal(g) {
        if (g[1] - d[1]).abs() > TOL {
            return false;
        }
        (
            g[0].min(g[2]),
            g[0].max(g[2]),
            d[0].min(d[2]),
            d[0].max(d[2]),
        )
    } else {
        if (g[0] - d[0]).abs() > TOL {
            return false;
        }
        (
            g[1].min(g[3]),
            g[1].max(g[3]),
            d[1].min(d[3]),
            d[1].max(d[3]),
        )
    };
    let overlap = (b.min(e) - a.max(c)).max(0.0);
    overlap >= (b - a) * 0.5
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Command;

    #[test]
    fn a_click_anywhere_in_a_cell_goes_to_its_text() {
        let mut e = Engine::with_bundled_fonts();
        e.new_document("a.docx").expect("new");
        let mut run = |c: &str| {
            let c: Command = serde_json::from_str(c).expect("json");
            e.command(c).expect("command")
        };
        run(r#"{"cmd":"insertTable","rows":2,"cols":2}"#);
        // The second cell has three lines: the first is as tall, with one.
        run(r#"{"cmd":"tab","back":false}"#);
        run(r#"{"cmd":"insertText","text":"one\ntwo\nthree"}"#);
        let mut cell_at = |x: f32, y: f32| {
            let r = run(&format!(
                r#"{{"cmd":"click","page":0,"x":{x},"y":{y},"extend":false,"count":1}}"#
            ));
            let t = r.format.table.expect("in a table");
            (t.row, t.col)
        };
        // Across the first row: the text changes at the line between the cells, which are
        // equally wide (85 to 553 pt), not half way between the two texts.
        let (top, mut edge) = (57.7_f32, 90.0_f32);
        while cell_at(edge, top + 5.0).1 == 0 {
            edge += 1.0;
        }
        assert!((edge - 319.0).abs() < 2.0, "{edge}");
        // Below its only line the first cell is still the first cell.
        assert_eq!(cell_at(100.0, top + 35.0), (0, 0));
        assert_eq!(cell_at(edge - 2.0, top + 35.0), (0, 0));
        assert_eq!(cell_at(edge + 2.0, top + 35.0), (0, 1));
    }

    #[test]
    fn borderless_table_edges_become_gridlines_not_page_content() {
        let mut e = Engine::with_bundled_fonts();
        e.set_table_grid(true);
        e.new_document("a.docx").expect("new");
        e.command(Command::InsertTable { rows: 2, cols: 2 })
            .expect("table");
        // A new table has borders: no gridline on them.
        let with_borders = e.table_gridlines(0).len();
        run(
            &mut e,
            r#"{"cmd":"tableEdit","edit":{"kind":"select","part":"table"}}"#,
        );
        e.command(Command::TableEdit {
            edit: bo_edit::TableEdit::Borders {
                preset: bo_edit::BorderPreset::None,
                pen: None,
            },
        })
        .expect("no borders");
        let grid = e.table_gridlines(0);
        bo_layout::set_table_grid(false);
        assert_eq!(with_borders, 0);
        assert!(grid.len() >= 8, "{grid:?}");
        // The page drawing never has them.
        let json = e.page_json(0).expect("page");
        assert!(!json.contains(bo_layout::GRID_STYLE));
    }

    fn run(e: &mut Engine, json: &str) -> crate::edit::EditResult {
        e.command(serde_json::from_str(json).unwrap()).unwrap()
    }

    #[test]
    fn gridlines_and_shaded_merge_fields_travel_with_the_page() {
        let mut e = Engine::with_bundled_fonts();
        e.new_document("t.docx").unwrap();
        run(&mut e, r#"{"cmd":"insertTable","rows":2,"cols":2}"#);
        let row = run(&mut e, r#"{"cmd":"tableRowHeight"}"#).count.unwrap();
        assert!((200..600).contains(&row), "{row}");
        // The eraser finds the line between the two columns.
        let s = &e.document().unwrap().sections[0].page;
        let mid = f32::midpoint(
            s.margin_left.to_pt(),
            s.width.to_pt() - s.margin_right.to_pt(),
        );
        let y = s.margin_top.to_pt() + 8.0;
        let at = |x: f32| format!(r#"{{"cmd":"tableLineAt","page":0,"x":{x},"y":{y},"reach":5}}"#);
        let r = run(&mut e, &at(mid + 3.0)).rects;
        assert!(
            r.len() == 1 && r[0].w < 0.1 && (r[0].x - mid).abs() < 2.0,
            "{r:?}"
        );
        assert_eq!(run(&mut e, &at(mid + 40.0)).rects.len(), 0);
        run(
            &mut e,
            r#"{"cmd":"tableEdit","edit":{"kind":"select","part":"table"}}"#,
        );
        run(
            &mut e,
            r#"{"cmd":"tableEdit","edit":{"kind":"borders","preset":"none"}}"#,
        );
        assert!(!e.page_json(0).unwrap().contains("\"grid\""));
        let r = run(&mut e, r#"{"cmd":"showTableGridlines","on":true}"#);
        assert_eq!(r.dirty, vec![0]);
        assert!(e.page_json(0).unwrap().contains("\"grid\""));
        run(&mut e, r#"{"cmd":"showTableGridlines","on":false}"#);
        assert!(!e.page_json(0).unwrap().contains("\"grid\""));

        run(&mut e, r#"{"cmd":"mergeInsertField","name":"City"}"#);
        assert!(!e.page_json(0).unwrap().contains("\"fields\""));
        run(&mut e, r#"{"cmd":"highlightMergeFields","on":true}"#);
        assert_eq!(e.merge_field_rects(0).len(), 1);
        assert!(e.page_json(0).unwrap().contains("\"fields\""));
    }

    #[test]
    fn an_alignment_tab_puts_text_at_the_right_margin_and_is_kept() {
        let mut e = Engine::with_bundled_fonts();
        e.new_document("t.docx").unwrap();
        run(&mut e, r#"{"cmd":"insertText","text":"left"}"#);
        run(
            &mut e,
            r#"{"cmd":"insertAlignTab","align":"Right","leader":"Dot"}"#,
        );
        let r = run(&mut e, r#"{"cmd":"insertText","text":"end"}"#);
        let page = &e.layout().unwrap().pages[0];
        let s = &e.document().unwrap().sections[0].page;
        let right = page.width - s.margin_right.to_pt();
        let caret = r.caret.unwrap();
        assert!((caret.x - right).abs() < 0.6, "{} {right}", caret.x);
        // A centred one before the text of the line aligns it in the middle.
        let bytes = e.save_docx().unwrap();
        let mut again = Engine::with_bundled_fonts();
        again.open(&bytes, "t.docx").unwrap();
        let p = again.session().unwrap().para_text(0).unwrap();
        assert_eq!(p, "left\tend");
        let r = run(&mut e, r#"{"cmd":"undo"}"#);
        assert!(r.error.is_none());
    }

    #[test]
    fn text_flows_into_a_linked_box_and_back() {
        let mut e = Engine::with_bundled_fonts();
        e.new_document("t.docx").unwrap();
        let shape =
            r#"{"cmd":"insertShape","preset":"rect","width":90,"height":40,"textBox":true}"#;
        let first = run(&mut e, shape).drawing.unwrap();
        let long = "word ".repeat(40);
        run(
            &mut e,
            &format!(r#"{{"cmd":"insertText","text":"{long}"}}"#),
        );
        run(&mut e, r#"{"cmd":"closeTextBox"}"#);
        run(&mut e, r#"{"cmd":"move","motion":"docEnd"}"#);
        let second = run(&mut e, shape).drawing.unwrap();
        run(&mut e, r#"{"cmd":"closeTextBox"}"#);
        // Both boxes are in the same paragraph; the order of their anchors may have changed.
        let boxes: Vec<_> = (0..4)
            .filter_map(|at| e.drawing_frame(first.para, at))
            .collect();
        assert_eq!(boxes.len(), 2, "{first:?} {second:?}");
        let text = |e: &Engine, at| {
            let i = e.session().unwrap().drawing(first.para, at).unwrap();
            i.shape.as_deref().unwrap().text.clone()
        };
        let full = |e: &Engine, at| {
            text(e, at).is_some_and(|b| {
                b.iter().any(|b| matches!(b, bo_model::Block::Paragraph(p) if !p.plain_text().trim().is_empty()))
            })
        };
        let (a, b) = if full(&e, boxes[0].at) {
            (boxes[0].at, boxes[1].at)
        } else {
            (boxes[1].at, boxes[0].at)
        };
        let link = |from, to| {
            format!(
                r#"{{"cmd":"linkTextBoxes","para":{0},"at":{from},"toPara":{0},"toAt":{to}}}"#,
                first.para
            )
        };
        // Only an empty box takes the text.
        assert_eq!(
            run(&mut e, &link(b, a)).error.as_deref(),
            Some("textLinkEmpty")
        );
        let r = run(&mut e, &link(a, b));
        assert_eq!(r.error, None);
        assert!(r.drawing.unwrap().linked);
        assert!(text(&e, b).is_none());
        run(&mut e, r#"{"cmd":"undo"}"#);
        assert!(text(&e, b).is_some() && full(&e, a));
        run(&mut e, r#"{"cmd":"redo"}"#);
        let r = run(
            &mut e,
            &format!(
                r#"{{"cmd":"breakTextLink","para":{},"at":{a}}}"#,
                first.para
            ),
        );
        assert_eq!(r.error, None);
        assert!(!r.drawing.unwrap().linked);
        assert!(full(&e, a) && text(&e, b).is_some() && !full(&e, b));
    }
}
