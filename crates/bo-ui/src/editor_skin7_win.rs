//! BlueEditor round 7 (a child of `reader_window`): the File page's Skins in BlueEditor. The
//! page and its palettes are BlueReader's (`reader_skins28_win.rs`, `reader_skins8_win.rs`),
//! laid over the editor's own measured look; there is no dark mode.
use super::ReaderWindow;

impl ReaderWindow {
    /// Documents (tab indices) the next print prints whole with one set of settings.
    pub(crate) fn set_batch(&mut self, tabs: Vec<usize>) {
        self.prefs6.batch = tabs;
    }

    /// Skin chosen on the File page.
    #[cfg(test)]
    pub(crate) fn skin_index(&self) -> usize {
        self.prefs6.prefs.skin
    }
}
