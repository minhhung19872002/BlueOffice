//! The data model as the cube of the `CUBE…` functions (ECMA-376 Part 1, §18.17.7), under the
//! connection `ThisWorkbookDataModel`.
//!
//! Member expressions name a measure, `[Measures].[Total]`, or a value of a column,
//! `[Sales].[Region].[North]` or `[Sales].[Region].&[North]`; a level named like the column
//! (`[Sales].[Region].[Region].&[North]`) or `[All]` before the value is accepted, and
//! `[Sales].[Region].[All]` (or the column alone) is every value. Members in parentheses, or
//! separated by commas, make a tuple. A set is `[Sales].[Region].Children` (or `.Members`,
//! which has the All member first when asked of the column itself) or members in braces.

use super::eval::{Context, Evaluator, V};
use super::{DataModel, Key, ModelData};
use bo_formula::{CubeMember, CubeSource, DateSystem, ErrorKind, Value};
use bo_model::sheet::{CellValue, Workbook};
use std::collections::BTreeSet;

/// A cube over the loaded model.
#[derive(Debug)]
struct ModelCube {
    data: ModelData,
    system: DateSystem,
    /// The file has a model or an OLAP connection of other software.
    foreign: bool,
}

/// The cube of the workbook's data model, `None` without one.
pub(crate) fn source(wb: &Workbook) -> Option<Box<dyn CubeSource>> {
    let def = DataModel::read(wb);
    if def.is_empty() {
        return None;
    }
    Some(Box::new(ModelCube {
        data: ModelData::load_def(wb, def),
        system: if wb.date1904 {
            DateSystem::Date1904
        } else {
            DateSystem::Date1900
        },
        foreign: other_cube(wb),
    }))
}

/// Whether the file brings a cube of other software: a model that cannot be read here, or an
/// OLAP connection (§18.13.9 `olapPr`).
fn other_cube(wb: &Workbook) -> bool {
    (super::foreign_parts(wb).iter()).any(|p| p.kind != "customXml")
        || (wb.opaque.parts.iter())
            .filter(|p| p.name.eq_ignore_ascii_case("/xl/connections.xml"))
            .any(|p| String::from_utf8_lossy(&p.data).contains("olapPr"))
}

/// Whether a formula of the workbook reads a cube.
pub(crate) fn workbook_reads_cube(wb: &Workbook) -> bool {
    (wb.sheets.iter())
        .flat_map(|ws| ws.cells.values())
        .filter_map(|c| c.formula.as_ref())
        .any(|f| reads_cube(&f.text))
}

/// Whether formula `text` may call a `CUBE…` function.
pub(crate) fn reads_cube(text: &str) -> bool {
    (text.as_bytes().windows(4)).any(|w| w.eq_ignore_ascii_case(b"CUBE"))
}

/// Whether one of `cells` of sheet `sheet` is in a table of the model.
pub(crate) fn feeds_model(wb: &Workbook, sheet: usize, cells: &[(u32, u32)]) -> bool {
    let Some(ws) = wb.sheets.get(sheet).filter(|ws| !ws.tables.is_empty()) else {
        return false;
    };
    let def = DataModel::read(wb);
    ws.tables
        .iter()
        .filter(|t| def.table(&t.name).is_some())
        .any(|t| {
            cells
                .iter()
                .any(|&(row, col)| t.range.contains(bo_model::sheet::CellRef { row, col }))
        })
}

/// One step of an expression: a name in brackets, `&[key]`, or a word (`Children`).
#[derive(Debug, Clone, PartialEq)]
enum Step {
    Name(String),
    Key(String),
    Word(String),
}

/// What an expression names.
#[derive(Debug, Clone, PartialEq)]
enum Member {
    Measure(usize),
    /// Every value of a column.
    All(usize, usize),
    Value(usize, usize, CellValue),
}

/// The steps of `text` (`[A].[B].&[c]`); `]]` in a name is `]`.
fn steps(text: &str) -> Option<Vec<Step>> {
    let mut out = Vec::new();
    let mut rest = text.trim();
    loop {
        let key = rest.strip_prefix('&');
        let at = key.unwrap_or(rest);
        if let Some(body) = at.strip_prefix('[') {
            let mut name = String::new();
            let mut chars = body.char_indices().peekable();
            let end = loop {
                let (i, c) = chars.next()?;
                if c != ']' {
                    name.push(c);
                } else if chars.next_if(|(_, c)| *c == ']').is_some() {
                    name.push(']');
                } else {
                    break i + 1;
                }
            };
            out.push(if key.is_some() {
                Step::Key(name)
            } else {
                Step::Name(name)
            });
            rest = &body[end..];
        } else {
            let n = rest
                .find(|c: char| !c.is_alphanumeric() && c != '_')
                .unwrap_or(rest.len());
            if n == 0 || key.is_some() {
                return None;
            }
            out.push(Step::Word(rest[..n].to_owned()));
            rest = &rest[n..];
        }
        rest = rest.trim_start();
        if rest.is_empty() {
            return Some(out);
        }
        rest = rest.strip_prefix('.')?.trim_start();
    }
}

/// `text` cut at the commas outside brackets, parentheses and braces.
fn list(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut from, mut depth, mut name) = (0, 0_i32, false);
    for (i, c) in text.char_indices() {
        match c {
            '[' => name = true,
            // `]]` closes and opens the name again on the next pass: harmless here.
            ']' => name = false,
            '(' | '{' if !name => depth += 1,
            ')' | '}' if !name => depth -= 1,
            ',' if !name && depth == 0 => {
                out.push(text[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(text[from..].trim());
    out
}

/// `text` without the parentheses around the whole of it.
fn bare(text: &str) -> &str {
    let t = text.trim();
    t.strip_prefix('(')
        .and_then(|t| t.strip_suffix(')'))
        .map_or(t, str::trim)
}

fn quoted(name: &str) -> String {
    format!("[{}]", name.replace(']', "]]"))
}

impl ModelCube {
    /// The text of a value, as a member key.
    fn text(v: &CellValue) -> String {
        match v {
            CellValue::Number(n) => bo_formula::format_number(*n, "General", DateSystem::Date1900),
            CellValue::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
            CellValue::Error(e) => e.as_str().to_owned(),
            v => v.as_text().unwrap_or_default(),
        }
    }

    /// The distinct values of a column, blanks last left out, in the order of a cube:
    /// numbers, then texts.
    fn values(&self, t: usize, c: usize) -> Vec<CellValue> {
        let mut seen = BTreeSet::new();
        let mut out: Vec<CellValue> = (self.data.tables[t].rows.iter())
            .filter_map(|r| r.get(c))
            .filter(|v| !matches!(v, CellValue::Empty) && seen.insert(Key::of(v)))
            .cloned()
            .collect();
        out.sort_by(|a, b| match (a, b) {
            (CellValue::Number(a), CellValue::Number(b)) => a.total_cmp(b),
            (CellValue::Number(_), _) => std::cmp::Ordering::Less,
            (_, CellValue::Number(_)) => std::cmp::Ordering::Greater,
            (a, b) => Self::text(a)
                .to_lowercase()
                .cmp(&Self::text(b).to_lowercase()),
        });
        out
    }

    /// Table and column of the first two steps.
    fn column(&self, steps: &[Step]) -> Option<(usize, usize)> {
        let [Step::Name(t), Step::Name(c), ..] = steps else {
            return None;
        };
        let t = self.data.def.table(t)?;
        Some((t, self.data.tables[t].column(c)?))
    }

    fn find(&self, text: &str) -> Result<Member, ErrorKind> {
        let steps = steps(text).ok_or(ErrorKind::NA)?;
        if let [Step::Name(m), Step::Name(name)] = steps.as_slice() {
            if m.eq_ignore_ascii_case("Measures") {
                let i = self.data.def.measure(name).ok_or(ErrorKind::NA)?;
                return Ok(Member::Measure(i));
            }
        }
        let (t, c) = self.column(&steps).ok_or(ErrorKind::NA)?;
        let mut rest = &steps[2..];
        let all = |s: &Step| matches!(s, Step::Name(n) if n.eq_ignore_ascii_case("All"));
        if rest.len() == 2 {
            // The level of the column, or the All member above its values.
            let level = matches!(&rest[0], Step::Name(n)
                if n.to_lowercase() == self.data.tables[t].columns[c].to_lowercase());
            if !level && !all(&rest[0]) {
                return Err(ErrorKind::NA);
            }
            rest = &rest[1..];
        }
        let wanted = match rest {
            [] => return Ok(Member::All(t, c)),
            [Step::Name(n) | Step::Key(n)] => n,
            _ => return Err(ErrorKind::NA),
        };
        let lower = wanted.to_lowercase();
        let value = (self.values(t, c).into_iter()).find(|v| Self::text(v).to_lowercase() == lower);
        match value {
            Some(v) => Ok(Member::Value(t, c, v)),
            None if all(&rest[0]) => Ok(Member::All(t, c)),
            None => Err(ErrorKind::NA),
        }
    }

    fn shown(&self, m: &Member) -> CubeMember {
        let column = |t: usize, c: usize| {
            let table = &self.data.tables[t];
            format!("{}.{}", quoted(&table.name), quoted(&table.columns[c]))
        };
        match m {
            Member::Measure(i) => {
                let name = &self.data.def.measures[*i].name;
                CubeMember {
                    caption: name.clone(),
                    expression: format!("[Measures].{}", quoted(name)),
                }
            }
            Member::All(t, c) => CubeMember {
                caption: "All".into(),
                expression: format!("{}.[All]", column(*t, *c)),
            },
            Member::Value(t, c, v) => {
                let text = Self::text(v);
                CubeMember {
                    expression: format!("{}.&{}", column(*t, *c), quoted(&text)),
                    caption: text,
                }
            }
        }
    }
}

impl CubeSource for ModelCube {
    fn beside_foreign(&self) -> bool {
        self.foreign
    }

    fn member(&self, parts: &[String]) -> Result<CubeMember, ErrorKind> {
        let mut found = Vec::new();
        for p in parts.iter().flat_map(|p| list(bare(p))) {
            found.push(self.shown(&self.find(p)?));
        }
        let last = found.last().ok_or(ErrorKind::NA)?;
        if found.len() == 1 {
            return Ok(last.clone());
        }
        let all: Vec<&str> = found.iter().map(|m| m.expression.as_str()).collect();
        Ok(CubeMember {
            caption: last.caption.clone(),
            expression: format!("({})", all.join(",")),
        })
    }

    fn set(&self, expression: &str) -> Result<Vec<CubeMember>, ErrorKind> {
        let text = expression.trim();
        if let Some(inner) = text.strip_prefix('{').and_then(|t| t.strip_suffix('}')) {
            let mut out = Vec::new();
            for part in list(inner).into_iter().filter(|p| !p.is_empty()) {
                out.extend(self.set(part)?);
            }
            return Ok(out);
        }
        if let Some(mut path) = steps(text) {
            if let Some(Step::Word(word)) = path.last().cloned() {
                path.pop();
                let children = word.eq_ignore_ascii_case("Children");
                if !children && !word.eq_ignore_ascii_case("Members") {
                    return Err(ErrorKind::NA);
                }
                let (t, c) = self.column(&path).ok_or(ErrorKind::NA)?;
                let mut out = Vec::new();
                match &path[2..] {
                    // The members of the column have the All member first.
                    [] if !children => out.push(self.shown(&Member::All(t, c))),
                    [] => {}
                    [Step::Name(n)]
                        if n.eq_ignore_ascii_case("All")
                            || n.to_lowercase()
                                == self.data.tables[t].columns[c].to_lowercase() => {}
                    _ => return Err(ErrorKind::NA),
                }
                out.extend(
                    (self.values(t, c).into_iter()).map(|v| self.shown(&Member::Value(t, c, v))),
                );
                return Ok(out);
            }
        }
        Ok(vec![self.member(&[text.to_owned()])?])
    }

    fn value(&self, slices: &[Vec<String>]) -> Result<Value, ErrorKind> {
        let mut ctx = Context::default();
        let mut measure = None;
        for slice in slices {
            // Alternatives of one column widen the slice; those of a tuple narrow it.
            let mut any: Vec<(usize, usize, Vec<CellValue>)> = Vec::new();
            let mut whole: Vec<(usize, usize)> = Vec::new();
            for text in slice.iter().flat_map(|p| list(bare(p))) {
                match self.find(text)? {
                    Member::Measure(i) => measure = Some(i),
                    Member::All(t, c) => whole.push((t, c)),
                    Member::Value(t, c, v) => {
                        if let Some(a) = any.iter_mut().find(|a| (a.0, a.1) == (t, c)) {
                            a.2.push(v);
                        } else {
                            any.push((t, c, vec![v]));
                        }
                    }
                }
            }
            for (t, c, values) in any {
                if !whole.contains(&(t, c)) {
                    ctx.keep(t, c, &values);
                }
            }
        }
        let measure = measure.ok_or(ErrorKind::Value)?;
        Ok(match Evaluator::new(&self.data).measure(measure, &ctx) {
            V::Blank => Value::Empty,
            v => crate::formula::to_value(&v.into_cell(), self.system),
        })
    }
}
