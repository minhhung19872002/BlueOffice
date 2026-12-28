//! A small PresentationML package builder (ECMA-376 Part 1, §19) for decks
//! converted from other formats (`.ppt` [MS-PPT], `.odp` ODF 1.3): slides with
//! preset-geometry shapes, text, pictures and speaker notes on one master with
//! three layouts (title, title and content, blank) and one theme. The result is
//! an ordinary `.pptx` that [`crate::read_pptx`] opens and BlueSlide edits.
//!
//! Coordinates are EMU (§20.1.10.16 `ST_Coordinate`), font sizes hundredths of
//! a point (§21.1.10.72 `ST_TextFontSize`), colours `RRGGBB` (§20.1.2.3.32 `srgbClr`).

use bo_opc::xml::escape;
use bo_opc::{ContentTypes, Package};
use std::fmt::Write as _;

use bo_drawingml::chart::URI_CHART as NS_CHART;

const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
const CT: &str = "application/vnd.openxmlformats-officedocument.";
const DECL: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const TREE_HEAD: &str = r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>"#;
/// Id of the first master; its layouts and the further masters follow (§19.7.10
/// `ST_SlideMasterId`: from 2 147 483 648, shared with the layouts).
const FIRST_MASTER: usize = 2_147_483_648;
const CLR_MAP: &str = r#"bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink""#;

/// A deck to write.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DeckSpec {
    /// Slide size in EMU (§19.2.1.39 `sldSz`; clamped to 914 400 – 51 206 400).
    pub width: i64,
    /// Slide height in EMU (same range as `width`).
    pub height: i64,
    /// Slides in presentation order.
    pub slides: Vec<SlideSpec>,
    /// `dc:title` of the core properties.
    pub title: Option<String>,
    /// Who wrote the comments ([`SlideSpec::comments`]).
    pub authors: Vec<crate::comments::CommentAuthor>,
    /// Masters of the deck; empty: one built-in master.
    pub masters: Vec<MasterSpec>,
    /// Sounds (WAV files) of links and transitions: name and file.
    pub sounds: Vec<(String, Vec<u8>)>,
    /// Custom shows (§19.2.1.6 `custShow`): name and slides from 0.
    pub shows: Vec<(String, Vec<usize>)>,
}

/// A slide master (§19.3.1.42 `sldMaster`) with its theme; it gets the three layouts of
/// [`LayoutKind`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MasterSpec {
    /// Name of its theme.
    pub name: String,
    /// Theme colours `RRGGBB`: dark 1, light 1, dark 2, light 2, accents 1–6, hyperlink,
    /// followed hyperlink (§20.1.6.2 `clrScheme`).
    pub colors: Option<[String; 12]>,
    /// Font of titles (§20.1.4.1.24 `majorFont`).
    pub major_font: Option<String>,
    /// Font of other text (§20.1.4.1.25 `minorFont`).
    pub minor_font: Option<String>,
    /// Background; `None`: the theme's light colour.
    pub background: Option<Paint>,
    /// Shapes every slide shows, and the placeholders (title, body, date, footer, number) with
    /// their boxes; a title or body that is missing stands where the built-in master has it.
    pub shapes: Vec<ShapeSpec>,
    /// Text of titles (§19.3.1.49 `titleStyle`), level 1; empty: built-in.
    pub title: Vec<LevelSpec>,
    /// Text of bodies by level (§19.3.1.5 `bodyStyle`); empty: built-in.
    pub body: Vec<LevelSpec>,
    /// Other text by level (§19.3.1.35 `otherStyle`); empty: built-in.
    pub other: Vec<LevelSpec>,
    /// Titles of title slides, where they differ.
    pub center_title: Vec<LevelSpec>,
    /// Subtitles of title slides, where they differ.
    pub subtitle: Vec<LevelSpec>,
}

/// The formatting of one outline level (§21.1.2.4.13 `lvl1pPr` …).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LevelSpec {
    /// Paragraph properties (its runs and level are not read).
    pub para: ParaSpec,
    /// Run properties (its text is not read).
    pub run: RunSpec,
}

impl LevelSpec {
    /// `lvlNpPr`; `font`: the theme font of a run without one.
    fn xml(&self, n: usize, font: &str) -> String {
        let (pa, pk) = para_props(&self.para);
        let (ra, _) = run_props(&self.run);
        let color = self.run.color.as_deref().and_then(hex).map_or_else(
            || r#"<a:schemeClr val="tx1"/>"#.to_owned(),
            |c| format!(r#"<a:srgbClr val="{c}"/>"#),
        );
        let latin = self
            .run
            .font
            .as_deref()
            .filter(|f| !f.is_empty())
            .map_or_else(|| format!("+{font}-lt"), escape);
        format!(
            r#"<a:lvl{n}pPr{pa} defTabSz="914400" rtl="0" eaLnBrk="1" latinLnBrk="0" hangingPunct="1">{pk}<a:defRPr{ra} kern="1200"><a:solidFill>{color}</a:solidFill><a:latin typeface="{latin}"/><a:ea typeface="+{font}-ea"/><a:cs typeface="+{font}-cs"/></a:defRPr></a:lvl{n}pPr>"#
        )
    }

    /// All nine levels: the last one given stands for the deeper ones, each further in.
    fn all(levels: &[LevelSpec], font: &str) -> String {
        let Some(last) = levels.last() else {
            return String::new();
        };
        (0..9)
            .map(|i| {
                let l = levels.get(i).cloned().unwrap_or_else(|| {
                    let mut l = last.clone();
                    let steps = i64::try_from(i + 1 - levels.len()).unwrap_or(0);
                    l.para.margin_left = l.para.margin_left.map(|m| m + 457_200 * steps);
                    l
                });
                l.xml(i + 1, font)
            })
            .collect()
    }
}

/// Slide layout used by a slide (§19.7.15 `ST_SlideLayoutType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LayoutKind {
    /// Title slide (`title`): centred title and subtitle.
    Title,
    /// Title and content (`obj`): title and body placeholder.
    TitleContent,
    /// Blank layout (`blank`): no placeholders.
    #[default]
    Blank,
}

/// One slide.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SlideSpec {
    /// §19.2.1.33 sldId@id: 256 to 2147483647, each once; else the slide gets the next free one.
    pub id: Option<u32>,
    /// Layout the slide is based on.
    pub layout: LayoutKind,
    /// Index of its master in [`DeckSpec::masters`].
    pub master: usize,
    /// The shapes of the master are not shown (§19.3.1.38 sld@showMasterSp).
    pub hide_master_shapes: bool,
    /// Shapes of the slide tree, back to front.
    pub shapes: Vec<ShapeSpec>,
    /// Left out of the show (§19.3.1.38 sld@show).
    pub hidden: bool,
    /// Speaker notes, one string per paragraph.
    pub notes: Vec<String>,
    /// Solid background colour (`p:bg/p:bgPr`).
    pub background: Option<String>,
    /// Gradient background (over `background`).
    pub background_gradient: Option<GradientSpec>,
    /// Any other background (over both).
    pub background_fill: Option<Paint>,
    /// Slide transition (§19.3.1.50 `transition`).
    pub transition: Option<TransitionSpec>,
    /// Main-sequence effects (§19.3.1.48 `timing`), in order.
    pub animations: Vec<AnimSpec>,
    /// The whole §19.3.1.48 `timing` instead of `animations`: each `spid` is the letter `s` and
    /// an index into `shapes`, or `g` and the number of a group.
    pub timing: Option<bo_model::slide::XmlElement>,
    /// Comments ([MS-PPTX] 2.1 comment part); their authors are [`DeckSpec::authors`].
    pub comments: Vec<crate::comments::ModernComment>,
}

/// A slide transition (§19.3.1.50 `transition`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TransitionSpec {
    /// Local name of the effect element (`fade`, `push`, `wipe`, `cover`, `pull`, `split`,
    /// `dissolve`, `circle`, …); empty: no effect element (a cut).
    pub effect: String,
    /// Attributes of the effect element (`dir`, `orient`, `thruBlk`, …).
    pub attrs: Vec<(String, String)>,
    /// §19.7.54 `ST_TransitionSpeed`: `fast`, `med`, `slow`.
    pub speed: Option<String>,
    /// `advTm`: advance after this many milliseconds.
    pub advance_after_ms: Option<u32>,
    /// Exact duration in ms ([MS-PPTX] `p14:dur`).
    pub dur_ms: Option<u32>,
    /// A click does not go on (`advClick`). This and the sounds go with the effects of §19.5.
    pub no_click: bool,
    /// Sound: index into [`DeckSpec::sounds`] and whether it goes round (§19.3.1.51 `stSnd`).
    pub sound: Option<(usize, bool)>,
    /// It stops the sound that plays (§19.3.1.20 `endSnd`).
    pub stop_sound: bool,
}

/// An effect of a slide's main sequence on one of its shapes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnimSpec {
    /// Index of the target in [`SlideSpec::shapes`].
    pub shape: usize,
    /// Plays on the outermost group around that shape.
    pub group: bool,
    /// The effect (its `shape_id` is replaced by the target's id).
    pub animation: bo_model::slide::Animation,
    /// A motion path's §19.5.4 animMotion@path: the effect is written as a custom path.
    pub motion_path: Option<String>,
    /// A call to the clip the target holds; the effect's class is then `mediacall`.
    pub media_call: Option<MediaCall>,
}

/// A call to a media clip (§19.5 cmd).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaCall {
    /// `playFrom(0.0)`, `togglePause` or `stop`.
    pub command: String,
    /// The clip is a video (else audio).
    pub video: bool,
}

/// `timing` with the ids of the shapes; what targets none is left out, also the nodes above it that
/// are empty then (§19.5.33 childTnLst has a node at least).
fn own_timing(
    el: &bo_model::slide::XmlElement,
    id: &dyn Fn(&str) -> Option<u32>,
) -> Option<bo_model::slide::XmlElement> {
    use bo_model::slide::XmlNode;
    let mut out = el.clone();
    if let Some((_, v)) = out.attrs.iter_mut().find(|(k, _)| k == "spid") {
        *v = id(v)?.to_string();
    }
    let list = |name: &str| matches!(name, "p:childTnLst" | "p:subTnLst" | "p:bldLst");
    out.children = Vec::with_capacity(el.children.len());
    for c in &el.children {
        let XmlNode::Element(e) = c else {
            out.children.push(c.clone());
            continue;
        };
        match own_timing(e, id) {
            Some(e) => out.children.push(XmlNode::Element(e)),
            None if list(&el.name) || (list(&e.name) && e.name != "p:childTnLst") => {}
            None => return None,
        }
    }
    (!list(&el.name) || !out.children.is_empty()).then_some(out)
}

/// §19.3.1.48 timing of the effects whose target was written (`written` = shape index → id, id of
/// its outermost group).
fn timing_xml(anims: &[AnimSpec], written: &[(usize, u32, Option<u32>)]) -> String {
    // §19.5 video / §19.5 audio: the node a clip with calls plays in.
    let mut others: Vec<bo_model::slide::XmlElement> = Vec::new();
    let animations: Vec<_> = anims
        .iter()
        .filter_map(|a| {
            let (_, own, outer) = *written.iter().find(|(k, ..)| *k == a.shape)?;
            let id = outer
                .filter(|_| a.group && a.media_call.is_none())
                .unwrap_or(own);
            let mut x = a.animation.clone();
            x.shape_id = id;
            if let Some(c) = &a.media_call {
                x.source = Some(crate::anim::media_call_effect(id, &c.command));
                let node = crate::anim::media_node(id, c.video);
                if !others.contains(&node) {
                    others.push(node);
                }
            }
            if let Some(p) = &a.motion_path {
                let mut par = crate::anim::custom_path_effect(id, x.dur_ms, p);
                // A path of the catalog keeps its §19.5.29 cTn@presetID.
                if let bo_model::slide::AnimEffect::Named(n) = &x.effect {
                    if let Some(def) = crate::anim_catalog::by_id(n) {
                        if let Some(bo_model::slide::XmlNode::Element(ctn)) =
                            par.children.first_mut()
                        {
                            ctn.attrs.push(("presetID".into(), def.preset.to_string()));
                            ctn.attrs.push(("presetSubtype".into(), "0".into()));
                        }
                    }
                }
                x.source = Some(par);
            }
            Some(x)
        })
        .collect();
    if animations.is_empty() {
        return String::new();
    }
    // §19.5 bldP: text whose paragraphs have effects of their own builds paragraph by paragraph.
    let mut builds: Vec<bo_model::slide::Build> = Vec::new();
    for a in &animations {
        let (Some(bo_model::slide::AnimTarget::Paragraphs { .. }), Some(group_id)) =
            (&a.opts.target, a.opts.group_id)
        else {
            continue;
        };
        if builds
            .iter()
            .all(|b| b.key() != Some((a.shape_id, group_id)))
        {
            builds.push(bo_model::slide::Build::Paragraph(
                bo_model::slide::ParaBuild {
                    shape_id: a.shape_id,
                    group_id,
                    build: "p".into(),
                    level: 1,
                    reverse: false,
                    anim_bg: false,
                    attrs: Vec::new(),
                },
            ));
        }
    }
    let t = bo_model::slide::Timing {
        animations,
        others,
        builds,
        ..bo_model::slide::Timing::default()
    };
    let mut out = String::new();
    if let Some(x) = crate::anim::write_timing(&t) {
        bo_drawingml::dom::write_element(&x.xml, &mut out);
    }
    out
}

/// `p:transition` of a transition spec (attributes `spd`, `advTm`; one effect child); an effect
/// of [MS-PPTX] (`p14:`, `p15:`, `p159:`) or an exact duration in `mc:AlternateContent`.
/// `sound`: the attributes of its sound ([`sound_ref`]).
fn transition_xml(t: &TransitionSpec, sound: Option<&str>) -> String {
    if t.dur_ms.is_some() || t.effect.contains(':') {
        let kind = (!t.effect.is_empty()).then(|| crate::anim::kind_named(&t.effect));
        let x = crate::anim::write_transition(&bo_model::slide::Transition {
            kind,
            speed: t.speed.clone(),
            dur_ms: t.dur_ms,
            advance_after_ms: t.advance_after_ms,
            attrs: t.attrs.clone(),
            ..bo_model::slide::Transition::default()
        });
        let mut out = String::new();
        bo_drawingml::dom::write_element(&x.xml, &mut out);
        return out;
    }
    let mut a = String::new();
    if let Some(sp) = t
        .speed
        .as_deref()
        .filter(|s| matches!(*s, "fast" | "med" | "slow"))
    {
        let _ = write!(a, r#" spd="{sp}""#);
    }
    if t.no_click {
        a.push_str(r#" advClick="0""#);
    }
    if let Some(ms) = t.advance_after_ms {
        let _ = write!(a, r#" advTm="{ms}""#);
    }
    let effect = if t.effect.is_empty() {
        String::new()
    } else {
        let mut attrs = String::new();
        for (k, v) in &t.attrs {
            let _ = write!(attrs, r#" {}="{}""#, escape(k), escape(v));
        }
        format!("<p:{}{attrs}/>", escape(&t.effect))
    };
    // §19.3.1.39 sndAc.
    let action = match (sound, t.stop_sound) {
        (Some(s), _) => {
            let turn = if t.sound.is_some_and(|s| s.1) {
                r#" loop="1""#
            } else {
                ""
            };
            format!("<p:sndAc><p:stSnd{turn}><p:snd {s}/></p:stSnd></p:sndAc>")
        }
        (None, true) => "<p:sndAc><p:endSnd/></p:sndAc>".to_owned(),
        _ => String::new(),
    };
    format!("<p:transition{a}>{effect}{action}</p:transition>")
}

/// The attributes of `a:snd` / `p:snd` for sound `i` of the deck, its relationship added.
fn sound_ref(i: usize, deck: &DeckSpec, rels: &mut Rels) -> Option<String> {
    let (name, _) = deck.sounds.get(i)?;
    let rid = format!("rId{}", rels.len() + 1);
    rels.push(rel(&rid, "audio", &format!("../media/{}", sound_file(i))));
    Some(format!(r#"r:embed="{rid}" name="{}""#, escape(name)))
}

fn sound_file(i: usize) -> String {
    format!("sound{}.wav", i + 1)
}

/// Placeholder role of a shape (§19.7.10 `ST_PlaceholderType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placeholder {
    /// `title`.
    Title,
    /// `ctrTitle` (title slide).
    CenterTitle,
    /// `subTitle` (title slide).
    SubTitle,
    /// `body`.
    Body,
    /// `dt`.
    Date,
    /// `ftr`.
    Footer,
    /// `sldNum`.
    Number,
}

impl Placeholder {
    /// `p:ph` (§19.3.1.36) on a slide, layout or (`on_master`) master.
    pub(crate) fn xml(self, on_master: bool) -> &'static str {
        match (self, on_master) {
            (Placeholder::Title | Placeholder::CenterTitle, true) | (Placeholder::Title, false) => {
                r#"<p:ph type="title"/>"#
            }
            (Placeholder::CenterTitle, false) => r#"<p:ph type="ctrTitle"/>"#,
            (Placeholder::SubTitle, false) => r#"<p:ph type="subTitle" idx="1"/>"#,
            (Placeholder::Body, false) => r#"<p:ph idx="1"/>"#,
            (Placeholder::Body | Placeholder::SubTitle, true) => r#"<p:ph type="body" idx="1"/>"#,
            (Placeholder::Date, false) => r#"<p:ph type="dt" sz="half" idx="10"/>"#,
            (Placeholder::Footer, false) => r#"<p:ph type="ftr" sz="quarter" idx="11"/>"#,
            (Placeholder::Number, false) => r#"<p:ph type="sldNum" sz="quarter" idx="12"/>"#,
            (Placeholder::Date, true) => r#"<p:ph type="dt" sz="half" idx="2"/>"#,
            (Placeholder::Footer, true) => r#"<p:ph type="ftr" sz="quarter" idx="3"/>"#,
            (Placeholder::Number, true) => r#"<p:ph type="sldNum" sz="quarter" idx="4"/>"#,
        }
    }
}

/// Fill of a shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Paint {
    /// `a:noFill`.
    None,
    /// `a:solidFill` / `a:srgbClr`.
    Solid(String),
    /// A solid fill with an opacity in 1/1000 % (§20.1.2.3.1 `alpha`).
    Clear(String, i32),
    /// `a:blipFill` (§20.1.8.14), stretched or (`tile`) repeated.
    Picture {
        /// The picture.
        picture: Picture,
        /// Repeated in its own size (§20.1.8.58 `tile`) instead of stretched.
        tile: bool,
    },
    /// `a:gradFill`.
    Gradient(GradientSpec),
    /// `a:pattFill` (§20.1.8.47): preset (§20.1.10.51), foreground and background `RRGGBB`.
    Pattern {
        /// Preset pattern, e.g. `dkDnDiag`.
        preset: String,
        /// `fgClr`.
        fg: String,
        /// `bgClr`.
        bg: String,
    },
}

/// A gradient fill (§20.1.8.33 `gradFill`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GradientSpec {
    /// Stops: position in 1/1000 % and `RRGGBB` (§20.1.8.36 `gs`).
    pub stops: Vec<(i32, String)>,
    /// Linear angle, clockwise in 60 000ths of a degree (§20.1.8.41 `lin`); `None` for a
    /// circular path gradient (§20.1.8.46 `path`).
    pub angle: Option<i32>,
    /// Path focus `fillToRect` l, t, r, b in 1/1000 % (§20.1.8.31).
    pub focus: [i32; 4],
}

/// `a:gradFill` of a gradient spec.
fn gradient_xml(g: &GradientSpec) -> String {
    let mut gs = String::new();
    for (pos, c) in &g.stops {
        if let Some(c) = hex(c) {
            let _ = write!(
                gs,
                r#"<a:gs pos="{}"><a:srgbClr val="{c}"/></a:gs>"#,
                pos.clamp(&0, &100_000)
            );
        }
    }
    let shade = if let Some(a) = g.angle {
        format!(r#"<a:lin ang="{}" scaled="0"/>"#, a.rem_euclid(21_600_000))
    } else {
        let [l, t, r, b] = g.focus.map(|v| v.clamp(0, 100_000));
        format!(r#"<a:path path="circle"><a:fillToRect l="{l}" t="{t}" r="{r}" b="{b}"/></a:path>"#)
    };
    format!(r#"<a:gradFill rotWithShape="1"><a:gsLst>{gs}</a:gsLst>{shade}</a:gradFill>"#)
}

/// Outline of a shape (§20.1.2.2.24 `ln`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LineSpec {
    /// `None` = no line.
    pub color: Option<String>,
    /// Width in EMU.
    pub width: i64,
    /// Preset dash (§20.1.8.48 `prstDash`, §20.1.10.49 e.g. `dash`); `None`: solid.
    pub dash: Option<String>,
    /// Dashes of its own, each with the gap after it, in 1/1000 % of the width (§20.1.8.21
    /// `custDash`); over `dash`.
    pub own_dash: Vec<(u32, u32)>,
    /// Arrow at the line's start (§20.1.8.38 `headEnd`).
    pub head: Option<ArrowSpec>,
    /// Arrow at the line's end (§20.1.8.57 `tailEnd`).
    pub tail: Option<ArrowSpec>,
}

/// A line end (§20.1.8.38 `headEnd` / §20.1.8.57 `tailEnd`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ArrowSpec {
    /// §20.1.10.33 `ST_LineEndType`: `triangle`, `stealth`, `diamond`, `oval`, `arrow`.
    pub kind: String,
    /// §20.1.10.35 `ST_LineEndWidth`: `sm`, `med`, `lg`.
    pub w: String,
    /// §20.1.10.34 `ST_LineEndLength`: `sm`, `med`, `lg`.
    pub len: String,
}

/// A video or audio clip shown by a picture (§20.1.3.6 `videoFile` / §20.1.3.1 `audioFile`
/// with the [MS-PPTX] §2.3.2 `p14:media` embedding).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MediaSpec {
    /// The clip's bytes, stored as a media part.
    pub data: Vec<u8>,
    /// File extension (`mp4`, `mp3`, …).
    pub ext: String,
    /// A video (else audio).
    pub video: bool,
}

/// A chart part (§21.2 `c:chartSpace`) and the workbook it takes its data from, which it names
/// as the relationship `rId1`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChartSpec {
    /// The chart part.
    pub xml: Vec<u8>,
    /// The workbook, an `.xlsx` file.
    pub workbook: Vec<u8>,
}

/// Media type of a video or audio extension.
fn clip_type(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "ogv" => "video/ogg",
        "mov" => "video/quicktime",
        "wmv" => "video/x-ms-wmv",
        "avi" => "video/x-msvideo",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "ogg" | "oga" => "audio/ogg",
        "aac" => "audio/aac",
        "flac" => "audio/flac",
        "wma" => "audio/x-ms-wma",
        _ => return None,
    })
}

/// An embedded picture (§19.3.1.37 `pic`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// Encoded image bytes, stored as the media part.
    pub data: Vec<u8>,
    /// File extension: `png`, `jpeg`, `gif`, `bmp`, `tiff`, `emf`, `wmf`.
    pub ext: String,
}

/// What an end of a connector holds on to (§20.1.2.2.36 stCxn, §20.1.2.2.13 endCxn).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectorEnd {
    /// The shape: where it is in the list this one is in.
    pub shape: usize,
    /// Which of its connection sites (§20.1.9.10 cxnLst), from 0.
    pub site: u32,
}

/// A shape, text box or picture.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShapeSpec {
    /// A connector (§19.3.1.19 cxnSp) and what its start and end hold on to.
    pub connector: Option<[Option<ConnectorEnd>; 2]>,
    /// Title and description for people who do not see it (§20.1.2.2.8 cNvPr@title, @descr).
    pub alt: [String; 2],
    /// Columns of the text and the space between them in EMU (§21.1.2.1.1 bodyPr@numCol,
    /// @spcCol).
    pub columns: Option<(u32, i64)>,
    /// Opacity of a gradient or picture fill in 1/1000 % (a colour has its own,
    /// [`Paint::Clear`]).
    pub fill_alpha: Option<i32>,
    /// Shape name (`p:cNvPr/@name`).
    pub name: String,
    /// Left offset in EMU (`a:xfrm/a:off/@x`).
    pub x: i64,
    /// Top offset in EMU (`a:xfrm/a:off/@y`).
    pub y: i64,
    /// Width in EMU (`a:xfrm/a:ext/@cx`).
    pub cx: i64,
    /// Height in EMU (`a:xfrm/a:ext/@cy`).
    pub cy: i64,
    /// Rotation in 60 000ths of a degree (§20.1.10.3 `ST_Angle`).
    pub rot: i32,
    /// Horizontal flip (`a:xfrm/@flipH`).
    pub flip_h: bool,
    /// Vertical flip (`a:xfrm/@flipV`).
    pub flip_v: bool,
    /// Preset geometry (§20.1.10.56 `ST_ShapeType`), `rect` when empty.
    pub geometry: String,
    /// Adjust values of the preset geometry (§20.1.9.5 `avLst`): name and value.
    pub adjust: Vec<(String, i64)>,
    /// `None`: inherited (placeholders) / theme style.
    pub fill: Option<Paint>,
    /// Outline; `None` = inherited / theme style.
    pub line: Option<LineSpec>,
    /// Placeholder role (`p:nvPr/p:ph`); `None` for a free shape.
    pub placeholder: Option<Placeholder>,
    /// Paragraphs of the text body; empty = no text.
    pub text: Vec<ParaSpec>,
    /// `bodyPr/@anchor`: `t`, `ctr` or `b`.
    pub anchor: Option<String>,
    /// Insets of the text left, top, right, bottom in EMU (`bodyPr/@lIns` …); `None`: the
    /// inherited ones.
    pub insets: Option<[i64; 4]>,
    /// The lines are not broken (`bodyPr/@wrap="none"`).
    pub no_wrap: bool,
    /// Direction of the text (§20.1.10.82 `ST_TextVerticalType`); `None`: horizontal.
    pub vertical: Option<String>,
    /// Text warp (§20.1.9.19 `prstTxWarp`), e.g. `textPlain`.
    pub warp: Option<String>,
    /// How text and shape fit each other (§21.1.2.1.1–§21.1.2.1.3); `None` = inherited.
    pub autofit: Option<bo_model::slide::Autofit>,
    /// Picture content: the shape is written as `p:pic` instead of `p:sp`.
    pub picture: Option<Picture>,
    /// What the picture stands for, a package of its own in a `.ppt` ([MS-ODRAW] §2.3.2.23
    /// metroBlob): a shape, a diagram or ink. It is written in place of the picture unless the
    /// shape is in a group.
    pub stands_for: Option<Vec<u8>>,
    /// Crop of the picture left, top, right, bottom in 1/1000 % (§20.1.8.55 `srcRect`).
    pub crop: [i32; 4],
    /// Table content: the shape is written as a `p:graphicFrame` holding an `a:tbl`.
    pub table: Option<TableSpec>,
    /// Custom outline (§20.1.9.8 `custGeom`) in EMU inside the shape's box, over `geometry`.
    pub path: Option<Vec<PathSpec>>,
    /// Where the text stands in `path`: left, top, right, bottom in EMU (§20.1.9.22 `rect`);
    /// `None`: the whole box.
    pub text_area: Option<[i64; 4]>,
    /// Outer shadow (§20.1.8.49 `outerShdw` in `effectLst`).
    pub shadow: Option<ShadowSpec>,
    /// A clip the picture plays (its poster frame is `picture`).
    pub media: Option<MediaSpec>,
    /// A chart instead of a shape.
    pub chart: Option<ChartSpec>,
    /// The groups around the shape (§19.3.1.22 grpSp), outermost first, by a number of their own
    /// on the slide. The shapes of a group follow each other.
    pub group: Vec<u32>,
    /// What the groups that start with this shape are themselves.
    pub group_looks: Vec<GroupSpec>,
    /// Where a click leads (§21.1.2.3.5 hlinkClick): an address out of the file, `#` and a slide
    /// number from 1, a jump of the show (`ppaction://hlinkshowjump?jump=nextslide`, …), a macro
    /// (`ppaction://macro?name=…`) or a program (`ppaction://program?` and its command line). The
    /// last two are kept for the file and never run.
    pub link: Option<String>,
    /// The same for the pointer over it (§21.1.2.3.6 hlinkHover).
    pub hover: Option<String>,
}

/// An outer shadow (§20.1.8.49 `outerShdw`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShadowSpec {
    /// Blur radius in EMU (`blurRad`).
    pub blur: i64,
    /// Distance in EMU (`dist`).
    pub dist: i64,
    /// Direction, clockwise from the x axis in 60 000ths of a degree (`dir`).
    pub dir: i32,
    /// Colour `RRGGBB`.
    pub color: String,
    /// Opacity in 1/1000 % (§20.1.2.3.1 `alpha`).
    pub alpha: i32,
}

/// One path of a custom geometry (§20.1.9.15 `path`), coordinates in EMU from the shape's
/// top-left corner.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PathSpec {
    /// The path is filled (`fill` other than `none`).
    pub fill: bool,
    /// The path is outlined (`stroke`).
    pub stroke: bool,
    /// Segments.
    pub segs: Vec<PathSeg>,
}

/// A path segment (§20.1.9.15 moveTo, lnTo, quadBezTo, cubicBezTo, close).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathSeg {
    /// `moveTo`.
    Move(i64, i64),
    /// `lnTo`.
    Line(i64, i64),
    /// `quadBezTo`: control point, end point.
    Quad(i64, i64, i64, i64),
    /// `cubicBezTo`: two control points, end point.
    Cubic(i64, i64, i64, i64, i64, i64),
    /// `close`.
    Close,
}

/// A table (§21.1.3.13 `tbl`) with direct cell formatting, no table style.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TableSpec {
    /// Table style (§21.1.3.15 `tableStyleId`): what the cells do not say is the style's.
    pub style: Option<String>,
    /// Parts of the style in use: first row, last row, first column, last column, rows and
    /// columns in turn (§21.1.3.15 `tblPr`).
    pub parts: [bool; 6],
    /// Column widths in EMU (§21.1.3.2 `gridCol`).
    pub columns: Vec<i64>,
    /// Rows.
    pub rows: Vec<RowSpec>,
}

/// A table row (§21.1.3.18 `tr`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RowSpec {
    /// Height in EMU.
    pub height: i64,
    /// Cells, one per grid column (merged ones included).
    pub cells: Vec<CellSpec>,
}

/// A table cell (§21.1.3.16 `tc`, §21.1.3.17 `tcPr`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CellSpec {
    /// Columns spanned (`gridSpan`), 1 when not merged.
    pub grid_span: u32,
    /// Rows spanned (`rowSpan`).
    pub row_span: u32,
    /// Merged into the cell on the left (`hMerge`).
    pub h_merge: bool,
    /// Merged into the cell above (`vMerge`).
    pub v_merge: bool,
    /// Fill; `None` = no fill.
    pub fill: Option<String>,
    /// A gradient, pattern or transparent fill, over `fill`; pictures are left out.
    pub paint: Option<Paint>,
    /// Direction of the text (`vert`, §20.1.10.82); `None`: horizontal.
    pub vertical: Option<String>,
    /// Borders left, right, top, bottom (`lnL`, `lnR`, `lnT`, `lnB`); `None` = none.
    pub borders: [Option<LineSpec>; 4],
    /// Margins left, right, top, bottom in EMU (`marL`, `marR`, `marT`, `marB`).
    pub margins: [i64; 4],
    /// `t`, `ctr` or `b`.
    pub anchor: Option<String>,
    /// Paragraphs.
    pub text: Vec<ParaSpec>,
}

/// A paragraph (§21.1.2.2.6 `p`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ParaSpec {
    /// Runs of the paragraph.
    pub runs: Vec<RunSpec>,
    /// Outline level 0–8.
    pub level: u8,
    /// `l`, `ctr`, `r`, `just`.
    pub align: Option<String>,
    /// `Some(true)` = bullet `•`, `Some(false)` = `buNone`, `None` = inherited.
    pub bullet: Option<bool>,
    /// Numbered (§21.1.2.4.1 buAutoNum), over `bullet`.
    pub numbered: bool,
    /// Scheme of the number (§20.1.10.61); `None`, or one the schema does not have:
    /// `arabicPeriod`.
    pub number_scheme: Option<String>,
    /// First number of the sequence (`startAt`), 1–32767.
    pub number_start: Option<i32>,
    /// Left margin in EMU (`pPr/@marL`); `None` = inherited.
    pub margin_left: Option<i64>,
    /// First-line indent in EMU (`pPr/@indent`); `None` = inherited.
    pub indent: Option<i64>,
    /// Bullet character and its font, for `bullet` = `Some(true)`; `None`: `•`.
    pub bullet_char: Option<(String, Option<String>)>,
    /// Bullet colour (§21.1.2.4.4 `buClr`).
    pub bullet_color: Option<String>,
    /// Bullet size in 1/1000 % of the text (§21.1.2.4.9 `buSzPct`).
    pub bullet_size: Option<i32>,
    /// Line spacing (§21.1.2.2.5 `lnSpc`).
    pub line_spacing: Option<Spacing>,
    /// Space before (§21.1.2.2.10 `spcBef`).
    pub space_before: Option<Spacing>,
    /// Space after (§21.1.2.2.9 `spcAft`).
    pub space_after: Option<Spacing>,
}

/// A spacing of lines or paragraphs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spacing {
    /// 1/1000 % of a line (§21.1.2.2.11 `spcPct`).
    Percent(i32),
    /// 1/100 pt (§21.1.2.2.12 `spcPts`).
    Points(i32),
}

impl Spacing {
    fn xml(self, tag: &str) -> String {
        match self {
            Spacing::Percent(v) => {
                let v = v.clamp(0, 13_200_000);
                format!(r#"<a:{tag}><a:spcPct val="{v}"/></a:{tag}>"#)
            }
            Spacing::Points(v) => {
                let v = v.clamp(0, 158_400);
                format!(r#"<a:{tag}><a:spcPts val="{v}"/></a:{tag}>"#)
            }
        }
    }
}

/// §20.1.10.61 ST_TextAutonumberScheme.
const NUMBER_SCHEMES: [&str; 41] = [
    "alphaLcParenBoth",
    "alphaUcParenBoth",
    "alphaLcParenR",
    "alphaUcParenR",
    "alphaLcPeriod",
    "alphaUcPeriod",
    "arabicParenBoth",
    "arabicParenR",
    "arabicPeriod",
    "arabicPlain",
    "romanLcParenBoth",
    "romanUcParenBoth",
    "romanLcParenR",
    "romanUcParenR",
    "romanLcPeriod",
    "romanUcPeriod",
    "circleNumDbPlain",
    "circleNumWdBlackPlain",
    "circleNumWdWhitePlain",
    "arabicDbPeriod",
    "arabicDbPlain",
    "ea1ChsPeriod",
    "ea1ChsPlain",
    "ea1ChtPeriod",
    "ea1ChtPlain",
    "ea1JpnChsDbPeriod",
    "ea1JpnKorPlain",
    "ea1JpnKorPeriod",
    "arabic1Minus",
    "arabic2Minus",
    "hebrew2Minus",
    "thaiAlphaPeriod",
    "thaiAlphaParenR",
    "thaiAlphaParenBoth",
    "thaiNumPeriod",
    "thaiNumParenR",
    "thaiNumParenBoth",
    "hindiAlphaPeriod",
    "hindiNumPeriod",
    "hindiNumParenR",
    "hindiAlpha1Period",
];

/// The autofit child of a `bodyPr`.
fn autofit_xml(fit: Option<&bo_model::slide::Autofit>) -> String {
    use bo_model::slide::Autofit;
    match fit {
        None => String::new(),
        Some(Autofit::None) => "<a:noAutofit/>".to_owned(),
        Some(Autofit::Shape) => "<a:spAutoFit/>".to_owned(),
        Some(Autofit::Normal {
            font_scale,
            ln_spc_reduction,
        }) => {
            let mut a = String::new();
            if let Some(v) = font_scale {
                // §20.1.10.75 ST_TextFontScalePercent: 1–100 %.
                let _ = write!(a, r#" fontScale="{}""#, (*v).clamp(1000, 100_000));
            }
            if let Some(v) = ln_spc_reduction {
                let _ = write!(a, r#" lnSpcReduction="{}""#, (*v).clamp(0, 13_200_000));
            }
            format!("<a:normAutofit{a}/>")
        }
    }
}

/// A text run (§21.1.2.3.8 `r`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RunSpec {
    /// `sngStrike` or `dblStrike` (§21.1.2.3.9 rPr@strike).
    pub strike: Option<String>,
    /// Colour behind the text (§21.1.2.3.4 highlight), `RRGGBB`.
    pub highlight: Option<String>,
    /// `small` or `all` (rPr@cap).
    pub caps: Option<String>,
    /// Space between the characters in hundredths of a point (rPr@spc).
    pub spacing: i32,
    /// The run is an equation, `text` its linear form: content of an `a14:m` ([MS-ODRAWXML]
    /// 2.6) as XML.
    pub omml: Option<String>,
    /// Run text (`a:t`).
    pub text: String,
    /// Bold (`a:rPr/@b`).
    pub bold: bool,
    /// Italic (`a:rPr/@i`).
    pub italic: bool,
    /// Single underline (`a:rPr/@u="sng"`).
    pub underline: bool,
    /// Says that the text is not bold, not italic or not underlined where it would inherit it.
    pub regular: [bool; 3],
    /// Raised or lowered text, 1/1000 % (`a:rPr/@baseline`); 0: neither.
    pub baseline: i32,
    /// A field (§21.1.2.2.4 `fld`) of this type, e.g. `slidenum`; `text` is what it shows.
    pub field: Option<String>,
    /// Hundredths of a point.
    pub size: Option<u32>,
    /// Text colour as `RRGGBB` (`a:solidFill/a:srgbClr`).
    pub color: Option<String>,
    /// Latin typeface (`a:latin/@typeface`).
    pub font: Option<String>,
    /// Where a click on the run leads ([`ShapeSpec::link`]).
    pub link: Option<String>,
    /// The same for the pointer over it (§21.1.2.3.7 hlinkMouseOver).
    pub hover: Option<String>,
    /// Shadow of the letters (§20.1.8.49 `outerShdw`).
    pub shadow: Option<ShadowSpec>,
}

impl RunSpec {
    /// Plain text run.
    pub fn text(s: &str) -> RunSpec {
        RunSpec {
            text: s.to_owned(),
            ..RunSpec::default()
        }
    }
}

impl ParaSpec {
    /// A paragraph of one plain run.
    pub fn plain(s: &str) -> ParaSpec {
        ParaSpec {
            runs: vec![RunSpec::text(s)],
            ..ParaSpec::default()
        }
    }
}

fn hex(c: &str) -> Option<String> {
    let h = c.trim().trim_start_matches('#');
    (h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit())).then(|| h.to_ascii_uppercase())
}

fn solid(c: &str) -> String {
    hex(c).map_or_else(
        || "<a:noFill/>".to_owned(),
        |h| format!(r#"<a:solidFill><a:srgbClr val="{h}"/></a:solidFill>"#),
    )
}

/// The `a:hlinkClick` element (§21.1.2.3.5) of each link of a slide.
type Links = std::collections::BTreeMap<String, String>;

/// Start of the action of a jump of the show.
pub(crate) const SHOW_JUMP: &str = "ppaction://hlinkshowjump?jump=";
/// Splits the sound off a link ([`DeckSpec::sounds`]).
pub const SOUND_MARK: char = '\u{1F}';
/// Start of the action of a custom show.
const CUSTOM_SHOW: &str = "ppaction://customshow?id=";
/// The action that only plays a sound.
const NO_ACTION: &str = "ppaction://noaction";
/// Start of the action of a macro.
const MACRO: &str = "ppaction://macro?name=";
/// Start of a link to a program.
const PROGRAM: &str = "ppaction://program?";
/// Jumps a link of another format may ask for.
const JUMPS: [&str; 6] = [
    "nextslide",
    "previousslide",
    "firstslide",
    "lastslide",
    "lastslideviewed",
    "endshow",
];

/// The `a:hlinkClick` of `link` on a slide of `slides`, its relationship added to `rels`; `None`
/// for a place this deck does not have.
///
/// A link may end with [`SOUND_MARK`] and what it plays: an index into [`DeckSpec::sounds`] or
/// `stop`.
fn link_xml(link: &str, slides: usize, deck: &DeckSpec, rels: &mut Rels) -> Option<String> {
    let Some((link, sound)) = link.split_once(SOUND_MARK) else {
        return target_xml(link, slides, deck, rels);
    };
    let xml = target_xml(link, slides, deck, rels)
        .unwrap_or_else(|| format!(r#"<a:hlinkClick r:id="" action="{NO_ACTION}"/>"#));
    let start = xml.strip_suffix("/>")?;
    // §20.1.2.2.32 snd.
    match sound.parse().ok() {
        Some(i) => match sound_ref(i, deck, rels) {
            Some(s) => Some(format!("{start}><a:snd {s}/></a:hlinkClick>")),
            None => Some(xml),
        },
        None => Some(format!(r#"{start} endSnd="1"/>"#)),
    }
}

fn target_xml(link: &str, slides: usize, deck: &DeckSpec, rels: &mut Rels) -> Option<String> {
    let rid = format!("rId{}", rels.len() + 1);
    if let Some(n) = link.strip_prefix('#') {
        let n = n
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=slides).contains(n))?;
        rels.push(rel(&rid, "slide", &format!("slide{n}.xml")));
        let action = crate::zoom::ACTION_SLIDE_JUMP;
        return Some(format!(r#"<a:hlinkClick r:id="{rid}" action="{action}"/>"#));
    }
    if let Some(name) = link.strip_prefix(MACRO).filter(|n| !n.is_empty()) {
        let name = escape(name);
        return Some(format!(r#"<a:hlinkClick r:id="" action="{MACRO}{name}"/>"#));
    }
    if let Some(path) = link.strip_prefix(PROGRAM).filter(|p| !p.trim().is_empty()) {
        // The target is a URI: a command line has blanks.
        rels.push(rel(&rid, "hyperlink", &path.trim().replace(' ', "%20")));
        let action = PROGRAM.trim_end_matches('?');
        return Some(format!(r#"<a:hlinkClick r:id="{rid}" action="{action}"/>"#));
    }
    if let Some(show) = link.strip_prefix(CUSTOM_SHOW) {
        let id = show.split('&').next()?.parse::<usize>().ok()?;
        let back = if show.ends_with("&return=true") {
            "&amp;return=true"
        } else {
            ""
        };
        return (id < deck.shows.len())
            .then(|| format!(r#"<a:hlinkClick r:id="" action="{CUSTOM_SHOW}{id}{back}"/>"#));
    }
    if link.starts_with("ppaction:") {
        let jump = link.strip_prefix(SHOW_JUMP)?;
        return JUMPS
            .contains(&jump)
            .then(|| format!(r#"<a:hlinkClick r:id="" action="{SHOW_JUMP}{jump}"/>"#));
    }
    rels.push(rel(&rid, "hyperlink", link));
    Some(format!(r#"<a:hlinkClick r:id="{rid}"/>"#))
}

/// The elements of a click (`a:hlinkClick`) and of the pointer over it, called `over`.
fn link_elements(
    link: Option<&String>,
    hover: Option<&String>,
    over: &str,
    links: &Links,
) -> String {
    let of = |l: Option<&String>| l.and_then(|l| links.get(l)).map_or("", String::as_str);
    format!("{}{}", of(link), of(hover).replace("a:hlinkClick", over))
}

/// Title and description as attributes of a `p:cNvPr` (§20.1.2.2.8).
fn alt_attrs(alt: &[String; 2]) -> String {
    let mut a = String::new();
    for (k, v) in ["title", "descr"].iter().zip(alt) {
        if !v.is_empty() {
            let _ = write!(a, r#" {k}="{}""#, escape(v));
        }
    }
    a
}

/// `p:cNvPr` (§20.1.2.2.8) of a shape with its links.
fn c_nv_pr(id: u32, name: &str, s: &ShapeSpec, links: &Links) -> String {
    let mut l = link_elements(s.link.as_ref(), s.hover.as_ref(), "a:hlinkHover", links);
    if s.media.is_some() && s.link.is_none() {
        // A click on a clip plays it.
        l.insert_str(0, r#"<a:hlinkClick r:id="" action="ppaction://media"/>"#);
    }
    let a = alt_attrs(&s.alt);
    if l.is_empty() {
        return format!(r#"<p:cNvPr id="{id}" name="{name}"{a}/>"#);
    }
    format!(r#"<p:cNvPr id="{id}" name="{name}"{a}>{l}</p:cNvPr>"#)
}

/// Attributes and children of the properties of a run (§21.1.2.3.9 `rPr`), its link left out.
/// An `a:effectLst` with the shadow; algn tl, it does not turn with the shape.
fn shadow_xml(sh: &ShadowSpec) -> Option<String> {
    let c = hex(&sh.color)?;
    Some(format!(
        r#"<a:effectLst><a:outerShdw blurRad="{}" dist="{}" dir="{}" algn="tl" rotWithShape="0"><a:srgbClr val="{c}"><a:alpha val="{}"/></a:srgbClr></a:outerShdw></a:effectLst>"#,
        sh.blur.clamp(0, 2_147_483_647),
        sh.dist.clamp(0, 2_147_483_647),
        sh.dir.rem_euclid(21_600_000),
        sh.alpha.clamp(0, 100_000)
    ))
}

pub(crate) fn run_props(r: &RunSpec) -> (String, String) {
    let mut a = String::new();
    if let Some(sz) = r.size {
        // §21.1.10.72: 1–4000 pt.
        let _ = write!(a, r#" sz="{}""#, sz.clamp(100, 400_000));
    }
    for (on, off, yes, no) in [
        (r.bold, r.regular[0], r#" b="1""#, r#" b="0""#),
        (r.italic, r.regular[1], r#" i="1""#, r#" i="0""#),
        (r.underline, r.regular[2], r#" u="sng""#, r#" u="none""#),
    ] {
        if on {
            a.push_str(yes);
        } else if off {
            a.push_str(no);
        }
    }
    if let Some(s) = r.strike.as_deref() {
        let _ = write!(a, r#" strike="{}""#, escape(s));
    }
    if let Some(c) = r.caps.as_deref() {
        let _ = write!(a, r#" cap="{}""#, escape(c));
    }
    if r.spacing != 0 {
        // §20.1.10.74 ST_TextPoint.
        let _ = write!(a, r#" spc="{}""#, r.spacing.clamp(-400_000, 400_000));
    }
    if r.baseline != 0 {
        let _ = write!(a, r#" baseline="{}""#, r.baseline.clamp(-100_000, 100_000));
    }
    let mut kids = String::new();
    if let Some(c) = r.color.as_deref().and_then(hex) {
        let _ = write!(kids, r#"<a:solidFill><a:srgbClr val="{c}"/></a:solidFill>"#);
    }
    if let Some(s) = &r.shadow {
        // Before the fonts in CT_TextCharacterProperties.
        kids.push_str(&shadow_xml(s).unwrap_or_default());
    }
    if let Some(c) = r.highlight.as_deref().and_then(hex) {
        let _ = write!(kids, r#"<a:highlight><a:srgbClr val="{c}"/></a:highlight>"#);
    }
    if let Some(f) = r.font.as_deref().filter(|f| !f.is_empty()) {
        let _ = write!(kids, r#"<a:latin typeface="{}"/>"#, escape(f));
    }
    (a, kids)
}

/// An equation of a paragraph ([MS-ODRAWXML] 2.6 `m`), its math the content.
const EQUATION: &str = "<a14:m>";

fn run_xml(r: &RunSpec, links: &Links) -> String {
    if let Some(m) = &r.omml {
        return format!("{EQUATION}{m}</a14:m>");
    }
    let (own, mut kids) = run_props(r);
    let a = format!(r#" lang="vi-VN"{own} dirty="0""#);
    // §21.1.2.3.5 hlinkClick, §21.1.2.3.7 hlinkMouseOver, after the fonts in
    // CT_TextCharacterProperties.
    let (click, over) = (r.link.as_ref(), r.hover.as_ref());
    kids.push_str(&link_elements(click, over, "a:hlinkMouseOver", links));
    if let Some(f) = &r.field {
        return format!(
            r#"<a:fld id="{{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}}" type="{}"><a:rPr{a}>{kids}</a:rPr><a:t>{}</a:t></a:fld>"#,
            escape(f),
            escape(&r.text)
        );
    }
    // Line breaks inside a paragraph become `a:br` (§21.1.2.2.1).
    let mut out = String::new();
    for (i, part) in r.text.split(['\u{2028}', '\u{b}']).enumerate() {
        if i > 0 {
            let _ = write!(out, "<a:br><a:rPr{a}/></a:br>");
        }
        if !part.is_empty() || i == 0 {
            let _ = write!(
                out,
                "<a:r><a:rPr{a}>{kids}</a:rPr><a:t>{}</a:t></a:r>",
                escape(part)
            );
        }
    }
    out
}

/// Attributes and children of the properties of a paragraph (§21.1.2.2.7 `pPr`), its level left
/// out, in the order of the schema.
pub(crate) fn para_props(p: &ParaSpec) -> (String, String) {
    let mut attrs = String::new();
    if let Some(al) = p.align.as_deref() {
        if matches!(al, "l" | "ctr" | "r" | "just" | "dist") {
            let _ = write!(attrs, r#" algn="{al}""#);
        }
    }
    // §20.1.10.73 ST_TextMargin, §20.1.10.72 ST_TextIndent.
    if let Some(m) = p.margin_left {
        let _ = write!(attrs, r#" marL="{}""#, m.clamp(0, 51_206_400));
    }
    if let Some(i) = p.indent {
        let _ = write!(attrs, r#" indent="{}""#, i.clamp(-51_206_400, 51_206_400));
    }
    let mut kids = String::new();
    for (v, tag) in [
        (p.line_spacing, "lnSpc"),
        (p.space_before, "spcBef"),
        (p.space_after, "spcAft"),
    ] {
        if let Some(v) = v {
            kids.push_str(&v.xml(tag));
        }
    }
    if p.numbered || p.bullet == Some(true) {
        if let Some(c) = p.bullet_color.as_deref().and_then(hex) {
            let _ = write!(kids, r#"<a:buClr><a:srgbClr val="{c}"/></a:buClr>"#);
        }
        if let Some(v) = p.bullet_size {
            // §20.1.10.76 ST_TextBulletSizePercent: 25–400 %.
            let v = v.clamp(25_000, 400_000);
            let _ = write!(kids, r#"<a:buSzPct val="{v}"/>"#);
        }
    }
    match p.bullet {
        _ if p.numbered => {
            let scheme = p
                .number_scheme
                .as_deref()
                .filter(|s| NUMBER_SCHEMES.contains(s))
                .unwrap_or("arabicPeriod");
            let start = p
                .number_start
                .filter(|n| (1..=32_767).contains(n))
                .map(|n| format!(r#" startAt="{n}""#))
                .unwrap_or_default();
            let _ = write!(
                kids,
                r#"<a:buFont typeface="+mj-lt"/><a:buAutoNum type="{scheme}"{start}/>"#
            );
        }
        Some(true) => {
            let (c, font) = p
                .bullet_char
                .as_ref()
                .map_or(("•", Some("Arial")), |(c, f)| (c.as_str(), f.as_deref()));
            if let Some(f) = font.filter(|f| !f.is_empty()) {
                let _ = write!(kids, r#"<a:buFont typeface="{}"/>"#, escape(f));
            }
            let _ = write!(kids, r#"<a:buChar char="{}"/>"#, escape(c));
        }
        Some(false) => kids.push_str("<a:buNone/>"),
        None => {}
    }
    (attrs, kids)
}

fn para_xml(p: &ParaSpec, links: &Links) -> String {
    let (own, bullet) = para_props(p);
    let attrs = if p.level > 0 {
        format!(r#" lvl="{}"{own}"#, p.level.min(8))
    } else {
        own
    };
    let ppr = if attrs.is_empty() && bullet.is_empty() {
        String::new()
    } else if bullet.is_empty() {
        format!("<a:pPr{attrs}/>")
    } else {
        format!("<a:pPr{attrs}>{bullet}</a:pPr>")
    };
    let runs: String = p.runs.iter().map(|r| run_xml(r, links)).collect();
    format!(r#"<a:p>{ppr}{runs}<a:endParaRPr lang="vi-VN" dirty="0"/></a:p>"#)
}

fn xfrm(s: &ShapeSpec) -> String {
    let mut a = String::new();
    if s.rot != 0 {
        let _ = write!(a, r#" rot="{}""#, s.rot.rem_euclid(21_600_000));
    }
    if s.flip_h {
        a.push_str(r#" flipH="1""#);
    }
    if s.flip_v {
        a.push_str(r#" flipV="1""#);
    }
    format!(
        r#"<a:xfrm{a}><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm>"#,
        s.x,
        s.y,
        s.cx.max(0),
        s.cy.max(0)
    )
}

fn geometry(s: &ShapeSpec) -> String {
    if let Some(paths) = s.path.as_ref().filter(|p| !p.is_empty()) {
        // §20.1.9.8 custGeom: avLst, gdLst, ahLst, cxnLst, rect, pathLst in schema order.
        // The path is as large as the box: a coordinate of the rect is one of the shape.
        let [l, t, r, b] = s.text_area.map_or_else(
            || ["l", "t", "r", "b"].map(str::to_owned),
            |v| v.map(|v| v.to_string()),
        );
        let mut out = format!(
            r#"<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="{l}" t="{t}" r="{r}" b="{b}"/><a:pathLst>"#,
        );
        for p in paths {
            let _ = write!(
                out,
                r#"<a:path w="{}" h="{}"{}{}>"#,
                s.cx.max(1),
                s.cy.max(1),
                if p.fill { "" } else { r#" fill="none""# },
                if p.stroke { "" } else { r#" stroke="0""# }
            );
            for seg in &p.segs {
                let pt = |x: i64, y: i64| format!(r#"<a:pt x="{x}" y="{y}"/>"#);
                match *seg {
                    PathSeg::Move(x, y) => {
                        let _ = write!(out, "<a:moveTo>{}</a:moveTo>", pt(x, y));
                    }
                    PathSeg::Line(x, y) => {
                        let _ = write!(out, "<a:lnTo>{}</a:lnTo>", pt(x, y));
                    }
                    PathSeg::Quad(a, b, x, y) => {
                        let _ = write!(out, "<a:quadBezTo>{}{}</a:quadBezTo>", pt(a, b), pt(x, y));
                    }
                    PathSeg::Cubic(a, b, c, d, x, y) => {
                        let _ = write!(
                            out,
                            "<a:cubicBezTo>{}{}{}</a:cubicBezTo>",
                            pt(a, b),
                            pt(c, d),
                            pt(x, y)
                        );
                    }
                    PathSeg::Close => out.push_str("<a:close/>"),
                }
            }
            out.push_str("</a:path>");
        }
        out.push_str("</a:pathLst></a:custGeom>");
        return out;
    }
    let g = if s.geometry.is_empty() {
        "rect"
    } else {
        s.geometry.as_str()
    };
    format!(
        r#"<a:prstGeom prst="{}">{}</a:prstGeom>"#,
        escape(g),
        if s.adjust.is_empty() {
            "<a:avLst/>".to_owned()
        } else {
            let gd =
                |(n, v): &(String, i64)| format!(r#"<a:gd name="{}" fmla="val {v}"/>"#, escape(n));
            let all: String = s.adjust.iter().map(gd).collect();
            format!("<a:avLst>{all}</a:avLst>")
        }
    )
}

/// A table cell (§21.1.3.16 `tc`): its text body and `tcPr` (margins, anchor, borders in
/// the schema's order `lnL lnR lnT lnB`, then the fill).
fn cell_xml(c: &CellSpec, styled: bool, links: &Links) -> String {
    let mut a = String::new();
    if c.grid_span > 1 {
        let _ = write!(a, r#" gridSpan="{}""#, c.grid_span);
    }
    if c.row_span > 1 {
        let _ = write!(a, r#" rowSpan="{}""#, c.row_span);
    }
    if c.h_merge {
        a.push_str(r#" hMerge="1""#);
    }
    if c.v_merge {
        a.push_str(r#" vMerge="1""#);
    }
    let paras: String = if c.text.is_empty() {
        r#"<a:p><a:endParaRPr lang="vi-VN" dirty="0"/></a:p>"#.to_owned()
    } else {
        c.text.iter().map(|p| para_xml(p, links)).collect()
    };
    let [l, r, t, b] = c.margins.map(|m| m.clamp(0, 51_206_400));
    let anchor = c
        .anchor
        .as_deref()
        .filter(|a| matches!(*a, "t" | "ctr" | "b"))
        .map(|a| format!(r#" anchor="{a}""#))
        .unwrap_or_default();
    let mut pr = String::new();
    for (tag, ln) in ["lnL", "lnR", "lnT", "lnB"].iter().zip(&c.borders) {
        match ln
            .as_ref()
            .and_then(|l| Some((l.color.as_deref().and_then(hex)?, l)))
        {
            Some((col, LineSpec { width: w, dash, .. })) => {
                let dash = dash.as_ref().map_or_else(String::new, |d| {
                    format!(r#"<a:prstDash val="{}"/>"#, escape(d))
                });
                let _ = write!(
                    pr,
                    r#"<a:{tag} w="{}"><a:solidFill><a:srgbClr val="{col}"/></a:solidFill>{dash}</a:{tag}>"#,
                    (*w).clamp(0, 20_116_800)
                );
            }
            None if styled => {}
            None => {
                let _ = write!(pr, "<a:{tag}><a:noFill/></a:{tag}>");
            }
        }
    }
    let paint = c
        .paint
        .as_ref()
        .filter(|p| !matches!(p, Paint::Picture { .. }));
    match (paint, c.fill.as_deref()) {
        (Some(p), _) => pr.push_str(&paint_xml(p, None)),
        (None, Some(f)) => pr.push_str(&solid(f)),
        (None, None) if styled => {}
        (None, None) => pr.push_str("<a:noFill/>"),
    }
    let vert = c
        .vertical
        .as_ref()
        .map(|v| format!(r#" vert="{}""#, escape(v)))
        .unwrap_or_default();
    format!(
        r#"<a:tc{a}><a:txBody><a:bodyPr/><a:lstStyle/>{paras}</a:txBody><a:tcPr marL="{l}" marR="{r}" marT="{t}" marB="{b}"{vert}{anchor}>{pr}</a:tcPr></a:tc>"#
    )
}

/// A table frame (§19.3.1.21 `graphicFrame`, §21.1.3.13 `tbl`).
fn table_xml(nv: &str, s: &ShapeSpec, t: &TableSpec, links: &Links) -> String {
    let mut grid = String::new();
    for w in &t.columns {
        let _ = write!(grid, r#"<a:gridCol w="{}"/>"#, (*w).max(0));
    }
    let mut rows = String::new();
    for r in &t.rows {
        let _ = write!(rows, r#"<a:tr h="{}">"#, r.height.max(0));
        for c in r.cells.iter().take(t.columns.len()) {
            rows.push_str(&cell_xml(c, t.style.is_some(), links));
        }
        // Every row has a cell for every grid column (§21.1.3.18).
        for _ in r.cells.len()..t.columns.len() {
            rows.push_str(&cell_xml(&CellSpec::default(), t.style.is_some(), links));
        }
        rows.push_str("</a:tr>");
    }
    let style = t.style.as_ref().map_or_else(
        || "<a:tblPr/>".to_owned(),
        |id| {
            let names = [
                "firstRow", "lastRow", "firstCol", "lastCol", "bandRow", "bandCol",
            ];
            let mut parts = String::new();
            for (name, _) in names.iter().zip(t.parts).filter(|(_, on)| *on) {
                let _ = write!(parts, r#" {name}="1""#);
            }
            format!(
                "<a:tblPr{parts}><a:tableStyleId>{}</a:tableStyleId></a:tblPr>",
                escape(id)
            )
        },
    );
    format!(
        r#"<p:graphicFrame><p:nvGraphicFramePr>{nv}<p:cNvGraphicFramePr><a:graphicFrameLocks noGrp="1"/></p:cNvGraphicFramePr><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl>{style}<a:tblGrid>{grid}</a:tblGrid>{rows}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#,
        s.x,
        s.y,
        s.cx.max(0),
        s.cy.max(0)
    )
}

/// The fill element of a paint; `rid` is the relationship of its picture.
pub(crate) fn paint_xml(p: &Paint, rid: Option<&str>) -> String {
    match p {
        Paint::None => "<a:noFill/>".to_owned(),
        Paint::Solid(c) => solid(c),
        Paint::Clear(c, alpha) => hex(c).map_or_else(
            || "<a:noFill/>".to_owned(),
            |h| {
                let v = (*alpha).clamp(0, 100_000);
                format!(
                    r#"<a:solidFill><a:srgbClr val="{h}"><a:alpha val="{v}"/></a:srgbClr></a:solidFill>"#
                )
            },
        ),
        Paint::Gradient(g) => gradient_xml(g),
        Paint::Pattern { preset, fg, bg } => match (hex(fg), hex(bg)) {
            (Some(fg), Some(bg)) => format!(
                r#"<a:pattFill prst="{}"><a:fgClr><a:srgbClr val="{fg}"/></a:fgClr><a:bgClr><a:srgbClr val="{bg}"/></a:bgClr></a:pattFill>"#,
                escape(preset)
            ),
            _ => String::new(),
        },
        Paint::Picture { tile, .. } => rid.map_or_else(String::new, |rid| {
            let how = if *tile {
                r#"<a:tile tx="0" ty="0" sx="100000" sy="100000" flip="none" algn="tl"/>"#
            } else {
                "<a:stretch><a:fillRect/></a:stretch>"
            };
            format!(r#"<a:blipFill><a:blip r:embed="{rid}"/>{how}</a:blipFill>"#)
        }),
    }
}

/// How a shape is written.
#[derive(Clone, Copy, Default)]
struct Refs<'a> {
    /// Relationship of the picture.
    picture: Option<&'a str>,
    /// Relationship of the chart.
    chart: Option<&'a str>,
    /// Relationship of the picture of the fill.
    fill: Option<&'a str>,
    /// Relationships of the clip: link and embedding.
    clip: Option<(&'a str, &'a str)>,
    /// On a master.
    master: bool,
}

fn shape_xml(
    id: u32,
    s: &ShapeSpec,
    Refs {
        picture: rid,
        chart,
        fill: fill_rid,
        clip,
        master,
    }: Refs<'_>,
    links: &Links,
) -> String {
    let name = if s.name.is_empty() {
        format!("Shape {id}")
    } else {
        s.name.clone()
    };
    let nv = c_nv_pr(id, &escape(&name), s, links);
    if let Some(t) = &s.table {
        return table_xml(&nv, s, t, links);
    }
    if let Some(rid) = chart {
        // §19.3.1.21 graphicFrame with a §21.2.2.27 chart.
        return format!(
            r#"<p:graphicFrame><p:nvGraphicFramePr>{nv}<p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></p:xfrm><a:graphic><a:graphicData uri="{NS_CHART}"><c:chart xmlns:c="{NS_CHART}" r:id="{rid}"/></a:graphicData></a:graphic></p:graphicFrame>"#,
            s.x,
            s.y,
            s.cx.max(0),
            s.cy.max(0)
        );
    }
    let mut sp_pr = format!("{}{}", xfrm(s), geometry(s));
    if let Some(p) = &s.fill {
        let mut paint = paint_xml(p, fill_rid);
        if let Some(a) = s.fill_alpha.map(|a| a.clamp(0, 100_000)) {
            // §20.1.8.4 alphaModFix of the picture, §20.1.2.3.1 alpha of every stop.
            paint = match (p, fill_rid) {
                (Paint::Picture { .. }, Some(rid)) => paint.replacen(
                    &format!(r#"<a:blip r:embed="{rid}"/>"#),
                    &format!(r#"<a:blip r:embed="{rid}"><a:alphaModFix amt="{a}"/></a:blip>"#),
                    1,
                ),
                (Paint::Gradient(_), _) => paint.replace(
                    r#""/></a:gs>"#,
                    &format!(r#""><a:alpha val="{a}"/></a:srgbClr></a:gs>"#),
                ),
                _ => paint,
            };
        }
        sp_pr.push_str(&paint);
    }
    if let Some(l) = &s.line {
        match l.color.as_deref().and_then(hex) {
            Some(c) => {
                // §20.1.2.2.24 ln: fill, prstDash, headEnd, tailEnd in schema order.
                let mut ln = format!(r#"<a:solidFill><a:srgbClr val="{c}"/></a:solidFill>"#);
                if !l.own_dash.is_empty() {
                    ln.push_str("<a:custDash>");
                    for (d, sp) in &l.own_dash {
                        let _ = write!(ln, r#"<a:ds d="{d}" sp="{sp}"/>"#);
                    }
                    ln.push_str("</a:custDash>");
                } else if let Some(d) = &l.dash {
                    let _ = write!(ln, r#"<a:prstDash val="{}"/>"#, escape(d));
                }
                for (tag, end) in [("headEnd", &l.head), ("tailEnd", &l.tail)] {
                    if let Some(a) = end {
                        let _ = write!(
                            ln,
                            r#"<a:{tag} type="{}" w="{}" len="{}"/>"#,
                            escape(&a.kind),
                            escape(&a.w),
                            escape(&a.len)
                        );
                    }
                }
                let _ = write!(
                    sp_pr,
                    r#"<a:ln w="{}">{ln}</a:ln>"#,
                    l.width.clamp(0, 20_116_800)
                );
            }
            None => sp_pr.push_str("<a:ln><a:noFill/></a:ln>"),
        }
    }
    if let Some(sh) = &s.shadow {
        // §20.1.8.26 effectLst after the outline.
        sp_pr.push_str(&shadow_xml(sh).unwrap_or_default());
    }
    if let (Some(pic), Some(rid)) = (&s.picture, rid) {
        let _ = pic;
        // §19.3.1.33 nvPr: the clip link, then the p14:media extension embedding it.
        let nv_pr = match (clip, &s.media) {
            (Some((link, embed)), Some(m)) => format!(
                r#"<p:nvPr><a:{} r:link="{link}"/><p:extLst><p:ext uri="{{DAA4B4D4-6D71-4841-9C94-3DE7FCFB9230}}"><p14:media xmlns:p14="http://schemas.microsoft.com/office/powerpoint/2010/main" r:embed="{embed}"/></p:ext></p:extLst></p:nvPr>"#,
                if m.video { "videoFile" } else { "audioFile" }
            ),
            _ => "<p:nvPr/>".to_owned(),
        };
        let crop = if s.crop == [0; 4] {
            String::new()
        } else {
            let [l, t, r, b] = s.crop;
            format!(r#"<a:srcRect l="{l}" t="{t}" r="{r}" b="{b}"/>"#)
        };
        return format!(
            r#"<p:pic><p:nvPicPr>{nv}<p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr>{nv_pr}</p:nvPicPr><p:blipFill><a:blip r:embed="{rid}"/>{crop}<a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>{sp_pr}</p:spPr></p:pic>"#
        );
    }
    if let Some(ends) = s.connector.filter(|_| s.text.is_empty()) {
        let mut held = String::new();
        // As the shapes of a list are numbered in [`shapes_of`].
        let first = if master { 4 } else { 2 };
        for (tag, end) in ["stCxn", "endCxn"].iter().zip(ends) {
            if let Some(e) = end {
                let (id, idx) = (e.shape.saturating_add(first), e.site);
                let _ = write!(held, r#"<a:{tag} id="{id}" idx="{idx}"/>"#);
            }
        }
        return format!(
            "<p:cxnSp><p:nvCxnSpPr>{nv}<p:cNvCxnSpPr>{held}</p:cNvCxnSpPr><p:nvPr/></p:nvCxnSpPr><p:spPr>{sp_pr}</p:spPr></p:cxnSp>"
        );
    }
    let locks = s.placeholder.is_some();
    let ph = s.placeholder.map_or("", |p| p.xml(master));
    let c_nv_sp = if locks {
        r#"<p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr>"#
    } else if s.text.is_empty() {
        "<p:cNvSpPr/>"
    } else {
        r#"<p:cNvSpPr txBox="1"/>"#
    };
    // Without text the body still says how text typed later stands and whether the shape grows.
    let says_nothing =
        s.text.is_empty() && s.anchor.is_none() && s.autofit.is_none() && s.insets.is_none();
    let tx = if says_nothing && s.placeholder.is_none() {
        String::new()
    } else {
        let anchor = s
            .anchor
            .as_deref()
            .filter(|a| matches!(*a, "t" | "ctr" | "b"))
            .map(|a| format!(r#" anchor="{a}""#))
            .unwrap_or_default();
        let mut wrap = String::new();
        if let Some(v) = &s.vertical {
            let _ = write!(wrap, r#" vert="{}""#, escape(v));
        }
        if s.no_wrap {
            wrap.push_str(r#" wrap="none""#);
        } else if s.placeholder.is_none() {
            wrap.push_str(r#" wrap="square""#);
        }
        if let Some([l, t, r, b]) = s.insets.map(|i| i.map(|v| v.clamp(0, 51_206_400))) {
            let _ = write!(wrap, r#" lIns="{l}" tIns="{t}" rIns="{r}" bIns="{b}""#);
        }
        if let Some((n, gap)) = s.columns {
            let _ = write!(
                wrap,
                r#" numCol="{}" spcCol="{}""#,
                n.clamp(1, 16),
                gap.clamp(0, 2_147_483_647)
            );
        }
        if s.placeholder.is_none() {
            wrap.push_str(r#" rtlCol="0""#);
        }
        let paras: String = if s.text.is_empty() {
            r#"<a:p><a:endParaRPr lang="vi-VN" dirty="0"/></a:p>"#.to_owned()
        } else {
            s.text.iter().map(|p| para_xml(p, links)).collect()
        };
        let warp = s.warp.as_deref().map_or_else(String::new, |w| {
            format!(
                r#"<a:prstTxWarp prst="{}"><a:avLst/></a:prstTxWarp>"#,
                escape(w)
            )
        });
        let fit = warp + &autofit_xml(s.autofit.as_ref());
        format!("<p:txBody><a:bodyPr{wrap}{anchor}>{fit}</a:bodyPr><a:lstStyle/>{paras}</p:txBody>")
    };
    format!(
        "<p:sp><p:nvSpPr>{nv}{c_nv_sp}<p:nvPr>{ph}</p:nvPr></p:nvSpPr><p:spPr>{sp_pr}</p:spPr>{tx}</p:sp>"
    )
}

fn rels_xml(rels: &[(String, String, String)]) -> Vec<u8> {
    let mut s = format!(
        r#"{DECL}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#
    );
    for (id, ty, target) in rels {
        // §21.1.2.3.5: the address of a hyperlink is outside the package.
        let mode = if ty == "hyperlink" {
            r#" TargetMode="External""#
        } else {
            ""
        };
        let ty = if ty.contains("://") {
            ty.clone()
        } else {
            format!("{REL}{ty}")
        };
        let _ = write!(
            s,
            r#"<Relationship Id="{id}" Type="{ty}" Target="{}"{mode}/>"#,
            escape(target)
        );
    }
    s.push_str("</Relationships>");
    s.into_bytes()
}

/// The links of `s` and in its text, its table included.
fn link_targets(s: &ShapeSpec) -> impl Iterator<Item = &String> {
    let cells = s
        .table
        .iter()
        .flat_map(|t| &t.rows)
        .flat_map(|r| &r.cells)
        .flat_map(|c| &c.text);
    s.text
        .iter()
        .chain(cells)
        .flat_map(|p| &p.runs)
        .flat_map(|r| r.link.iter().chain(&r.hover))
        .chain(&s.link)
        .chain(&s.hover)
        .filter(|l| !l.trim().is_empty())
}

/// The groups around `s`; a placeholder or table is never in one (§19.3.1.36 ph,
/// §20.1.2.2.19 graphicFrameLocks@noGrp).
fn groups_of(s: &ShapeSpec) -> &[u32] {
    /// Levels kept.
    const DEEPEST: usize = 16;
    if s.placeholder.is_some() || s.table.is_some() {
        return &[];
    }
    &s.group[..s.group.len().min(DEEPEST)]
}

/// The box around `shapes` as they stand, turned ones included: left, top, width, height.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn bounds<'a>(shapes: impl Iterator<Item = &'a ShapeSpec>) -> [i64; 4] {
    let mut b: Option<[f64; 4]> = None;
    for s in shapes {
        let (hw, hh) = (s.cx.max(0) as f64 / 2.0, s.cy.max(0) as f64 / 2.0);
        let (sn, cs) = (f64::from(s.rot) / 60_000.0).to_radians().sin_cos();
        let (w, h) = (hw * cs.abs() + hh * sn.abs(), hw * sn.abs() + hh * cs.abs());
        let (mx, my) = (s.x as f64 + hw, s.y as f64 + hh);
        let c = [mx - w, my - h, mx + w, my + h];
        b = Some(b.map_or(c, |b| {
            [
                b[0].min(c[0]),
                b[1].min(c[1]),
                b[2].max(c[2]),
                b[3].max(c[3]),
            ]
        }));
    }
    let [l, t, r, bottom] = b.unwrap_or_default().map(|v| v.round() as i64);
    [l, t, r - l, bottom - t]
}

/// What a group of shapes is itself.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GroupSpec {
    /// Its number in [`ShapeSpec::group`].
    pub number: u32,
    /// Its name; empty: one is made.
    pub name: String,
    /// Title and what it shows in words (§20.1.2.2.8 cNvPr@title, @descr).
    pub alt: [String; 2],
    /// Its box in EMU: left, top, width, height; `None`: the box around its shapes.
    pub frame: Option<[i64; 4]>,
}

/// The start of a group (§19.3.1.22 grpSp) whose children keep the slide's coordinates
/// (§20.1.7.2 chExt, §20.1.7.3 chOff equal to the group's own box).
fn group_head(id: u32, look: Option<&GroupSpec>, around: [i64; 4]) -> String {
    let [x, y, cx, cy] = look.and_then(|g| g.frame).unwrap_or(around);
    let name = match look {
        Some(g) if !g.name.is_empty() => escape(&g.name),
        _ => format!("Group {id}"),
    };
    let alt = look.map_or_else(String::new, |g| alt_attrs(&g.alt));
    format!(
        r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="{id}" name="{name}"{alt}/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/><a:chOff x="{x}" y="{y}"/><a:chExt cx="{cx}" cy="{cy}"/></a:xfrm></p:grpSpPr>"#
    )
}

fn rel(id: &str, ty: &str, target: &str) -> (String, String, String) {
    (id.to_owned(), ty.to_owned(), target.to_owned())
}

/// The colours of the built-in theme: dark 1, light 1, dark 2, light 2, six accents, hyperlink,
/// followed hyperlink.
const COLORS: [&str; 12] = [
    "000000", "FFFFFF", "1F3864", "E7E6E6", "4472C4", "ED7D31", "A5A5A5", "FFC000", "5B9BD5",
    "70AD47", "0563C1", "954F72",
];

fn theme(name: &str, spec: Option<&MasterSpec>) -> String {
    let own = spec.and_then(|m| m.colors.as_ref());
    let color = |i: usize| {
        own.and_then(|c| hex(&c[i]))
            .unwrap_or_else(|| COLORS[i].to_owned())
    };
    let base = |n: &str, sys: &str, i: usize| {
        let v = color(i);
        if v == COLORS[i] {
            format!(r#"<a:{n}><a:sysClr val="{sys}" lastClr="{v}"/></a:{n}>"#)
        } else {
            format!(r#"<a:{n}><a:srgbClr val="{v}"/></a:{n}>"#)
        }
    };
    let font = |f: Option<&String>, or: &str| {
        escape(f.filter(|f| !f.is_empty()).map_or(or, String::as_str))
    };
    let major = font(spec.and_then(|m| m.major_font.as_ref()), "Calibri Light");
    let minor = font(spec.and_then(|m| m.minor_font.as_ref()), "Calibri");
    let clr = |n: &str, i: usize| format!(r#"<a:{n}><a:srgbClr val="{}"/></a:{n}>"#, color(i));
    let ln = |w: u32| {
        format!(
            r#"<a:ln w="{w}" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/><a:miter lim="800000"/></a:ln>"#
        )
    };
    format!(
        r#"{DECL}<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="{name}"><a:themeElements><a:clrScheme name="{name}">{dk1}{lt1}{dk2}{lt2}{a1}{a2}{a3}{a4}{a5}{a6}{h}{fh}</a:clrScheme><a:fontScheme name="{name}"><a:majorFont><a:latin typeface="{major}"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont><a:minorFont><a:latin typeface="{minor}"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme><a:fmtScheme name="{name}"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"><a:tint val="50000"/></a:schemeClr></a:solidFill><a:solidFill><a:schemeClr val="phClr"><a:shade val="80000"/></a:schemeClr></a:solidFill></a:fillStyleLst><a:lnStyleLst>{l1}{l2}{l3}</a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:solidFill><a:schemeClr val="phClr"><a:tint val="95000"/></a:schemeClr></a:solidFill><a:solidFill><a:schemeClr val="phClr"><a:tint val="93000"/></a:schemeClr></a:solidFill></a:bgFillStyleLst></a:fmtScheme></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>"#,
        dk1 = base("dk1", "windowText", 0),
        lt1 = base("lt1", "window", 1),
        dk2 = clr("dk2", 2),
        lt2 = clr("lt2", 3),
        a1 = clr("accent1", 4),
        a2 = clr("accent2", 5),
        a3 = clr("accent3", 6),
        a4 = clr("accent4", 7),
        a5 = clr("accent5", 8),
        a6 = clr("accent6", 9),
        h = clr("hlink", 10),
        fh = clr("folHlink", 11),
        l1 = ln(6350),
        l2 = ln(12700),
        l3 = ln(19050),
    )
}

#[allow(clippy::too_many_arguments)]
fn ph_shape(
    id: u32,
    name: &str,
    ph: &str,
    x: i64,
    y: i64,
    cx: i64,
    cy: i64,
    anchor: &str,
    list: &str,
) -> String {
    let list = if list.is_empty() {
        "<a:lstStyle/>".to_owned()
    } else {
        format!("<a:lstStyle>{list}</a:lstStyle>")
    };
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr>{ph}</p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr vert="horz" lIns="91440" tIns="45720" rIns="91440" bIns="45720" rtlCol="0"{anchor}><a:normAutofit/></a:bodyPr>{list}<a:p><a:endParaRPr lang="vi-VN"/></a:p></p:txBody></p:sp>"#
    )
}

/// `n` hundred-thousandths of `v`: the boxes of the layouts, measured on the slides of the
/// reference presentation app.
fn part(v: i64, n: i64) -> i64 {
    (v * n + 50_000) / 100_000
}

/// The placeholder of `spec` with this role.
fn own_box(spec: Option<&MasterSpec>, ph: Placeholder) -> Option<&ShapeSpec> {
    spec?.shapes.iter().find(|s| s.placeholder == Some(ph))
}

/// The levels of text that is neither title nor body (§19.3.1.35 otherStyle).
fn other_text(spec: Option<&MasterSpec>) -> String {
    let own = spec.map_or_else(String::new, |m| LevelSpec::all(&m.other, "mn"));
    if !own.is_empty() {
        return own;
    }
    let mut out = String::new();
    for i in 0..9 {
        let _ = write!(
            out,
            r#"<a:lvl{n}pPr marL="{mar}" algn="l" defTabSz="914400" rtl="0" eaLnBrk="1" latinLnBrk="0" hangingPunct="1"><a:defRPr sz="1800" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:lvl{n}pPr>"#,
            n = i + 1,
            mar = 457_200 * i,
        );
    }
    out
}

/// Master `m` (from 0) of the deck: `tree` are its own shapes, `bg` its background.
fn master(w: i64, h: i64, m: usize, spec: Option<&MasterSpec>, tree: &str, bg: &str) -> String {
    let id = |k: usize| FIRST_MASTER + 4 * m + k;
    let title = ph_shape(
        2,
        "Title Placeholder 1",
        r#"<p:ph type="title"/>"#,
        part(w, 6_875),
        part(h, 5_324),
        part(w, 86_250),
        part(h, 19_329),
        r#" anchor="ctr""#,
        "",
    );
    let body = ph_shape(
        3,
        "Text Placeholder 2",
        r#"<p:ph type="body" idx="1"/>"#,
        part(w, 6_875),
        part(h, 26_620),
        part(w, 86_250),
        part(h, 63_449),
        "",
        "",
    );
    let title = if own_box(spec, Placeholder::Title).is_some() {
        String::new()
    } else {
        title
    };
    let body = if own_box(spec, Placeholder::Body).is_some() {
        String::new()
    } else {
        body
    };
    let lvl = |n: u8, mar: i64, sz: u32| {
        format!(
            r#"<a:lvl{n}pPr marL="{mar}" indent="-228600" algn="l" defTabSz="914400" rtl="0" eaLnBrk="1" latinLnBrk="0" hangingPunct="1"><a:spcBef><a:spcPts val="600"/></a:spcBef><a:buFont typeface="Arial"/><a:buChar char="•"/><a:defRPr sz="{sz}" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:lvl{n}pPr>"#
        )
    };
    let style = |own: Option<&Vec<LevelSpec>>, font: &str, or: String| {
        own.filter(|l| !l.is_empty())
            .map_or(or, |l| LevelSpec::all(l, font))
    };
    let titles = style(
        spec.map(|m| &m.title),
        "mj",
        r#"<a:lvl1pPr algn="l" defTabSz="914400" rtl="0" eaLnBrk="1" latinLnBrk="0" hangingPunct="1"><a:spcBef><a:spcPct val="0"/></a:spcBef><a:buNone/><a:defRPr sz="4000" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mj-lt"/><a:ea typeface="+mj-ea"/><a:cs typeface="+mj-cs"/></a:defRPr></a:lvl1pPr>"#.to_owned(),
    );
    let bodies = style(
        spec.map(|m| &m.body),
        "mn",
        lvl(1, 228_600, 2800)
            + &lvl(2, 685_800, 2400)
            + &lvl(3, 1_143_000, 2000)
            // §19.3.1.5 bodyStyle has nine levels (§21.1.2.4.13–§21.1.2.4.21).
            + &(4..=9)
                .map(|n| lvl(n, 228_600 + 457_200 * i64::from(n - 1), 1800))
                .collect::<String>(),
    );
    let others = other_text(spec);
    let bg = if bg.is_empty() {
        r#"<p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg>"#
    } else {
        bg
    };
    let (l1, l2, l3) = (id(1), id(2), id(3));
    format!(
        r#"{DECL}<p:sldMaster {NS}><p:cSld>{bg}<p:spTree>{TREE_HEAD}{title}{body}{tree}</p:spTree></p:cSld><p:clrMap {CLR_MAP}/><p:sldLayoutIdLst><p:sldLayoutId id="{l1}" r:id="rId1"/><p:sldLayoutId id="{l2}" r:id="rId2"/><p:sldLayoutId id="{l3}" r:id="rId3"/></p:sldLayoutIdLst><p:txStyles><p:titleStyle>{titles}</p:titleStyle><p:bodyStyle>{bodies}</p:bodyStyle><p:otherStyle><a:defPPr><a:defRPr lang="vi-VN"/></a:defPPr>{others}</p:otherStyle></p:txStyles></p:sldMaster>"#
    )
}

fn layout(kind: &str, name: &str, shapes: &str) -> String {
    format!(
        r#"{DECL}<p:sldLayout {NS} type="{kind}" preserve="1"><p:cSld name="{name}"><p:spTree>{TREE_HEAD}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#
    )
}

fn layouts(w: i64, h: i64, spec: Option<&MasterSpec>) -> [String; 3] {
    let list = |l: Option<&Vec<LevelSpec>>, font: &str| {
        l.filter(|l| !l.is_empty())
            .map(|l| LevelSpec::all(l, font))
            .unwrap_or_default()
    };
    let anchor = |s: &ShapeSpec| {
        s.anchor
            .as_deref()
            .filter(|a| matches!(*a, "t" | "ctr" | "b"))
            .map(|a| format!(r#" anchor="{a}""#))
            .unwrap_or_default()
    };
    // Date, footer and number of the master, for the layouts too.
    let feet = [
        (Placeholder::Date, 4, "Date Placeholder 3"),
        (Placeholder::Footer, 5, "Footer Placeholder 4"),
        (Placeholder::Number, 6, "Slide Number Placeholder 5"),
    ]
    .iter()
    .filter_map(|&(ph, id, name)| {
        let s = own_box(spec, ph)?;
        Some(ph_shape(
            id,
            name,
            ph.xml(false),
            s.x,
            s.y,
            s.cx,
            s.cy,
            &anchor(s),
            "",
        ))
    })
    .collect::<String>();
    let title = own_box(spec, Placeholder::Title).map_or(
        (
            part(w, 6_875),
            part(h, 5_324),
            part(w, 86_250),
            part(h, 19_329),
            r#" anchor="ctr""#.to_owned(),
        ),
        |s| (s.x, s.y, s.cx, s.cy, anchor(s)),
    );
    let body = own_box(spec, Placeholder::Body).map_or(
        (
            part(w, 6_875),
            part(h, 26_620),
            part(w, 86_250),
            part(h, 63_449),
            String::new(),
        ),
        |s| (s.x, s.y, s.cx, s.cy, anchor(s)),
    );
    [
        layout(
            "title",
            "Title Slide",
            &(ph_shape(
                2,
                "Title 1",
                Placeholder::CenterTitle.xml(false),
                part(w, 12_500),
                part(h, 16_366),
                part(w, 75_000),
                part(h, 34_815),
                r#" anchor="b""#,
                &list(spec.map(|m| &m.center_title), "mj"),
            ) + &ph_shape(
                3,
                "Subtitle 2",
                Placeholder::SubTitle.xml(false),
                part(w, 12_500),
                part(h, 52_523),
                part(w, 75_000),
                part(h, 24_143),
                "",
                &list(spec.map(|m| &m.subtitle), "mn"),
            ) + &feet),
        ),
        layout(
            "obj",
            "Title and Content",
            &(ph_shape(
                2,
                "Title 1",
                Placeholder::Title.xml(false),
                title.0,
                title.1,
                title.2,
                title.3,
                &title.4,
                "",
            ) + &ph_shape(
                3,
                "Content Placeholder 2",
                Placeholder::Body.xml(false),
                body.0,
                body.1,
                body.2,
                body.3,
                &body.4,
                "",
            ) + &feet),
        ),
        layout("blank", "Blank", &feet),
    ]
}

const NOTES_MASTER: &str = r#"<p:notesMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:cSld><p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr><p:sp><p:nvSpPr><p:cNvPr id="2" name="Slide Image Placeholder 1"/><p:cNvSpPr><a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/></p:cNvSpPr><p:nvPr><p:ph type="sldImg" idx="2"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="685800" y="1143000"/><a:ext cx="5486400" cy="3086100"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln w="12700"><a:solidFill><a:prstClr val="black"/></a:solidFill></a:ln></p:spPr></p:sp><p:sp><p:nvSpPr><p:cNvPr id="3" name="Notes Placeholder 2"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="body" sz="quarter" idx="3"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="685800" y="4400550"/><a:ext cx="5486400" cy="3600450"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="vi-VN"/></a:p></p:txBody></p:sp></p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:notesStyle><a:lvl1pPr marL="0" algn="l" defTabSz="914400" rtl="0" eaLnBrk="1" latinLnBrk="0" hangingPunct="1"><a:defRPr sz="1200" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/><a:ea typeface="+mn-ea"/><a:cs typeface="+mn-cs"/></a:defRPr></a:lvl1pPr></p:notesStyle></p:notesMaster>"#;

fn notes_xml(paras: &[String]) -> String {
    let body: String = paras
        .iter()
        .map(|p| para_xml(&ParaSpec::plain(p), &Links::new()))
        .collect();
    let body = if body.is_empty() {
        r#"<a:p><a:endParaRPr lang="vi-VN"/></a:p>"#.to_owned()
    } else {
        body
    };
    format!(
        r#"{DECL}<p:notes {NS}><p:cSld><p:spTree>{TREE_HEAD}<p:sp><p:nvSpPr><p:cNvPr id="2" name="Slide Image Placeholder 1"/><p:cNvSpPr><a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/></p:cNvSpPr><p:nvPr><p:ph type="sldImg"/></p:nvPr></p:nvSpPr><p:spPr/></p:sp><p:sp><p:nvSpPr><p:cNvPr id="3" name="Notes Placeholder 2"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>{body}</p:txBody></p:sp></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>"#
    )
}

/// Media type of a picture extension (Part 2 §10.1.2.1 default content types).
fn media_type(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "png" => "image/png",
        "jpeg" | "jpg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "tiff" | "tif" => "image/tiff",
        "emf" => "image/x-emf",
        "wmf" => "image/x-wmf",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        _ => return None,
    })
}

/// The media parts written so far.
#[derive(Default)]
struct Media {
    pictures: usize,
    clips: usize,
    charts: usize,
    /// Objects kept with their pictures ([`crate::kept`]) and the types of their parts.
    kept: usize,
    kept_types: Vec<(String, String)>,
    /// Extensions with a default content type.
    exts: Vec<String>,
}

pub(crate) type Rels = Vec<(String, String, String)>;

impl Media {
    fn ext(&mut self, e: &str) {
        if !self.exts.iter().any(|x| x == e) {
            self.exts.push(e.to_owned());
        }
    }

    /// Writes a picture and returns its relationship; `None`: a kind that has no media type.
    fn picture(&mut self, pkg: &mut Package, rels: &mut Rels, p: &Picture) -> Option<String> {
        media_type(&p.ext)?;
        self.pictures += 1;
        let ext = if p.ext == "jpg" {
            "jpeg"
        } else {
            p.ext.as_str()
        };
        let file = format!("media/image{}.{ext}", self.pictures);
        pkg.put_part(&format!("/ppt/{file}"), p.data.clone());
        self.ext(ext);
        let rid = format!("rId{}", rels.len() + 1);
        rels.push((rid.clone(), "image".into(), format!("../{file}")));
        Some(rid)
    }

    /// Writes a chart with its workbook and returns its relationship.
    fn chart(&mut self, pkg: &mut Package, rels: &mut Rels, c: &ChartSpec) -> String {
        self.charts += 1;
        let n = self.charts;
        pkg.put_part(&format!("/ppt/charts/chart{n}.xml"), c.xml.clone());
        pkg.put_part(
            &format!("/ppt/embeddings/workbook{n}.xlsx"),
            c.workbook.clone(),
        );
        self.ext("xlsx");
        pkg.put_part(
            &format!("/ppt/charts/_rels/chart{n}.xml.rels"),
            rels_xml(&[rel(
                "rId1",
                "package",
                &format!("../embeddings/workbook{n}.xlsx"),
            )]),
        );
        let rid = format!("rId{}", rels.len() + 1);
        rels.push((
            rid.clone(),
            "chart".into(),
            format!("../charts/chart{n}.xml"),
        ));
        rid
    }

    /// Writes a clip and returns its relationships, link and embedding.
    fn clip(
        &mut self,
        pkg: &mut Package,
        rels: &mut Rels,
        m: &MediaSpec,
    ) -> Option<(String, String)> {
        clip_type(&m.ext)?;
        self.clips += 1;
        let file = format!("media/media{}.{}", self.clips, m.ext);
        pkg.put_part(&format!("/ppt/{file}"), m.data.clone());
        self.ext(&m.ext);
        let target = format!("../{file}");
        let link = format!("rId{}", rels.len() + 1);
        rels.push((
            link.clone(),
            if m.video { "video" } else { "audio" }.into(),
            target.clone(),
        ));
        let embed = format!("rId{}", rels.len() + 1);
        rels.push((
            embed.clone(),
            "http://schemas.microsoft.com/office/2007/relationships/media".into(),
            target,
        ));
        Some((link, embed))
    }
}

/// `p:bg` (§19.3.1.1) with a paint of its own.
fn background_xml(p: &Paint, pkg: &mut Package, media: &mut Media, rels: &mut Rels) -> String {
    let rid = match p {
        Paint::Picture { picture, .. } => media.picture(pkg, rels, picture),
        _ => None,
    };
    let fill = paint_xml(p, rid.as_deref());
    if fill.is_empty() {
        return String::new();
    }
    format!("<p:bg><p:bgPr>{fill}<a:effectLst/></p:bgPr></p:bg>")
}

/// The shapes that were written: index in the list, id, id of the outermost group.
type Written = Vec<(usize, u32, Option<u32>)>;

/// The shapes of a slide or (`on_master`) master in their groups; pictures, clips and links go
/// into the package and `rels`.
fn tree_xml(
    pkg: &mut Package,
    media: &mut Media,
    rels: &mut Rels,
    list: &[ShapeSpec],
    deck: &DeckSpec,
    on_master: bool,
) -> (String, Written, Vec<(u32, u32)>) {
    let mut shapes = String::new();
    let mut groups = Vec::new();
    let mut written = Written::new();
    let mut links = Links::new();
    // The slides a jump could go to are not beside a master.
    let slides = if on_master { 0 } else { deck.slides.len() };
    for l in list.iter().flat_map(link_targets) {
        if !links.contains_key(l) {
            if let Some(xml) = link_xml(l, slides, deck, rels) {
                links.insert(l.clone(), xml);
            }
        }
    }
    // The open groups: number and shape id.
    let mut open: Vec<(u32, u32)> = Vec::new();
    // On a master the ids after the built-in title and body.
    let first = if on_master { 4 } else { 2 };
    let mut next_id = u32::try_from(list.len())
        .unwrap_or(u32::MAX / 2)
        .saturating_add(first);
    for (k, sh) in list.iter().enumerate() {
        let id = u32::try_from(k)
            .unwrap_or(u32::MAX - first)
            .saturating_add(first);
        let rid = sh
            .picture
            .as_ref()
            .and_then(|p| media.picture(pkg, rels, p));
        if sh.picture.is_some() && rid.is_none() {
            continue;
        }
        let chart = sh.chart.as_ref().map(|c| media.chart(pkg, rels, c));
        let fill = match &sh.fill {
            Some(Paint::Picture { picture, .. }) => media.picture(pkg, rels, picture),
            _ => None,
        };
        let path = groups_of(sh);
        let same = open
            .iter()
            .zip(path)
            .take_while(|(o, g)| o.0 == **g)
            .count();
        shapes.push_str(&"</p:grpSp>".repeat(open.len() - same));
        open.truncate(same);
        for d in same..path.len() {
            // Groups in each other that start at one shape can have one number: inner ones are
            // first.
            let outer = path[same..d].iter().filter(|n| **n == path[d]).count();
            let look = (sh.group_looks.iter().rev())
                .filter(|g| g.number == path[d])
                .nth(outer);
            let members = list[k..]
                .iter()
                .take_while(|m| groups_of(m).starts_with(&path[..=d]));
            shapes.push_str(&group_head(next_id, look, bounds(members)));
            open.push((path[d], next_id));
            groups.push((path[d], next_id));
            next_id += 1;
        }
        written.push((k, id, open.first().map(|o| o.1)));
        let clip = sh
            .media
            .as_ref()
            .filter(|_| rid.is_some())
            .and_then(|m| media.clip(pkg, rels, m));
        let refs = Refs {
            picture: rid.as_deref(),
            chart: chart.as_deref(),
            fill: fill.as_deref(),
            clip: clip.as_ref().map(|(l, e)| (l.as_str(), e.as_str())),
            master: on_master,
        };
        let mut xml = shape_xml(id, sh, refs, &links);
        if let Some(blob) = sh.stands_for.as_ref().filter(|_| path.is_empty()) {
            media.kept += 1;
            let at = [sh.x, sh.y, sh.cx, sh.cy];
            let (n, types) = (media.kept, &mut media.kept_types);
            if let Some(own) = crate::kept::write(blob, (id, at), &xml, n, pkg, rels, types) {
                xml = own;
            }
        }
        if xml.contains(EQUATION) {
            // ECMA-376 Part 3, §10.2.1: the linear form for readers without equations.
            let plain = shape_xml(id, &without_equations(sh), refs, &links);
            let _ = write!(
                shapes,
                r#"<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" xmlns:m="{}" Requires="a14">{xml}</mc:Choice><mc:Fallback>{plain}</mc:Fallback></mc:AlternateContent>"#,
                bo_math::omml::NS
            );
        } else {
            shapes.push_str(&xml);
        }
    }
    shapes.push_str(&"</p:grpSp>".repeat(open.len()));
    (shapes, written, groups)
}

/// The shape with the linear form of its equations.
fn without_equations(s: &ShapeSpec) -> ShapeSpec {
    let mut s = s.clone();
    let cells = s
        .table
        .iter_mut()
        .flat_map(|t| &mut t.rows)
        .flat_map(|r| &mut r.cells);
    for p in s.text.iter_mut().chain(cells.flat_map(|c| &mut c.text)) {
        for r in &mut p.runs {
            r.omml = None;
        }
    }
    s
}

/// The identifiers of the slides (§19.2.1.33 sldId@id).
fn slide_ids(deck: &DeckSpec) -> Vec<u32> {
    let own: Vec<_> = deck
        .slides
        .iter()
        .map(|s| s.id.filter(|v| (256..0x8000_0000).contains(v)))
        .collect();
    let mut used = std::collections::HashSet::new();
    let kept: Vec<_> = own
        .into_iter()
        .map(|id| id.filter(|v| used.insert(*v)))
        .collect();
    let mut free = (256..).filter(|v| !used.contains(v));
    kept.into_iter()
        .map(|id| id.or_else(|| free.next()).unwrap_or(u32::MAX))
        .collect()
}

/// Writes `deck` as a `.pptx` package.
pub fn build_pptx(deck: &DeckSpec) -> Result<Vec<u8>, bo_opc::OpcError> {
    let w = deck.width.clamp(914_400, 51_206_400);
    let h = deck.height.clamp(914_400, 51_206_400);
    let mut pkg = Package::new();
    let has_notes = deck.slides.iter().any(|s| !s.notes.is_empty());
    let mut ct = ContentTypes {
        defaults: vec![
            (
                "rels".into(),
                "application/vnd.openxmlformats-package.relationships+xml".into(),
            ),
            ("xml".into(), "application/xml".into()),
        ],
        overrides: Vec::new(),
    };
    let mut over = |name: &str, t: &str| ct.set_override(name, t);
    over(
        "/ppt/presentation.xml",
        &format!("{CT}presentationml.presentation.main+xml"),
    );
    let masters: Vec<Option<&MasterSpec>> = if deck.masters.is_empty() {
        vec![None]
    } else {
        deck.masters.iter().map(Some).collect()
    };
    for m in 1..=masters.len() {
        over(
            &format!("/ppt/slideMasters/slideMaster{m}.xml"),
            &format!("{CT}presentationml.slideMaster+xml"),
        );
        over(
            &format!("/ppt/theme/theme{m}.xml"),
            &format!("{CT}theme+xml"),
        );
    }
    over(
        "/docProps/core.xml",
        "application/vnd.openxmlformats-package.core-properties+xml",
    );
    pkg.put_part(
        "/_rels/.rels",
        rels_xml(&[
            rel(
                "rId2",
                "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties",
                "docProps/core.xml",
            ),
            rel("rId1", "officeDocument", "ppt/presentation.xml"),
        ]),
    );
    let title = deck.title.as_deref().map(escape).unwrap_or_default();
    pkg.put_part(
        "/docProps/core.xml",
        format!(r#"{DECL}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{title}</dc:title></cp:coreProperties>"#).into_bytes(),
    );
    let mut prels = vec![rel("rId1", "slideMaster", "slideMasters/slideMaster1.xml")];
    let mut sld_ids = String::new();
    let ids = slide_ids(deck);
    for (i, id) in ids.iter().enumerate() {
        let rid = format!("rId{}", i + 2);
        let _ = write!(sld_ids, r#"<p:sldId id="{id}" r:id="{rid}"/>"#);
        prels.push((rid, "slide".into(), format!("slides/slide{}.xml", i + 1)));
    }
    let n = deck.slides.len() + 2;
    let notes_lst = if has_notes {
        prels.push((
            format!("rId{n}"),
            "notesMaster".into(),
            "notesMasters/notesMaster1.xml".into(),
        ));
        format!(r#"<p:notesMasterIdLst><p:notesMasterId r:id="rId{n}"/></p:notesMasterIdLst>"#)
    } else {
        String::new()
    };
    prels.push((
        format!("rId{}", prels.len() + 1),
        "theme".into(),
        "theme/theme1.xml".into(),
    ));
    let mut master_ids = format!(r#"<p:sldMasterId id="{FIRST_MASTER}" r:id="rId1"/>"#);
    for m in 1..masters.len() {
        let rid = format!("rId{}", prels.len() + 1);
        let id = FIRST_MASTER + 4 * m;
        let _ = write!(master_ids, r#"<p:sldMasterId id="{id}" r:id="{rid}"/>"#);
        prels.push((
            rid,
            "slideMaster".into(),
            format!("slideMasters/slideMaster{}.xml", m + 1),
        ));
    }
    if !deck.authors.is_empty() {
        pkg.put_part(
            "/ppt/authors.xml",
            crate::comments::authors_xml(&deck.authors).into_bytes(),
        );
        ct.set_override("/ppt/authors.xml", crate::comments::CT_AUTHORS);
        prels.push((
            format!("rId{}", prels.len() + 1),
            crate::comments::REL_AUTHORS.into(),
            "authors.xml".into(),
        ));
    }
    let sld_lst = if sld_ids.is_empty() {
        String::new()
    } else {
        format!("<p:sldIdLst>{sld_ids}</p:sldIdLst>")
    };
    // §19.2.1.7 custShowLst; a show of no slides has an empty list.
    let mut shows = String::new();
    for (i, (name, slides)) in deck.shows.iter().enumerate() {
        let mut list = String::new();
        for s in slides.iter().filter(|s| **s < deck.slides.len()) {
            let _ = write!(list, r#"<p:sld r:id="rId{}"/>"#, s + 2);
        }
        let _ = write!(
            shows,
            r#"<p:custShow name="{}" id="{i}"><p:sldLst>{list}</p:sldLst></p:custShow>"#,
            escape(name)
        );
    }
    if !shows.is_empty() {
        shows = format!("<p:custShowLst>{shows}</p:custShowLst>");
    }
    // §19.2.1.8: what text boxes, footers, dates and numbers take, see `inherit::TextStyleStack`.
    let others = other_text(deck.masters.first());
    pkg.put_part(
        "/ppt/presentation.xml",
        format!(r#"{DECL}<p:presentation {NS}><p:sldMasterIdLst>{master_ids}</p:sldMasterIdLst>{notes_lst}{sld_lst}<p:sldSz cx="{w}" cy="{h}"/><p:notesSz cx="6858000" cy="9144000"/>{shows}<p:defaultTextStyle><a:defPPr><a:defRPr lang="vi-VN"/></a:defPPr>{others}</p:defaultTextStyle></p:presentation>"#).into_bytes(),
    );
    pkg.put_part("/ppt/_rels/presentation.xml.rels", rels_xml(&prels));
    let mut media = Media::default();
    // Only the sounds something plays: a file can still have those of slides that were deleted.
    let mut played = vec![false; deck.sounds.len()];
    for (m, spec) in masters.iter().enumerate() {
        let n = m + 1;
        let first = 3 * m;
        let name = spec
            .map(|s| s.name.as_str())
            .filter(|n| !n.is_empty())
            .unwrap_or("BlueSlide");
        pkg.put_part(
            &format!("/ppt/theme/theme{n}.xml"),
            theme(&escape(name), *spec).into_bytes(),
        );
        let mut rels: Vec<_> = (1..=3)
            .map(|k| {
                let l = first + k;
                rel(
                    &format!("rId{k}"),
                    "slideLayout",
                    &format!("../slideLayouts/slideLayout{l}.xml"),
                )
            })
            .collect();
        rels.push(rel("rId4", "theme", &format!("../theme/theme{n}.xml")));
        let (tree, ..) = spec.map_or_else(Default::default, |s| {
            tree_xml(&mut pkg, &mut media, &mut rels, &s.shapes, deck, true)
        });
        let bg = spec
            .and_then(|s| s.background.as_ref())
            .map(|p| background_xml(p, &mut pkg, &mut media, &mut rels))
            .unwrap_or_default();
        pkg.put_part(
            &format!("/ppt/slideMasters/slideMaster{n}.xml"),
            master(w, h, m, *spec, &tree, &bg).into_bytes(),
        );
        pkg.put_part(
            &format!("/ppt/slideMasters/_rels/slideMaster{n}.xml.rels"),
            rels_xml(&rels),
        );
        for (i, l) in layouts(w, h, *spec).into_iter().enumerate() {
            let k = first + i + 1;
            let name = format!("/ppt/slideLayouts/slideLayout{k}.xml");
            pkg.put_part(&name, l.into_bytes());
            pkg.put_part(
                &format!("/ppt/slideLayouts/_rels/slideLayout{k}.xml.rels"),
                rels_xml(&[rel(
                    "rId1",
                    "slideMaster",
                    &format!("../slideMasters/slideMaster{n}.xml"),
                )]),
            );
            ct.set_override(&name, &format!("{CT}presentationml.slideLayout+xml"));
        }
    }
    if has_notes {
        let notes_theme = format!("theme/theme{}.xml", masters.len() + 1);
        pkg.put_part(
            "/ppt/notesMasters/notesMaster1.xml",
            format!("{DECL}{NOTES_MASTER}").into_bytes(),
        );
        pkg.put_part(
            "/ppt/notesMasters/_rels/notesMaster1.xml.rels",
            rels_xml(&[rel("rId1", "theme", &format!("../{notes_theme}"))]),
        );
        pkg.put_part(
            &format!("/ppt/{notes_theme}"),
            theme("Notes", None).into_bytes(),
        );
        ct.set_override(
            "/ppt/notesMasters/notesMaster1.xml",
            &format!("{CT}presentationml.notesMaster+xml"),
        );
        ct.set_override(&format!("/ppt/{notes_theme}"), &format!("{CT}theme+xml"));
    }
    let mut notes_n = 0;
    for (i, s) in deck.slides.iter().enumerate() {
        let kind = match s.layout {
            LayoutKind::Title => 1,
            LayoutKind::TitleContent => 2,
            LayoutKind::Blank => 3,
        };
        let layout = 3 * s.master.min(masters.len() - 1) + kind;
        let mut rels = vec![rel(
            "rId1",
            "slideLayout",
            &format!("../slideLayouts/slideLayout{layout}.xml"),
        )];
        let (shapes, written, groups) =
            tree_xml(&mut pkg, &mut media, &mut rels, &s.shapes, deck, false);
        let fill = s
            .background_fill
            .clone()
            .or_else(|| s.background_gradient.clone().map(Paint::Gradient))
            .or_else(|| {
                let c = s.background.as_deref().and_then(hex)?;
                Some(Paint::Solid(c))
            });
        let bg = fill
            .map(|p| background_xml(&p, &mut pkg, &mut media, &mut rels))
            .unwrap_or_default();
        let transition = s
            .transition
            .as_ref()
            .map(|t| {
                let sound = t.sound.and_then(|(i, _)| sound_ref(i, deck, &mut rels));
                transition_xml(t, sound.as_deref())
            })
            .unwrap_or_default();
        let timing = match &s.timing {
            None => timing_xml(&s.animations, &written),
            Some(t) => {
                let id = |v: &str| {
                    let n: u32 = v.get(1..)?.parse().ok()?;
                    if v.starts_with('g') {
                        return groups.iter().find(|(g, _)| *g == n).map(|(_, id)| *id);
                    }
                    let own = written.iter().find(|(k, ..)| *k == n as usize);
                    own.filter(|_| v.starts_with('s')).map(|w| w.1)
                };
                let mut out = String::new();
                if let Some(x) = own_timing(t, &id) {
                    bo_drawingml::dom::write_element(&x, &mut out);
                }
                out
            }
        };
        let show = match (s.hidden, s.hide_master_shapes) {
            (false, false) => "",
            (true, false) => r#" show="0""#,
            (false, true) => r#" showMasterSp="0""#,
            (true, true) => r#" showMasterSp="0" show="0""#,
        };
        let name = format!("/ppt/slides/slide{}.xml", i + 1);
        pkg.put_part(
            &name,
            format!(
                r"{DECL}<p:sld {NS}{show}><p:cSld>{bg}<p:spTree>{TREE_HEAD}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>{transition}{timing}</p:sld>"
            )
            .into_bytes(),
        );
        if !s.comments.is_empty() {
            let id = ids[i];
            let file = format!("comments/modernComment_{id:X}_0.xml");
            let part = format!("/ppt/{file}");
            pkg.put_part(
                &part,
                crate::comments::comments_xml(&s.comments, id, 0).into_bytes(),
            );
            ct.set_override(&part, crate::comments::CT_COMMENTS);
            rels.push((
                format!("rId{}", rels.len() + 1),
                crate::comments::REL_COMMENTS.into(),
                format!("../{file}"),
            ));
        }
        if !s.notes.is_empty() {
            notes_n += 1;
            let nname = format!("/ppt/notesSlides/notesSlide{notes_n}.xml");
            pkg.put_part(&nname, notes_xml(&s.notes).into_bytes());
            pkg.put_part(
                &format!("/ppt/notesSlides/_rels/notesSlide{notes_n}.xml.rels"),
                rels_xml(&[
                    rel("rId1", "notesMaster", "../notesMasters/notesMaster1.xml"),
                    rel("rId2", "slide", &format!("../slides/slide{}.xml", i + 1)),
                ]),
            );
            ct.set_override(&nname, &format!("{CT}presentationml.notesSlide+xml"));
            let rid = format!("rId{}", rels.len() + 1);
            rels.push((
                rid,
                "notesSlide".into(),
                format!("../notesSlides/notesSlide{notes_n}.xml"),
            ));
        }
        for (k, on) in played.iter_mut().enumerate() {
            let file = format!("../media/{}", sound_file(k));
            *on |= rels.iter().any(|(_, _, target)| *target == file);
        }
        pkg.put_part(
            &format!("/ppt/slides/_rels/slide{}.xml.rels", i + 1),
            rels_xml(&rels),
        );
        ct.set_override(&name, &format!("{CT}presentationml.slide+xml"));
    }
    for (i, (_, data)) in deck.sounds.iter().enumerate().filter(|(i, _)| played[*i]) {
        pkg.put_part(&format!("/ppt/media/{}", sound_file(i)), data.clone());
        media.ext("wav");
    }
    for n in 1..=media.charts {
        ct.set_override(
            &format!("/ppt/charts/chart{n}.xml"),
            &format!("{CT}drawingml.chart+xml"),
        );
    }
    for (part, t) in &media.kept_types {
        ct.set_override(part, t);
    }
    for e in media.exts {
        if let Some(t) = media_type(&e).or_else(|| clip_type(&e)) {
            ct.defaults.push((e, t.to_owned()));
        }
    }
    pkg.set_content_types(&ct);
    pkg.write()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deck() -> DeckSpec {
        let png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        DeckSpec {
            width: 9_144_000,
            height: 6_858_000,
            title: Some("Thử & kiểm".into()),
            slides: vec![
                SlideSpec {
                    hidden: false,
                    background_gradient: None,
                    transition: None,
                    animations: Vec::new(),
                    timing: None,
                    layout: LayoutKind::Title,
                    shapes: vec![ShapeSpec {
                        placeholder: Some(Placeholder::CenterTitle),
                        x: 685_800,
                        y: 2_130_425,
                        cx: 7_772_400,
                        cy: 1_470_025,
                        text: vec![ParaSpec::plain("Báo cáo <năm>")],
                        ..ShapeSpec::default()
                    }],
                    notes: vec!["Ghi chú 1".into()],
                    background: Some("F2F2F2".into()),
                    ..SlideSpec::default()
                },
                SlideSpec {
                    shapes: vec![
                        ShapeSpec {
                            geometry: "ellipse".into(),
                            x: 100,
                            y: 200,
                            cx: 3_000_000,
                            cy: 2_000_000,
                            rot: 30 * 60_000,
                            fill: Some(Paint::Solid("C00000".into())),
                            line: Some(LineSpec {
                                color: Some("000000".into()),
                                width: 12_700,
                                ..LineSpec::default()
                            }),
                            text: vec![ParaSpec {
                                runs: vec![RunSpec {
                                    text: "Đậm\u{2028}dòng 2".into(),
                                    bold: true,
                                    size: Some(2400),
                                    color: Some("FFFFFF".into()),
                                    font: Some("Arial".into()),
                                    ..RunSpec::default()
                                }],
                                align: Some("ctr".into()),
                                ..ParaSpec::default()
                            }],
                            anchor: Some("ctr".into()),
                            ..ShapeSpec::default()
                        },
                        ShapeSpec {
                            name: "Ảnh".into(),
                            x: 4_000_000,
                            cx: 1_000_000,
                            cy: 1_000_000,
                            picture: Some(Picture {
                                data: png,
                                ext: "png".into(),
                            }),
                            ..ShapeSpec::default()
                        },
                    ],
                    ..SlideSpec::default()
                },
            ],
            ..DeckSpec::default()
        }
    }

    #[test]
    fn builds_a_deck_the_reader_opens() {
        let bytes = build_pptx(&deck()).unwrap();
        let p = crate::read_pptx(&bytes).unwrap();
        assert_eq!(p.slides.len(), 2);
        let pkg = Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
        let s2 =
            String::from_utf8(pkg.part("/ppt/slides/slide2.xml").unwrap().data.clone()).unwrap();
        assert!(s2.contains(r#"<a:prstGeom prst="ellipse">"#));
        assert!(s2.contains(r#"rot="1800000""#));
        assert!(s2.contains("<a:br>"));
        assert!(s2.contains(r#"<a:blip r:embed="rId2"/>"#));
        assert!(pkg.part("/ppt/media/image1.png").is_some());
        assert!(pkg.part("/ppt/notesSlides/notesSlide1.xml").is_some());
        let s1 =
            String::from_utf8(pkg.part("/ppt/slides/slide1.xml").unwrap().data.clone()).unwrap();
        assert!(s1.contains("Báo cáo &lt;năm&gt;"));
        assert!(s1.contains(r#"<p:ph type="ctrTitle"/>"#));
        // Saved again by the regular writer.
        assert!(crate::write_pptx(&p).is_ok());
    }

    /// §19.2.1.8 defaultTextStyle says how text outside titles and bodies looks, §19.3.1.35
    /// otherStyle does not (measured).
    #[test]
    fn text_boxes_take_the_style_of_the_presentation() {
        let mut p = crate::read_pptx(&build_pptx(&deck()).unwrap()).unwrap();
        let shape = bo_model::slide::Shape::default();
        let para = bo_model::slide::Paragraph::default();
        let font = |p: &bo_model::slide::Presentation| {
            let at = crate::inherit::Level::Slide(0);
            let stack = crate::inherit::TextStyleStack::new(p, at, &[&shape]);
            let look = stack.paragraph(&para).def_rpr.unwrap();
            look.latin.unwrap().typeface
        };
        assert_eq!(font(&p), "+mn-lt");
        let levels = &p.default_text_style.as_ref().unwrap().levels;
        assert_eq!(levels[8].as_ref().unwrap().mar_l, Some(8 * 457_200));
        // A file without one: Arial, whatever its master says of other text.
        p.default_text_style = None;
        assert!(p.masters[0].text_styles.other.is_some());
        assert_eq!(font(&p), "Arial");
    }

    /// A deck of several masters, with notes and without: every relationship of the presentation
    /// has an id of its own and each slide stands on its master.
    #[test]
    fn slides_stand_on_their_own_master() {
        let title = |size: u32| MasterSpec {
            title: vec![LevelSpec {
                run: RunSpec {
                    size: Some(size),
                    ..RunSpec::default()
                },
                ..LevelSpec::default()
            }],
            ..MasterSpec::default()
        };
        for notes in [true, false] {
            let mut d = deck();
            d.masters = vec![title(6000), title(4400), title(2000)];
            let slide = SlideSpec {
                layout: LayoutKind::TitleContent,
                shapes: vec![ShapeSpec {
                    placeholder: Some(Placeholder::Title),
                    text: vec![ParaSpec::plain("Title")],
                    ..ShapeSpec::default()
                }],
                notes: if notes { vec!["Note".into()] } else { vec![] },
                ..SlideSpec::default()
            };
            d.slides = (0..3)
                .map(|master| SlideSpec {
                    master,
                    ..slide.clone()
                })
                .collect();
            let bytes = build_pptx(&d).unwrap();
            let pkg = Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
            let p = crate::read_pptx(&bytes).unwrap();
            let rels = pkg.relationships("/ppt/presentation.xml").unwrap();
            let mut ids: Vec<_> = rels.iter().map(|r| r.id.as_str()).collect();
            let all = ids.len();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), all, "notes: {notes}");
            let flat = crate::flatten(&p);
            let sizes: Vec<_> = (flat.slides.iter())
                .map(|s| s.shapes[0].paragraphs[0].runs[0].size)
                .collect();
            assert_eq!(sizes, [6000, 4400, 2000], "notes: {notes}");
        }
    }

    #[test]
    fn sounds_and_custom_shows_are_written() {
        let link = |l: &str, hover: Option<&str>| ShapeSpec {
            geometry: "rect".into(),
            cx: 100,
            cy: 100,
            link: Some(l.into()),
            hover: hover.map(str::to_owned),
            ..ShapeSpec::default()
        };
        let deck = DeckSpec {
            width: 12_192_000,
            height: 6_858_000,
            sounds: vec![
                ("ding.wav".into(), b"RIFF".to_vec()),
                ("of a deleted slide.wav".into(), b"RIFF-unplayed".to_vec()),
            ],
            shows: vec![("A & B".into(), vec![1, 0, 7])],
            slides: vec![
                SlideSpec {
                    shapes: vec![
                        link("ppaction://customshow?id=0&return=true", None),
                        // No such show.
                        link("ppaction://customshow?id=1", None),
                        link("#2\u{1F}0", Some("ppaction://noaction\u{1F}stop")),
                    ],
                    transition: Some(TransitionSpec {
                        effect: "fade".into(),
                        no_click: true,
                        sound: Some((0, true)),
                        ..TransitionSpec::default()
                    }),
                    ..SlideSpec::default()
                },
                SlideSpec::default(),
            ],
            ..DeckSpec::default()
        };
        let bytes = build_pptx(&deck).unwrap();
        let pkg = Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
        let text = |n: &str| String::from_utf8(pkg.part(n).unwrap().data.clone()).unwrap();
        let p = text("/ppt/presentation.xml");
        assert!(p.contains(r#"<p:custShowLst><p:custShow name="A &amp; B" id="0"><p:sldLst><p:sld r:id="rId3"/><p:sld r:id="rId2"/></p:sldLst></p:custShow></p:custShowLst>"#), "{p}");
        let s = text("/ppt/slides/slide1.xml");
        assert!(
            s.contains(r#"action="ppaction://customshow?id=0&amp;return=true"/>"#),
            "{s}"
        );
        assert!(!s.contains("customshow?id=1"));
        assert!(s.contains(r#"<a:snd r:embed="rId3" name="ding.wav"/></a:hlinkClick><a:hlinkHover r:id="" action="ppaction://noaction" endSnd="1"/>"#), "{s}");
        assert!(s.contains(r#"<p:transition advClick="0"><p:fade/><p:sndAc><p:stSnd loop="1"><p:snd r:embed="rId4" name="ding.wav"/></p:stSnd></p:sndAc></p:transition>"#), "{s}");
        assert!(text("/ppt/slides/_rels/slide1.xml.rels").contains("../media/sound1.wav"));
        // Nothing plays the second one.
        assert_eq!(pkg.part("/ppt/media/sound1.wav").unwrap().data, b"RIFF");
        assert!(!pkg.parts().iter().any(|p| p.data == b"RIFF-unplayed"));
        assert!(crate::read_pptx(&bytes).is_ok());
    }

    #[test]
    fn macros_programs_and_hover_links_are_written_for_the_file() {
        let mut d = deck();
        let run = RunSpec {
            hover: Some("#2".into()),
            ..RunSpec::text("over")
        };
        d.slides[0].shapes = vec![ShapeSpec {
            link: Some("ppaction://program?notepad.exe a&b.txt".into()),
            hover: Some("ppaction://macro?name=Do%20It".into()),
            text: vec![ParaSpec {
                runs: vec![run],
                ..ParaSpec::default()
            }],
            ..ShapeSpec::default()
        }];
        let pkg = Package::read(&build_pptx(&d).unwrap(), &bo_opc::Limits::default()).unwrap();
        let text = |n: &str| String::from_utf8(pkg.part(n).unwrap().data.clone()).unwrap();
        let s = text("/ppt/slides/slide1.xml");
        assert!(s.contains(r#" action="ppaction://program"/><a:hlinkHover r:id="" action="ppaction://macro?name=Do%20It"/></p:cNvPr>"#), "{s}");
        assert!(s.contains("<a:hlinkMouseOver r:id=\""), "{s}");
        assert!(
            s.contains(&format!("action=\"{}\"", crate::zoom::ACTION_SLIDE_JUMP)),
            "{s}"
        );
        let p = crate::read_pptx(&build_pptx(&d).unwrap()).unwrap();
        let rels = &p.slides[0].info.rels;
        let program = rels.iter().find(|r| r.external).unwrap();
        assert_eq!(program.target, "notepad.exe%20a&b.txt");
    }

    #[test]
    fn a_shape_without_text_keeps_its_anchor_and_autofit() {
        let shape = |anchor: Option<&str>, autofit| {
            let mut d = deck();
            d.slides[0].shapes = vec![ShapeSpec {
                geometry: "rect".into(),
                anchor: anchor.map(str::to_owned),
                autofit,
                ..ShapeSpec::default()
            }];
            let pkg = Package::read(&build_pptx(&d).unwrap(), &bo_opc::Limits::default()).unwrap();
            String::from_utf8(pkg.part("/ppt/slides/slide1.xml").unwrap().data.clone()).unwrap()
        };
        let grows = shape(Some("ctr"), Some(bo_model::slide::Autofit::Shape));
        assert!(grows.contains(r#"anchor="ctr"><a:spAutoFit/></a:bodyPr>"#));
        assert!(!grows.contains("txBox"), "{grows}");
        assert!(!shape(None, None).contains("<p:txBody>"));
    }

    #[test]
    fn numbers_indents_and_autofit_stay_inside_the_schema() {
        use bo_model::slide::Autofit;
        let para = |scheme: &str, start, margin| ParaSpec {
            numbered: true,
            number_scheme: Some(scheme.into()),
            number_start: Some(start),
            margin_left: Some(margin),
            indent: Some(-342_900),
            ..ParaSpec::plain("a")
        };
        let mut d = deck();
        d.slides[0].shapes[0].text = vec![
            para("alphaLcParenR", 3, 342_900),
            para("\"/><evil", 99_999, i64::MAX),
        ];
        d.slides[0].shapes[0].autofit = Some(Autofit::Normal {
            font_scale: Some(62_500),
            ln_spc_reduction: Some(20_000),
        });
        let pkg = Package::read(&build_pptx(&d).unwrap(), &bo_opc::Limits::default()).unwrap();
        let s =
            String::from_utf8(pkg.part("/ppt/slides/slide1.xml").unwrap().data.clone()).unwrap();
        assert!(s.contains(r#"<a:normAutofit fontScale="62500" lnSpcReduction="20000"/>"#));
        assert!(s.contains(r#"<a:buAutoNum type="alphaLcParenR" startAt="3"/>"#));
        assert!(s.contains(r#"<a:buAutoNum type="arabicPeriod"/>"#));
        assert!(s.contains(r#"marL="51206400" indent="-342900""#));
    }

    #[test]
    fn a_group_has_its_own_name_words_and_box() {
        let look = GroupSpec {
            number: 7,
            name: "A & B".into(),
            alt: [String::new(), "Hai khối".into()],
            frame: Some([1, 2, 30, 40]),
        };
        let xml = group_head(9, Some(&look), [5, 5, 5, 5]);
        assert!(
            xml.contains(r#"id="9" name="A &amp; B" descr="Hai khối"/>"#),
            "{xml}"
        );
        let place = r#"<a:off x="1" y="2"/><a:ext cx="30" cy="40"/><a:chOff x="1" y="2"/><a:chExt cx="30" cy="40"/>"#;
        assert!(xml.contains(place), "{xml}");
        let xml = group_head(9, None, [5, 6, 7, 8]);
        assert!(xml.contains(r#"name="Group 9"/>"#) && xml.contains(r#"<a:off x="5" y="6"/>"#));
    }

    #[test]
    fn slides_keep_their_numbers_and_clips_play() {
        let slide = |id| SlideSpec {
            id,
            ..SlideSpec::default()
        };
        let deck = |ids: &[Option<u32>]| DeckSpec {
            slides: ids.iter().map(|i| slide(*i)).collect(),
            ..DeckSpec::default()
        };
        let d = deck(&[Some(256), Some(258), None, Some(258), Some(7)]);
        assert_eq!(slide_ids(&d), [256, 258, 257, 259, 260]);
        assert_eq!(slide_ids(&deck(&[None, None])), [256, 257]);

        let mut clip = ShapeSpec {
            media: Some(MediaSpec::default()),
            ..ShapeSpec::default()
        };
        let xml = c_nv_pr(2, "C", &clip, &Links::new());
        assert!(
            xml.contains(r#"r:id="" action="ppaction://media""#),
            "{xml}"
        );
        clip.link = Some("#1".into());
        assert!(!c_nv_pr(2, "C", &clip, &Links::new()).contains("media"));
    }
}
