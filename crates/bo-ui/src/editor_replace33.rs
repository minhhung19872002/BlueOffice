//! Several files written next to each other (round 33): names made safe — they can come from
//! inside a document — and a question before files that are there already are replaced.
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::{button, label, Form, On};
use crate::editor_window::EditorWindow;
use crate::reader_window::ReaderRequest;
use std::path::PathBuf;

/// Longest file name written.
const LONGEST: usize = 180;

/// `name` as the name of a file in the folder the user chose, whatever the document says: no
/// folders, none of the characters or names Windows keeps for itself, nothing that hides the
/// real extension.
#[must_use]
pub fn safe_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = base
        .chars()
        .map(|c| {
            let turns = matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
            if "<>:\"|?*".contains(c) || c.is_control() || turns {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean
        .trim_start_matches(['.', ' '])
        .trim_end_matches(['.', ' ']);
    if clean.is_empty() {
        return "file".to_owned();
    }
    let (stem, ext) = split(clean);
    let stem: String = stem.chars().take(LONGEST).collect();
    // `CON`, `NUL.txt`, `com1.pdf`: devices, not files.
    let first = clean
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_uppercase();
    let numbered = |p: &str| {
        first.strip_prefix(p).is_some_and(|n| {
            matches!(
                n,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    };
    let device = matches!(
        first.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || numbered("COM")
        || numbered("LPT");
    format!("{}{stem}{ext}", if device { "_" } else { "" })
}

/// Name and extension (with its dot, when it is a short one).
fn split(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 && name.len() - i <= 12 => name.split_at(i),
        _ => (name, ""),
    }
}

/// Safe names for `names`, no two of them the same file.
#[must_use]
pub fn safe_file_names<'a>(names: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut used = std::collections::HashSet::new();
    names
        .map(|n| {
            let name = safe_file_name(n);
            let (stem, ext) = split(&name);
            let numbered = (2..).map(|k| format!("{stem} ({k}){ext}"));
            std::iter::once(name.clone())
                .chain(numbered)
                .find(|c| used.insert(c.to_lowercase()))
                .unwrap_or_default()
        })
        .collect()
}

impl EditorWindow {
    /// `files` are there already: ask whether to replace them.
    pub(crate) fn ask_replace33(&mut self, files: Vec<(PathBuf, Vec<u8>)>) {
        let Some((first, _)) = files.first() else {
            return;
        };
        let name = first.file_name().unwrap_or_default().to_string_lossy();
        let text = if files.len() == 1 {
            self.t("pdfRound33.replaceOne").replace("{{name}}", &name)
        } else {
            self.t("pdfRound33.replaceMany")
                .replace("{{count}}", &files.len().to_string())
        };
        let b = |id, x: f32, key| button(id, [x, 118.0, 91.0, 28.0], self.t(key), On::Always);
        let c = vec![
            label(25.0, 66.0, text),
            b("ok", 365.0, "pdfEditor.yes"),
            b("cancel", 465.0, "pdfEditor.no"),
        ];
        let mut f = Form::new(self.t("pdfRound33.replaceTitle"), (578.0, 164.0), c);
        f.default = "cancel";
        self.replace33 = files;
        self.form8.push((f, FormWhat::Replace33));
    }

    /// Yes.
    pub(crate) fn replace33_ok(&mut self) {
        let files = std::mem::take(&mut self.replace33);
        self.push(ReaderRequest::WriteMany(files));
    }
}

#[cfg(test)]
mod tests {
    use super::{safe_file_name, safe_file_names};
    use crate::editor_tests::{key, window};
    use crate::reader_window::ReaderRequest;
    use crate::{Key, PdfWindow};

    #[test]
    fn names_from_a_document_stay_in_the_folder() {
        for (name, safe) in [
            ("report.pdf", "report.pdf"),
            ("Báo cáo 1.2.pdf", "Báo cáo 1.2.pdf"),
            (r"..\..\x.bat", "x.bat"),
            ("../../etc/x", "x"),
            (r"C:\Windows\x.dll", "x.dll"),
            (r"\\server\share\x.txt", "x.txt"),
            ("C:x.txt", "C_x.txt"),
            ("a.txt:hidden.exe", "a.txt_hidden.exe"),
            ("a\u{0}b\n.txt", "a_b_.txt"),
            ("invoice\u{202e}fdp.exe", "invoice_fdp.exe"),
            ("..", "file"),
            ("", "file"),
            ("folder/", "file"),
            ("x.exe. . ", "x.exe"),
            ("NUL", "_NUL"),
            ("con.tar.gz", "_con.tar.gz"),
            ("Lpt1 .txt", "_Lpt1 .txt"),
            ("console.txt", "console.txt"),
        ] {
            assert_eq!(safe_file_name(name), safe, "{name:?}");
        }
        let long = safe_file_name(&format!("{}.pdf", "a".repeat(400)));
        assert!(long.len() < 200 && long.ends_with("a.pdf"), "{long}");
    }

    #[test]
    fn two_files_of_one_name_are_two_files() {
        let names = ["a.pdf", "x/A.pdf", "b", "b", "a (2).pdf"];
        assert_eq!(
            safe_file_names(names.into_iter()),
            ["a.pdf", "A (2).pdf", "b", "b (2)", "a (2) (2).pdf"]
        );
    }

    #[test]
    fn files_that_are_there_are_replaced_only_after_yes() {
        let mut w = window(1);
        let files = vec![(std::path::PathBuf::from("D:/x/a.pdf"), vec![1, 2])];
        w.ask_replace(files.clone());
        key(&mut w, Key::Escape, false, false);
        assert!(w.form8.is_empty());
        let wrote = |w: &mut crate::EditorWindow| {
            w.take_requests().into_iter().find_map(|r| match r {
                ReaderRequest::WriteMany(f) => Some(f),
                _ => None,
            })
        };
        assert_eq!(wrote(&mut w), None);
        w.ask_replace(files.clone());
        w.form8.last_mut().expect("question").0.default = "ok";
        key(&mut w, Key::Enter, false, false);
        assert_eq!(wrote(&mut w), Some(files));
        assert!(w.form8.is_empty());
    }
}
