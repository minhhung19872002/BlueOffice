//! The predefined table styles: a file names one by its id alone (ECMA-376 Part 1, §21.1.3.15
//! tableStyleId), with or without a definition in the table styles part.
//!
//! The ids and names are the published ones ("Programmatically Working with Table Styles in
//! PowerPoint 2010", Microsoft Learn). The definitions are BlueSlide's own, written in the
//! §20.1.4.2.26 tblStyle schema so that a table looks as measured on drawn slides.

use std::fmt::Write as _;

/// The look a style belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Family {
    /// Nothing drawn.
    Plain,
    /// Black lines only.
    Grid,
    /// The theme's fill behind see-through bands.
    Themed1,
    /// The theme's strongest fill and its shadow.
    Themed2,
    /// Lines above and below.
    Light1,
    /// A filled header in an outline.
    Light2,
    /// A coloured grid.
    Light3,
    /// Outline, horizontal lines and a filled header.
    Medium1,
    /// Tinted cells between white lines.
    Medium2,
    /// Black rules, grey bands.
    Medium3,
    /// A coloured grid over tinted cells.
    Medium4,
    /// Cells in the full colour.
    Dark1,
    /// Tinted cells without lines, the header in the next colour.
    Dark2,
}

/// A predefined style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preset {
    /// `styleId`.
    pub id: &'static str,
    /// Its look.
    pub family: Family,
    /// Accent colour 1–6; 0: the text colour.
    pub accent: u8,
}

const fn p(family: Family, accent: u8, id: &'static str) -> Preset {
    Preset { id, family, accent }
}

/// Every predefined style, in the order of the gallery.
pub const PRESETS: [Preset; 74] = {
    use Family::{
        Dark1, Dark2, Grid, Light1, Light2, Light3, Medium1, Medium2, Medium3, Medium4, Plain,
        Themed1, Themed2,
    };
    [
        p(Plain, 0, "{2D5ABB26-0587-4C30-8999-92F81FD0307C}"),
        p(Themed1, 1, "{3C2FFA5D-87B4-456A-9821-1D502468CF0F}"),
        p(Themed1, 2, "{284E427A-3D55-4303-BF80-6455036E1DE7}"),
        p(Themed1, 3, "{69C7853C-536D-4A76-A0AE-DD22124D55A5}"),
        p(Themed1, 4, "{775DCB02-9BB8-47FD-8907-85C794F793BA}"),
        p(Themed1, 5, "{35758FB7-9AC5-4552-8A53-C91805E547FA}"),
        p(Themed1, 6, "{08FB837D-C827-4EFA-A057-4D05807E0F7C}"),
        p(Grid, 0, "{5940675A-B579-460E-94D1-54222C63F5DA}"),
        p(Themed2, 1, "{D113A9D2-9D6B-4929-AA2D-F23B5EE8CBE7}"),
        p(Themed2, 2, "{18603FDC-E32A-4AB5-989C-0864C3EAD2B8}"),
        p(Themed2, 3, "{306799F8-075E-4A3A-A7F6-7FBC6576F1A4}"),
        p(Themed2, 4, "{E269D01E-BC32-4049-B463-5C60D7B0CCD2}"),
        p(Themed2, 5, "{327F97BB-C833-4FB7-BDE5-3F7075034690}"),
        p(Themed2, 6, "{638B1855-1B75-4FBE-930C-398BA8C253C6}"),
        p(Light1, 0, "{9D7B26C5-4107-4FEC-AEDC-1716B250A1EF}"),
        p(Light1, 1, "{3B4B98B0-60AC-42C2-AFA5-B58CD77FA1E5}"),
        p(Light1, 2, "{0E3FDE45-AF77-4B5C-9715-49D594BDF05E}"),
        p(Light1, 3, "{C083E6E3-FA7D-4D7B-A595-EF9225AFEA82}"),
        p(Light1, 4, "{D27102A9-8310-4765-A935-A1911B00CA55}"),
        p(Light1, 5, "{5FD0F851-EC5A-4D38-B0AD-8093EC10F338}"),
        p(Light1, 6, "{68D230F3-CF80-4859-8CE7-A43EE81993B5}"),
        p(Light2, 0, "{7E9639D4-E3E2-4D34-9284-5A2195B3D0D7}"),
        p(Light2, 1, "{69012ECD-51FC-41F1-AA8D-1B2483CD663E}"),
        p(Light2, 2, "{72833802-FEF1-4C79-8D5D-14CF1EAF98D9}"),
        p(Light2, 3, "{F2DE63D5-997A-4646-A377-4702673A728D}"),
        p(Light2, 4, "{17292A2E-F333-43FB-9621-5CBBE7FDCDCB}"),
        p(Light2, 5, "{5A111915-BE36-4E01-A7E5-04B1672EAD32}"),
        p(Light2, 6, "{912C8C85-51F0-491E-9774-3900AFEF0FD7}"),
        p(Light3, 0, "{616DA210-FB5B-4158-B5E0-FEB733F419BA}"),
        p(Light3, 1, "{BC89EF96-8CEA-46FF-86C4-4CE0E7609802}"),
        p(Light3, 2, "{5DA37D80-6434-44D0-A028-1B22A696006F}"),
        p(Light3, 3, "{8799B23B-EC83-4686-B30A-512413B5E67A}"),
        p(Light3, 4, "{ED083AE6-46FA-4A59-8FB0-9F97EB10719F}"),
        p(Light3, 5, "{BDBED569-4797-4DF1-A0F4-6AAB3CD982D8}"),
        p(Light3, 6, "{E8B1032C-EA38-4F05-BA0D-38AFFFC7BED3}"),
        p(Medium1, 0, "{793D81CF-94F2-401A-BA57-92F5A7B2D0C5}"),
        p(Medium1, 1, "{B301B821-A1FF-4177-AEE7-76D212191A09}"),
        p(Medium1, 2, "{9DCAF9ED-07DC-4A11-8D7F-57B35C25682E}"),
        p(Medium1, 3, "{1FECB4D8-DB02-4DC6-A0A2-4F2EBAE1DC90}"),
        p(Medium1, 4, "{1E171933-4619-4E11-9A3F-F7608DF75F80}"),
        p(Medium1, 5, "{FABFCF23-3B69-468F-B69F-88F6DE6A72F2}"),
        p(Medium1, 6, "{10A1B5D5-9B99-4C35-A422-299274C87663}"),
        p(Medium2, 0, "{073A0DAA-6AF3-43AB-8588-CEC1D06C72B9}"),
        p(Medium2, 1, MEDIUM_2_ACCENT_1),
        p(Medium2, 2, "{21E4AEA4-8DFA-4A89-87EB-49C32662AFE0}"),
        p(Medium2, 3, "{F5AB1C69-6EDB-4FF4-983F-18BD219EF322}"),
        p(Medium2, 4, "{00A15C55-8517-42AA-B614-E9B94910E393}"),
        p(Medium2, 5, "{7DF18680-E054-41AD-8BC1-D1AEF772440D}"),
        p(Medium2, 6, "{93296810-A885-4BE3-A3E7-6D5BEEA58F35}"),
        p(Medium3, 0, "{8EC20E35-A176-4012-BC5E-935CFFF8708E}"),
        p(Medium3, 1, "{6E25E649-3F16-4E02-A733-19D2CDBF48F0}"),
        p(Medium3, 2, "{85BE263C-DBD7-4A20-BB59-AAB30ACAA65A}"),
        p(Medium3, 3, "{EB344D84-9AFB-497E-A393-DC336BA19D2E}"),
        p(Medium3, 4, "{EB9631B5-78F2-41C9-869B-9F39066F8104}"),
        p(Medium3, 5, "{74C1A8A3-306A-4EB7-A6B1-4F7E0EB9C5D6}"),
        p(Medium3, 6, "{2A488322-F2BA-4B5B-9748-0D474271808F}"),
        p(Medium4, 0, "{D7AC3CCA-C797-4891-BE02-D94E43425B78}"),
        p(Medium4, 1, "{69CF1AB2-1976-4502-BF36-3FF5EA218861}"),
        p(Medium4, 2, "{8A107856-5554-42FB-B03E-39F5DBC370BA}"),
        p(Medium4, 3, "{0505E3EF-67EA-436B-97B2-0124C06EBD24}"),
        p(Medium4, 4, "{C4B1156A-380E-4F78-BDF5-A606A8083BF9}"),
        p(Medium4, 5, "{22838BEF-8BB2-4498-84A7-C5851F593DF1}"),
        p(Medium4, 6, "{16D9F66E-5EB9-4882-86FB-DCBF35E3C3E4}"),
        p(Dark1, 0, "{E8034E78-7F5D-4C2E-B375-FC64B27BC917}"),
        p(Dark1, 1, "{125E5076-3810-47DD-B79F-674D7AD40C01}"),
        p(Dark1, 2, "{37CE84F3-28C3-443E-9E96-99CF82512B78}"),
        p(Dark1, 3, "{D03447BB-5D67-496B-8E87-E561075AD55C}"),
        p(Dark1, 4, "{E929F9F4-4A8F-4326-A1B4-22849713DDAB}"),
        p(Dark1, 5, "{8FD4443E-F989-4FC4-A0C8-D5A2AF1F390B}"),
        p(Dark1, 6, "{AF606853-7671-496A-8E4F-DF71F8EC918B}"),
        p(Dark2, 0, "{5202B0CA-FC54-4496-8BCA-5EF66A818D29}"),
        p(Dark2, 1, "{0660B408-B3CF-4A94-85FC-2B1E0A45F4A2}"),
        p(Dark2, 3, "{91EBBBCC-DAD2-459C-BE2E-F6DE35CF9A28}"),
        p(Dark2, 5, "{46F890A9-2807-4EBB-B81D-B2AA78EC7F39}"),
    ]
};

/// Style of a new table when the deck names no other.
pub const MEDIUM_2_ACCENT_1: &str = "{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}";
/// Style of a table whose style was cleared.
pub const PLAIN: &str = "{2D5ABB26-0587-4C30-8999-92F81FD0307C}";

/// The predefined style with this id.
pub fn preset(id: &str) -> Option<Preset> {
    PRESETS
        .iter()
        .copied()
        .find(|p| p.id.eq_ignore_ascii_case(id))
}

impl Preset {
    /// `styleName`.
    pub fn name(self) -> String {
        let base = match self.family {
            Family::Plain => return "No Style, No Grid".into(),
            Family::Grid => return "No Style, Table Grid".into(),
            Family::Themed1 => "Themed Style 1",
            Family::Themed2 => "Themed Style 2",
            Family::Light1 => "Light Style 1",
            Family::Light2 => "Light Style 2",
            Family::Light3 => "Light Style 3",
            Family::Medium1 => "Medium Style 1",
            Family::Medium2 => "Medium Style 2",
            Family::Medium3 => "Medium Style 3",
            Family::Medium4 => "Medium Style 4",
            Family::Dark1 => "Dark Style 1",
            Family::Dark2 => "Dark Style 2",
        };
        match (self.family, self.accent) {
            (_, 0) => base.into(),
            (Family::Dark2, a) => format!("{base} - Accent {a}/Accent {}", a + 1),
            (_, a) => format!("{base} - Accent {a}"),
        }
    }

    /// Its §20.1.4.2.26 tblStyle.
    pub fn xml(self) -> String {
        let accent = format!("accent{}", self.accent);
        let c: &str = if self.accent == 0 { "dk1" } else { &accent };
        let mut parts = String::new();
        // CT_TableStyle is a sequence: background, whole table, bands, columns, rows, corners.
        for part in self.parts(c) {
            part.write(&mut parts);
        }
        format!(
            r#"<a:tblStyle styleId="{}" styleName="{}">{}{parts}</a:tblStyle>"#,
            self.id,
            self.name(),
            self.background(c)
        )
    }

    /// §20.1.4.2.25 tblBg.
    fn background(self, c: &str) -> String {
        let refs = |idx: u32, effect: u32| {
            format!(
                r#"<a:tblBg><a:fillRef idx="{idx}"><a:schemeClr val="{c}"/></a:fillRef><a:effectRef idx="{effect}"><a:schemeClr val="{c}"/></a:effectRef></a:tblBg>"#
            )
        };
        match self.family {
            Family::Themed1 => refs(2, 1),
            Family::Themed2 => refs(3, 3),
            _ => String::new(),
        }
    }

    #[allow(clippy::too_many_lines)]
    fn parts(self, c: &str) -> Vec<Part> {
        const PT: u32 = 12_700;
        let ln = |w: u32, clr: &str| line(w, "sng", clr);
        let dbl = |clr: &str| line(4 * PT, "dbl", clr);
        let tint = |clr: &str, v: u32| solid(clr, &format!(r#"<a:tint val="{v}000"/>"#));
        let shade = |clr: &str, v: u32| solid(clr, &format!(r#"<a:shade val="{v}000"/>"#));
        let alpha = |clr: &str, v: u32| solid(clr, &format!(r#"<a:alpha val="{v}000"/>"#));
        let full = |clr: &str| solid(clr, "");
        let bold = |name: &'static str, text: &str| Part::new(name).text(true, text);
        // Both bands: the first one of each pair is filled.
        let bands = |fill: String| {
            [
                Part::new("band1H").fill(&fill),
                Part::new("band2H"),
                Part::new("band1V").fill(&fill),
                Part::new("band2V"),
            ]
        };
        let whole = |text: &str| Part::new("wholeTbl").text(false, text);
        let mut out = Vec::new();
        match self.family {
            Family::Plain => out.push(whole("tx1").all(NO_LINE).fill(NO_FILL)),
            Family::Grid => out.push(whole("tx1").all(&ln(PT, "tx1")).fill(NO_FILL)),
            Family::Themed1 => {
                let (thin, line2, white) = (line_ref(1, c), line_ref(2, c), line_ref(2, "lt1"));
                out.push(whole("dk1").all(&thin).fill(NO_FILL));
                out.extend(bands(alpha(c, 40)));
                out.push(bold("lastCol", "dk1").side(LEFT, &line2));
                out.push(bold("firstCol", "dk1").side(RIGHT, &line2));
                out.push(
                    bold("lastRow", "dk1")
                        .side(TOP, &line2)
                        .side(INSIDE_V, NO_LINE)
                        .fill(NO_FILL),
                );
                out.push(
                    bold("firstRow", "lt1")
                        .side(BOTTOM, &white)
                        .side(INSIDE_V, NO_LINE)
                        .fill(&full(c)),
                );
            }
            Family::Themed2 => {
                let white = line_ref(2, "lt1");
                out.push(whole("lt1").all(NO_LINE).fill(NO_FILL));
                out.extend(bands(alpha("lt1", 20)));
                out.push(bold("lastCol", "lt1").side(LEFT, &white));
                out.push(bold("firstCol", "lt1").side(RIGHT, &white));
                out.push(bold("lastRow", "lt1").side(TOP, &white).fill(NO_FILL));
                out.push(Part::new("seCell").side(LEFT, NO_LINE));
                out.push(Part::new("swCell").side(RIGHT, NO_LINE));
                out.push(bold("firstRow", "lt1").side(BOTTOM, &white).fill(NO_FILL));
            }
            Family::Light1 => {
                let l = ln(PT, c);
                out.push(whole("tx1").side(TOP, &l).side(BOTTOM, &l).fill(NO_FILL));
                out.extend(bands(alpha(c, 20)));
                out.push(bold("lastCol", "tx1"));
                out.push(bold("firstCol", "tx1"));
                out.push(bold("lastRow", "tx1").side(TOP, &l).fill(NO_FILL));
                out.push(bold("firstRow", "tx1").side(BOTTOM, &l).fill(NO_FILL));
            }
            Family::Light2 => {
                let l = line_ref(1, c);
                out.push(whole("tx1").outline(&l).fill(NO_FILL));
                out.push(Part::new("band1H").side(TOP, &l).side(BOTTOM, &l));
                out.push(Part::new("band2H"));
                out.push(Part::new("band1V").side(LEFT, &l).side(RIGHT, &l));
                out.push(Part::new("band2V").side(LEFT, &l).side(RIGHT, &l));
                out.push(bold("lastCol", "tx1"));
                out.push(bold("firstCol", "tx1"));
                out.push(bold("lastRow", "tx1").side(TOP, &dbl(c)));
                out.push(bold("firstRow", "bg1").fill(&full(c)));
            }
            Family::Light3 => {
                out.push(whole("tx1").all(&ln(PT, c)).fill(NO_FILL));
                out.extend(bands(alpha(c, 20)));
                out.push(bold("lastCol", "tx1"));
                out.push(bold("firstCol", "tx1"));
                out.push(bold("lastRow", "tx1").side(TOP, &dbl(c)).fill(NO_FILL));
                out.push(
                    bold("firstRow", "tx1")
                        .side(BOTTOM, &ln(2 * PT, c))
                        .fill(NO_FILL),
                );
            }
            Family::Medium1 => {
                let l = ln(PT, c);
                out.push(
                    whole("dk1")
                        .outline(&l)
                        .side(INSIDE_H, &l)
                        .fill(&full("lt1")),
                );
                out.extend(bands(tint(c, 20)));
                out.push(bold("lastCol", "dk1"));
                out.push(bold("firstCol", "dk1"));
                out.push(bold("lastRow", "dk1").side(TOP, &dbl(c)).fill(&full("lt1")));
                out.push(bold("firstRow", "lt1").fill(&full(c)));
            }
            Family::Medium2 => {
                let thick = ln(3 * PT, "lt1");
                out.push(whole("dk1").all(&ln(PT, "lt1")).fill(&tint(c, 20)));
                out.extend(bands(tint(c, 40)));
                out.push(bold("lastCol", "lt1").fill(&full(c)));
                out.push(bold("firstCol", "lt1").fill(&full(c)));
                out.push(bold("lastRow", "lt1").side(TOP, &thick).fill(&full(c)));
                out.push(bold("firstRow", "lt1").side(BOTTOM, &thick).fill(&full(c)));
            }
            Family::Medium3 => {
                let rule = ln(2 * PT, "dk1");
                out.push(
                    whole("dk1")
                        .side(TOP, &rule)
                        .side(BOTTOM, &rule)
                        .fill(&full("lt1")),
                );
                out.extend(bands(tint("dk1", 20)));
                out.push(bold("lastCol", "lt1").fill(&full(c)));
                out.push(bold("firstCol", "lt1").fill(&full(c)));
                out.push(
                    bold("lastRow", "dk1")
                        .side(TOP, &dbl("dk1"))
                        .fill(&full("lt1")),
                );
                out.push(bold("firstRow", "lt1").side(BOTTOM, &rule).fill(&full(c)));
            }
            Family::Medium4 => {
                out.push(whole("dk1").all(&ln(PT, c)).fill(&tint(c, 20)));
                out.extend(bands(tint(c, 40)));
                out.push(bold("lastCol", "dk1"));
                out.push(bold("firstCol", "dk1"));
                out.push(
                    bold("lastRow", "dk1")
                        .side(TOP, &ln(2 * PT, c))
                        .fill(&tint(c, 20)),
                );
                out.push(bold("firstRow", "dk1").fill(&tint(c, 20)));
            }
            Family::Dark1 => {
                // Greys are lighter steps of the text colour, colours darker ones.
                let (body, band, column, last) = if self.accent == 0 {
                    (tint(c, 20), tint(c, 40), tint(c, 60), tint(c, 60))
                } else {
                    (full(c), shade(c, 60), shade(c, 60), shade(c, 40))
                };
                let white = ln(2 * PT, "lt1");
                out.push(whole("lt1").fill(&body));
                out.extend(bands(band));
                out.push(bold("lastCol", "lt1").side(LEFT, &white).fill(&column));
                out.push(bold("firstCol", "lt1").side(RIGHT, &white).fill(&column));
                out.push(bold("lastRow", "lt1").side(TOP, &white).fill(&last));
                out.push(Part::new("seCell").side(LEFT, NO_LINE));
                out.push(Part::new("swCell").side(RIGHT, NO_LINE));
                out.push(
                    bold("firstRow", "lt1")
                        .side(BOTTOM, &white)
                        .fill(&full("dk1")),
                );
                out.push(Part::new("neCell").side(LEFT, NO_LINE));
                out.push(Part::new("nwCell").side(RIGHT, NO_LINE));
            }
            Family::Dark2 => {
                let head = if self.accent == 0 {
                    "dk1".to_owned()
                } else {
                    format!("accent{}", self.accent + 1)
                };
                out.push(whole("dk1").fill(&tint(c, 20)));
                out.extend(bands(tint(c, 40)));
                out.push(bold("lastCol", "dk1"));
                out.push(bold("firstCol", "dk1"));
                out.push(
                    bold("lastRow", "dk1")
                        .side(TOP, &dbl("dk1"))
                        .fill(&tint(c, 20)),
                );
                out.push(bold("firstRow", "lt1").fill(&full(&head)));
            }
        }
        out
    }
}

const NO_LINE: &str = "<a:ln><a:noFill/></a:ln>";
const NO_FILL: &str = "<a:noFill/>";

const LEFT: usize = 0;
const RIGHT: usize = 1;
const TOP: usize = 2;
const BOTTOM: usize = 3;
const INSIDE_H: usize = 4;
const INSIDE_V: usize = 5;
const SIDES: [&str; 6] = ["left", "right", "top", "bottom", "insideH", "insideV"];

fn solid(clr: &str, mods: &str) -> String {
    format!(r#"<a:solidFill><a:schemeClr val="{clr}">{mods}</a:schemeClr></a:solidFill>"#)
}

fn line(w: u32, cmpd: &str, clr: &str) -> String {
    format!(r#"<a:ln w="{w}" cmpd="{cmpd}">{}</a:ln>"#, solid(clr, ""))
}

/// Line `idx` of the theme (§20.1.4.2.19 lnRef).
fn line_ref(idx: u32, clr: &str) -> String {
    format!(r#"<a:lnRef idx="{idx}"><a:schemeClr val="{clr}"/></a:lnRef>"#)
}

/// A CT_TablePartStyle being written.
struct Part {
    name: &'static str,
    text: String,
    sides: [String; 6],
    fill: String,
}

impl Part {
    fn new(name: &'static str) -> Part {
        Part {
            name,
            text: String::new(),
            sides: Default::default(),
            fill: String::new(),
        }
    }

    fn text(mut self, bold: bool, clr: &str) -> Part {
        self.text = format!(
            r#"<a:tcTxStyle{}><a:fontRef idx="minor"><a:prstClr val="black"/></a:fontRef><a:schemeClr val="{clr}"/></a:tcTxStyle>"#,
            if bold { r#" b="on""# } else { "" }
        );
        self
    }

    fn side(mut self, i: usize, ln: &str) -> Part {
        ln.clone_into(&mut self.sides[i]);
        self
    }

    fn outline(self, ln: &str) -> Part {
        self.side(LEFT, ln)
            .side(RIGHT, ln)
            .side(TOP, ln)
            .side(BOTTOM, ln)
    }

    fn all(self, ln: &str) -> Part {
        self.outline(ln).side(INSIDE_H, ln).side(INSIDE_V, ln)
    }

    fn fill(mut self, f: &str) -> Part {
        f.clone_into(&mut self.fill);
        self
    }

    fn write(&self, out: &mut String) {
        let _ = write!(out, "<a:{}>{}<a:tcStyle><a:tcBdr>", self.name, self.text);
        for (side, ln) in SIDES.iter().zip(&self.sides) {
            if !ln.is_empty() {
                let _ = write!(out, "<a:{side}>{ln}</a:{side}>");
            }
        }
        out.push_str("</a:tcBdr>");
        if !self.fill.is_empty() {
            let _ = write!(out, "<a:fill>{}</a:fill>", self.fill);
        }
        let _ = write!(out, "</a:tcStyle></a:{}>", self.name);
    }
}
