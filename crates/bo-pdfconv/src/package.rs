//! A package under construction: parts, relations and content types (ECMA-376 Part 2).
use crate::Pic;
use bo_opc::xml::escape;
use bo_opc::{ContentTypes, Package};

/// Relationship type namespace of ECMA-376 Part 1.
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// Relations of one part.
#[derive(Debug, Default, Clone)]
pub(crate) struct Rels(Vec<(String, String, bool)>);

impl Rels {
    /// Add a relation of `kind` (the last part of its type) and give its id.
    pub(crate) fn add(&mut self, kind: &str, target: &str, outside: bool) -> String {
        let new = (kind.to_owned(), target.to_owned(), outside);
        let k = self.0.iter().position(|r| *r == new).unwrap_or_else(|| {
            self.0.push(new);
            self.0.len() - 1
        });
        format!("rId{}", k + 1)
    }

    fn xml(&self) -> String {
        let l: String = self
            .0
            .iter()
            .enumerate()
            .map(|(k, (kind, target, outside))| {
                let mode = if *outside {
                    r#" TargetMode="External""#
                } else {
                    ""
                };
                format!(
                    r#"<Relationship Id="rId{}" Type="{REL}/{kind}" Target="{}"{mode}/>"#,
                    k + 1,
                    escape(target)
                )
            })
            .collect::<Vec<_>>()
            .concat();
        format!(
            r#"{HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{l}</Relationships>"#
        )
    }
}

/// XML declaration of every part.
pub(crate) const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;

pub(crate) struct Builder {
    pkg: Package,
    types: ContentTypes,
    /// Pictures written so far, each once.
    media: Vec<(Vec<u8>, String)>,
    folder: &'static str,
}

impl Builder {
    /// A package whose main part is `main` of `content` type; pictures go to `folder`.
    pub(crate) fn new(main: &str, folder: &'static str) -> Self {
        let mut b = Self {
            pkg: Package::new(),
            types: ContentTypes {
                defaults: vec![
                    (
                        "rels".into(),
                        "application/vnd.openxmlformats-package.relationships+xml".into(),
                    ),
                    ("xml".into(), "application/xml".into()),
                    ("png".into(), "image/png".into()),
                    ("jpg".into(), "image/jpeg".into()),
                ],
                overrides: Vec::new(),
            },
            media: Vec::new(),
            folder,
        };
        let mut r = Rels::default();
        r.add("officeDocument", main, false);
        b.pkg.put_part("/_rels/.rels", r.xml().into_bytes());
        b
    }

    /// Add an XML part with its content type.
    pub(crate) fn part(&mut self, name: &str, kind: &str, xml: String) {
        self.types.set_override(name, kind);
        self.pkg.put_part(name, xml.into_bytes());
    }

    /// Write the relations of part `/folder/file`.
    pub(crate) fn rels(&mut self, folder: &str, file: &str, r: &Rels) {
        if !r.0.is_empty() {
            self.pkg
                .put_part(&format!("{folder}/_rels/{file}.rels"), r.xml().into_bytes());
        }
    }

    /// The name (`media/imageN.ext`) of a picture, written on first use.
    pub(crate) fn picture(&mut self, p: &Pic) -> String {
        if let Some((_, n)) = self.media.iter().find(|m| m.0 == p.data) {
            return n.clone();
        }
        let name = format!("media/image{}.{}", self.media.len() + 1, p.ext);
        self.pkg
            .put_part(&format!("{}/{name}", self.folder), p.data.clone());
        self.media.push((p.data.clone(), name.clone()));
        name
    }

    pub(crate) fn finish(mut self) -> Result<Vec<u8>, String> {
        self.pkg.set_content_types(&self.types);
        self.pkg.write().map_err(|e| e.to_string())
    }
}

/// Six hexadecimal digits of a colour.
pub(crate) fn hex(c: [u8; 3]) -> String {
    format!("{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// Text for XML: escaped, without characters XML does not allow.
pub(crate) fn text(s: &str) -> String {
    let clean: String = s
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{fffe}' | '\u{ffff}'))
        .collect();
    escape(&clean)
}
