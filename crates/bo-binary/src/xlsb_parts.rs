//! Drawings of a `.xlsb`: DrawingML parts, the same as in an `.xlsx` ([MS-XLSB] §2.1.7).

use bo_model::sheet::OpaquePart;
use bo_opc::{rels_part_name, resolve_target, ContentTypes, Package, TargetMode};
use std::collections::HashSet;

/// Most parts one drawing may bring.
const MAX_PARTS: usize = 10_000;

/// The drawing `name` with everything it refers to: charts, pictures, the parts of those.
pub(crate) fn drawing(pkg: &Package, types: &ContentTypes, name: &str) -> Vec<OpaquePart> {
    let mut out: Vec<OpaquePart> = Vec::new();
    let mut seen = HashSet::new();
    let mut next = vec![name.to_owned()];
    while let Some(name) = next.pop() {
        if out.len() >= MAX_PARTS || !seen.insert(name.to_ascii_lowercase()) {
            continue;
        }
        // The sheets are records of this format, not for an .xlsx.
        let inner = name.to_ascii_lowercase().starts_with("/xl/worksheets/");
        let Some(part) = pkg.part(&name).filter(|_| !inner) else {
            continue;
        };
        out.push(OpaquePart {
            name: part.name.clone(),
            content_type: types.get(&name).map(str::to_owned),
            data: part.data.clone(),
        });
        let rels = pkg.relationships(&name).unwrap_or_default();
        let inside = rels.iter().filter(|r| r.mode == TargetMode::Internal);
        next.extend(inside.map(|r| resolve_target(&name, &r.target)));
        if let Some(r) = pkg.part(&rels_part_name(&name)) {
            out.push(OpaquePart {
                name: r.name.clone(),
                content_type: None,
                data: r.data.clone(),
            });
        }
    }
    out
}
