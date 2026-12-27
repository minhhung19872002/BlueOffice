//! Ids of VML shapes (ECMA-376 Part 4, §19.1.2.19 shape `id`, §19.2.2.19 OLEObject `ShapeID`):
//! a copied object keeps its markup, but no two shapes of a part may have one id.

use std::collections::HashSet;

/// Shapes with an id of their own; `v:shapetype` is shared.
const SHAPES: &[&str] = &[
    "v:shape",
    "v:rect",
    "v:roundrect",
    "v:oval",
    "v:line",
    "v:polyline",
    "v:arc",
    "v:curve",
    "v:image",
    "v:group",
];

/// `xml` with a new id for every later shape that repeats one, and the object it shows pointing
/// to it. `None` when nothing repeats.
pub(crate) fn unique(xml: &str) -> Option<String> {
    if !xml.contains("<v:") {
        return None;
    }
    // Place of the value of each id, and whether it is that of a shape.
    let mut found: Vec<(std::ops::Range<usize>, bool)> = Vec::new();
    let mut at = 0;
    while let Some(i) = xml[at..].find('<') {
        let start = at + i + 1;
        let Some(len) = xml[start..].find('>') else {
            break;
        };
        let tag = &xml[start..start + len];
        at = start + len;
        let name = tag.split([' ', '/', '\n']).next().unwrap_or_default();
        let (attr, shape) = match name {
            "o:OLEObject" => (" ShapeID=\"", false),
            n if SHAPES.contains(&n) => (" id=\"", true),
            _ => continue,
        };
        let Some(v) = tag.find(attr).map(|p| p + attr.len()) else {
            continue;
        };
        if let Some(n) = tag[v..].find('"').filter(|n| *n > 0) {
            found.push((start + v..start + v + n, shape));
        }
    }
    let ids = found.iter().filter(|(_, shape)| *shape);
    let mut used: HashSet<String> = ids
        .clone()
        .map(|(r, _)| xml[r.clone()].to_owned())
        .collect();
    if used.len() == ids.count() {
        return None;
    }
    let mut seen: HashSet<&str> = HashSet::new();
    // The last shape with a new id: what it was, what it is.
    let mut last: Option<(&str, String)> = None;
    let mut next = 1025_u32;
    let mut out = String::with_capacity(xml.len() + 64);
    let mut from = 0;
    for (range, shape) in found {
        let id = &xml[range.clone()];
        if shape {
            if seen.insert(id) {
                last = None;
                continue;
            }
            // `_x0000_i…` stands in the line, `_x0000_s…` floats.
            let kind = if id.starts_with("_x0000_i") { "i" } else { "s" };
            let new = loop {
                let new = format!("_x0000_{kind}{next}");
                next += 1;
                if used.insert(new.clone()) {
                    break new;
                }
            };
            last = Some((id, new));
        }
        let Some((_, new)) = last.as_ref().filter(|(old, _)| *old == id) else {
            continue;
        };
        out.push_str(&xml[from..range.start]);
        out.push_str(new);
        from = range.end;
    }
    out.push_str(&xml[from..]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::unique;

    #[test]
    fn a_copied_shape_gets_an_id_of_its_own() {
        let object = |a: &str| {
            format!("<w:object><v:shapetype id=\"t75\"/><v:shape id=\"{a}\" type=\"#t75\"/><o:OLEObject Type=\"Embed\" ShapeID=\"{a}\"/></w:object>")
        };
        let old = object("_x0000_i1025");
        assert_eq!(unique(&old), None);
        let want = format!("{old}{}", object("_x0000_i1026"));
        assert_eq!(unique(&format!("{old}{old}")), Some(want));
        assert_eq!(unique("<w:p/>"), None);
    }
}
