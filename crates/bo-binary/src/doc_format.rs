//! The formats of a character and of a paragraph of a `.doc`: the sprms of [MS-DOC] §2.6.1 and
//! §2.6.2 as the properties of the model. Only what is said is set; what is not said comes from
//! the styles, as in `w:rPr` and `w:pPr` (ECMA-376 Part 1, §17.3.1, §17.3.2).

use crate::bytes::{i16_at, i32_at, u16_at, u32_at};
use crate::doc::{ico_color, sprms};
use crate::doc_table::{brc, brc80, colorref, mixed};
use bo_model::run_fx::{EastAsianLayout, ShadingPattern};
use bo_model::{
    Alignment, Border, Borders, Color, DropCap, FloatingFrame, FrameProps, HalfPoints, Lang,
    LineSpacing, ParaProps, RunProps, TabAlign, TabLeader, TabStop, Twips, Underline, VertAlign,
};

/// Character properties being accumulated.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Chp {
    pub props: RunProps,
    pub istd: Option<u16>,
    /// Where in the Data stream the picture or the data of the character is, and which it is.
    pub place: Option<u32>,
    pub data: bool,
    /// §2.9.? CSymbolOperand: the font and the character U+0028 stands for.
    pub symbol: Option<(u16, u16)>,
}

/// §2.9.327 ToggleOperand: 0 off, 1 on, 0x80 as the style has it, 0x81 the other way.
pub(crate) fn toggle(op: u8, style: Option<bool>) -> Option<bool> {
    match op {
        0 => Some(false),
        1 => Some(true),
        0x81 => Some(!style.unwrap_or(false)),
        _ => None,
    }
}

/// §2.9.133 Kul as §17.18.99 ST_Underline.
fn underline(kul: u8) -> Underline {
    match kul {
        0 => Underline::None,
        2 => Underline::Words,
        3 => Underline::Double,
        4 => Underline::Dotted,
        6 => Underline::Thick,
        7 => Underline::Dash,
        9 => Underline::DotDash,
        10 => Underline::DotDotDash,
        11 => Underline::Wave,
        20 => Underline::DottedHeavy,
        23 => Underline::DashedHeavy,
        25 => Underline::DashDotHeavy,
        26 => Underline::DashDotDotHeavy,
        27 => Underline::WavyHeavy,
        39 => Underline::DashLong,
        43 => Underline::WavyDouble,
        55 => Underline::DashLongHeavy,
        _ => Underline::Single,
    }
}

/// §2.9.121 Ipat as §17.18.78 ST_Shd names it; `None`: it has no name there.
fn pattern_name(ipat: u16) -> Option<&'static str> {
    const FIRST: [&str; 26] = [
        "clear",
        "solid",
        "pct5",
        "pct10",
        "pct20",
        "pct25",
        "pct30",
        "pct40",
        "pct50",
        "pct60",
        "pct70",
        "pct75",
        "pct80",
        "pct90",
        "horzStripe",
        "vertStripe",
        "reverseDiagStripe",
        "diagStripe",
        "horzCross",
        "diagCross",
        "thinHorzStripe",
        "thinVertStripe",
        "thinReverseDiagStripe",
        "thinDiagStripe",
        "thinHorzCross",
        "thinDiagCross",
    ];
    Some(match ipat {
        0..=25 => FIRST[usize::from(ipat)],
        37 => "pct12",
        38 => "pct15",
        43 => "pct35",
        44 => "pct37",
        46 => "pct45",
        49 => "pct55",
        51 => "pct62",
        52 => "pct65",
        57 => "pct85",
        58 => "pct87",
        60 => "pct95",
        _ => return None,
    })
}

type Shade = (Option<Color>, Option<ShadingPattern>);

fn shade(fore: Option<Color>, back: Option<Color>, ipat: u16) -> Shade {
    match pattern_name(ipat) {
        _ if ipat == 0xFFFF => (None, None),
        Some(val) => {
            let plain = ipat == 0 && fore.is_none();
            let pattern = (!plain).then(|| ShadingPattern {
                val: val.to_owned(),
                color: fore,
                theme: None,
            });
            (back, pattern)
        }
        None => (mixed(fore, back, ipat), None),
    }
}

/// §2.9.250 SHDOperand: a count of bytes, then §2.9.249 Shd.
fn shd(op: &[u8]) -> Option<Shade> {
    let d = op.get(1..11)?;
    Some(shade(colorref(d), colorref(&d[4..]), u16_at(d, 8).ok()?))
}

/// §2.9.248 Shd80.
fn shd80(op: &[u8]) -> Option<Shade> {
    let v = u16_at(op, 0).ok().filter(|v| *v != 0xFFFF)?;
    let ico = |v: u16| ico_color(u8::try_from(v & 0x1F).unwrap_or(0));
    Some(shade(ico(v), ico(v >> 5), v >> 10))
}

/// [MS-LCID]: the tag of a language; `None` for those that are rare in documents.
fn language(lid: u16) -> Option<&'static str> {
    const TAGS: &[(u16, &str)] = &[
        (0x0401, "ar-SA"),
        (0x0402, "bg-BG"),
        (0x0403, "ca-ES"),
        (0x0404, "zh-TW"),
        (0x0405, "cs-CZ"),
        (0x0406, "da-DK"),
        (0x0407, "de-DE"),
        (0x0408, "el-GR"),
        (0x0409, "en-US"),
        (0x040A, "es-ES"),
        (0x040B, "fi-FI"),
        (0x040C, "fr-FR"),
        (0x040D, "he-IL"),
        (0x040E, "hu-HU"),
        (0x0410, "it-IT"),
        (0x0411, "ja-JP"),
        (0x0412, "ko-KR"),
        (0x0413, "nl-NL"),
        (0x0414, "nb-NO"),
        (0x0415, "pl-PL"),
        (0x0416, "pt-BR"),
        (0x0418, "ro-RO"),
        (0x0419, "ru-RU"),
        (0x041A, "hr-HR"),
        (0x041B, "sk-SK"),
        (0x041D, "sv-SE"),
        (0x041E, "th-TH"),
        (0x041F, "tr-TR"),
        (0x0421, "id-ID"),
        (0x0422, "uk-UA"),
        (0x0424, "sl-SI"),
        (0x0425, "et-EE"),
        (0x0426, "lv-LV"),
        (0x0427, "lt-LT"),
        (0x0429, "fa-IR"),
        (0x042A, "vi-VN"),
        (0x0439, "hi-IN"),
        (0x043E, "ms-MY"),
        (0x0453, "km-KH"),
        (0x0454, "lo-LA"),
        (0x0804, "zh-CN"),
        (0x0807, "de-CH"),
        (0x0809, "en-GB"),
        (0x080A, "es-MX"),
        (0x080C, "fr-BE"),
        (0x0810, "it-CH"),
        (0x0813, "nl-BE"),
        (0x0814, "nn-NO"),
        (0x0816, "pt-PT"),
        (0x0C04, "zh-HK"),
        (0x0C07, "de-AT"),
        (0x0C09, "en-AU"),
        (0x0C0A, "es-ES"),
        (0x0C0C, "fr-CA"),
        (0x1004, "zh-SG"),
        (0x1009, "en-CA"),
        (0x100C, "fr-CH"),
        (0x1409, "en-NZ"),
        (0x4009, "en-IN"),
        (0x4809, "en-SG"),
    ];
    let k = TAGS.binary_search_by_key(&lid, |t| t.0).ok()?;
    Some(TAGS[k].1)
}

/// §2.9.? UFEL: §17.3.2.10 eastAsianLayout.
fn east_asian(op: &[u8]) -> Option<EastAsianLayout> {
    let (v, id) = (u16_at(op, 1).ok()?, i32_at(op, 3).ok()?);
    let (vert, combine) = (v & 1 != 0, v & 2 != 0);
    (vert || combine).then(|| EastAsianLayout {
        id: Some(i64::from(id)),
        combine: combine.then_some(true),
        combine_brackets: match (v >> 8) & 7 {
            1 if combine => Some("round"),
            2 if combine => Some("square"),
            3 if combine => Some("angle"),
            4 if combine => Some("curly"),
            _ => None,
        }
        .map(str::to_owned),
        vert: vert.then_some(true),
        vert_compress: (vert && v & 0x1000 != 0).then_some(true),
    })
}

/// Puts the character sprms of `grpprl` into `chp`; `style`: what its styles give.
pub(crate) fn apply_chp(grpprl: &[u8], chp: &mut Chp, style: &RunProps, fonts: &[String]) {
    let p = &mut chp.props;
    for (sprm, op) in sprms(grpprl) {
        let b0 = op.first().copied().unwrap_or(0);
        let w = u16_at(op, 0).ok();
        let int = i16_at(op, 0).map(i32::from).ok();
        let font = || w.and_then(|f| fonts.get(usize::from(f)).cloned());
        match sprm {
            // sprmCFBold … sprmCFImprint, sprmCFEmboss
            0x0835 => p.bold = toggle(b0, style.bold),
            0x0836 => p.italic = toggle(b0, style.italic),
            0x0837 => p.strike = toggle(b0, style.strike),
            0x0838 => p.outline = toggle(b0, style.outline),
            0x0839 => p.shadow = toggle(b0, style.shadow),
            0x083A => p.small_caps = toggle(b0, style.small_caps),
            0x083B => p.caps = toggle(b0, style.caps),
            0x083C => p.hidden = toggle(b0, style.hidden),
            0x0854 => p.imprint = toggle(b0, style.imprint),
            0x0858 => p.emboss = toggle(b0, style.emboss),
            0x085A => p.rtl = toggle(b0, style.rtl),
            0x0875 => p.no_proof = toggle(b0, style.no_proof),
            0x0882 => p.complex = toggle(b0, style.complex),
            // sprmCFDStrike
            0x2A53 => p.double_strike = Some(b0 != 0),
            // sprmCPicLocation, sprmCFData
            0x6A03 => chp.place = u32_at(op, 0).ok(),
            0x0806 => chp.data = b0 != 0,
            // sprmCSymbol
            0x6A09 => chp.symbol = w.zip(u16_at(op, 2).ok()),
            // sprmCKul, sprmCCvUl
            0x2A3E => p.underline = Some(underline(b0)),
            0x6877 => p.underline_color = colorref(op),
            // sprmCHps, sprmCHpsPos, sprmCHpsKern, sprmCCharScale, sprmCDxaSpace
            0x4A43 => p.size = w.filter(|h| *h > 0).map(|h| HalfPoints(h.into())),
            0x4845 => p.position = int.map(|v| v.clamp(-3168, 3168)),
            0x484B => p.kern = w.map(|h| HalfPoints(h.into())),
            0x4852 => p.scale = w.map(|v| u32::from(v).clamp(1, 600)),
            0x8840 => p.spacing = int.map(Twips),
            // sprmCIss
            0x2A48 => {
                p.vert_align = Some(match b0 {
                    1 => VertAlign::Superscript,
                    2 => VertAlign::Subscript,
                    _ => VertAlign::Baseline,
                });
            }
            // sprmCRgFtc0 (ASCII), sprmCRgFtc1 (East Asia), sprmCRgFtc2 (others), sprmCFtcBi
            0x4A4F => p.font = font(),
            0x4A50 => p.font_east_asia = font(),
            0x4A51 => p.font_h_ansi = font(),
            0x4A5E => p.font_cs = font(),
            // sprmCHighlight
            0x2A0C => p.highlight = ico_color(b0),
            // sprmCIco, sprmCCv: automatic is black, as the reader of `.docx` has it
            0x2A42 => p.color = Some(ico_color(b0).unwrap_or(Color::BLACK)),
            0x6870 => p.color = Some(colorref(op).unwrap_or(Color::BLACK)),
            // sprmCShd80, sprmCShd
            0x4866 | 0xCA71 => {
                let shade = if sprm == 0xCA71 { shd(op) } else { shd80(op) };
                (p.shading, p.shading_pattern) = shade.unwrap_or_default();
            }
            // sprmCBrc80, sprmCBrc
            0x6865 => p.border = brc80(op).filter(Border::is_visible),
            0xCA72 => p.border = op.get(1..).and_then(brc).filter(Border::is_visible),
            // sprmCRgLid0(_80), sprmCRgLid1(_80), sprmCLidBi
            0x486D | 0x486E | 0x4873 | 0x4874 | 0x485F => {
                let Some(tag) = w.and_then(language) else {
                    continue;
                };
                let lang = p.lang.get_or_insert_with(Lang::default);
                *match sprm {
                    0x486D | 0x4873 => &mut lang.val,
                    0x485F => &mut lang.bidi,
                    _ => &mut lang.east_asia,
                } = Some(tag.to_owned());
            }
            // sprmCFELayout
            0xCA78 => p.east_asian = east_asian(op),
            // sprmCIstd (character style)
            0x4A30 => chp.istd = w,
            _ => {}
        }
    }
    // One font for both when there is nothing else to say (see `RunProps::font`).
    if p.font.is_some() && p.font == p.font_h_ansi {
        p.font_h_ansi = None;
    }
}

/// What the mark of a paragraph ends besides it (§2.4.3 Overview of Tables).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Mark {
    #[default]
    Paragraph,
    Cell,
    Row,
}

/// Paragraph properties being accumulated.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Pap {
    pub props: ParaProps,
    /// 1-based LFO index (0 = not in a list) and its level.
    pub ilfo: Option<u16>,
    pub ilvl: Option<u8>,
    /// Tables around the paragraph, and the mark it is there.
    pub in_table: bool,
    pub itap: u32,
    pub end: Mark,
    frame: FloatingFrame,
    /// §2.9.? DCS
    drop_cap: u16,
}

/// Puts the paragraph sprms of `grpprl` into `pap`.
pub(crate) fn apply_pap(grpprl: &[u8], pap: &mut Pap) {
    let p = &mut pap.props;
    for (sprm, op) in sprms(grpprl) {
        let b0 = op.first().copied().unwrap_or(0);
        let int = i16_at(op, 0).map_or(0, i32::from);
        let s16 = i16_at(op, 0).ok().map(|v| Twips(i32::from(v)));
        let u16v = u16_at(op, 0).ok().map(|v| Twips(i32::from(v)));
        let on = Some(b0 != 0);
        match sprm {
            // sprmPIlfo / sprmPIlvl (§2.6.2)
            0x460B => pap.ilfo = u16_at(op, 0).ok(),
            0x260A => pap.ilvl = Some(b0.min(8)),
            // sprmPFInTable, sprmPItap, sprmPDtap
            0x2416 => pap.in_table = b0 != 0,
            0x6649 => pap.itap = u32_at(op, 0).unwrap_or(0).min(1000),
            0x664A => {
                let by = i32_at(op, 0).unwrap_or(0).clamp(-1000, 1000);
                pap.itap = pap.itap.saturating_add_signed(by);
            }
            // sprmPFTtp, sprmPFInnerTableCell, sprmPFInnerTtp
            0x2417 | 0x244C if b0 != 0 => pap.end = Mark::Row,
            0x244B if b0 != 0 => pap.end = Mark::Cell,
            // sprmPJc80, sprmPJc
            0x2403 | 0x2461 => {
                p.align = Some(match b0 {
                    1 => Alignment::Center,
                    2 => Alignment::Right,
                    4 if sprm == 0x2461 => Alignment::Distribute,
                    3 | 4 | 5 | 7 | 8 | 9 => Alignment::Justify,
                    _ => Alignment::Left,
                });
            }
            // sprmPFKeep, sprmPFKeepFollow, sprmPFPageBreakBefore, sprmPFWidowControl
            0x2405 => p.keep_lines = on,
            0x2406 => p.keep_next = on,
            0x2407 => p.page_break_before = on,
            0x2431 => p.widow_control = on,
            // sprmPFNoLineNumb, sprmPFNoAutoHyph, sprmPFUsePgsuSettings
            0x240C => p.suppress_line_numbers = on,
            0x242A => p.suppress_auto_hyphens = on,
            0x2447 => p.snap_to_grid = on,
            // sprmPFAutoSpaceDE, sprmPFAutoSpaceDN, sprmPFBiDi
            0x2437 => p.auto_space_de = on,
            0x2438 => p.auto_space_dn = on,
            0x2441 => p.bidi = on,
            // sprmPFContextualSpacing, sprmPFMirrorIndents, sprmPOutLvl
            0x246D => p.contextual_spacing = on,
            0x2470 => p.mirror_indents = on,
            0x2640 => p.outline_level = Some(b0.min(9)),
            // sprmPDxaLeft80 / sprmPDxaLeft
            0x840F | 0x845E => p.indent_left = s16.or(p.indent_left),
            // sprmPDxaRight80 / sprmPDxaRight
            0x840E | 0x845D => p.indent_right = s16.or(p.indent_right),
            // sprmPDxaLeft180 / sprmPDxaLeft1
            0x8411 | 0x8460 => p.indent_first_line = s16.or(p.indent_first_line),
            // sprmPDyaBefore / sprmPDyaAfter
            0xA413 => p.space_before = u16v.or(p.space_before),
            0xA414 => p.space_after = u16v.or(p.space_after),
            // sprmPDyaLine (§2.9.150 LSPD)
            0x6412 => {
                if let (Ok(dya), Ok(mult)) = (i16_at(op, 0), i16_at(op, 2)) {
                    p.line_spacing = Some(if mult != 0 {
                        LineSpacing::Auto(u32::from(dya.unsigned_abs()))
                    } else if dya < 0 {
                        LineSpacing::Exact(Twips(-i32::from(dya)))
                    } else {
                        LineSpacing::AtLeast(Twips(i32::from(dya)))
                    });
                }
            }
            // sprmPChgTabsPapx, sprmPChgTabs
            0xC60D | 0xC615 => tabs(op, sprm == 0xC615, p.tabs.get_or_insert_with(Vec::new)),
            // sprmPShd80, sprmPShd
            0x442D | 0xC64D => {
                let shade = if sprm == 0xC64D { shd(op) } else { shd80(op) };
                (p.shading, p.shading_pattern) = shade.unwrap_or_default();
            }
            // sprmPBrcTop80 … sprmPBrcBetween80, sprmPBrcTop … sprmPBrcBetween
            0x6424..=0x6428 | 0xC64E..=0xC652 => {
                let line = if sprm < 0xC000 {
                    brc80(op)
                } else {
                    op.get(1..).and_then(brc)
                };
                let b = p.borders.get_or_insert_with(Borders::default);
                *match sprm {
                    0x6424 | 0xC64E => &mut b.top,
                    0x6425 | 0xC64F => &mut b.left,
                    0x6426 | 0xC650 => &mut b.bottom,
                    0x6427 | 0xC651 => &mut b.right,
                    _ => &mut b.inside_h,
                } = line;
            }
            // sprmPDcs, sprmPWr, sprmPPc and the place and size of the frame
            0x442C => pap.drop_cap = u16_at(op, 0).unwrap_or(0),
            0x2423 => pap.frame.wrap = wrap(b0).map(str::to_owned),
            0x261B => {
                let of = |k: u8, names: [&str; 3]| {
                    let n = usize::from(b0 >> k & 3);
                    names.get(n).map(|s| (*s).to_owned())
                };
                pap.frame.v_anchor = of(4, ["margin", "page", "text"]);
                pap.frame.h_anchor = of(6, ["text", "margin", "page"]);
            }
            0x8418 => {
                (pap.frame.x, pap.frame.x_align) =
                    place(int, ["center", "right", "inside", "outside", ""]);
            }
            0x8419 => {
                (pap.frame.y, pap.frame.y_align) =
                    place(int, ["top", "center", "bottom", "inside", "outside"]);
            }
            0x841A => pap.frame.width = u16v.filter(|v| v.0 > 0),
            // §2.9.? WHeightAbs: the highest bit is for "at least"
            0x442B => {
                let v = u16_at(op, 0).unwrap_or(0);
                let high = i32::from(v & 0x7FFF);
                pap.frame.height = (high > 0).then_some(Twips(high));
                let rule = if v & 0x8000 != 0 { "atLeast" } else { "exact" };
                pap.frame.height_rule = (high > 0).then(|| rule.to_owned());
            }
            0x842E => pap.frame.v_space = u16v.filter(|v| v.0 > 0),
            0x842F => pap.frame.h_space = u16v.filter(|v| v.0 > 0),
            _ => {}
        }
    }
    frame(pap);
}

/// §17.18.104 ST_Wrap; automatic is not said.
fn wrap(v: u8) -> Option<&'static str> {
    ["auto", "notBeside", "around", "none", "tight", "through"]
        .get(usize::from(v))
        .copied()
        .filter(|w| *w != "auto")
}

/// sprmPDxaAbs, sprmPDyaAbs: a distance (one more than it is), or a place by its name.
fn place(v: i32, names: [&str; 5]) -> (Option<Twips>, Option<String>) {
    let named = |k: usize| (None, Some(names[k].to_owned()));
    match v {
        0 => (None, None),
        -4 => named(0),
        -8 => named(1),
        -12 => named(2),
        -16 => named(3),
        -20 if !names[4].is_empty() => named(4),
        _ => (Some(Twips(v - 1)), None),
    }
}

/// §17.3.1.11 framePr: a drop cap, or a frame when it has a place or a size.
fn frame(pap: &mut Pap) {
    let f = &pap.frame;
    let kind = match pap.drop_cap & 7 {
        1 => Some(DropCap::Drop),
        2 => Some(DropCap::Margin),
        _ => None,
    };
    if let Some(drop_cap) = kind {
        pap.props.frame = Some(FrameProps {
            drop_cap,
            lines: u8::try_from(pap.drop_cap >> 3 & 31)
                .unwrap_or(1)
                .clamp(1, 10),
            h_space: f.h_space.unwrap_or(Twips(0)),
            text_anchor: drop_cap == DropCap::Margin && f.h_anchor.as_deref() == Some("text"),
        });
    } else if f.x.is_some()
        || f.y.is_some()
        || f.x_align.is_some()
        || f.y_align.is_some()
        || f.width.is_some()
        || f.height.is_some()
        || matches!(f.wrap.as_deref(), Some("around" | "tight" | "through"))
    {
        pap.props.floating_frame = Some(Box::new(f.clone()));
    }
}

/// §2.9.? PChgTabsPapxOperand and PChgTabsOperand (`close`: with how near a stop has to be):
/// the stops that go, then those that come with their §2.9.? TBD.
fn tabs(op: &[u8], close: bool, out: &mut Vec<TabStop>) {
    let count = |at: usize| usize::from(op.get(at).copied().unwrap_or(0)).min(64);
    let pos = |at: usize| i16_at(op, at).ok().map(|v| Twips(i32::from(v)));
    let mut set = |stop: TabStop| {
        out.retain(|t| t.pos != stop.pos);
        out.push(stop);
    };
    let gone = count(1);
    for k in 0..gone {
        if let Some(pos) = pos(2 + 2 * k) {
            set(TabStop {
                pos,
                align: TabAlign::Clear,
                leader: TabLeader::None,
            });
        }
    }
    let at = 2 + gone * if close { 4 } else { 2 };
    let come = count(at);
    for k in 0..come {
        let look = op.get(at + 1 + 2 * come + k).copied();
        let (Some(pos), Some(look)) = (pos(at + 1 + 2 * k), look) else {
            break;
        };
        set(TabStop {
            pos,
            align: match look & 7 {
                1 => TabAlign::Center,
                2 => TabAlign::Right,
                3 => TabAlign::Decimal,
                4 => TabAlign::Bar,
                _ => TabAlign::Left,
            },
            leader: match look >> 3 & 7 {
                1 | 5 => TabLeader::Dot,
                2 => TabLeader::Hyphen,
                3 | 4 => TabLeader::Underscore,
                _ => TabLeader::None,
            },
        });
    }
    out.sort_by_key(|t| t.pos);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chp(g: &[u8]) -> RunProps {
        let mut chp = Chp::default();
        let style = RunProps {
            bold: Some(true),
            ..RunProps::default()
        };
        apply_chp(g, &mut chp, &style, &["Arial".into(), "Symbol".into()]);
        chp.props
    }

    fn pap(g: &[u8]) -> ParaProps {
        let mut pap = Pap::default();
        apply_pap(g, &mut pap);
        pap.props
    }

    #[test]
    fn toggles() {
        assert_eq!(toggle(0x81, Some(true)), Some(false));
        assert_eq!(toggle(0x81, None), Some(true));
        assert_eq!(toggle(0x80, Some(true)), None, "as the style has it");
        assert_eq!(chp(&[0x35, 0x08, 0x81]).bold, Some(false));
    }

    #[test]
    fn characters() {
        let p = chp(&[
            0x3E, 0x2A, 43, // double wavy underline
            0x77, 0x68, 255, 0, 0, 0, // in red
            0x48, 0x2A, 1, // superscript
            0x3A, 0x08, 1, // small capitals
            0x40, 0x88, 0xEC, 0xFF, // 1 pt closer
            0x45, 0x48, 6, 0, // 3 pt higher
            0x52, 0x48, 150, 0, // 150 %
            0x0C, 0x2A, 7, // yellow
            0x73, 0x48, 0x2A, 0x04, // Vietnamese
            0x4F, 0x4A, 0, 0, 0x51, 0x4A, 0, 0, // Arial
            0x71, 0xCA, 10, 0, 0, 255, 0, 255, 255, 255, 0, 37, 0, // 12.5 % blue on white
            0x72, 0xCA, 8, 0, 0, 0, 0xFF, 4, 1, 0, 0, // a box
        ]);
        assert_eq!(p.underline, Some(Underline::WavyDouble));
        assert_eq!(p.underline_color, Some(Color { r: 255, g: 0, b: 0 }));
        assert_eq!(p.vert_align, Some(VertAlign::Superscript));
        assert_eq!((p.small_caps, p.caps, p.bold), (Some(true), None, None));
        assert_eq!((p.spacing, p.position), (Some(Twips(-20)), Some(6)));
        assert_eq!(p.scale, Some(150));
        assert_eq!(p.highlight, Color::from_highlight("yellow"));
        assert_eq!(p.lang, Some(Lang::latin("vi-VN")));
        assert_eq!((p.font.as_deref(), p.font_h_ansi), (Some("Arial"), None));
        let pattern = p.shading_pattern.unwrap();
        assert_eq!(pattern.val, "pct12");
        assert_eq!(pattern.color, Some(Color { r: 0, g: 0, b: 255 }));
        assert_eq!(p.border, Some(Border::single(4)));
    }

    #[test]
    fn paragraphs() {
        let p = pap(&[
            0x05, 0x24, 1, 0x06, 0x24, 1, 0x31, 0x24, 0, // kept together, no widow control
            0x40, 0x26, 2, // level 3 of the outline
            0x61, 0x24, 4, // distributed
            0x4E, 0xC6, 8, 255, 0, 0, 0, 12, 3, 1, 0, // a red double line above
            // The stop at 720 goes, one at 5000 with dots comes.
            0x0D, 0xC6, 8, 1, 0xD0, 2, 1, 0x88, 0x13, 0x0A, 0,
        ]);
        assert_eq!((p.keep_lines, p.keep_next), (Some(true), Some(true)));
        assert_eq!((p.widow_control, p.outline_level), (Some(false), Some(2)));
        assert_eq!(p.align, Some(Alignment::Distribute));
        let top = p.borders.unwrap().top.unwrap();
        assert_eq!((top.style.as_str(), top.size, top.space), ("double", 12, 1));
        let stop = |pos, align, leader| TabStop {
            pos: Twips(pos),
            align,
            leader,
        };
        assert_eq!(
            p.tabs.unwrap(),
            [
                stop(720, TabAlign::Clear, TabLeader::None),
                stop(5000, TabAlign::Right, TabLeader::Dot)
            ]
        );
    }

    #[test]
    fn frames() {
        let cap = pap(&[0x2C, 0x44, 1 | 3 << 3, 0, 0x23, 0x24, 2]);
        let cap = cap.frame.unwrap();
        assert_eq!((cap.drop_cap, cap.lines), (DropCap::Drop, 3));
        // 3000 wide, in the middle of the page, 1000 below the top of the margins
        let f = pap(&[
            0x1A, 0x84, 0xB8, 0x0B, 0x1B, 0x26, 0x80, 0x18, 0x84, 0xFC, 0xFF, 0x19, 0x84, 0xE9, 3,
        ]);
        let f = f.floating_frame.unwrap();
        assert_eq!((f.width, f.y), (Some(Twips(3000)), Some(Twips(1000))));
        assert_eq!(f.x_align.as_deref(), Some("center"));
        assert_eq!(f.h_anchor.as_deref(), Some("page"));
        assert_eq!(f.v_anchor.as_deref(), Some("margin"));
        assert_eq!(pap(&[0x05, 0x24, 1]).floating_frame, None);
    }
}
