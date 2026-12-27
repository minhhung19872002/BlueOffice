//! Document-wide equation settings (ECMA-376 Part 1, §22.1.2.62 mathPr, in the settings part).

use crate::Twips;
use serde::{Deserialize, Serialize};

/// `m:mathPr`; the default is what a new document of the reference word processor carries.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MathSettings {
    /// §22.1.2.61 mathFont.
    pub font: String,
    /// §22.1.2.16 brkBin: a line breaks `before`, `after` an operator, or it is repeated (`repeat`).
    pub break_bin: String,
    /// §22.1.2.17 brkBinSub: how a repeated subtraction shows (`--`, `+-`, `-+`).
    pub break_bin_sub: String,
    /// §22.1.2.107 smallFrac: fractions in fractions of display equations are smaller.
    pub small_frac: bool,
    /// §22.1.2.30 dispDef: the margins and justification below are used.
    pub display_defaults: bool,
    /// §22.1.2.59 lMargin.
    pub left_margin: Twips,
    /// §22.1.2.91 rMargin.
    pub right_margin: Twips,
    /// §22.1.2.25 defJc: `left`, `right`, `center`, `centerGroup`.
    pub justify: String,
    /// §22.1.2.119 wrapIndent: indent of wrapped lines.
    pub wrap_indent: Twips,
    /// §22.1.2.120 wrapRight: wrapped lines end at the right margin instead.
    pub wrap_right: bool,
    /// §22.1.2.49 intLim: where limits of integrals go (`subSup`, `undOvr`).
    pub int_limits: String,
    /// §22.1.2.71 naryLim: the same for the other n-ary operators.
    pub nary_limits: String,
}

impl Default for MathSettings {
    fn default() -> Self {
        MathSettings {
            font: "Cambria Math".into(),
            break_bin: "before".into(),
            break_bin_sub: "--".into(),
            small_frac: false,
            display_defaults: true,
            left_margin: Twips(0),
            right_margin: Twips(0),
            justify: "centerGroup".into(),
            wrap_indent: Twips(1440),
            wrap_right: false,
            int_limits: "subSup".into(),
            nary_limits: "undOvr".into(),
        }
    }
}

impl MathSettings {
    /// Whether these are the defaults.
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == MathSettings::default()
    }

    /// The settings with unknown words replaced by the defaults and margins inside a page.
    #[must_use]
    pub fn checked(mut self) -> Self {
        let d = MathSettings::default();
        let known = |v: &mut String, of: &[&str], default: String| {
            if !of.contains(&v.as_str()) {
                *v = default;
            }
        };
        known(
            &mut self.break_bin,
            &["before", "after", "repeat"],
            d.break_bin,
        );
        known(
            &mut self.break_bin_sub,
            &["--", "+-", "-+"],
            d.break_bin_sub,
        );
        known(
            &mut self.justify,
            &["left", "right", "center", "centerGroup"],
            d.justify,
        );
        known(&mut self.int_limits, &["subSup", "undOvr"], d.int_limits);
        known(&mut self.nary_limits, &["subSup", "undOvr"], d.nary_limits);
        if self.font.trim().is_empty() {
            self.font = d.font;
        }
        for t in [
            &mut self.left_margin,
            &mut self.right_margin,
            &mut self.wrap_indent,
        ] {
            t.0 = t.0.clamp(0, 31_680);
        }
        self
    }
}
