//! `replaceFont`: one typeface for another in the whole deck (§21.1.2.3.7 latin, §21.1.2.3.3 ea,
//! §21.1.2.3.1 cs, §21.1.2.3.10 sym, §21.1.2.4.6 buFont and the theme's §20.1.4.1.18 fontScheme),
//! and the typefaces it uses.

use super::ops::Tx;
use super::style_cmds::replace_slide;
use super::{master, refuse, R};
use bo_model::slide::Presentation;
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;

/// Every `typeface` in a model value.
fn collect(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                match x {
                    // `+mj-lt` and the like stand for the theme's fonts (§20.1.10.80).
                    Value::String(s) if k == "typeface" && !s.is_empty() && !s.starts_with('+') => {
                        out.insert(s.clone());
                    }
                    _ => collect(x, out),
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|x| collect(x, out)),
        _ => {}
    }
}

/// Puts `to` where a `typeface` is `from`, and drops what described the old font (`panose`,
/// `charset`, …). Tells whether anything changed.
fn swap(v: &mut Value, from: &str, to: &str) -> bool {
    match v {
        Value::Object(m) => {
            let hit = m
                .get("typeface")
                .and_then(Value::as_str)
                .is_some_and(|s| s.eq_ignore_ascii_case(from));
            if hit {
                m.insert("typeface".into(), to.into());
                if let Some(a) = m.get_mut("attrs") {
                    *a = Value::Array(Vec::new());
                }
                return true;
            }
            let mut any = false;
            for x in m.values_mut() {
                any |= swap(x, from, to);
            }
            any
        }
        Value::Array(a) => {
            let mut any = false;
            for x in a {
                any |= swap(x, from, to);
            }
            any
        }
        _ => false,
    }
}

/// `x` with the font swapped, or `None` when it does not use it.
fn swapped<T: Serialize + DeserializeOwned>(x: &T, from: &str, to: &str) -> Option<T> {
    let mut v = serde_json::to_value(x).ok()?;
    if !swap(&mut v, from, to) {
        return None;
    }
    serde_json::from_value(v).ok()
}

/// The typefaces of the slides and of the themes' Latin fonts, in alphabetical order.
pub fn fonts_used(pres: &Presentation) -> Vec<String> {
    let mut out = BTreeSet::new();
    for s in &pres.slides {
        if let Ok(v) = serde_json::to_value(&s.data) {
            collect(&v, &mut out);
        }
    }
    for t in &pres.themes {
        for f in [&t.fonts.major.latin, &t.fonts.minor.latin] {
            if !f.typeface.is_empty() {
                out.insert(f.typeface.clone());
            }
        }
    }
    out.into_iter().collect()
}

/// `replaceFont`.
pub(super) fn cmd_replace_font(tx: &mut Tx<'_>, from: &str, to: &str) -> R<()> {
    let to = to.trim();
    if from.is_empty() || to.is_empty() || to.starts_with('+') {
        return refuse("noFont");
    }
    for i in 0..tx.pres.slides.len() {
        let mut s = tx.pres.slides[i].clone();
        let Some(data) = swapped(&s.data, from, to) else {
            continue;
        };
        s.data = data;
        replace_slide(tx, i, s)?;
    }
    master::pres_edit(tx, |p| {
        for l in &mut p.layouts {
            if let Some(d) = swapped(&l.data, from, to) {
                l.data = d;
            }
        }
        for m in &mut p.masters {
            if let Some(x) = swapped(m, from, to) {
                *m = x;
            }
        }
        for t in &mut p.themes {
            if let Some(x) = swapped(&t.fonts, from, to) {
                t.fonts = x;
            }
        }
        if let Some(x) = swapped(&p.default_text_style, from, to) {
            p.default_text_style = x;
        }
        Ok(())
    })
}
