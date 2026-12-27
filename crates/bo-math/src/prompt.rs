//! The text an empty equation shows ("Type equation here."): one run in the character style
//! `PlaceholderText`, inside a content control that shows its placeholder (ECMA-376 Part 1, §17.5.2.39
//! showingPlcHdr). What is typed replaces it.

use crate::Node;
use bo_model::slide::XmlElement;

/// Style of placeholder text.
pub const STYLE: &str = "PlaceholderText";

/// An equation that shows `text` until something is typed.
#[must_use]
pub fn prompt(text: &str) -> Vec<Node> {
    let text = text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    crate::from_omml(&format!(
        r#"<m:oMath xmlns:m="{}" xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><m:r><w:rPr><w:rStyle w:val="{STYLE}"/><w:rFonts w:ascii="Cambria Math" w:hAnsi="Cambria Math"/><w:color w:val="666666"/></w:rPr><m:t>{text}</m:t></m:r></m:oMath>"#,
        crate::omml::NS
    ))
    .unwrap_or_default()
}

/// Whether the equation is only its prompt.
#[must_use]
pub fn is_prompt(nodes: &[Node]) -> bool {
    matches!(nodes, [Node::Run(_, _, pr)] if pr.text.as_ref().is_some_and(styled))
}

/// Whether run properties (`w:rPr`) carry the placeholder style (§17.3.2.29 rStyle).
#[must_use]
pub fn styled(rpr: &XmlElement) -> bool {
    rpr.elements().any(|e| {
        e.local() == "rStyle"
            && e.attrs
                .iter()
                .any(|(k, v)| k.ends_with("val") && v == STYLE)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prompt_is_known_after_a_round_trip() {
        let nodes = prompt("Type equation <here>.");
        assert!(is_prompt(&nodes));
        let back = crate::from_omml(&crate::to_omml(&nodes)).unwrap_or_default();
        assert_eq!(back, nodes);
        assert!(!is_prompt(&crate::unicode_math::parse("x")));
        assert!(!is_prompt(&[]));
    }

    #[test]
    fn a_small_fraction_keeps_its_size() {
        let ns = crate::omml::NS;
        let xml = format!(
            r#"<m:oMath xmlns:m="{ns}"><m:box><m:e><m:argPr><m:argSz m:val="-1"/></m:argPr><m:f><m:num><m:r><m:t>a</m:t></m:r><m:ctrlPr/></m:num><m:den><m:r><m:t>b</m:t></m:r></m:den></m:f></m:e></m:box></m:oMath>"#
        );
        let nodes = crate::from_omml(&xml).unwrap_or_default();
        assert!(
            matches!(&nodes[..], [Node::Boxed { size: -1, .. }]),
            "{nodes:?}"
        );
        assert!(crate::read::same_omml(&xml, &crate::to_omml(&nodes)));
    }
}
