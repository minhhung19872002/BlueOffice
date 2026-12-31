//! Headers, footers and page numbers: what stands at the same place on several pages.
use crate::layout::Item;
use crate::page::Seg;
use crate::Style;
use std::collections::HashMap;
use std::sync::Arc;

/// Part of the page height looked at, at the top and at the bottom.
const ZONE: f32 = 0.14;

/// Text and place without the digits.
fn key(i: &Item) -> Option<String> {
    let r = i.rect();
    let at = |v: f32| (v / 4.0).round() as i32;
    Some(match i {
        Item::Text(s) => {
            let mut t = String::new();
            for c in s.text().chars() {
                if !c.is_ascii_digit() {
                    t.push(c);
                } else if !t.ends_with('#') {
                    t.push('#');
                }
            }
            format!("{t}@{}", at(s.base))
        }
        Item::Rule(l) => format!("rule {} {} {}", at(l.at), at(l.from), at(l.to)),
        Item::Pic(_) => format!("pic {} {} {} {}", at(r[0]), at(r[1]), at(r[2]), at(r[3])),
        Item::Table(_) => return None,
    })
}

/// Numbers in a text: place in characters, length and value.
fn numbers(t: &str) -> Vec<(usize, usize, i64)> {
    let mut out: Vec<(usize, usize, i64)> = Vec::new();
    let mut open = false;
    for (k, c) in t.chars().enumerate() {
        let Some(d) = c.to_digit(10) else {
            open = false;
            continue;
        };
        match out.last_mut().filter(|_| open) {
            Some(l) => {
                l.1 += 1;
                l.2 = l.2.saturating_mul(10).saturating_add(i64::from(d));
            }
            None => out.push((k, 1, i64::from(d))),
        }
        open = true;
    }
    out
}

/// Header and footer items of a page.
#[derive(Debug, Default)]
pub(crate) struct Marks {
    pub top: Vec<Item>,
    pub bottom: Vec<Item>,
}

/// Take headers and footers out of the pages' items (with page heights). Gives them and the
/// number of the first page.
pub(crate) fn take(pages: &mut [(f32, Vec<Item>)]) -> (Vec<Marks>, i32) {
    let n = pages.len();
    let mut out: Vec<Marks> = (0..n).map(|_| Marks::default()).collect();
    if n < 2 {
        return (out, 1);
    }
    let edge = |h: f32, i: &Item| {
        let r = i.rect();
        if r[3] < ZONE * h {
            Some(true)
        } else if r[1] > (1.0 - ZONE) * h {
            Some(false)
        } else {
            None
        }
    };
    let all: Vec<Vec<Item>> = pages.iter().map(|p| p.1.clone()).collect();
    let mut seen: HashMap<String, Vec<usize>> = HashMap::new();
    for (p, (h, items)) in pages.iter().enumerate() {
        for i in items.iter().filter(|i| edge(*h, i).is_some()) {
            if let Some(k) = key(i) {
                let l = seen.entry(k).or_default();
                if l.last() != Some(&p) {
                    l.push(p);
                }
            }
        }
    }
    let least = if n < 4 { 2 } else { (n / 4).max(2) };
    for p in 0..n {
        let (h, items) = &pages[p];
        let repeated = |i: &Item| {
            key(i)
                .and_then(|k| seen.get(&k))
                .is_some_and(|l| l.len() >= least || n == 3 && l.len() == 2)
        };
        // From the edge of the page inwards, up to the first thing that is only here.
        let own = |top: bool| {
            let l = items
                .iter()
                .filter(|i| edge(*h, i) == Some(top) && !repeated(i));
            if top {
                l.map(|i| i.rect()[1]).fold(f32::MAX, f32::min)
            } else {
                l.map(|i| i.rect()[3]).fold(f32::MIN, f32::max)
            }
        };
        let (up, down) = (own(true), own(false));
        let mut rest = Vec::new();
        for i in std::mem::take(&mut pages[p].1) {
            let h = pages[p].0;
            let r = i.rect();
            match edge(h, &i).filter(|_| repeated(&i)) {
                Some(true) if r[3] <= up + 1.0 => out[p].top.push(i),
                Some(false) if r[1] >= down - 1.0 => out[p].bottom.push(i),
                _ => rest.push(i),
            }
        }
        pages[p].1 = rest;
    }
    // Pages with nothing else on them: that is their text.
    if pages.iter().all(|p| p.1.is_empty()) {
        for (p, l) in pages.iter_mut().zip(all) {
            p.1 = l;
        }
        return ((0..n).map(|_| Marks::default()).collect(), 1);
    }
    // Page numbers count up with the pages.
    let mut texts: HashMap<String, Vec<(usize, String)>> = HashMap::new();
    for (p, m) in out.iter().enumerate() {
        for i in m.top.iter().chain(&m.bottom) {
            if let (Some(k), Item::Text(s)) = (key(i), i) {
                texts.entry(k).or_default().push((p, s.text()));
            }
        }
    }
    let mut kinds: HashMap<String, Vec<u8>> = HashMap::new();
    // The number of the first page: the one most pages agree on.
    let mut votes: HashMap<i64, usize> = HashMap::new();
    for l in texts.values().filter(|l| l.len() > 1) {
        let vals: Vec<Vec<i64>> = l
            .iter()
            .map(|(p, t)| {
                let l = numbers(t).into_iter();
                // `00002` counts something else.
                l.filter(|n| n.1 == n.2.max(1).to_string().len())
                    .map(|n| n.2 - *p as i64)
                    .collect()
            })
            .collect();
        for off in &vals[0] {
            if vals.iter().all(|v| v.contains(off)) {
                *votes.entry(*off).or_default() += l.len();
            }
        }
    }
    let first = votes
        .into_iter()
        .max_by_key(|(off, n)| (*n, std::cmp::Reverse((off - 1).abs())))
        .map(|v| v.0);
    for (k, l) in &texts {
        let vals: Vec<Vec<i64>> = l
            .iter()
            .map(|(_, t)| numbers(t).iter().map(|n| n.2).collect())
            .collect();
        let count = vals.iter().map(Vec::len).min().unwrap_or(0);
        let mut kind = Vec::new();
        for c in 0..count {
            let off: Vec<i64> = l
                .iter()
                .zip(&vals)
                .map(|((p, _), v)| v[c] - *p as i64)
                .collect();
            if l.len() > 1 && off.iter().all(|o| Some(*o) == first) {
                kind.push(1);
            } else {
                kind.push(0);
            }
        }
        if kind.contains(&1) {
            for (c, k) in kind.iter_mut().enumerate() {
                if *k == 0 && vals.iter().all(|v| v[c] == n as i64) {
                    *k = 2;
                }
            }
        }
        kinds.insert(k.clone(), kind);
    }
    for m in &mut out {
        for i in m.top.iter_mut().chain(&mut m.bottom) {
            let Some(kind) = key(i).and_then(|k| kinds.get(&k).cloned()) else {
                continue;
            };
            if let Item::Text(s) = i {
                number(s, &kind);
            }
        }
    }
    let first = first.unwrap_or(1).clamp(0, 100_000) as i32;
    (out, first)
}

/// Mark the characters of page numbers.
fn number(s: &mut Seg, kind: &[u8]) {
    let l = numbers(&s.text());
    let mut k = 0;
    for c in &mut s.chars {
        let what = l
            .iter()
            .zip(kind)
            .find(|((from, len, _), _)| k >= *from && k < from + len)
            .map_or(0, |(_, w)| *w);
        if what > 0 {
            c.style = Arc::new(Style {
                number: what,
                ..Style::clone(&c.style)
            });
        }
        k += c.text.chars().count();
    }
}
