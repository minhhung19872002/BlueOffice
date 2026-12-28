//! Copied slides as presentation programs share them ("Slides Package"): a small presentation
//! whose parts are in `/clipboard` instead of `/ppt` (ECMA-376 Part 1, §13; form found by
//! looking at copies of own decks). What comes in is untrusted, like every copy: limits, nothing
//! outside is named afterwards, no programs.

use super::{
    dom, drop_elements, each_element, kind_of, relative, web_address, BTreeSet, Object, Package,
    Relationship, Source, TargetMode, XmlElement, XmlNode, MAX_BYTES,
};
use bo_opc::{resolve_target, Limits};

const MAIN: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml";
/// The type office programs give the presentation of a copy.
const MAIN_COPY: &str = "application/vnd.ms-powerpoint.presentation.macroEnabled.main+xml";
const CHART: &str = "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";
/// Slides with their pictures and clips are larger than a few shapes.
const DECK_LIMITS: Limits = Limits {
    max_entries: 5_000,
    max_part_size: 256 << 20,
    max_total_size: 512 << 20,
    max_ratio: 200,
};
const MAX_DECK: usize = 4 * MAX_BYTES;

/// The package with its parts in folder `to` instead of `from` and presentation type `main`.
/// Parts for which `gone` returns `true` are left out.
fn moved(
    pkg: &Package,
    (from, to): (&str, &str),
    main: &str,
    gone: &dyn Fn(&str, &str) -> bool,
) -> Option<Package> {
    let types = pkg.content_types().ok()?;
    let at = |n: &str| match n.get(..from.len()) {
        Some(p) if p.eq_ignore_ascii_case(from) => format!("{to}{}", &n[from.len()..]),
        _ => n.to_owned(),
    };
    let mut out = Package::new();
    for p in pkg.parts() {
        if p.name == bo_opc::CONTENT_TYPES || is_rels(&p.name) {
            continue;
        }
        let ct = types.get(&p.name).unwrap_or("application/octet-stream");
        if gone(&p.name, ct) {
            continue;
        }
        let ct = if ct.contains("presentation.main+xml")
            || ct.contains("presentation.macroEnabled.main+xml")
        {
            main
        } else {
            ct
        };
        out.add_part(&at(&p.name), ct, p.data.clone()).ok()?;
    }
    for source in std::iter::once("/").chain(pkg.parts().iter().map(|p| p.name.as_str())) {
        if source != "/" && (source == bo_opc::CONTENT_TYPES || is_rels(source)) {
            continue;
        }
        let Ok(rels) = pkg.relationships(source) else {
            continue;
        };
        let new = at(source);
        let rels: Vec<Relationship> = (rels.into_iter())
            .filter_map(|mut r| {
                if r.mode == TargetMode::Internal {
                    let target = at(&resolve_target(source, &r.target));
                    if source == "/" {
                        out.part(&target)?;
                    }
                    r.target = if source == "/" {
                        target.trim_start_matches('/').to_owned()
                    } else {
                        relative(&new, &target)
                    };
                }
                Some(r)
            })
            .collect();
        if !rels.is_empty() && (source == "/" || out.part(&new).is_some()) {
            out.set_relationships(&new, &rels);
        }
    }
    Some(out)
}

fn is_rels(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".rels")
}

/// The presentation `deck`, which holds only the copied slides, as other programs take it.
/// The properties of the file and the workbooks behind charts stay here: a chart has the cells
/// it shows.
pub fn slides_out(deck: &[u8]) -> Option<Vec<u8>> {
    let mut pkg = Package::read(deck, &Limits::default()).ok()?;
    plain_charts(&mut pkg)?;
    let pkg = clean(pkg)?;
    let pkg = moved(&pkg, ("/ppt/", "/clipboard/"), MAIN_COPY, &|n, _| {
        n.starts_with("/docProps/") || n.starts_with("/customXml/")
    })?;
    pkg.write().ok().filter(|b| b.len() <= MAX_DECK)
}

/// The slides another program copied as a presentation that can be opened; `None` when `bytes`
/// is damaged, too large or something else.
pub fn slides_in(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.len() > MAX_DECK || !bytes.starts_with(b"PK") {
        return None;
    }
    let pkg = Package::read(bytes, &DECK_LIMITS).ok()?;
    let pkg = moved(&pkg, ("/clipboard/", "/ppt/"), MAIN, &|n, ct| {
        // Nothing that runs.
        n.starts_with("/docProps/")
            || ["vbaProject", "vbaData", "activeX", "control"]
                .iter()
                .any(|bad| ct.contains(bad))
    })?;
    pkg.part("/ppt/presentation.xml")?;
    clean(pkg)?.write().ok()
}

/// Every chart with its own cells instead of its workbook.
fn plain_charts(pkg: &mut Package) -> Option<()> {
    let types = pkg.content_types().ok()?;
    let charts: Vec<String> = (pkg.parts().iter())
        .map(|p| p.name.clone())
        .filter(|n| types.get(n) == Some(CHART))
        .collect();
    for name in charts {
        let object = {
            let pkg = &*pkg;
            Object::chart(
                &name,
                &Source {
                    bytes: &|n| pkg.part(n).map(|p| p.data.clone()),
                    rels: &|n| pkg.relationships(n).unwrap_or_default(),
                },
            )
        };
        let mut rels = pkg.relationships(&name).unwrap_or_default();
        let books: Vec<String> = (rels.iter())
            .filter(|r| kind_of(&r.rel_type) == "package" && r.mode == TargetMode::Internal)
            .map(|r| resolve_target(&name, &r.target))
            .collect();
        let mut root = dom::parse(&pkg.part(&name)?.data, &name).ok()?;
        rels.retain(|r| !matches!(kind_of(&r.rel_type), "package" | "externalLinkPath"));
        drop_elements(&mut root, &|e| {
            matches!(e.local(), "externalData" | "pivotSource") || e.local().starts_with("filtered")
        });
        each_element(&mut root, &mut |e| {
            // What is not understood keeps no file name.
            if e.local() == "f" && e.text().contains(['[', '\\', '/']) {
                let cells = e.text().rsplit(']').next().unwrap_or_default().to_owned();
                let known = !cells.contains(['[', '\\', '/']);
                let cells = Some(cells).filter(|_| known).unwrap_or_default();
                e.children = vec![XmlNode::Text(cells)];
            }
        });
        let mut data = dom::to_part_xml(&root);
        for b in &books {
            pkg.remove_part(b);
        }
        if let Some(o) = &object {
            let chart = o.files.get(o.parts.first()?)?;
            // The other parts keep their names: only the workbook is new.
            let same = chart.rels.iter().all(|r| {
                kind_of(&r.rel_type) == "package" || rels.iter().any(|old| old.id == r.id)
            });
            let book = (chart.rels.iter()).find(|r| kind_of(&r.rel_type) == "package");
            if let Some((r, file)) = book
                .filter(|_| same)
                .and_then(|r| Some((r, o.files.get(&r.target)?)))
            {
                let mut n = 1;
                let free = loop {
                    let free = format!("/ppt/embeddings/Microsoft_Excel_Worksheet{n}.xlsx");
                    if pkg.part(&free).is_none() {
                        break free;
                    }
                    n += 1;
                };
                pkg.add_part(&free, &file.content_type, file.data.clone())
                    .ok()?;
                rels.push(Relationship {
                    target: relative(&name, &free),
                    ..r.clone()
                });
                data.clone_from(&chart.data);
            }
        }
        pkg.put_part(&name, data);
        pkg.set_relationships(&name, &rels);
    }
    Some(())
}

/// The package without what it names outside of it but for addresses on the web that a click
/// goes to.
fn clean(mut pkg: Package) -> Option<Package> {
    let names: Vec<String> = (pkg.parts().iter())
        .map(|p| p.name.clone())
        .filter(|n| n.to_ascii_lowercase().ends_with(".xml") && *n != bo_opc::CONTENT_TYPES)
        .collect();
    for name in names {
        let rels = pkg.relationships(&name).unwrap_or_default();
        let (kept, dropped): (Vec<Relationship>, Vec<Relationship>) =
            rels.into_iter().partition(|r| {
                (r.mode == TargetMode::Internal
                    && pkg.part(&resolve_target(&name, &r.target)).is_some())
                    || (r.mode == TargetMode::External
                        && kind_of(&r.rel_type) == "hyperlink"
                        && web_address(&r.target))
            });
        let known: BTreeSet<&str> = kept.iter().map(|r| r.id.as_str()).collect();
        let part = pkg.part(&name)?;
        // Most parts name nothing outside and start no program.
        let text = String::from_utf8_lossy(&part.data);
        if dropped.is_empty() && !["program", "macro", "file"].iter().any(|a| acts(&text, a)) {
            continue;
        }
        let mut root = dom::parse(&part.data, &name).ok()?;
        without_outside(&mut root, &known);
        pkg.put_part(&name, dom::to_part_xml(&root));
        pkg.set_relationships(&name, &kept);
    }
    Some(pkg)
}

/// §21.1.2.3.5 hlinkClick@action: `ppaction://program`, `macro`, `hlinkfile`.
fn acts(text: &str, what: &str) -> bool {
    text.contains(&format!("ppaction://{what}"))
        || text.contains(&format!("ppaction://hlink{what}"))
}

/// Take out the elements that name a relationship which is not in `known`, and clicks that start
/// something. `true`: the element itself has to go.
fn without_outside(el: &mut XmlElement, known: &BTreeSet<&str>) -> bool {
    if el.attr("r:embed").is_some_and(|v| known.contains(v)) {
        el.attrs.retain(|(k, _)| k != "r:link");
    }
    if el
        .attr("action")
        .is_some_and(|a| ["program", "macro", "file"].iter().any(|w| acts(a, w)))
    {
        return true;
    }
    if (el.attrs.iter())
        .any(|(k, v)| k.starts_with("r:") && !v.is_empty() && !known.contains(v.as_str()))
    {
        return true;
    }
    let mut lost = false;
    el.children.retain_mut(|c| match c {
        XmlNode::Element(e) => {
            let gone = without_outside(e, known);
            lost |= gone;
            !gone
        }
        XmlNode::Text(_) => true,
    });
    // A frame is nothing without what it shows (§19.3.1.21 graphicFrame).
    lost && matches!(
        el.name.as_str(),
        "a:graphicData" | "a:graphic" | "p:graphicFrame"
    )
}
