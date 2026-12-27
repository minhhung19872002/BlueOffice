//! BlueEditor round 11: the Share tab, laid out as the reference editor's (black box at 125 %):
//! Email ▾ | Send for Shared Review ▾, Manage Shared Review ▾, Send for Email Review, Manage
//! Email Review ▾, Tracker. The reference's buttons for third-party note-taking and
//! document-management services are not offered (their names are other companies' brands);
//! shared reviews go through a folder everybody can reach (`editor_review38`).
use crate::editor_window::EditorWindow;
use crate::reader_window::Kind;

/// Ribbon items of the Share tab.
pub(crate) fn share_tab_items() -> Vec<(&'static str, Kind)> {
    use Kind::{Big, Sep};
    vec![
        ("sep1", Sep),
        ("share.mailMenu", Big("mail", "pdfEditor11.email", true)),
        ("sep2", Sep),
        (
            "share.sharedReview",
            Big("sharedReview", "pdfEditor11.sendShared", false),
        ),
        (
            "share.manageShared",
            Big("sharedReview", "pdfEditor11.manageShared", true),
        ),
        (
            "share.emailReview11",
            Big("emailReview", "pdfEditor11.sendEmailReview", false),
        ),
        (
            "share.manageEmail",
            Big("emailReview", "pdfEditor11.manageEmail", true),
        ),
        ("share.tracker", Big("tracker", "pdfShare12.tracker", false)),
        ("sep3", Sep),
    ]
}

/// Share tab commands shown grey.
pub(crate) const SHARE_LATER: [&str; 1] = ["share.manageEmail"];

impl EditorWindow {
    /// Run a command of the reader window under the editor.
    fn run_reader11(&mut self, cmd: &str) {
        self.r.run_command(cmd, &crate::editor_window::Estimate);
    }

    /// Commands of the Share tab; false when `cmd` is not one.
    pub(crate) fn share11_command(&mut self, cmd: &str) -> bool {
        match cmd {
            // Send for Email Review: the document goes out as an e-mail attachment.
            "share.emailReview11" => self.run_reader11("share.mail"),
            _ => return self.review38_command(cmd),
        }
        true
    }
}
