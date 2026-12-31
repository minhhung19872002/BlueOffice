use std::collections::HashMap;
use std::sync::Arc;
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

/// Index of a face inside a [`FontManager`].
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct FaceId(pub u32);

/// Metadata and metrics of a loaded face (metrics in font units).
#[derive(Debug, Clone)]
pub struct FaceInfo {
    /// Family name from the `name` table.
    pub family: String,
    /// Bold face (bold flag or weight of at least 600).
    pub bold: bool,
    /// Italic or oblique face.
    pub italic: bool,
    /// Font units per em.
    pub units_per_em: u16,
    /// `OS/2.xAvgCharWidth`: mean width of the characters (0 without an `OS/2` table).
    pub avg_width: u16,
    /// `OS/2.ySuperscriptYOffset` and `ySubscriptYOffset`: how far raised and lowered letters
    /// stand from the baseline (0 without an `OS/2` table).
    pub script_offsets: (u16, u16),
    /// Ascender (positive, above the baseline).
    pub ascender: i16,
    /// Descender (negative, below the baseline).
    pub descender: i16,
    /// Extra gap between lines.
    pub line_gap: i16,
    /// Underline position relative to the baseline.
    pub underline_position: i16,
    /// Underline thickness.
    pub underline_thickness: i16,
    /// Strikeout position relative to the baseline.
    pub strikeout_position: i16,
    /// `OS/2` weight class (400 regular, 700 bold, 900 black).
    pub weight: u16,
    /// `OS/2` width class (5 normal, 3 condensed).
    pub width: u16,
    /// Sans-serif design: `OS/2` PANOSE serif style 11–15 (OpenType `OS/2.panose`,
    /// bSerifStyle normal / obtuse / perpendicular sans, flared, rounded).
    pub sans: bool,
    /// `OS/2.usWinAscent` (0 without an `OS/2` table): the line extent above the
    /// baseline GDI-based layout uses (a desktop presentation app's text lines).
    pub win_ascent: u16,
    /// `OS/2.usWinDescent` (positive, below the baseline; 0 without an `OS/2` table).
    pub win_descent: u16,
    /// `OS/2.fsSelection` bit 7 USE_TYPO_METRICS: the font asks for its typographic
    /// metrics (`ascender` / `descender` above) rather than the Windows ones.
    pub use_typo_metrics: bool,
    /// GDI's external leading in font units: the part of `hhea.lineGap` that the Windows
    /// metrics (`usWinAscent + usWinDescent`) do not already cover — see [`FaceInfo::line_metrics`].
    pub external_leading: i16,
    /// A Chinese / Japanese / Korean font: `OS/2.ulCodePageRange1` bits 17–21 (JIS,
    /// simplified and traditional Chinese, Korean Wansung / Johab).
    pub east_asian: bool,
    /// Latin text kerns by the older `kern` table only, not by `GPOS` (OpenType `kern`
    /// feature).
    pub kern_table_only: bool,
}

/// Faces bundled as metric-compatible stand-ins whose own vertical metrics differ from
/// the family they replace: (stand-in family, ascent, descent) in em of the replaced
/// family's text lines, measured black-box in the reference word processor
/// (docs/ui/REPORT.md, Fidelity round 1): Caladea stands in for Cambria, whose single
/// lines are 1.1724 em high with the baseline 0.9502 em below the line top.
const STAND_IN_LINES: &[(&str, f32, f32)] = &[("Caladea", 0.9502, 0.2222)];

/// Requested families that are often drawn with an unrelated face (symbol fonts and
/// Courier New have no bundled substitute): (lower-case family, ascent, descent) in em,
/// the text line those fonts give in the reference word processor (measured black-box,
/// docs/ui/REPORT.md "Dàn trang vòng 2": with 11 pt Calibri, a Symbol run raises the
/// line top by 0.59 pt, a Courier New run lowers its bottom by 0.35 pt, Wingdings
/// changes nothing; a 20 pt Courier New run has its top 16.7 pt above the baseline).
const SUBSTITUTED_LINES: &[(&str, f32, f32)] = &[
    ("symbol", 1.0054, 0.2197),
    ("wingdings", 0.8989, 0.2109),
    ("courier new", 0.8325, 0.3003),
];

impl FaceInfo {
    /// Line extents a desktop word processor lays text lines out with, in font units:
    /// (ascent, descent, external leading). These are GDI's `TEXTMETRIC` values —
    /// `tmAscent = OS/2.usWinAscent`, `tmDescent = OS/2.usWinDescent`,
    /// `tmExternalLeading = max(0, hhea.lineGap − ((usWinAscent + usWinDescent) −
    /// (hhea.ascender − hhea.descender)))` (OpenType `OS/2` and `hhea` tables) — which
    /// the reference application uses whatever `USE_TYPO_METRICS` says. A face without
    /// Windows metrics keeps its ascender / descender / line gap.
    #[must_use]
    pub fn line_metrics(&self) -> (f32, f32, f32) {
        let upem = f32::from(self.units_per_em);
        if let Some(&(_, a, d)) = STAND_IN_LINES.iter().find(|(f, ..)| *f == self.family) {
            return (a * upem, d * upem, 0.0);
        }
        if self.win_ascent == 0 && self.win_descent == 0 {
            return (
                f32::from(self.ascender),
                -f32::from(self.descender),
                f32::from(self.line_gap.max(0)),
            );
        }
        let (a, d) = (f32::from(self.win_ascent), f32::from(self.win_descent));
        if self.east_asian {
            // East Asian fonts take 1.3 × their Windows extent, the extra split evenly above
            // and below (measured black-box in the reference word processor, single lines
            // with a SimSun / MS Gothic / Microsoft YaHei / Malgun Gothic run: 1.2975 em for
            // SimSun at 12 and 20 pt, baseline 0.96 pt lower than a Times line — docs/ui/
            // REPORT.md "Dàn trang vòng 13").
            // No external leading (SimSun's hhea lineGap of 0.14 em is not added: 15.6 pt
            // at 12 pt, like MS Gothic without one).
            let extra = 0.15 * (a + d);
            return (a + extra, d + extra, 0.0);
        }
        (a, d, f32::from(self.external_leading))
    }
}

/// A big-endian `u16` of the face's `OS/2` table at byte `at` (0 when absent).
fn os2_u16(face: &ttf_parser::Face<'_>, at: usize) -> u16 {
    face.raw_face()
        .table(ttf_parser::Tag::from_bytes(b"OS/2"))
        .and_then(|t| t.get(at..at + 2))
        .map_or(0, |b| u16::from_be_bytes([b[0], b[1]]))
}

struct Face {
    data: Arc<Vec<u8>>,
    index: u32,
    info: FaceInfo,
    /// Printable ASCII characters the face has a glyph for (bit per code point): ASCII text
    /// it covers is itemized without parsing the face again.
    ascii: [u64; 2],
    /// A font of signs: its characters are in the private use range from U+F020 on (OpenType
    /// `cmap` platform 3, encoding 0).
    signs: bool,
    /// Loaded for the glyphs of other fonts' text only: used after every other face.
    extra: bool,
}

/// The `cmap` table of a font of signs (OpenType `cmap`: platform 3, encoding 0).
fn signs_table<'a>(face: &ttf_parser::Face<'a>) -> Option<ttf_parser::cmap::Subtable<'a>> {
    let tables = face.tables().cmap?.subtables.into_iter();
    let mut signs =
        tables.filter(|t| t.platform_id == ttf_parser::PlatformId::Windows && t.encoding_id == 0);
    signs.next()
}

/// Bits of the printable ASCII characters `face` maps to a glyph.
fn ascii_coverage(face: &ttf_parser::Face<'_>) -> [u64; 2] {
    let mut bits = [0_u64; 2];
    for b in 0x20_u8..0x7f {
        if face.glyph_index(char::from(b)).is_some() {
            bits[usize::from(b >> 6)] |= 1 << (b & 63);
        }
    }
    bits
}

/// Shape cache key: face, kerning, OpenType features (tag, value), text.
type ShapeKey = (FaceId, bool, Vec<([u8; 4], u32)>, String);

/// Longest text whose shaping result is cached: a run without break opportunities
/// (hostile files: megabytes in one text box) is cut and measured in many different
/// pieces, each shaped once, which must not be kept at 20 bytes per glyph.
const SHAPE_CACHE_MAX_TEXT: usize = 16 << 10;
/// Bytes of keys and glyphs the shaping cache holds before it starts over.
const SHAPE_CACHE_BYTES: usize = 64 << 20;

/// A shaped glyph in font units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapedGlyph {
    /// Glyph index in the face.
    pub glyph_id: u16,
    /// Byte offset of the cluster in the shaped text.
    pub cluster: u32,
    /// Horizontal advance.
    pub x_advance: i32,
    /// Horizontal offset from the pen position.
    pub x_offset: i32,
    /// Vertical offset from the pen position.
    pub y_offset: i32,
}

/// Metric-compatible substitutes (product brief §2). Keys are lower-case.
const FALLBACKS: &[(&str, &[&str])] = &[
    // Equations (OMML default math font): a font with an OpenType MATH table.
    ("cambria math", &["stix two math"]),
    ("times new roman", &["liberation serif", "tinos"]),
    ("times", &["liberation serif", "tinos"]),
    ("arial", &["liberation sans", "arimo"]),
    ("helvetica", &["liberation sans", "arimo"]),
    ("calibri", &["carlito"]),
    ("calibri light", &["carlito"]),
    // Common presentation theme fonts without a metric-compatible substitute:
    // nearest bundled sans / serif design.
    ("aptos", &["carlito"]),
    ("aptos display", &["carlito"]),
    ("aptos narrow", &["carlito"]),
    ("segoe ui", &["carlito", "liberation sans"]),
    ("verdana", &["liberation sans", "arimo"]),
    ("tahoma", &["liberation sans", "arimo"]),
    ("georgia", &["liberation serif", "tinos"]),
    ("cambria", &["caladea"]),
    ("courier new", &["liberation mono", "cousine"]),
    // East Asian families a document names but the system may not have (MS Mincho ships
    // with the reference's own fonts, not with Windows): an installed CJK face, Mincho /
    // serif designs first (layout round 15, r14-12).
    ("ms mincho", CJK_SERIF),
    ("ms pmincho", CJK_SERIF),
    ("ｍｓ 明朝", CJK_SERIF),
    ("ｍｓ ｐ明朝", CJK_SERIF),
    ("yu mincho", CJK_SERIF),
    ("游明朝", CJK_SERIF),
    ("simsun", CJK_SERIF),
    ("宋体", CJK_SERIF),
    ("ms gothic", CJK_SANS),
    ("ms pgothic", CJK_SANS),
    ("ｍｓ ゴシック", CJK_SANS),
    ("yu gothic", CJK_SANS),
    ("游ゴシック", CJK_SANS),
    ("游ゴシック light", CJK_SANS),
    ("meiryo", CJK_SANS),
    ("microsoft yahei", CJK_SANS),
    ("微软雅黑", CJK_SANS),
];

/// Mean width of the text of a family beside that of Carlito, which stands in for it:
/// (family, regular and italic, bold). One factor per style, measured on the lines the
/// reference word processor sets (layout round 19: 24 lines each of Vietnamese and English;
/// single lines differ from it by up to 1.7 %).
const STAND_IN_WIDTHS: &[(&str, f32, f32)] = &[
    ("aptos", 1.043, 1.072),
    ("aptos display", 0.970, 0.997),
    ("aptos narrow", 0.957, 0.968),
];

/// Installed East Asian serif (Mincho / Song) faces, then sans ones.
const CJK_SERIF: &[&str] = &[
    "ms mincho",
    "yu mincho",
    "simsun",
    "nsimsun",
    "ms gothic",
    "yu gothic",
    "microsoft yahei",
    "malgun gothic",
];

/// Installed East Asian sans (Gothic / Hei) faces, then serif ones.
const CJK_SANS: &[&str] = &[
    "ms gothic",
    "yu gothic",
    "meiryo",
    "microsoft yahei",
    "malgun gothic",
    "ms mincho",
    "yu mincho",
    "simsun",
];

/// Installed families searched for a character no loaded face has: emoji first for emoji,
/// then symbols, East Asian and the remaining scripts of the usual system fonts.
#[cfg(not(target_arch = "wasm32"))]
const GLYPH_FAMILIES: &[&str] = &[
    "segoe ui symbol",
    "yu gothic",
    "ms gothic",
    "microsoft yahei",
    "simsun",
    "malgun gothic",
    "microsoft jhenghei",
    "segoe ui",
    "segoe ui historic",
    "nirmala ui",
    "leelawadee ui",
    "ebrima",
    "apple symbols",
    "arial unicode ms",
    "noto sans symbols",
    "noto sans symbols 2",
    "noto sans cjk jp",
    "dejavu sans",
];
#[cfg(not(target_arch = "wasm32"))]
const EMOJI_FAMILIES: &[&str] = &["segoe ui emoji", "segoe ui symbol", "noto emoji"];

/// Characters looked up in every installed font (each such search reads all their `cmap`s);
/// a document full of characters nothing draws must not stall the layout.
#[cfg(not(target_arch = "wasm32"))]
const MAX_FULL_SEARCHES: u32 = 16;

/// Family used when nothing else matches.
const LAST_RESORT: &[&str] = &["tinos", "liberation serif", "carlito", "liberation sans"];

/// Owns fonts and a shaping cache.
#[derive(Default)]
pub struct FontManager {
    faces: Vec<Face>,
    by_family: HashMap<String, Vec<FaceId>>,
    shape_cache: HashMap<ShapeKey, Arc<[ShapedGlyph]>>,
    /// Bytes held by `shape_cache` (keys and glyphs), bounded by [`SHAPE_CACHE_BYTES`].
    shape_cache_bytes: usize,
    /// Shaping results are not cached (see [`FontManager::set_shape_caching`]).
    no_shape_cache: bool,
    /// [`FontManager::shape`] and [`FontManager::measure`] leave pair kerning out.
    no_kerning: bool,
    resolve_cache: HashMap<(String, bool, bool), Option<FaceId>>,
    /// Installed OS fonts, loaded per family on first use (native hosts that opt in).
    #[cfg(not(target_arch = "wasm32"))]
    system: Option<crate::SystemFontIndex>,
    /// Lower-case families whose system files were already read.
    #[cfg(not(target_arch = "wasm32"))]
    system_loaded: std::collections::HashSet<String>,
    /// System files read for a family, with their faces (a file can hold two families).
    #[cfg(not(target_arch = "wasm32"))]
    system_files: HashMap<std::path::PathBuf, Vec<FaceId>>,
    /// (character, bold, italic) → the face that draws it when the text's own cannot.
    glyph_cache: HashMap<(char, bool, bool), Option<FaceId>>,
    /// Searches of every installed font done ([`MAX_FULL_SEARCHES`]).
    #[cfg(not(target_arch = "wasm32"))]
    full_searches: u32,
    /// Advances in whole pixels by face and pixels per em.
    pub(crate) pixels: HashMap<(FaceId, u16), crate::pixel::PixelFace>,
}

impl FontManager {
    /// Create an empty manager.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of faces.
    pub fn len(&self) -> usize {
        self.faces.len()
    }

    /// True when no fonts are loaded.
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    /// Register a font file (TTF/OTF, or every face of a TTC). Returns the new face ids.
    pub fn add_font(&mut self, data: Vec<u8>) -> Vec<FaceId> {
        let data = Arc::new(data);
        let count = ttf_parser::fonts_in_collection(&data).unwrap_or(1);
        let mut ids = Vec::new();
        for index in 0..count {
            let Ok(face) = ttf_parser::Face::parse(&data, index) else {
                continue;
            };
            let Some(family) = family_name(&face) else {
                continue;
            };
            let underline = face.underline_metrics();
            let strike = face.strikeout_metrics();
            let info = FaceInfo {
                bold: face.is_bold() || face.weight().to_number() >= 600,
                italic: face.is_italic() || face.is_oblique(),
                units_per_em: face.units_per_em(),
                avg_width: os2_u16(&face, 2),
                script_offsets: (os2_u16(&face, 24), os2_u16(&face, 16)),
                ascender: face.ascender(),
                descender: face.descender(),
                line_gap: face.line_gap(),
                underline_position: underline
                    .map_or(-(face.units_per_em() as i16) / 10, |m| m.position),
                underline_thickness: underline
                    .map_or((face.units_per_em() / 20) as i16, |m| m.thickness),
                strikeout_position: strike.map_or((face.units_per_em() / 4) as i16, |m| m.position),
                weight: face.weight().to_number(),
                width: face.width().to_number(),
                sans: face
                    .raw_face()
                    .table(ttf_parser::Tag::from_bytes(b"OS/2"))
                    .and_then(|t| t.get(33))
                    .is_some_and(|s| (11..=15).contains(s)),
                win_ascent: os2_u16(&face, 74),
                win_descent: os2_u16(&face, 76),
                use_typo_metrics: os2_u16(&face, 62) & 0x80 != 0,
                external_leading: {
                    let h = face.tables().hhea;
                    let win = i32::from(os2_u16(&face, 74)) + i32::from(os2_u16(&face, 76));
                    let mac = i32::from(h.ascender) - i32::from(h.descender);
                    i16::try_from((i32::from(h.line_gap) - (win - mac)).max(0)).unwrap_or(0)
                },
                // ulCodePageRange1 (OS/2 version 1+, offset 78): bits 17–21 are bits 1–5 of
                // its high word.
                east_asian: os2_u16(&face, 0) >= 1 && os2_u16(&face, 78) & 0b11_1110 != 0,
                kern_table_only: face.tables().kern.is_some() && !kerns_latin(&face),
                family,
            };
            let id = FaceId(self.faces.len() as u32);
            // Typographic family (id 16) and legacy family (id 1): "Arial Narrow" is
            // found by that name and also groups under "Arial".
            for name in family_names(face.names()) {
                let ids = self.by_family.entry(name.to_lowercase()).or_default();
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            let ascii = ascii_coverage(&face);
            self.faces.push(Face {
                data: data.clone(),
                index,
                info,
                ascii,
                signs: signs_table(&face).is_some(),
                extra: false,
            });
            ids.push(id);
        }
        self.resolve_cache.clear();
        self.glyph_cache.clear();
        ids
    }

    /// Drop the cached shaping results (the faces stay loaded). Hosts call it when a
    /// document closes so that runs of documents no longer open are not kept
    /// (CORE-PERF-001: memory returns to a plateau after opening many documents).
    pub fn clear_caches(&mut self) {
        self.shape_cache = HashMap::new();
        self.shape_cache_bytes = 0;
    }

    /// Turn the shaping cache on (default) or off for the next calls. Text shaped once
    /// and never again (the chunks of a huge unbroken run) is shaped with the cache off
    /// so that its glyphs (20 bytes per character) are not kept.
    pub fn set_shape_caching(&mut self, on: bool) {
        self.no_shape_cache = !on;
    }

    /// Whether [`FontManager::shape`] and [`FontManager::measure`] apply pair kerning (default).
    /// Off for spreadsheets, whose text is set on plain advances.
    pub fn set_kerning(&mut self, on: bool) {
        self.no_kerning = !on;
    }

    /// See [`FontManager::set_kerning`].
    pub fn kerning(&self) -> bool {
        !self.no_kerning
    }

    /// Number of cached shaping results (memory diagnostics).
    pub fn cached_shapes(&self) -> usize {
        self.shape_cache.len()
    }

    /// Bytes held by the cached shaping results, keys included (memory diagnostics).
    pub fn cached_shape_bytes(&self) -> usize {
        self.shape_cache_bytes
    }

    /// Load every `.ttf`/`.otf`/`.ttc` in a directory (native targets only).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn add_fonts_from_dir(&mut self, dir: &std::path::Path) -> usize {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return 0;
        };
        let mut n = 0;
        for entry in rd.flatten() {
            let p = entry.path();
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if matches!(ext.as_str(), "ttf" | "otf" | "ttc") {
                if let Ok(bytes) = std::fs::read(&p) {
                    n += self.add_font(bytes).len();
                }
            }
        }
        n
    }

    /// Uses the installed fonts of `index` for families that are not loaded:
    /// a document asking for one loads its files then (ids after the bundled fonts).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_system_fonts(&mut self, index: crate::SystemFontIndex) {
        self.system = Some(index);
        self.system_loaded.clear();
        self.resolve_cache.clear();
        self.glyph_cache.clear();
        self.full_searches = 0;
    }

    /// Installed families available through [`FontManager::set_system_fonts`] (sorted).
    pub fn system_families(&self) -> Vec<String> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(idx) = &self.system {
            return idx.families();
        }
        Vec::new()
    }

    /// Loads the system files of `family` once; true when the family is now loaded.
    #[cfg(not(target_arch = "wasm32"))]
    fn load_system_family(&mut self, family: &str) -> bool {
        let Some(idx) = self.system.clone() else {
            return false;
        };
        if !idx.contains(family) || !self.system_loaded.insert(family.to_owned()) {
            return false;
        }
        for path in idx.files_of(family) {
            if self.system_files.contains_key(path) {
                continue;
            }
            if let Ok(bytes) = std::fs::read(path) {
                let ids = self.add_font(bytes);
                self.system_files.insert(path.clone(), ids);
            }
        }
        self.by_family.contains_key(family)
    }

    /// Whether the faces known as `family` all came with system files read for another
    /// one: "Calibri Light" also belongs to the typographic family "Calibri" (OpenType
    /// `name` ids 1 and 16), whose regular face is then still to be read.
    #[cfg(not(target_arch = "wasm32"))]
    fn partly_loaded(&self, family: &str) -> bool {
        !self.system_loaded.contains(family)
            && self.by_family.get(family).is_some_and(|faces| {
                faces
                    .iter()
                    .all(|f| self.system_files.values().any(|ids| ids.contains(f)))
            })
    }

    #[cfg(target_arch = "wasm32")]
    #[allow(clippy::unused_self)]
    fn partly_loaded(&self, _family: &str) -> bool {
        false
    }

    #[cfg(target_arch = "wasm32")]
    #[allow(clippy::unused_self)]
    fn load_system_family(&mut self, _family: &str) -> bool {
        false
    }

    /// Face metadata.
    pub fn info(&self, id: FaceId) -> &FaceInfo {
        &self.faces[id.0 as usize].info
    }

    /// Advance in em that a letter missing from the stand-in face `primary` has in the
    /// family it stands in for, when a fallback face draws it: Caladea (for Cambria)
    /// lacks most Vietnamese letters, which Cambria sets as wide as their base letter,
    /// the horned ơ / ư families (U+031B) wider by the horn (measured black-box from the
    /// reference word processor's Cambria: o / u / O / U + 0.068 / 0.071 / 0.072 / 0.106 em,
    /// italic + 0.075 / 0.081 / 0.085 / 0.116 em). `None` when `primary` is not such a
    /// stand-in or lacks the base letter.
    #[must_use]
    pub fn stand_in_advance(&self, primary: FaceId, c: char) -> Option<f32> {
        let info = self.info(primary);
        if info.family != "Caladea" {
            return None;
        }
        let mut parts = std::iter::once(c).nfd();
        let base = parts.next()?;
        let horn = parts.any(|m| m == '\u{031B}');
        let face = self.face(primary)?;
        let gid = face.glyph_index(base)?;
        let adv = f32::from(face.glyph_hor_advance(gid)?) / f32::from(info.units_per_em.max(1));
        let extra = match (horn, base, info.italic) {
            (false, ..) => 0.0,
            (true, 'o', false) => 0.068,
            (true, 'o', true) => 0.075,
            (true, 'u', false) => 0.071,
            (true, 'u', true) => 0.081,
            (true, 'O', false) => 0.072,
            (true, 'O', true) => 0.085,
            (true, _, false) => 0.106,
            (true, _, true) => 0.116,
        };
        Some(adv + extra)
    }

    /// Text line extents (ascent, descent, external leading) in em for a run that asked
    /// for `family` and is drawn with `face` ([`FaceInfo::line_metrics`]); when `face`
    /// is an unrelated substitute of a symbol font or Courier New, the extents of the
    /// requested font as the reference word processor lays it out.
    #[must_use]
    pub fn line_extent(&self, family: &str, face: FaceId) -> (f32, f32, f32) {
        let info = self.info(face);
        if !info.family.eq_ignore_ascii_case(family) {
            if let Some(&(_, a, d)) = SUBSTITUTED_LINES
                .iter()
                .find(|(f, ..)| f.eq_ignore_ascii_case(family))
            {
                return (a, d, 0.0);
            }
        }
        let em = f32::from(info.units_per_em.max(1));
        let (a, d, g) = info.line_metrics();
        (a / em, d / em, g / em)
    }

    /// Factor for the advances of `face` in a run that asked for `family`: 1, unless Carlito
    /// stands in for a wider or narrower family without a metric-compatible substitute.
    #[must_use]
    pub fn stand_in_width(&self, family: &str, face: FaceId, bold: bool) -> f32 {
        if self.info(face).family != "Carlito" {
            return 1.0;
        }
        STAND_IN_WIDTHS
            .iter()
            .find(|(f, ..)| f.eq_ignore_ascii_case(family))
            .map_or(
                1.0,
                |&(_, regular, heavy)| if bold { heavy } else { regular },
            )
    }

    /// Raw font file bytes and collection index (for PDF embedding).
    pub fn data(&self, id: FaceId) -> (&[u8], u32) {
        let f = &self.faces[id.0 as usize];
        (&f.data, f.index)
    }

    /// Parse the face (cheap: ttf-parser is zero-copy).
    pub fn face(&self, id: FaceId) -> Option<ttf_parser::Face<'_>> {
        let f = &self.faces[id.0 as usize];
        ttf_parser::Face::parse(&f.data, f.index).ok()
    }

    /// Resolve a family name and style to a face, applying the fallback table.
    pub fn resolve(&mut self, family: &str, bold: bool, italic: bool) -> Option<FaceId> {
        let key = (family.to_lowercase(), bold, italic);
        if let Some(r) = self.resolve_cache.get(&key) {
            return *r;
        }
        let r = self.resolve_uncached(&key.0, bold, italic);
        self.resolve_cache.insert(key, r);
        r
    }

    /// Family that would display `family` (same order as [`FontManager::resolve`]),
    /// without loading any installed font file.
    pub fn display_family(&self, family: &str) -> Option<String> {
        let lower = family.to_lowercase();
        let mut candidates: Vec<&str> = vec![&lower];
        if let Some((_, subs)) = FALLBACKS.iter().find(|(k, _)| *k == lower) {
            candidates.extend_from_slice(subs);
        }
        candidates.extend_from_slice(LAST_RESORT);
        for fam in candidates {
            if let Some(ids) = self.by_family.get(fam) {
                return ids.first().map(|id| self.info(*id).family.clone());
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(idx) = &self.system {
                if idx.contains(fam) {
                    return idx
                        .families()
                        .into_iter()
                        .find(|f| f.eq_ignore_ascii_case(fam));
                }
            }
        }
        self.faces.first().map(|f| f.info.family.clone())
    }

    fn resolve_uncached(&mut self, family: &str, bold: bool, italic: bool) -> Option<FaceId> {
        let mut candidates: Vec<&str> = vec![family];
        if let Some((_, subs)) = FALLBACKS.iter().find(|(k, _)| *k == family) {
            candidates.extend_from_slice(subs);
        }
        candidates.extend_from_slice(LAST_RESORT);
        for fam in candidates {
            // Loaded (bundled) family first, then the installed font of that name;
            // the metric-compatible substitute only when neither exists.
            if !self.by_family.contains_key(fam) || self.partly_loaded(fam) {
                self.load_system_family(fam);
            }
            if let Some(ids) = self.by_family.get(fam) {
                return Some(self.best_style(ids, bold, italic));
            }
        }
        self.faces.first().map(|_| {
            self.best_style(
                &(0..self.faces.len() as u32).map(FaceId).collect::<Vec<_>>(),
                bold,
                italic,
            )
        })
    }

    fn best_style(&self, ids: &[FaceId], bold: bool, italic: bool) -> FaceId {
        // Italic, then bold, then the normal width (a family such as "Arial" also
        // holds Narrow faces), then the weight nearest regular or bold (not Black).
        let target = if bold { 700 } else { 400 };
        *ids.iter()
            .min_by_key(|id| {
                let i = self.info(**id);
                u32::from(i.italic != italic) * 100_000
                    + u32::from(i.bold != bold) * 10_000
                    + u32::from(i.width != 5) * 1_000
                    + u32::from(i.weight.abs_diff(target))
            })
            .expect("non-empty family")
    }

    /// Does the face have a glyph for `c`?
    pub fn has_glyph(&self, id: FaceId, c: char) -> bool {
        self.face(id).is_some_and(|f| f.glyph_index(c).is_some())
    }

    /// Whether `face` is a font of signs with a glyph for every character of `text`, written in
    /// the private use range (U+F020–U+F0FF) or without its offset (U+0020–U+00FF).
    pub fn draws_signs(&self, face: FaceId, text: &str) -> bool {
        if !self.faces.get(face.0 as usize).is_some_and(|f| f.signs)
            || text.chars().all(char::is_whitespace)
        {
            return false;
        }
        let Some(f) = self.face(face) else {
            return false;
        };
        let Some(table) = signs_table(&f) else {
            return false;
        };
        text.chars().all(|c| {
            let u = u32::from(c);
            let code = match u {
                0x20..=0xFF => u + 0xF000,
                0xF020..=0xF0FF => u,
                _ => return false,
            };
            table.glyph_index(code).is_some_and(|g| g.0 != 0)
        })
    }

    /// The font file of a face, shared, and its index in it.
    pub(crate) fn face_data(&self, id: FaceId) -> (Arc<Vec<u8>>, u32) {
        let f = &self.faces[id.0 as usize];
        (f.data.clone(), f.index)
    }

    /// Split `text` into runs of faces: `primary` where it has glyphs, otherwise a
    /// face of the same style that does: a loaded one, else (native hosts with
    /// [`FontManager::set_system_fonts`]) an installed one. Returns byte ranges.
    pub fn itemize(
        &mut self,
        primary: FaceId,
        text: &str,
    ) -> Vec<(std::ops::Range<usize>, FaceId)> {
        // ASCII text the primary face covers (control characters stay with it too): one
        // run, as the per-character loop below would give, without parsing the face.
        if text.is_ascii() {
            if let Some(f) = self.faces.get(primary.0 as usize) {
                let covered = text.bytes().all(|b| {
                    b < 0x20 || b == 0x7f || f.ascii[usize::from(b >> 6)] >> (b & 63) & 1 == 1
                });
                if covered {
                    return if text.is_empty() {
                        Vec::new()
                    } else {
                        vec![(0..text.len(), primary)]
                    };
                }
            }
        }
        if self.draws_signs(primary, text) {
            return vec![(0..text.len(), primary)];
        }
        let mut out: Vec<(std::ops::Range<usize>, FaceId)> = Vec::new();
        let style = {
            let i = self.info(primary);
            (i.bold, i.italic)
        };
        let Some((data, index)) = self
            .faces
            .get(primary.0 as usize)
            .map(|f| (f.data.clone(), f.index))
        else {
            return vec![(0..text.len(), primary)];
        };
        let primary_face = ttf_parser::Face::parse(&data, index).ok();
        // Most document text has no decomposed marks. Keep its ordinary scalar path
        // instead of applying grapheme segmentation to every character.
        if !text.chars().any(is_mark) {
            for (pos, c) in text.char_indices() {
                // A joiner or variation selector belongs to the emoji before it.
                if let Some(face) = out.last().map(|l| l.1).filter(|f| *f != primary) {
                    if is_joiner(c) {
                        append_item(&mut out, pos..pos + c.len_utf8(), face);
                        continue;
                    }
                }
                let face = if c.is_control()
                    || primary_face
                        .as_ref()
                        .is_some_and(|f| f.glyph_index(c).is_some())
                {
                    primary
                } else {
                    self.fallback_for(c, style).unwrap_or(primary)
                };
                append_item(&mut out, pos..pos + c.len_utf8(), face);
            }
            return out;
        }
        for (start, cluster) in text.grapheme_indices(true) {
            // Choose one face for the whole combining sequence. The shaper can compose
            // decomposed text, so a font covering its NFC form is sufficient too.
            if cluster.chars().any(is_mark) {
                let composed: String = cluster.nfc().collect();
                let covers = |id| {
                    self.face(id).is_some_and(|f| {
                        [cluster, composed.as_str()].iter().any(|s| {
                            s.chars()
                                .all(|c| c.is_control() || f.glyph_index(c).is_some())
                        })
                    })
                };
                let face = if covers(primary) {
                    Some(primary)
                } else {
                    self.faces
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| covers(FaceId(*i as u32)))
                        .min_by_key(|(_, f)| {
                            f.extra as u8 * 4
                                + (f.info.italic != style.1) as u8 * 2
                                + (f.info.bold != style.0) as u8
                        })
                        .map(|(i, _)| FaceId(i as u32))
                };
                if let Some(face) = face {
                    append_item(&mut out, start..start + cluster.len(), face);
                    continue;
                }
            }
            for (offset, c) in cluster.char_indices() {
                let pos = start + offset;
                let covered = c.is_control()
                    || is_mark(c)
                    || primary_face
                        .as_ref()
                        .is_some_and(|f| f.glyph_index(c).is_some());
                let face = if covered {
                    // Combining marks stay with the preceding run's face.
                    if is_mark(c) {
                        out.last().map_or(primary, |l| l.1)
                    } else {
                        primary
                    }
                } else {
                    self.fallback_for(c, style).unwrap_or(primary)
                };
                let end = pos + c.len_utf8();
                append_item(&mut out, pos..end, face);
            }
        }
        out
    }

    /// The face that draws `c` when the text's own face cannot (cached).
    fn fallback_for(&mut self, c: char, style: (bool, bool)) -> Option<FaceId> {
        let key = (c, style.0, style.1);
        if let Some(f) = self.glyph_cache.get(&key) {
            return *f;
        }
        let mut found = self.loaded_with(c, style);
        if found.is_none() && self.load_system_glyph(c) {
            found = self.loaded_with(c, style);
        }
        if self.glyph_cache.len() >= 50_000 {
            self.glyph_cache.clear();
        }
        self.glyph_cache.insert(key, found);
        found
    }

    /// Loads an installed font with a glyph for `c`; true when one was loaded.
    #[cfg(not(target_arch = "wasm32"))]
    fn load_system_glyph(&mut self, c: char) -> bool {
        // Private use characters mean something else in every font; joiners draw nothing.
        let private = matches!(c as u32, 0xE000..=0xF8FF | 0xF_0000..=0x10_FFFF);
        if private || is_joiner(c) {
            return false;
        }
        let Some(idx) = self.system.clone() else {
            return false;
        };
        let emoji: &[&str] = if is_emoji(c) { EMOJI_FAMILIES } else { &[] };
        for family in emoji.iter().chain(GLYPH_FAMILIES) {
            let path = idx
                .files_of(family)
                .iter()
                .find(|p| crate::system::file_covers(p, c));
            if let Some(path) = path {
                let path = path.clone();
                if self.add_extra(&path) {
                    return true;
                }
            }
        }
        if self.full_searches >= MAX_FULL_SEARCHES {
            return false;
        }
        self.full_searches += 1;
        idx.files()
            .iter()
            .any(|p| crate::system::file_covers(p, c) && self.add_extra(p))
    }

    #[cfg(target_arch = "wasm32")]
    #[allow(clippy::unused_self)]
    fn load_system_glyph(&mut self, _c: char) -> bool {
        false
    }

    /// Loads a font file for its glyphs only.
    #[cfg(not(target_arch = "wasm32"))]
    fn add_extra(&mut self, path: &std::path::Path) -> bool {
        let Ok(bytes) = std::fs::read(path) else {
            return false;
        };
        let ids = self.add_font(bytes);
        for id in &ids {
            self.faces[id.0 as usize].extra = true;
        }
        // Its families are found by name as before: a document asking for one gets all its files.
        for faces in self.by_family.values_mut() {
            faces.retain(|f| !ids.contains(f));
        }
        self.by_family.retain(|_, faces| !faces.is_empty());
        !ids.is_empty()
    }

    fn loaded_with(&self, c: char, (bold, italic): (bool, bool)) -> Option<FaceId> {
        let mut best: Option<(u8, FaceId)> = None;
        for (i, f) in self.faces.iter().enumerate() {
            let Ok(face) = ttf_parser::Face::parse(&f.data, f.index) else {
                continue;
            };
            if face.glyph_index(c).is_some() {
                let score = f.extra as u8 * 4
                    + (f.info.italic != italic) as u8 * 2
                    + (f.info.bold != bold) as u8;
                if best.is_none_or(|(s, _)| score < s) {
                    best = Some((score, FaceId(i as u32)));
                }
            }
        }
        best.map(|b| b.1)
    }

    /// Shape `text` with `face`. Glyph metrics are in font units. Cached.
    pub fn shape(&mut self, id: FaceId, text: &str) -> Arc<[ShapedGlyph]> {
        self.shape_kern(id, text, !self.no_kerning)
    }

    /// Shape `text` with pair kerning on or off (OpenType `kern` feature; word
    /// processing applies kerning only from the size given by `w:kern`, ECMA-376
    /// Part 1 §17.3.2.19). Cached.
    pub fn shape_kern(&mut self, id: FaceId, text: &str, kern: bool) -> Arc<[ShapedGlyph]> {
        self.shape_features(id, text, kern, &[])
    }

    /// Shape `text` with pair kerning on or off and extra OpenType features as
    /// (tag, value) pairs (OpenType feature registry, e.g. `liga` = 0 turns standard
    /// ligatures off, `ss03` = 1 selects stylistic set 3), applied to the whole text.
    /// Features not listed keep the shaper's defaults. Cached.
    pub fn shape_features(
        &mut self,
        id: FaceId,
        text: &str,
        kern: bool,
        features: &[([u8; 4], u32)],
    ) -> Arc<[ShapedGlyph]> {
        let key = (!self.no_shape_cache && text.len() <= SHAPE_CACHE_MAX_TEXT)
            .then(|| (id, kern, features.to_vec(), text.to_owned()));
        if let Some(g) = key.as_ref().and_then(|k| self.shape_cache.get(k)) {
            return g.clone();
        }
        let f = &self.faces[id.0 as usize];
        let glyphs: Arc<[ShapedGlyph]> = match rustybuzz::Face::from_slice(&f.data, f.index) {
            Some(face) => {
                let mut buf = rustybuzz::UnicodeBuffer::new();
                buf.push_str(text);
                let tag = rustybuzz::ttf_parser::Tag::from_bytes;
                let mut feats: Vec<rustybuzz::Feature> = features
                    .iter()
                    .map(|(t, v)| rustybuzz::Feature::new(tag(t), *v, ..))
                    .collect();
                if !kern {
                    feats.push(rustybuzz::Feature::new(tag(b"kern"), 0, ..));
                }
                // The reference word processor draws Latin, Greek and Cyrillic text with the
                // font's own precomposed glyphs: Cambria's `ccmp` would split "ă" / "ế" into
                // a letter and marks (measured, layout round 15: its PDF shows one glyph per
                // Vietnamese letter). Complex scripts keep `ccmp`.
                // Text with combining marks typed as code points (NFD input) keeps `ccmp`
                // for dotless i / j and mark stacking.
                if is_simple_script(text)
                    && !text.chars().any(is_mark)
                    && !features.iter().any(|(t, _)| t == b"ccmp")
                {
                    feats.push(rustybuzz::Feature::new(tag(b"ccmp"), 0, ..));
                }
                let out = rustybuzz::shape(&face, &feats, buf);
                out.glyph_infos()
                    .iter()
                    .zip(out.glyph_positions())
                    .map(|(i, p)| ShapedGlyph {
                        glyph_id: i.glyph_id as u16,
                        cluster: i.cluster,
                        x_advance: p.x_advance,
                        x_offset: p.x_offset,
                        y_offset: p.y_offset,
                    })
                    .collect()
            }
            None => Arc::from(Vec::new()),
        };
        let Some(key) = key else {
            return glyphs;
        };
        let bytes = key.3.len() + glyphs.len() * std::mem::size_of::<ShapedGlyph>() + 64;
        if self.shape_cache.len() > 200_000 || self.shape_cache_bytes + bytes > SHAPE_CACHE_BYTES {
            self.shape_cache.clear();
            self.shape_cache_bytes = 0;
        }
        self.shape_cache_bytes += bytes;
        self.shape_cache.insert(key, glyphs.clone());
        glyphs
    }

    /// Kerning after each of `glyphs` by the older `kern` table alone (OpenType `kern` table,
    /// horizontal pairs), in font units; `None` for a face without one.
    pub fn table_kerning(&self, id: FaceId, glyphs: &[ShapedGlyph]) -> Option<Vec<i32>> {
        let f = &self.faces[id.0 as usize];
        let face = ttf_parser::Face::parse(&f.data, f.index).ok()?;
        let table = face.tables().kern?;
        let pair = |a: u16, b: u16| -> i32 {
            let (a, b) = (ttf_parser::GlyphId(a), ttf_parser::GlyphId(b));
            table
                .subtables
                .into_iter()
                .filter(|t| t.horizontal && !t.variable && !t.has_cross_stream)
                .filter_map(|t| t.glyphs_kerning(a, b))
                .map(i32::from)
                .sum()
        };
        let next = glyphs.iter().skip(1).map(|g| Some(g.glyph_id));
        Some(
            glyphs
                .iter()
                .zip(next.chain([None]))
                .map(|(g, next)| next.map_or(0, |n| pair(g.glyph_id, n)))
                .collect(),
        )
    }

    /// Advance width of a shaped text in points at `size_pt`.
    pub fn measure(&mut self, id: FaceId, text: &str, size_pt: f32) -> f32 {
        let upem = f32::from(self.info(id).units_per_em);
        let sum: i32 = self.shape(id, text).iter().map(|g| g.x_advance).sum();
        sum as f32 * size_pt / upem
    }
}

fn append_item(
    items: &mut Vec<(std::ops::Range<usize>, FaceId)>,
    range: std::ops::Range<usize>,
    face: FaceId,
) {
    match items.last_mut() {
        Some(last) if last.1 == face && last.0.end == range.start => last.0.end = range.end,
        _ => items.push((range, face)),
    }
}

/// Text only in Latin, Greek, Cyrillic, their combining marks and common punctuation /
/// symbols (no script that needs `ccmp` to be drawn).
#[must_use]
pub fn is_simple_script(text: &str) -> bool {
    text.chars().all(|c| {
        matches!(c as u32,
            0..=0x058F | 0x1D00..=0x1EFF | 0x2000..=0x20CF | 0x2100..=0x2BFF | 0x2C60..=0x2C7F
            | 0xA720..=0xA7FF | 0xFB00..=0xFB06 | 0xFE20..=0xFE2F)
    })
}

/// Zero width joiner and variation selectors (UTS #51 emoji sequences).
fn is_joiner(c: char) -> bool {
    matches!(c as u32, 0x200D | 0xFE00..=0xFE0F | 0xE0100..=0xE01EF)
}

/// Characters shown as emoji or pictographs (blocks of UTS #51 `Emoji` outside ASCII).
#[cfg(not(target_arch = "wasm32"))]
fn is_emoji(c: char) -> bool {
    matches!(c as u32, 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0x1F000..=0x1FAFF)
}

fn is_mark(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F)
}

/// Whether the `GPOS` table kerns the Latin script by default (OpenType `kern` feature):
/// Tahoma's kerns Arabic only.
fn kerns_latin(face: &ttf_parser::Face<'_>) -> bool {
    let tag = ttf_parser::Tag::from_bytes;
    let Some(gpos) = face.tables().gpos else {
        return false;
    };
    [b"latn", b"DFLT"]
        .into_iter()
        .find_map(|script| gpos.scripts.find(tag(script)))
        .and_then(|script| script.default_language)
        .is_some_and(|language| {
            language
                .feature_indices
                .into_iter()
                .filter_map(|i| gpos.features.get(i))
                .any(|feature| feature.tag == tag(b"kern"))
        })
}

fn family_name(face: &ttf_parser::Face<'_>) -> Option<String> {
    pick_family(face.names())
}

/// Typographic family (id 16) and legacy family (id 1), without duplicates — the names a
/// document can use for the face (OpenType `name` table).
pub(crate) fn family_names(names: ttf_parser::name::Names<'_>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in [
        ttf_parser::name_id::TYPOGRAPHIC_FAMILY,
        ttf_parser::name_id::FAMILY,
    ] {
        let name = names
            .into_iter()
            .filter(|n| n.name_id == id)
            .find_map(|n| n.to_string());
        if let Some(n) = name {
            if !out.iter().any(|o| o.eq_ignore_ascii_case(&n)) {
                out.push(n);
            }
        }
    }
    out
}

/// Typographic family (name id 16), else family (id 1) — OpenType `name` table.
pub(crate) fn pick_family(names: ttf_parser::name::Names<'_>) -> Option<String> {
    let pick = |id: u16| {
        names
            .into_iter()
            .filter(|n| n.name_id == id)
            .find_map(|n| n.to_string())
    };
    pick(ttf_parser::name_id::TYPOGRAPHIC_FAMILY).or_else(|| pick(ttf_parser::name_id::FAMILY))
}

#[cfg(test)]
mod tests {
    use super::is_simple_script;

    /// Vietnamese, Greek and Cyrillic text is drawn without `ccmp`; Thai, Arabic, Hebrew,
    /// Devanagari and CJK keep it.
    #[test]
    fn simple_scripts_skip_ccmp() {
        for t in ["Văn hóa ế ậ ữ", "Ελληνικά", "Русский", "“quotes” – € ½"]
        {
            assert!(is_simple_script(t), "{t}");
        }
        for t in ["ภาษาไทย", "العربية", "עברית", "हिन्दी", "数据"]
        {
            assert!(!is_simple_script(t), "{t}");
        }
    }
}
