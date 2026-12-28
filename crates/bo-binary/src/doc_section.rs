//! Sections of a `.doc` ([MS-DOC] §2.8.26 PlcfSed, §2.9.243 Sed, §2.6.4 Section Properties) and
//! their headers and footers (§2.3.3 Headers, §2.8.22 Plcfhdd).

use crate::bytes::{i16_at, slice, u16_at, u32_at, u8_at};
use crate::doc::{fcl, sprms, Reader};
use crate::doc_review::{before_wall, prop_mark, Who};
use bo_model::form::{DocProtection, PROTECT_FORMS, PROTECT_TRACKED};
use bo_model::{
    Block, ColumnDef, DocGrid, DocGridType, Document, HeaderFooter, Hyphenation, LineNumberRestart,
    LineNumbering, NotePos, NoteProps, NoteRestart, NumFormat, PageNumberFormat, PageSetup,
    PageVAlign, Section, SectionBreak, TextDirection, Twips,
};

/// Stories of note separators before those of the sections.
const SEPARATORS: usize = 6;

/// §2.2.1.3 MSONFC of [MS-OSHARED] as ECMA-376 Part 1, §17.18.59 ST_NumberFormat has it.
pub(crate) fn number_format(nfc: u16) -> NumFormat {
    let name = match nfc {
        1 => return NumFormat::UpperRoman,
        2 => return NumFormat::LowerRoman,
        3 => return NumFormat::UpperLetter,
        4 => return NumFormat::LowerLetter,
        22 => return NumFormat::DecimalZero,
        23 => return NumFormat::Bullet,
        255 => return NumFormat::None,
        5 => "ordinal",
        6 => "cardinalText",
        7 => "ordinalText",
        8 => "hex",
        9 => "chicago",
        57 => "numberInDash",
        _ => return NumFormat::Decimal,
    };
    NumFormat::Other(name.to_owned())
}

/// A section without its text.
pub(crate) struct SectionLook {
    /// The character position of its end.
    pub end: u32,
    pub section: Section,
    /// Who changed it, and what it was before.
    pub change: Option<(Who, Section)>,
}

/// The sections, in order.
pub(crate) fn sections(word: &[u8], plc: &[u8]) -> Vec<SectionLook> {
    let n = plc.len().saturating_sub(4) / 16;
    (0..n)
        .map_while(|i| {
            let end = u32_at(plc, 4 * (i + 1)).ok()?;
            let at = u32_at(plc, 4 * (n + 1) + 12 * i + 2).unwrap_or(u32::MAX);
            let grpprl = sepx(word, at).unwrap_or_default();
            // sprmSPropRMark; what is before sprmSWall is from before the change.
            let mut marks = sprms(grpprl).into_iter().rev();
            let who = marks.find(|(s, _)| *s == 0xD243);
            let old = before_wall(grpprl, 0x3239).map(section);
            Some(SectionLook {
                end,
                section: section(grpprl),
                change: who.and_then(|(_, op)| prop_mark(op)).zip(old),
            })
        })
        .collect()
}

/// §2.9.244 Sepx at `at`; all bits: the section has the default properties.
fn sepx(word: &[u8], at: u32) -> Option<&[u8]> {
    if at == u32::MAX {
        return None;
    }
    let size = usize::try_from(i16_at(word, at as usize).ok()?).ok()?;
    slice(word, (at as usize).checked_add(2)?, size).ok()
}

fn restart(rnc: u8) -> Option<NoteRestart> {
    match rnc {
        1 => Some(NoteRestart::EachSect),
        2 => Some(NoteRestart::EachPage),
        _ => None,
    }
}

fn section(grpprl: &[u8]) -> Section {
    let mut s = Section {
        // §2.6.4: US Letter with margins of 1" and 1.25".
        page: PageSetup {
            width: Twips(12_240),
            height: Twips(15_840),
            margin_top: Twips(1440),
            margin_bottom: Twips(1440),
            margin_left: Twips(1800),
            margin_right: Twips(1800),
            ..PageSetup::default()
        },
        ..Section::default()
    };
    let mut even = true;
    let mut own: Vec<ColumnDef> = Vec::new();
    let mut start = None;
    let mut restarts = false;
    let (mut grid, mut line_pitch, mut char_space) = (None, Twips(0), 0);
    let mut lines = LineNumbering {
        count_by: 0,
        start: 0,
        distance: None,
        restart: LineNumberRestart::default(),
    };
    for (sprm, op) in sprms(grpprl) {
        let byte = op.first().copied().unwrap_or(0);
        let Ok(word) = u16_at(op, 0).or_else(|_| u8_at(op, 0).map(u16::from)) else {
            continue;
        };
        let size = Twips(i32::from(word));
        // Negative: exactly this much, whatever a header needs.
        let edge = Twips(i32::from(word.cast_signed()).abs());
        match sprm {
            0xB01F => s.page.width = size,
            0xB020 => s.page.height = size,
            0xB021 => s.page.margin_left = size,
            0xB022 => s.page.margin_right = size,
            0x9023 => s.page.margin_top = edge,
            0x9024 => s.page.margin_bottom = edge,
            // sprmSDzaGutter, sprmSDyaHdrTop, sprmSDyaHdrBottom
            0xB025 => s.layout.gutter = size,
            0xB017 => s.page.header = size,
            0xB018 => s.page.footer = size,
            // sprmSBkc
            0x3009 => {
                s.break_type = match byte {
                    0 => SectionBreak::Continuous,
                    1 => SectionBreak::NextColumn,
                    3 => SectionBreak::EvenPage,
                    4 => SectionBreak::OddPage,
                    _ => SectionBreak::NextPage,
                }
            }
            0x300A => s.title_page = byte != 0,
            // sprmSFProtected: 1 is not protected
            0x3006 => s.form_unprotected = byte != 0,
            // sprmSCcolumns, sprmSDxaColumns, sprmSLBetween, sprmSFEvenlySpaced
            0x500B => s.columns.count = word.min(43) + 1,
            0x900C => s.columns.space = size,
            0x3019 => s.columns.separator = byte != 0,
            0x3005 => even = byte != 0,
            // sprmSDxaColWidth, sprmSDxaColSpacing: a column and its size
            0xF203 | 0xF204 => {
                let (k, Ok(v)) = (usize::from(byte), u16_at(op, 1)) else {
                    continue;
                };
                if k > 43 {
                    continue;
                }
                if own.len() <= k {
                    let none = ColumnDef {
                        width: Twips(0),
                        space: Twips(0),
                    };
                    own.resize(k + 1, none);
                }
                let v = Twips(i32::from(v));
                if sprm == 0xF203 {
                    own[k].width = v;
                } else {
                    own[k].space = v;
                }
            }
            // sprmSNfcPgn, sprmSFPgnRestart, sprmSPgnStart97, sprmSPgnStart
            0x300E => {
                let name = number_format(u16::from(byte));
                s.layout.page_number_format = PageNumberFormat::parse(name.as_str());
            }
            0x3011 => restarts = byte != 0,
            0x501C => start = Some(u32::from(word)),
            0x7044 => start = u32_at(op, 0).ok(),
            // sprmSVjc
            0x301A => {
                s.layout.v_align = match byte {
                    1 => PageVAlign::Center,
                    2 => PageVAlign::Both,
                    3 => PageVAlign::Bottom,
                    _ => PageVAlign::Top,
                }
            }
            // sprmSNLnnMod, sprmSDxaLnn, sprmSLnnMin, sprmSLnc
            0x5015 => lines.count_by = word,
            0x9016 => lines.distance = (word > 0).then_some(size),
            0x501B => lines.start = u32::from(word),
            0x3013 => {
                lines.restart = match byte {
                    1 => LineNumberRestart::NewSection,
                    2 => LineNumberRestart::Continuous,
                    _ => LineNumberRestart::NewPage,
                }
            }
            // sprmSTextFlow
            0x5033 => s.text_direction = text_flow(word),
            // sprmSClm (§2.9.246 SClmOperand), sprmSDyaLinePitch, sprmSDxtCharSpace
            0x5032 => {
                grid = match word {
                    1 => Some(DocGridType::LinesAndChars),
                    2 => Some(DocGridType::Lines),
                    3 => Some(DocGridType::SnapToChars),
                    _ => None,
                }
            }
            0x9031 => line_pitch = size,
            0x7030 => char_space = u32_at(op, 0).unwrap_or(0).cast_signed(),
            _ => note_props(&mut s, sprm, byte, word),
        }
    }
    if !even && own.len() == usize::from(s.columns.count) {
        s.columns.cols = own;
    }
    s.page_number_start = start.filter(|_| restarts);
    s.layout.doc_grid = grid.map(|kind| DocGrid {
        kind,
        line_pitch,
        char_space,
    });
    s.line_numbers = (lines.count_by > 0).then_some(lines);
    s
}

/// How the notes of a section are numbered and where they stand.
fn note_props(s: &mut Section, sprm: u16, byte: u8, word: u16) {
    let props: &mut NoteProps = match sprm {
        0x303B | 0x303C | 0x503F | 0x5040 => &mut s.footnote_pr,
        0x303E | 0x5041 | 0x5042 => &mut s.endnote_pr,
        _ => return,
    };
    match sprm {
        // sprmSFpc
        0x303B => {
            props.pos = match byte {
                0 => Some(NotePos::SectEnd),
                2 => Some(NotePos::BeneathText),
                _ => None,
            }
        }
        // sprmSRncFtn, sprmSRncEdn
        0x303C | 0x303E => props.restart = restart(byte),
        // sprmSNFtn, sprmSNEdn
        0x503F | 0x5041 => props.start = (word > 1).then_some(u32::from(word)),
        // sprmSNfcFtnRef, sprmSNfcEdnRef
        _ => props.fmt = Some(number_format(word)),
    }
}

/// §2.9.323 TextFlow; `None`: horizontal.
pub(crate) fn text_flow(value: u16) -> Option<TextDirection> {
    match value {
        1 => Some(TextDirection::TbRl),
        3 => Some(TextDirection::BtLr),
        4 => Some(TextDirection::LrTbV),
        5 => Some(TextDirection::TbRlV),
        _ => None,
    }
}

/// The character positions of a PLC without data (§2.2.2).
pub(crate) fn positions(plc: &[u8]) -> Vec<usize> {
    (plc.chunks_exact(4))
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]) as usize)
        .collect()
}

/// The options of §17.15.1.21 compat in their order there, each with its bit of Copts (§2.7.13,
/// which begins with Copts80 §2.7.12 and Copts60 §2.7.11) and what the bit is when it holds.
const COMPAT_OPTIONS: [(&str, usize, bool); 64] = [
    ("useSingleBorderforContiguousCells", 8, true),
    ("wpJustification", 30, true),
    ("noTabHangInd", 0, true),
    ("noLeading", 19, true),
    ("spaceForUL", 20, false),
    ("noColumnBalance", 5, true),
    ("balanceSingleByteDoubleByteWidth", 15, false),
    ("noExtraLineSpacing", 27, true),
    ("doNotLeaveBackslashAlone", 12, false),
    ("ulTrailSpace", 14, false),
    ("doNotExpandShiftReturn", 13, false),
    ("spacingInWholePoints", 17, true),
    ("lineWrapLikeWord6", 25, true),
    ("printBodyTextBeforeHeader", 18, true),
    ("printColBlack", 4, true),
    ("wpSpaceWidth", 29, true),
    ("showBreaksInFrames", 10, true),
    ("subFontBySize", 24, true),
    ("suppressBottomSpacing", 28, true),
    ("suppressTopSpacing", 7, true),
    ("suppressSpacingAtTopOfPage", 16, true),
    ("suppressTopSpacingWP", 22, true),
    ("suppressSpBfAfterPgBrk", 2, true),
    ("swapBordersFacingPages", 11, true),
    ("convMailMergeEsc", 6, true),
    ("truncateFontHeightsLikeWP6", 23, true),
    ("mwSmallCaps", 21, true),
    ("usePrinterMetrics", 31, true),
    ("doNotSuppressParagraphBorders", 26, true),
    ("wrapTrailSpaces", 3, true),
    ("footnoteLayoutLikeWW8", 33, true),
    ("shapeLayoutLikeWW8", 32, true),
    ("alignTablesRowByRow", 38, true),
    ("forgetLastTabAlignment", 36, true),
    ("adjustLineHeightInTable", 35, false),
    ("autoSpaceLikeWord95", 37, true),
    ("noSpaceRaiseLower", 1, true),
    ("doNotUseHTMLParagraphAutoSpacing", 34, true),
    ("layoutRawTableWidth", 39, true),
    ("layoutTableRowsApart", 40, true),
    ("useWord97LineBreakRules", 41, true),
    ("doNotBreakWrappedTables", 42, true),
    ("doNotSnapToGridInCell", 43, true),
    ("selectFldWithFirstOrLastChar", 44, true),
    ("applyBreakingRules", 45, true),
    ("doNotWrapTextWithPunct", 46, true),
    ("doNotUseEastAsianBreakRules", 47, true),
    ("useWord2002TableStyleRules", 48, true),
    ("growAutofit", 49, true),
    ("useNormalStyleForList", 50, true),
    ("doNotUseIndentAsNumberingTabStop", 51, true),
    ("useAltKinsokuLineBreakRules", 52, true),
    ("allowSpaceOfSameStyleInTable", 53, true),
    ("doNotSuppressIndentation", 54, true),
    ("doNotAutofitConstrainedTables", 55, true),
    ("autofitToFirstFixedWidthCell", 56, true),
    ("underlineTabInNumList", 57, true),
    ("displayHangulFixedWidth", 58, true),
    ("splitPgBreakAndParaMark", 59, true),
    ("doNotVertAlignCellWithSp", 60, true),
    ("doNotBreakConstrainedForcedTable", 61, true),
    ("doNotVertAlignInTxbx", 62, true),
    ("useAnsiKerningPairs", 63, true),
    ("cachedColBalance", 64, true),
];

/// The compatibility options that hold, from Dop2000, Dop95 or DopBase, whichever is there.
fn compat_options(dop: &[u8]) -> Vec<String> {
    let copts = match dop.len() {
        540.. => &dop[508..540],
        88.. => &dop[84..88],
        10.. => &dop[8..10],
        _ => &[],
    };
    let holds = |&&(_, bit, when): &&(&str, usize, bool)| {
        (copts.get(bit / 8)).is_some_and(|b| (b >> (bit % 8) & 1 != 0) == when)
    };
    let options = COMPAT_OPTIONS.iter().filter(holds);
    options.map(|(name, ..)| (*name).to_owned()).collect()
}

/// What holds for the whole document (§2.7.2 DopBase, §2.7.8 Dop2003).
pub(crate) fn settings(dop: &[u8], doc: &mut Document) {
    let bit = |byte: usize, bit: u8| dop.get(byte).is_some_and(|b| b >> bit & 1 != 0);
    let size = |at: usize| u16_at(dop, at).ok().filter(|v| *v > 0);
    doc.compat_options = compat_options(dop);
    doc.do_not_expand_shift_return =
        (doc.compat_options.iter()).any(|o| o == "doNotExpandShiftReturn");
    // fFacingPages, fRevMarking, fMirrorMargins, dxaTab
    doc.even_and_odd_headers = bit(0, 0);
    doc.track_revisions = bit(5, 7);
    doc.pages.mirror_margins = bit(6, 5);
    doc.default_tab_stop = size(10).map(|v| Twips(v.into()));
    // fAutoHyphen, fHyphCapitals, dxaHotZ, cConsecHypLim
    if bit(5, 4) {
        doc.hyphenation = Hyphenation {
            auto: true,
            no_caps: !bit(5, 3),
            zone: size(14).map(|v| Twips(v.into())),
            consecutive_limit: size(16),
        };
    }
    // fProtEnabled, fLockRev, fLockAtn, which fTreatLockAtnAsReadOnly makes read-only.
    let edit = if bit(7, 1) {
        PROTECT_FORMS
    } else if bit(7, 6) {
        PROTECT_TRACKED
    } else if bit(6, 4) && bit(594, 0) {
        "readOnly"
    } else if bit(6, 4) {
        "comments"
    } else {
        return;
    };
    doc.protection = Some(DocProtection {
        edit: edit.to_owned(),
        enforced: true,
        attrs: password(dop),
        ..DocProtection::default()
    });
}

/// lKeyProtDoc, the key of the password, as the attributes §17.15.1.29 documentProtection has
/// for it: the hash there is made from the same key.
fn password(dop: &[u8]) -> Vec<(String, String)> {
    const SPINS: u32 = 100_000;
    let (Ok(key @ 1..), Ok(salt)) = (u32_at(dop, 78), slice(dop, 20, 16)) else {
        return Vec::new();
    };
    // The salt: dates and times of the document.
    let alg = bo_crypto::HashAlgorithm::Sha512;
    let h = bo_crypto::protection::word_legacy_hash_of_key(alg, key, salt, SPINS);
    [
        ("cryptProviderType", "rsaAES"),
        ("cryptAlgorithmClass", "hash"),
        ("cryptAlgorithmType", "typeAny"),
        ("cryptAlgorithmSid", "14"),
        ("cryptSpinCount", &SPINS.to_string()),
        ("hash", &h.hash),
        ("salt", &h.salt),
    ]
    .map(|(n, v)| (n.to_owned(), v.to_owned()))
    .into()
}

impl Reader {
    /// The headers and footers of the sections of `doc`, and what stands under a footnote that
    /// goes on on the next page (§2.3.3: the third story).
    pub(crate) fn headers(&mut self, chars: &[(u16, u32)], doc: &mut Document) {
        let at = positions(self.part(fcl::PLCF_HDD));
        let from = self.main + self.ccp.footnotes as usize;
        // The mark after the text of a story only guards it.
        let all = self.ccp.headers as usize;
        let end_of = |b: usize| b.min(all).saturating_sub(1);
        if let (Some(&a), Some(&b)) = (at.get(2), at.get(3)) {
            let end = end_of(b);
            if a < end && from + end <= chars.len() {
                let notice = self.story(chars, from + a..from + end);
                let said = |b: &Block| b.as_paragraph().is_none_or(|p| !p.plain_text().is_empty());
                doc.continuation_notice = Some(notice).filter(|n| n.iter().any(said));
            }
        }
        for (n, section) in doc.sections.iter_mut().enumerate() {
            let mut stories: [Option<Vec<Block>>; 6] = Default::default();
            for (k, story) in stories.iter_mut().enumerate() {
                let i = SEPARATORS + 6 * n + k;
                let (Some(&a), Some(&b)) = (at.get(i), at.get(i + 1)) else {
                    return;
                };
                let end = end_of(b);
                if a < end && from + end <= chars.len() {
                    *story = Some(self.story(chars, from + a..from + end));
                }
            }
            let [even_header, header, even_footer, footer, first_header, first_footer] = stories;
            section.headers = HeaderFooter {
                default: header,
                first: first_header,
                even: even_header,
            };
            section.footers = HeaderFooter {
                default: footer,
                first: first_footer,
                even: even_footer,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_and_direction_of_a_section() {
        // sprmSClm, sprmSDyaLinePitch, sprmSDxtCharSpace, sprmSTextFlow
        let s = section(&[
            0x32, 0x50, 1, 0, 0x31, 0x90, 0x83, 1, 0x30, 0x70, 0x85, 4, 0, 0, 0x33, 0x50, 3, 0,
        ]);
        let grid = DocGrid {
            kind: DocGridType::LinesAndChars,
            line_pitch: Twips(387),
            char_space: 1157,
        };
        assert_eq!(s.layout.doc_grid, Some(grid));
        assert_eq!(s.text_direction, Some(TextDirection::BtLr));
        // A line pitch alone is no grid.
        let s = section(&[0x31, 0x90, 0x68, 1]);
        assert_eq!((s.layout.doc_grid, s.text_direction), (None, None));
    }

    #[test]
    fn compatibility_options() {
        // What Word writes for a document of its own, and the list it gives that `.doc` when it
        // saves it as `.docx`.
        let mut dop = vec![0u8; 694];
        let copts = [0, 0xF0, 0x10, 0, 8, 0, 0xFC, 0xFD, 1];
        dop[508..517].copy_from_slice(&copts);
        let word = "useNormalStyleForList doNotUseIndentAsNumberingTabStop \
            useAltKinsokuLineBreakRules allowSpaceOfSameStyleInTable doNotSuppressIndentation \
            doNotAutofitConstrainedTables autofitToFirstFixedWidthCell displayHangulFixedWidth \
            splitPgBreakAndParaMark doNotVertAlignCellWithSp doNotBreakConstrainedForcedTable \
            doNotVertAlignInTxbx useAnsiKerningPairs cachedColBalance";
        assert_eq!(compat_options(&dop).join(" "), word);
        // fExpShRtn off: a line that ends in a break is not stretched.
        dop[509] = 0xD0;
        let mut doc = Document::default();
        settings(&dop, &mut doc);
        assert!(doc.do_not_expand_shift_return);
        assert_eq!(doc.compat_options[0], "doNotExpandShiftReturn");
        // Only DopBase: fNoColumnBalance.
        let options = compat_options(&[0, 0, 0, 0, 0, 0, 0, 0, 0x20, 0xF0]);
        assert_eq!(options, ["noColumnBalance"]);
        assert_eq!(compat_options(&dop[..9]), [""; 0]);
    }

    #[test]
    fn settings_of_the_whole_document() {
        let mut dop = vec![0u8; 600];
        dop[0] = 1;
        dop[5] = 0x90;
        dop[6] = 0x20;
        dop[10..12].copy_from_slice(&567u16.to_le_bytes());
        dop[14..16].copy_from_slice(&360u16.to_le_bytes());
        let mut doc = Document::default();
        settings(&dop, &mut doc);
        assert!(doc.even_and_odd_headers && doc.track_revisions && doc.pages.mirror_margins);
        assert_eq!(doc.default_tab_stop, Some(Twips(567)));
        assert!(doc.hyphenation.auto && doc.hyphenation.no_caps);
        assert_eq!(doc.hyphenation.zone, Some(Twips(360)));
        assert_eq!(doc.hyphenation.consecutive_limit, None);
        assert_eq!(doc.protection, None);

        for (at, bits, edit) in [
            (7, 0x02, "forms"),
            (7, 0x40, "trackedChanges"),
            (6, 0x10, "comments"),
        ] {
            let mut dop = vec![0u8; 600];
            dop[at] = bits;
            let mut doc = Document::default();
            settings(&dop, &mut doc);
            let p = doc.protection.take().unwrap();
            assert_eq!((&*p.edit, p.enforced), (edit, true));
            assert_eq!(p.attrs, []);
            // The key of "Example" (§17.15.1.29).
            dop[78..82].copy_from_slice(&0x64CE_ED7E_u32.to_le_bytes());
            settings(&dop, &mut doc);
            let p = doc.protection.unwrap();
            let of = |n: &str| p.attr(n).unwrap().to_owned();
            assert_eq!(of("cryptAlgorithmSid"), "14");
            let known = bo_crypto::protection::WordLegacyHash {
                algorithm: bo_crypto::HashAlgorithm::Sha512,
                hash: of("hash"),
                salt: of("salt"),
                spin_count: 100_000,
            };
            let opens = |p: &str| bo_crypto::protection::verify_word_legacy(p, &known);
            assert_eq!([opens("Example"), opens("example")], [true, false]);
        }
        settings(&[], &mut doc);
    }
}
