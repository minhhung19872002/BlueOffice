//! Digital signatures of a package (ECMA-376 Part 2, §12): whether it has some, and the package
//! without them. A signature holds for the bytes of the parts it names, so a changed file must
//! not keep it.

use crate::{resolve_target, Limits, OpcError, Package, TargetMode};

/// Relationship of the package to its signature origin part (§12.2.1).
const REL_ORIGIN: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships/digital-signature/origin";
const DIR: &str = "/_xmlsignatures/";

fn is_signature(name: &str) -> bool {
    name.to_ascii_lowercase().starts_with(DIR)
}

/// Whether the bytes are a ZIP package with a signature. Names of ZIP entries are stored in
/// clear, so files without one are told apart without being read.
#[must_use]
pub fn signed(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK")
        && memchr::memmem::find(bytes, b"_xmlsignatures/").is_some()
        && origins(bytes).is_ok_and(|(_, o)| !o.is_empty())
}

/// The package, and the names of its signature origin parts.
fn origins(bytes: &[u8]) -> Result<(Package, Vec<String>), OpcError> {
    let pkg = Package::read(bytes, &Limits::default())?;
    let origins = (pkg.relationships("")?.into_iter())
        .filter(|r| r.rel_type == REL_ORIGIN && r.mode == TargetMode::Internal)
        .map(|r| resolve_target("/", &r.target))
        .collect();
    Ok((pkg, origins))
}

/// The package without its signatures: their parts, content types and relationship.
///
/// # Errors
/// When the bytes are not a package.
pub fn without(bytes: &[u8]) -> Result<Vec<u8>, OpcError> {
    let (mut pkg, mut gone) = origins(bytes)?;
    for origin in gone.clone() {
        gone.extend(
            (pkg.relationships(&origin)?.iter())
                .filter(|r| r.mode == TargetMode::Internal)
                .map(|r| resolve_target(&origin, &r.target)),
        );
        gone.push(crate::rels_part_name(&origin));
    }
    let more = pkg.parts().iter().filter(|p| is_signature(&p.name));
    gone.extend(more.map(|p| p.name.clone()).collect::<Vec<_>>());
    for name in &gone {
        pkg.remove_part(name);
    }
    let mut ct = pkg.content_types()?;
    ct.overrides
        .retain(|(n, _)| !gone.iter().any(|g| g.eq_ignore_ascii_case(n)));
    ct.defaults
        .retain(|(ext, _)| !ext.eq_ignore_ascii_case("sigs"));
    pkg.set_content_types(&ct);
    let mut rels = pkg.relationships("")?;
    rels.retain(|r| r.rel_type != REL_ORIGIN);
    pkg.set_relationships("", &rels);
    pkg.write()
}
