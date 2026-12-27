//! Mail merge (ECMA-376 Part 1, §17.16.5.35 MERGEFIELD; §17.14 mail merge):
//! filling merge fields from one data record, and producing one merged
//! document with a section per record. Rule fields live in [`rules`], recipient
//! list editing in [`recipients`], envelopes and label sheets in [`sheets`].

use crate::fields::{field_args, field_kind};
use bo_model::{Block, Document, MergeKind, Section, SectionBreak};

pub mod listing;
pub mod recipients;
pub mod rules;
pub mod sheets;
#[cfg(test)]
mod tests_ext;

/// Recipient data: column names and records (all values as display text).
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeData {
    /// Data source name (file name).
    pub name: String,
    /// Column names, in source order.
    pub fields: Vec<String>,
    /// Records: one value per column.
    #[serde(skip)]
    pub rows: Vec<Vec<String>>,
}

impl MergeData {
    /// Value of column `field` (case-insensitive) in record `row`.
    pub fn value(&self, row: usize, field: &str) -> Option<&str> {
        let col = self.fields.iter().position(|f| {
            f.trim().eq_ignore_ascii_case(field.trim()) || f.trim() == field.trim()
        })?;
        self.rows.get(row)?.get(col).map(String::as_str)
    }
}

/// Column name of a MERGEFIELD instruction (`MERGEFIELD "Họ tên" \* MERGEFORMAT`).
pub fn merge_field_name(instr: &str) -> Option<String> {
    (field_kind(instr) == "MERGEFIELD")
        .then(|| field_args(instr).get(1).cloned())
        .flatten()
}

/// Display placeholder of an unmerged field: `«name»`.
pub fn placeholder(name: &str) -> String {
    format!("«{name}»")
}

/// Result text of a MERGEFIELD for a value, applying `\b` / `\f` (text before /
/// after a non-empty value) and the case switches of §17.16.4.3.
pub fn merge_text(instr: &str, value: &str) -> String {
    let args = field_args(instr);
    let switch = |s: &str| {
        args.iter()
            .position(|a| a.eq_ignore_ascii_case(s))
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let mut v = match switch("\\*").as_deref() {
        Some(f) if f.eq_ignore_ascii_case("Upper") => value.to_uppercase(),
        Some(f) if f.eq_ignore_ascii_case("Lower") => value.to_lowercase(),
        Some(f) if f.eq_ignore_ascii_case("Caps") => value
            .split(' ')
            .map(|w| {
                let mut c = w.chars();
                c.next().map_or_else(String::new, |f| {
                    f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()
                })
            })
            .collect::<Vec<_>>()
            .join(" "),
        Some(f) if f.eq_ignore_ascii_case("FirstCap") => {
            let mut c = value.chars();
            c.next().map_or_else(String::new, |f| {
                f.to_uppercase().collect::<String>() + c.as_str()
            })
        }
        _ => value.to_owned(),
    };
    if !v.is_empty() {
        if let Some(b) = switch("\\b") {
            v = b + &v;
        }
        if let Some(f) = switch("\\f") {
            v.push_str(&f);
        }
    }
    v
}

/// Data rows of every record, in source order.
fn all_rows(data: &MergeData) -> Vec<usize> {
    (0..data.rows.len()).collect()
}

/// Copy of `doc` showing record `row` in its merge fields (fields are kept; used
/// for the preview). `None` shows the `«name»` placeholders.
pub fn preview(doc: &Document, data: &MergeData, row: Option<usize>) -> Document {
    let order = all_rows(data);
    let answers = rules::Answers::default();
    rules::preview_run(
        doc,
        rules::MergeRun {
            data,
            order: &order,
            answers: &answers,
        },
        row,
    )
}

/// Join merged documents into one: each starts on a new page (§17.6.22 nextPage).
pub fn combine(template: &Document, docs: Vec<rules::MergedDoc>) -> Document {
    let mut out = template.clone();
    out.sections.clear();
    out.comments.clear();
    // The result is a document like any other.
    out.design.merge_kind = None;
    if template.design.merge_kind == Some(MergeKind::Directory) {
        directory(&mut out, docs);
        if out.sections.is_empty() {
            out.sections = template.sections.clone();
        }
        return out;
    }
    for (n, m) in docs.into_iter().enumerate() {
        for (i, mut s) in m.doc.sections.into_iter().enumerate() {
            if n > 0 && i == 0 && s.break_type == SectionBreak::Continuous {
                s.break_type = SectionBreak::NextPage;
            }
            // Filled headers/footers need their own parts: regenerate the sectPr.
            if let Some(orig) = template.sections.get(i) {
                if orig.headers != s.headers || orig.footers != s.footers {
                    s.src = None;
                }
            }
            // The section's last paragraph carries its sectPr: regenerate it.
            if let Some(Block::Paragraph(p)) = s.blocks.last_mut() {
                p.src = None;
            }
            out.sections.push(Section { ..s });
        }
    }
    if out.sections.is_empty() {
        out.sections = template.sections.clone();
    }
    out
}

/// A directory (§17.18.55 `catalog`): the records follow each other without a page of their own.
/// A table that repeats goes on as one table; the empty paragraph a document must have after it
/// stands once, at the end.
fn directory(out: &mut Document, docs: Vec<rules::MergedDoc>) {
    let empty =
        |b: &Block| matches!(b, Block::Paragraph(p) if p.runs.iter().all(|r| r.content.is_empty()));
    for m in docs {
        let mut sections = m.doc.sections.into_iter();
        if out.sections.is_empty() {
            out.sections = sections.by_ref().collect();
            continue;
        }
        let Some(last) = out.sections.last_mut() else {
            return;
        };
        let mut blocks: Vec<Block> = sections.flat_map(|s| s.blocks).collect();
        // The last paragraph of a record may carry the section properties of the template.
        for b in blocks.last_mut().into_iter().chain(last.blocks.last_mut()) {
            if let Block::Paragraph(p) = b {
                p.src = None;
            }
        }
        if let [.., Block::Table(_), end] = last.blocks.as_slice() {
            if empty(end) {
                last.blocks.pop();
            }
        }
        if let (Some(Block::Table(t)), Some(Block::Table(next))) =
            (last.blocks.last_mut(), blocks.first_mut())
        {
            if t.grid == next.grid && t.props == next.props {
                t.src = None;
                t.rows.append(&mut next.rows);
                blocks.remove(0);
            }
        }
        last.blocks.append(&mut blocks);
    }
}

/// One document with the template repeated for every record (each record starts
/// on a new page, §17.6.22 nextPage).
pub fn merge_all(doc: &Document, data: &MergeData) -> Document {
    let order = all_rows(data);
    let answers = rules::Answers::default();
    combine(
        doc,
        rules::merge_each(
            doc,
            rules::MergeRun {
                data,
                order: &order,
                answers: &answers,
            },
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::{ParaProps, Paragraph, Run, RunContent, RunProps};

    fn template() -> Document {
        let f = |name: &str, extra: &str| RunContent::Field {
            instr: format!("MERGEFIELD {name}{extra} \\* MERGEFORMAT"),
            cached: placeholder(name),
            locked: false,
            codes: false,
        };
        Document {
            sections: vec![Section::new(vec![Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![Run {
                    props: RunProps::default(),
                    content: vec![
                        RunContent::Text("Kính gửi: ".into()),
                        f("\"Họ tên\"", ""),
                        f("ChucVu", " \\b \", \""),
                    ],
                }],
            ))])],
            ..Document::default()
        }
    }

    fn data() -> MergeData {
        MergeData {
            name: "ds.csv".into(),
            fields: vec!["Họ tên".into(), "ChucVu".into()],
            rows: vec![
                vec!["Nguyễn Văn An".into(), "Giám đốc".into()],
                vec!["Trần Thị Bình".into(), String::new()],
            ],
        }
    }

    #[test]
    fn names_switches_preview_and_merge() {
        assert_eq!(
            merge_field_name("MERGEFIELD \"Họ tên\" \\* MERGEFORMAT").as_deref(),
            Some("Họ tên")
        );
        assert_eq!(merge_text("MERGEFIELD x \\* Upper", "abc"), "ABC");
        assert_eq!(
            merge_text("MERGEFIELD x \\* Caps", "nguyễn văn"),
            "Nguyễn Văn"
        );
        assert_eq!(merge_text("MERGEFIELD x \\b \"(\" \\f \")\"", "a"), "(a)");
        assert_eq!(merge_text("MERGEFIELD x \\b \"(\"", ""), "");
        let t = template();
        let d = data();
        assert_eq!(
            preview(&t, &d, Some(0)).plain_text(),
            "Kính gửi: Nguyễn Văn An, Giám đốc"
        );
        assert_eq!(
            preview(&t, &d, None).plain_text(),
            "Kính gửi: «Họ tên»«ChucVu»"
        );
        let m = merge_all(&t, &d);
        assert_eq!(m.sections.len(), 2);
        assert_eq!(
            m.plain_text(),
            "Kính gửi: Nguyễn Văn An, Giám đốc\nKính gửi: Trần Thị Bình"
        );
        assert_eq!(m.sections[1].break_type, SectionBreak::NextPage);
    }

    #[test]
    fn a_directory_lists_the_records_after_each_other() {
        let mut t = template();
        t.design.merge_kind = Some(MergeKind::Directory);
        let m = merge_all(&t, &data());
        assert_eq!(m.sections.len(), 1);
        assert_eq!(m.sections[0].blocks.len(), 2);
        assert_eq!(m.design.merge_kind, None);
        // A table row per record: one table, one paragraph after it.
        let row = bo_model::Row {
            cells: vec![bo_model::Cell {
                blocks: t.sections[0].blocks.clone(),
                ..bo_model::Cell::default()
            }],
            ..bo_model::Row::default()
        };
        t.sections[0].blocks = vec![
            Block::Table(bo_model::Table {
                rows: vec![row],
                ..bo_model::Table::default()
            }),
            Block::Paragraph(Paragraph::default()),
        ];
        let m = merge_all(&t, &data());
        let [Block::Table(rows), Block::Paragraph(_)] = m.sections[0].blocks.as_slice() else {
            panic!("a table and a paragraph");
        };
        assert_eq!(rows.rows.len(), 2);
    }
}
