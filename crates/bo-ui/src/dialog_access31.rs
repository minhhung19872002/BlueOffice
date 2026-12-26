//! What a dialog says to assistive technology (a child of `dialog`): its message, fields and
//! page tabs beside the title and buttons of [`Dialog::access_parts`].
use super::{Dialog, R};

/// A field: what to read (label and value, a check box's state) and its box.
pub(crate) struct AccessField31 {
    pub index: usize,
    pub label: String,
    /// What a text box or list shows (dots of a password are left out).
    pub value: Option<String>,
    /// A check box's state.
    pub check: Option<bool>,
    pub rect: [f32; 4],
}

impl Dialog {
    /// The lines of the message, one after the other.
    pub(crate) fn access_message31(&self) -> String {
        let lines: Vec<&str> = self.message.iter().map(|l| l.trim()).collect();
        lines.join(" ").trim().to_owned()
    }

    /// The fields of the page shown.
    pub(crate) fn access_fields31(&self) -> Vec<AccessField31> {
        let shown = |i: &usize| self.tabs.is_empty() || self.fields[*i].tab == self.tab;
        (0..self.fields.len())
            .filter(shown)
            .filter_map(|i| {
                let f = &self.fields[i];
                let r = self.field_rects.get(i).filter(|r| r.w > 0.0)?;
                Some(AccessField31 {
                    index: i,
                    label: f.label.trim_end_matches(':').to_owned(),
                    value: (f.check.is_none() && !f.secret).then(|| f.shown(f.value.len())),
                    check: f.check,
                    rect: boxed(*r),
                })
            })
            .collect()
    }

    /// The page tabs: label, box, shown.
    pub(crate) fn access_tabs31(&self) -> Vec<(String, [f32; 4], bool)> {
        let tabs = self.tabs.iter().enumerate();
        tabs.map(|(i, (l, r))| (l.clone(), boxed(*r), i == self.tab))
            .collect()
    }

    /// The field with the caret.
    pub(crate) fn access_focus31(&self) -> Option<usize> {
        (self.focus < self.fields.len()).then_some(self.focus)
    }
}

fn boxed(r: R) -> [f32; 4] {
    [r.x, r.y, r.w, r.h]
}
