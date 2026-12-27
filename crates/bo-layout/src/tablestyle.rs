//! Table styles in the layout (ECMA-376 Part 1, §17.7.6): the header row, bands, first column…
//! of the table's style become the formatting of each cell, under what the cell, its paragraphs
//! and their styles set themselves (§17.7.2 style hierarchy).

use std::collections::HashMap;

use bo_model::table_style::{AppliedPart, CellAt, TableLook, TableStyle};
use bo_model::{
    Block, Border, Borders, Cell, Document, ParaProps, Row, RunProps, StyleKind, Table,
};

use crate::blocks::{table_style_ppr, with_table_ppr};

/// `t` with the formatting of its style on the cells, `None` when the style has none.
pub(crate) fn styled(doc: &Document, t: &Table, geo: &bo_model::TableGeometry) -> Option<Table> {
    let style = doc.styles.table_style(t.props.style.as_deref()?)?;
    let look = TableLook::of(t);
    let base = table_style_ppr(doc, t).unwrap_or_default();
    let cols = (geo.rows.iter().flatten())
        .map(|p| p.start + p.span)
        .max()
        .unwrap_or(0);
    let mut fill = RunFill::new(doc);
    let rows = (t.rows.iter().enumerate())
        .map(|(ri, row)| Row {
            props: row.props.clone(),
            cells: (row.cells.iter().enumerate())
                .map(|(ci, cell)| {
                    let place = geo.rows.get(ri).and_then(|r| r.get(ci));
                    let at = CellAt {
                        row: ri,
                        rows: t.rows.len(),
                        col: place.map_or(ci, |p| p.start),
                        span: place.map_or(1, |p| p.span),
                        cols,
                    };
                    let parts = style.applied(look, at);
                    // The table's own borders win over those of its style.
                    let borders = t.props.borders.is_none();
                    styled_cell(doc, cell, &style, &parts, borders, &base, &mut fill)
                })
                .collect(),
        })
        .collect();
    Some(Table {
        props: t.props.clone(),
        grid: t.grid.clone(),
        grid_change: t.grid_change.clone(),
        rows,
        src: None,
    })
}

fn styled_cell(
    doc: &Document,
    cell: &Cell,
    style: &TableStyle,
    parts: &[AppliedPart<'_>],
    borders: bool,
    base: &ParaProps,
    fill: &mut RunFill<'_>,
) -> Cell {
    let mut props = cell.props.clone();
    let own_shade = props.shading.is_some() || props.shading_pattern.is_some();
    let mut ppr = ParaProps::default();
    let mut rpr = style.rpr.clone();
    let mut edges = Borders::default();
    for a in parts {
        let c = &a.part.cell;
        ppr = a.part.ppr.inherit(&ppr);
        rpr = a.part.rpr.inherit(&rpr);
        if !own_shade && (c.shading.is_some() || c.shading_pattern.is_some()) {
            props.shading = c.shading;
            props.shading_theme.clone_from(&c.shading_theme);
            props.shading_pattern.clone_from(&c.shading_pattern);
        }
        if cell.props.v_align.is_none() && c.v_align.is_some() {
            props.v_align = c.v_align;
        }
        if let Some(b) = &c.borders {
            // §17.4.66 tcBorders of a part: its outer lines at its edges, else the inside ones.
            let line = |outer: bool, o: &Option<Border>, i: &Option<Border>| {
                if outer { o } else { i }.clone()
            };
            let [top, right, bottom, left] = a.edge;
            let set = |slot: &mut Option<Border>, v: Option<Border>| {
                if v.is_some() {
                    *slot = v;
                }
            };
            set(&mut edges.top, line(top, &b.top, &b.inside_h));
            set(&mut edges.right, line(right, &b.right, &b.inside_v));
            set(&mut edges.bottom, line(bottom, &b.bottom, &b.inside_h));
            set(&mut edges.left, line(left, &b.left, &b.inside_v));
        }
    }
    if borders && edges != Borders::default() {
        let own = props.borders.unwrap_or_default();
        props.borders = Some(Borders {
            top: own.top.or(edges.top),
            right: own.right.or(edges.right),
            bottom: own.bottom.or(edges.bottom),
            left: own.left.or(edges.left),
            ..own
        });
    }
    let mut blocks = if ppr == ParaProps::default() {
        cell.blocks.clone()
    } else {
        with_table_ppr(doc, &cell.blocks, &ppr.inherit(base))
    };
    if rpr != RunProps::default() {
        for b in &mut blocks {
            if let Block::Paragraph(p) = b {
                let para = fill.paragraph(p.props.style.as_deref());
                for r in &mut p.runs {
                    let styled = match &r.props.style {
                        Some(id) => fill.character(id).inherit(&para),
                        None => para.clone(),
                    };
                    fill_run(&mut r.props, &styled, &rpr);
                }
                if let Some(m) = &mut p.props.mark_run {
                    fill_run(m, &para, &rpr);
                }
            }
        }
    }
    Cell { props, blocks }
}

/// What the paragraph and character styles set, once per style.
struct RunFill<'a> {
    doc: &'a Document,
    para: HashMap<String, RunProps>,
    character: HashMap<String, RunProps>,
}

impl<'a> RunFill<'a> {
    fn new(doc: &'a Document) -> RunFill<'a> {
        RunFill {
            doc,
            para: HashMap::new(),
            character: HashMap::new(),
        }
    }

    fn paragraph(&mut self, id: Option<&str>) -> RunProps {
        let styles = &self.doc.styles;
        let id = id.or_else(|| {
            styles
                .default_of(StyleKind::Paragraph)
                .map(|s| s.id.as_str())
        });
        let Some(id) = id else {
            return RunProps::default();
        };
        self.para
            .entry(id.to_owned())
            .or_insert_with(|| styles.resolve_paragraph(id).1)
            .clone()
    }

    fn character(&mut self, id: &str) -> RunProps {
        let styles = &self.doc.styles;
        self.character
            .entry(id.to_owned())
            .or_insert_with(|| styles.resolve_character(id))
            .clone()
    }
}

/// Give `run` what the table style sets and neither the run nor its styles (`styled`) do.
fn fill_run(run: &mut RunProps, styled: &RunProps, table: &RunProps) {
    macro_rules! fill {
        ($($f:ident),*) => { $(
            if run.$f.is_none() && styled.$f.is_none() {
                run.$f.clone_from(&table.$f);
            }
        )* };
    }
    fill!(
        size,
        bold,
        italic,
        underline,
        strike,
        double_strike,
        highlight,
        shading,
        caps,
        small_caps,
        spacing,
        position,
        scale,
        outline,
        shadow,
        emboss,
        imprint,
        effects
    );
    if run.color.is_none()
        && run.theme_color.is_none()
        && styled.color.is_none()
        && styled.theme_color.is_none()
    {
        run.color = table.color;
        run.theme_color.clone_from(&table.theme_color);
    }
    // §17.3.2.26 rFonts: the Latin slots together, the other scripts on their own.
    let latin = |r: &RunProps| {
        r.font.is_some()
            || r.font_h_ansi.is_some()
            || r.theme_ascii.is_some()
            || r.theme_h_ansi.is_some()
    };
    if !latin(run) && !latin(styled) {
        run.font.clone_from(&table.font);
        run.font_h_ansi.clone_from(&table.font_h_ansi);
        run.theme_ascii.clone_from(&table.theme_ascii);
        run.theme_h_ansi.clone_from(&table.theme_h_ansi);
    }
    let asian = |r: &RunProps| r.font_east_asia.is_some() || r.theme_east_asia.is_some();
    if !asian(run) && !asian(styled) {
        run.font_east_asia.clone_from(&table.font_east_asia);
        run.theme_east_asia.clone_from(&table.theme_east_asia);
    }
    let complex = |r: &RunProps| r.font_cs.is_some() || r.theme_cs.is_some();
    if !complex(run) && !complex(styled) {
        run.font_cs.clone_from(&table.font_cs);
        run.theme_cs.clone_from(&table.theme_cs);
    }
}
