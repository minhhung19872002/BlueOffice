//! Round 28 (docs/ui/REPORT.md "Vòng 28"): access keys of the dialogs' labels, as the
//! reference word processor underlines them (read off its own dialogs at 125 %). Keyed by the
//! English label; a label translated otherwise keeps no access key. A child module of the
//! dialog forms.
use super::{DocForm, DocFormKind};

/// Labels of every dialog: (English label, underlined letter's char index).
const COMMON: [(&str, usize); 43] = [
    ("Font:", 0),
    ("Size:", 0),
    ("Font color:", 5),
    ("Underline style:", 0),
    ("Strikethrough", 4),
    ("Double strikethrough", 5),
    ("Superscript", 2),
    ("Subscript", 2),
    ("Small caps", 1),
    ("All caps", 0),
    ("Hidden", 0),
    ("Scale:", 1),
    ("Spacing:", 0),
    ("Position:", 0),
    ("Kerning for fonts:", 0),
    ("Points and above", 1),
    ("Ligatures:", 0),
    ("Number spacing:", 2),
    ("Number forms:", 7),
    ("Stylistic sets:", 1),
    ("Use Contextual Alternates", 15),
    ("Outline level:", 0),
    ("Number of columns:", 0),
    ("Line between", 1),
    ("Col #:", 0),
    ("Equal column width", 0),
    ("Apply to:", 0),
    ("Start new column", 6),
    // Table of Contents.
    ("Show page numbers", 0),
    ("Right align page numbers", 0),
    ("Tab leader:", 2),
    ("Formats:", 5),
    ("Show levels:", 5),
    ("Print Preview", 9),
    ("Web Preview", 0),
    ("Use hyperlinks instead of page numbers", 4),
    ("Options...", 0),
    ("Modify...", 0),
    // Borders and Shading.
    ("Box", 2),
    ("Shadow", 2),
    ("3-D", 2),
    ("Color:", 0),
    ("Width:", 0),
];

/// Labels of the Paragraph dialog (its "By:" is the second letter).
const PARAGRAPH: [(&str, usize); 11] = [
    ("Alignment:", 3),
    ("Left:", 0),
    ("Right:", 0),
    ("Special:", 0),
    ("By:", 1),
    ("Mirror indents", 0),
    ("Before:", 0),
    ("After:", 1),
    ("Line spacing:", 2),
    ("At:", 0),
    ("Don't add space between paragraphs of the same style", 13),
];

/// Labels of the Font dialog only.
const FONT: [(&str, usize); 3] = [("Font style:", 6), ("By:", 0), ("Text Effects...", 5)];

/// The table for dialog `kind`.
fn table(kind: DocFormKind) -> Vec<(&'static str, usize)> {
    let mut t: Vec<(&'static str, usize)> = COMMON.to_vec();
    match kind {
        DocFormKind::Font23 => t.extend(FONT),
        DocFormKind::Paragraph => t.extend(PARAGRAPH),
        _ => {}
    }
    t
}

/// Set the access keys of `f`'s labels that have none yet.
pub(super) fn apply(f: &mut DocForm) {
    let t = table(f.kind);
    for (id, label, has) in f.form.labelled() {
        if has {
            continue;
        }
        if let Some((_, at)) = t.iter().find(|(l, _)| *l == label.trim_end()) {
            if label.chars().nth(*at).is_some() {
                f.form.set_access(id, *at);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_keep_their_letters() {
        for (l, at) in COMMON.iter().chain(PARAGRAPH.iter()).chain(FONT.iter()) {
            let c = l.chars().nth(*at).expect("letter");
            assert!(c.is_alphanumeric(), "{l} {at}");
        }
        assert_eq!(
            table(DocFormKind::Paragraph).len(),
            COMMON.len() + PARAGRAPH.len()
        );
    }
}
