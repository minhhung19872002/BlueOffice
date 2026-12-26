//! Styles that update themselves: ECMA-376 Part 1, §17.7.4.2 `autoRedefine` — "a style
//! should automatically be updated when paragraphs of it are formatted directly".
//!
//! Formatting given to whole paragraphs of such a style goes into the style, so every
//! paragraph of the style follows; formatting part of a paragraph stays direct.

use crate::styles::{clean_para, clean_run};
use crate::{para, Op, Result, Session};
use bo_model::index::{body_paragraphs, para_at};
use bo_model::{ParaProps, Paragraph, RunProps, StyleKind};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::{Map, Value};

fn fields<T: Serialize>(v: &T) -> Map<String, Value> {
    match serde_json::to_value(v) {
        Ok(Value::Object(mut m)) => {
            m.retain(|_, v| !v.is_null());
            m
        }
        _ => Map::new(),
    }
}

/// `v` without the fields of `gone` it shares.
fn without<T: Serialize + DeserializeOwned + Default>(v: &T, gone: &Map<String, Value>) -> T {
    let all = serde_json::to_value(v).ok();
    let Some(Value::Object(mut m)) = all else {
        return T::default();
    };
    let empty = serde_json::to_value(T::default()).ok();
    for (k, x) in gone {
        if m.get(k) == Some(x) {
            match empty.as_ref().and_then(|e| e.get(k)) {
                Some(d) => {
                    m.insert(k.clone(), d.clone());
                }
                None => {
                    m.remove(k);
                }
            }
        }
    }
    serde_json::from_value(Value::Object(m)).unwrap_or_default()
}

/// The fields every map has with the same value.
fn shared(maps: impl IntoIterator<Item = Map<String, Value>>) -> Map<String, Value> {
    let mut it = maps.into_iter();
    let Some(mut out) = it.next() else {
        return Map::new();
    };
    for m in it {
        out.retain(|k, v| m.get(k) == Some(v));
    }
    out
}

fn of<T: DeserializeOwned + Default + Serialize>(m: &Map<String, Value>) -> T {
    let Ok(Value::Object(mut all)) = serde_json::to_value(T::default()) else {
        return T::default();
    };
    all.extend(m.clone());
    serde_json::from_value(Value::Object(all)).unwrap_or_default()
}

impl Session {
    /// After direct formatting of the selection (the steps since `depth`): what whole
    /// paragraphs of a self-updating style have in common moves into the style. The steps
    /// become one undo step. Returns whether the style changed. Not while changes are
    /// tracked: they are marked on the paragraphs.
    pub fn update_automatic_style(&mut self, depth: usize, paragraphs: bool) -> Result<bool> {
        if self.history_len() <= depth || self.track_changes() {
            return Ok(false);
        }
        let (a, b) = self.selection.ordered();
        let paths = body_paragraphs(&self.doc);
        let Some(paths) = paths.get(a.para..=b.para) else {
            return Ok(false);
        };
        let paras: Vec<Paragraph> = paths
            .iter()
            .filter_map(|p| para_at(&self.doc, p).cloned())
            .collect();
        let default = self
            .doc
            .styles
            .default_of(StyleKind::Paragraph)
            .map(|s| s.id.clone());
        let style_of = |p: &Paragraph| p.props.style.clone().or_else(|| default.clone());
        let Some(id) = paras.first().and_then(style_of) else {
            return Ok(false);
        };
        if paras.iter().any(|p| style_of(p).as_deref() != Some(&id))
            || !self
                .doc
                .style(&id)
                .is_some_and(|s| s.auto_redefine && s.kind == StyleKind::Paragraph)
        {
            return Ok(false);
        }
        let atoms: Vec<_> = paras.iter().map(para::flatten).collect();
        if !paragraphs {
            // Only text formatting of whole paragraphs.
            let last = atoms.last().map_or(0, |l| para::len(l));
            if self.selection.is_collapsed() || a.offset > 0 || b.offset < last {
                return Ok(false);
            }
        }
        let (to_para, to_run) = if paragraphs {
            let m = shared(paras.iter().map(|p| fields(&clean_para(&p.props))));
            (m, Map::new())
        } else {
            let runs = atoms.iter().flatten().map(|(r, _)| fields(&clean_run(r)));
            (Map::new(), shared(runs))
        };
        let mut sheet = self.doc.styles.clone();
        let Some(st) = sheet.styles.iter_mut().find(|s| s.id == id) else {
            return Ok(false);
        };
        st.ppr = of::<ParaProps>(&to_para).inherit(&st.ppr);
        st.ppr.style = None;
        st.rpr = of::<RunProps>(&to_run).inherit(&st.rpr);
        st.rpr.style = None;
        if sheet == self.doc.styles {
            return Ok(false);
        }
        let old = self.doc.styles.clone();
        let (first, count) = (a.para, paras.len());
        self.edit(move |tx, sel| {
            tx.push(Op::Styles {
                old: Box::new(old),
                new: Box::new(sheet),
            })?;
            for id in first..first + count {
                let (path, p, mut atoms) = tx.atoms(id)?;
                let mut q = p.clone();
                if paragraphs {
                    q.props = without(&p.props, &to_para);
                } else {
                    for (r, _) in &mut atoms {
                        *r = without(r, &to_run);
                    }
                    q = para::with_atoms(&p, atoms);
                }
                tx.replace_para(&path, q)?;
            }
            Ok(sel)
        })?;
        self.merge_history_since(depth);
        Ok(true)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use crate::{CharFormat, ParaFormat, Pos, Selection, Session};
    use bo_model::index::{body_paragraphs, para_at};
    use bo_model::{
        Alignment, Block, Document, ParaProps, Paragraph, Run, RunProps, Section, Style, StyleKind,
        Twips,
    };

    fn session(auto: bool) -> Session {
        let p = |t: &str, st: &str| {
            Block::Paragraph(Paragraph::new(
                ParaProps {
                    style: Some(st.into()),
                    ..ParaProps::default()
                },
                vec![Run::text(t, RunProps::default())],
            ))
        };
        let mut d = Document {
            sections: vec![Section::new(vec![
                p("first", "Note"),
                p("other", "Plain"),
                p("second", "Note"),
            ])],
            ..Default::default()
        };
        let mut st = Style::new("Note", "Note", StyleKind::Paragraph);
        st.auto_redefine = auto;
        d.styles.styles = vec![st, Style::new("Plain", "Plain", StyleKind::Paragraph)];
        Session::new(d)
    }

    fn para(s: &Session, i: usize) -> Paragraph {
        let path = body_paragraphs(s.doc()).remove(i);
        para_at(s.doc(), &path).unwrap().clone()
    }

    fn whole(s: &mut Session, i: usize) {
        let len = s.para_text(i).unwrap().len();
        s.set_selection(Selection {
            anchor: Pos::new(i, 0),
            focus: Pos::new(i, len),
        });
    }

    #[test]
    fn formatting_a_whole_paragraph_updates_its_style_in_one_step() {
        let mut s = session(true);
        whole(&mut s, 0);
        let d = s.history_len();
        s.format_text(&CharFormat::Bold).unwrap();
        assert!(s.update_automatic_style(d, false).unwrap());
        assert_eq!(s.history_len(), d + 1);
        assert_eq!(s.doc().style("Note").unwrap().rpr.bold, Some(true));
        assert_eq!(para(&s, 0).runs[0].props.bold, None);
        let d = s.history_len();
        s.format_paragraphs(&ParaFormat::Align {
            align: Alignment::Center,
        })
        .unwrap();
        assert!(s.update_automatic_style(d, true).unwrap());
        let st = s.doc().style("Note").unwrap().clone();
        assert_eq!(st.ppr.align, Some(Alignment::Center));
        assert_eq!(para(&s, 0).props.align, None);
        assert_eq!(para(&s, 0).props.style.as_deref(), Some("Note"));
        s.undo();
        s.undo();
        assert_eq!(s.doc(), session(true).doc());
    }

    #[test]
    fn part_of_a_paragraph_other_styles_and_tracking_stay_direct() {
        let mut s = session(true);
        s.set_selection(Selection {
            anchor: Pos::new(0, 0),
            focus: Pos::new(0, 3),
        });
        let d = s.history_len();
        s.format_text(&CharFormat::Bold).unwrap();
        assert!(!s.update_automatic_style(d, false).unwrap());
        // Two styles in the selection.
        s.select_all();
        s.format_paragraphs(&ParaFormat::SpaceBefore { twips: 120 })
            .unwrap();
        assert!(!s.update_automatic_style(d, true).unwrap());
        assert_eq!(para(&s, 0).props.space_before, Some(Twips(120)));
        let mut s = session(false);
        whole(&mut s, 0);
        let d = s.history_len();
        s.format_text(&CharFormat::Bold).unwrap();
        assert!(!s.update_automatic_style(d, false).unwrap());
        let mut s = session(true);
        s.set_track_changes(true);
        whole(&mut s, 0);
        let d = s.history_len();
        s.format_text(&CharFormat::Bold).unwrap();
        assert!(!s.update_automatic_style(d, false).unwrap());
        assert!(para(&s, 0).runs[0].props.change.is_some());
    }
}
