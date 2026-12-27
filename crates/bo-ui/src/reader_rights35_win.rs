//! Round 35: commands a protected document does not allow are grey until its permissions password
//! is given (measured on the reference with files that forbid one thing each), and the name of a
//! protected document says so.
use super::{lock33, ReaderWindow};
use bo_pdfread::Rights;

/// Whether `r` allows the command `id`.
fn allowed(r: Rights, id: &str) -> bool {
    let group = |of: &[&str]| of.iter().any(|p| id.starts_with(p));
    match id {
        "file.print" => r.print,
        "edit.copy" | "home.snapshot" | "view.textViewer" | "comment.summarize" | "cm.summary"
        | "conv.exportImages" | "conv.html" | "conv.officeMenu" | "conv.imageMenu"
        | "conv.otherMenu" => r.copy,
        "conv.quickOcr" | "ed.ocr" | "ocr39.file" => r.copy && r.modify,
        "org.extract" | "org.split" | "org.flatten" => r == Rights::ALL,
        "ed.crossRef" | "view.transitions" | "prot.whiteout" | "prot.hiddenMenu" => {
            r.annotate && r.modify
        }
        "form.recognize" | "prot.timestamp" => r.modify && r.fill,
        "ed.bookmark" | "org.delete" | "org.deleteNow" | "form.pageTemplates" => r.assemble,
        "form.reset" | "form.import" | "form.importData" => r.fill,
        "comment.keep" => true,
        "cm.exportMenu" | "comment.fdfMail" => r.copy || r.annotate,
        _ if group(&["comment.export"]) => r.copy || r.annotate,
        _ if group(&["fd."]) => r.annotate && r.modify,
        _ if group(&["org.insert", "org.rotate"]) => r.assemble,
        _ if group(&["fill.", "menu.fillPredef"]) => r.fill || r.modify,
        _ if !lock33::changes(id) => true,
        _ if group(&["tool.", "comment.", "draw.", "cm.", "menu."]) => r.annotate,
        _ => r.modify,
    }
}

impl ReaderWindow {
    pub(crate) fn rights35(&self) -> Rights {
        self.view().map_or(Rights::ALL, |v| v.doc().rights())
    }

    /// The protection of the document shown does not allow `id`.
    pub(crate) fn denied35(&self, id: &str) -> bool {
        self.showing_doc() && !allowed(self.rights35(), id)
    }

    /// The name of document tab `i` as shown: the title when the document asks for it
    /// (`/DisplayDocTitle`, ISO 32000-1 Table 150); a protected one is marked.
    pub(super) fn shown_name35(&self, i: usize) -> String {
        let Some(t) = self.tabs.get(i) else {
            return String::new();
        };
        let name = t.view.doc().shown_title().unwrap_or_else(|| t.name.clone());
        if t.view.doc().is_encrypted() {
            format!("{name} {}", self.t("pdfRights35.secured"))
        } else {
            name
        }
    }
}

#[cfg(test)]
mod tests {
    use super::allowed;
    use bo_pdfread::Rights;

    #[test]
    fn each_right_opens_its_commands() {
        let none = Rights {
            print: false,
            modify: false,
            copy: false,
            annotate: false,
            fill: false,
            assemble: false,
        };
        // What the reference greys without the right, and what stays on.
        let cases: [(Rights, &[&str], &[&str]); 5] = [
            (
                Rights {
                    copy: false,
                    ..Rights::ALL
                },
                &[
                    "home.snapshot",
                    "conv.officeMenu",
                    "org.split",
                    "conv.quickOcr",
                    "cm.summary",
                ],
                &[
                    "ed.editText",
                    "tool.highlight",
                    "org.crop",
                    "file.print",
                    "fd.text",
                ],
            ),
            (
                Rights {
                    annotate: false,
                    ..Rights::ALL
                },
                &[
                    "tool.highlight",
                    "cm.stamp",
                    "ed.crossRef",
                    "fd.text",
                    "prot.whiteout",
                ],
                &[
                    "ed.editText",
                    "ed.link",
                    "form.recognize",
                    "prot.timestamp",
                    "home.snapshot",
                ],
            ),
            (
                Rights {
                    modify: false,
                    ..Rights::ALL
                },
                &[
                    "ed.editText",
                    "ed.link",
                    "org.crop",
                    "acc.altText",
                    "form.tooltip",
                    "fd.text",
                ],
                &[
                    "ed.bookmark",
                    "org.insertMenu",
                    "org.delete",
                    "org.rotateMenu",
                    "cm.stamp",
                ],
            ),
            (
                Rights {
                    modify: false,
                    assemble: false,
                    ..Rights::ALL
                },
                &[
                    "ed.bookmark",
                    "org.insertMenu",
                    "org.delete",
                    "form.pageTemplates",
                ],
                &[
                    "comment.file",
                    "tool.note",
                    "org.bates",
                    "view.wordCount",
                    "conv.combine",
                ],
            ),
            (
                none,
                &["file.print", "fill.text", "comment.exportFdf", "form.reset"],
                &[
                    "prot.secureMenu",
                    "prot.redactMenu",
                    "org.interleave",
                    "acc.check",
                    "tool.hand",
                ],
            ),
        ];
        for (r, grey, on) in cases {
            for id in grey {
                assert!(!allowed(r, id), "{id} with {r:?}");
                assert!(allowed(Rights::ALL, id), "{id}");
            }
            for id in on {
                assert!(allowed(r, id), "{id} with {r:?}");
            }
        }
    }
}
