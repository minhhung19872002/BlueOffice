//! BlueEditor signing: everything is the reader window's (`reader_ids25_win.rs`, one
//! implementation for both apps); this maps the editor's older command names to it.
use crate::editor_window::EditorWindow;

impl EditorWindow {
    /// Signature commands; false when `cmd` is not one.
    pub(crate) fn sign_command(&mut self, cmd: &str) -> bool {
        let cmd = match cmd {
            "prot.sign" => "sign.place",
            "prot.sigPanel" => "sign.panel",
            c if c.starts_with("sign.") || c.starts_with("sig.") => c,
            _ => return false,
        };
        if self.r.dim25(cmd) {
            return true;
        }
        if matches!(cmd, "sign.place" | "sign.certifyVisible") {
            self.set_tool(None);
        }
        self.r.command25(cmd)
    }
}
