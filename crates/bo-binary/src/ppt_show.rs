//! What a `.ppt` says of its show: sounds, custom shows, transitions and slides left out.

use crate::bytes::{u32_at, utf16};
use crate::ppt::{children, MAX_SLIDES};
use std::collections::HashMap;

/// Splits the sound off a link: `link`, this mark, then an index into [`crate::PptDeck::sounds`]
/// or [`STOP_SOUND`]. A control character, so no address has it.
pub const SOUND_MARK: char = '\u{1F}';
/// The link stops the sound that plays.
pub const STOP_SOUND: &str = "stop";

const RT_SOUND_COLLECTION: u16 = 0x07E4;
const RT_SOUND: u16 = 0x07E6;
const RT_SOUND_DATA_BLOB: u16 = 0x07E7;
const RT_NAMED_SHOWS: u16 = 0x0410;
const RT_NAMED_SHOW: u16 = 0x0411;
const RT_NAMED_SHOW_SLIDES_ATOM: u16 = 0x0412;
const RT_SLIDE_SHOW_SLIDE_INFO_ATOM: u16 = 0x03F9;
const RT_CSTRING: u16 = 0x0FBA;
const MAX_SOUNDS: usize = 1000;
const MAX_SHOWS: usize = 1000;

/// A sound of the document ([MS-PPT] §2.4.16.3 SoundContainer): a WAV file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PptSound {
    /// Its name.
    pub name: String,
    /// The file.
    pub data: Vec<u8>,
}

/// A custom show (NamedShowContainer).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PptShow {
    /// Its name.
    pub name: String,
    /// Its slides from 0, in the order they are shown.
    pub slides: Vec<usize>,
}

/// How a slide comes (§2.6.6 SlideShowSlideInfoAtom).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PptTransition {
    /// Element of the effect as ECMA-376 Part 1, §19.5 has it (`fade`, `wipe`); empty: none.
    pub effect: &'static str,
    /// Its attributes that are not the default ones.
    pub attrs: Vec<(&'static str, String)>,
    /// `slow`, `med` or `fast`.
    pub speed: &'static str,
    /// The show goes on after this many milliseconds.
    pub advance_after_ms: Option<u32>,
    /// A click does not go on.
    pub no_click: bool,
    /// Sound: index into [`crate::PptDeck::sounds`] and whether it goes round.
    pub sound: Option<(usize, bool)>,
    /// It stops the sound that plays.
    pub stop_sound: bool,
}

/// What the document says for its links and slides.
#[derive(Debug, Clone, Default)]
pub(crate) struct ShowCtx {
    /// Index of a sound by its id.
    sounds: HashMap<u32, usize>,
    /// Names of the custom shows.
    shows: Vec<String>,
}

impl ShowCtx {
    /// Reads the sounds and custom shows of a DocumentContainer; `ids` are the slides in order.
    pub fn read(doc: &[u8], ids: &[u32]) -> (Self, Vec<PptSound>, Vec<PptShow>) {
        let mut ctx = ShowCtx::default();
        let (mut sounds, mut shows) = (Vec::new(), Vec::new());
        for (h, list) in children(doc) {
            for (ch, body) in children(list) {
                match (h.typ, ch.typ) {
                    (RT_SOUND_COLLECTION, RT_SOUND) if sounds.len() < MAX_SOUNDS => {
                        if let Some((id, s)) = sound(body) {
                            ctx.sounds.entry(id).or_insert(sounds.len());
                            sounds.push(s);
                        }
                    }
                    (RT_NAMED_SHOWS, RT_NAMED_SHOW) if shows.len() < MAX_SHOWS => {
                        shows.push(named_show(body, ids));
                    }
                    _ => {}
                }
            }
        }
        ctx.shows = shows.iter().map(|s: &PptShow| s.name.clone()).collect();
        (ctx, sounds, shows)
    }

    /// Index of the sound with this id.
    pub fn sound(&self, id: u32) -> Option<usize> {
        self.sounds.get(&id).copied()
    }

    /// The jump to the custom show `name` (ECMA-376 Part 1, §21.1.2.3.5), back afterwards.
    pub fn show(&self, name: &str, back: bool) -> Option<String> {
        let id = self.shows.iter().position(|s| s == name)?;
        let back = if back { "&return=true" } else { "" };
        Some(format!("ppaction://customshow?id={id}{back}"))
    }

    /// `link` with the sound of its InteractiveInfoAtom ([MS-PPT] §2.8): soundIdRef, and
    /// fStopSound (bit 1) of its flags.
    pub fn with_sound(&self, link: Option<String>, atom: &[u8]) -> Option<String> {
        let id = u32_at(atom, 0).unwrap_or(0);
        let stop = atom.get(11).is_some_and(|f| f & 2 != 0);
        let sound = match self.sounds.get(&id) {
            Some(i) => i.to_string(),
            None if stop => STOP_SOUND.to_owned(),
            None => return link,
        };
        let link = link.unwrap_or_else(|| "ppaction://noaction".to_owned());
        Some(format!("{link}{SOUND_MARK}{sound}"))
    }

    /// The transition of a slide and whether the show leaves it out.
    pub fn slide(&self, slide: &[u8]) -> (Option<PptTransition>, bool) {
        let records = children(slide);
        let atom = records
            .iter()
            .find(|(h, _)| h.typ == RT_SLIDE_SHOW_SLIDE_INFO_ATOM)
            .map(|(_, d)| *d)
            .filter(|d| d.len() >= 13);
        let Some(a) = atom else {
            return (None, false);
        };
        let flags = u16::from_le_bytes([a[10], a[11]]);
        let on = |bit: u16| flags & (1 << bit) != 0;
        let (effect, attrs) = effect(a[9], a[8]);
        let t = PptTransition {
            effect,
            attrs,
            speed: match a[12] {
                0 => "slow",
                1 => "med",
                _ => "fast",
            },
            // fAutoAdvance, fManualAdvance.
            advance_after_ms: on(10).then(|| u32_at(a, 0).unwrap_or(0)),
            no_click: !on(0),
            // fSound, fLoopSound.
            sound: on(4)
                .then(|| self.sounds.get(&u32_at(a, 4).ok()?))
                .flatten()
                .map(|i| (*i, on(6))),
            stop_sound: on(8) && !on(4),
        };
        let says = !t.effect.is_empty()
            || t.advance_after_ms.is_some()
            || t.no_click
            || t.sound.is_some()
            || t.stop_sound;
        // fHidden.
        (says.then_some(t), on(2))
    }
}

/// The id and content of a SoundContainer: strings 0 (name) and 2 (the id as text), the file.
fn sound(body: &[u8]) -> Option<(u32, PptSound)> {
    let (mut id, mut s) = (None, PptSound::default());
    for (h, d) in children(body) {
        match (h.typ, h.instance) {
            (RT_CSTRING, 0) => s.name = utf16(d),
            (RT_CSTRING, 2) => id = utf16(d).trim().parse().ok(),
            (RT_SOUND_DATA_BLOB, _) => s.data = d.to_vec(),
            _ => {}
        }
    }
    // Other kinds of sound have no place in the package.
    let wav = s.data.starts_with(b"RIFF") && s.data.get(8..12) == Some(b"WAVE");
    id.filter(|_| wav).map(|id| (id, s))
}

/// A NamedShowContainer: its name and the ids of its slides.
fn named_show(body: &[u8], ids: &[u32]) -> PptShow {
    let mut show = PptShow::default();
    for (h, d) in children(body) {
        match h.typ {
            RT_CSTRING => show.name = utf16(d),
            RT_NAMED_SHOW_SLIDES_ATOM => {
                show.slides = d
                    .chunks_exact(4)
                    .filter_map(|c| u32_at(c, 0).ok())
                    .filter_map(|id| ids.iter().position(|x| *x == id))
                    .take(MAX_SLIDES)
                    .collect();
            }
            _ => {}
        }
    }
    show
}

/// The effect of effectType `kind` and effectDirection `dir` (§2.6.6). All of them were compared
/// with the `.pptx` the reference app writes of the same transition; its newer effects are in
/// a `.ppt` as a plain fade (23).
fn effect(kind: u8, dir: u8) -> (&'static str, Vec<(&'static str, String)>) {
    // ECMA-376 Part 1, §19.7.8 ST_TransitionEightDirectionType; `l` and `lu` are the defaults.
    let way = || {
        ["", "u", "r", "d", "lu", "ru", "ld", "rd"]
            .get(usize::from(dir))
            .copied()
            .unwrap_or("")
    };
    let one = |name, v: &str| {
        if v.is_empty() {
            Vec::new()
        } else {
            vec![(name, v.to_owned())]
        }
    };
    let vertical = |on: bool| one("dir", if on { "vert" } else { "" });
    match kind {
        // Direction 2 and above: no transition.
        0 if dir < 2 => ("cut", one("thruBlk", ["", "1"][usize::from(dir)])),
        1 => ("random", Vec::new()),
        2 => ("blinds", vertical(dir == 0)),
        3 => ("checker", vertical(dir == 1)),
        4 => ("cover", one("dir", way())),
        5 => ("dissolve", Vec::new()),
        6 => ("fade", one("thruBlk", "1")),
        7 => ("pull", one("dir", way())),
        8 => ("randomBar", vertical(dir == 1)),
        9 => ("strips", one("dir", if dir == 4 { "" } else { way() })),
        10 => ("wipe", one("dir", way())),
        11 => ("zoom", one("dir", if dir == 1 { "in" } else { "" })),
        13 => {
            let mut a = one("orient", if dir & 2 != 0 { "vert" } else { "" });
            a.extend(one("dir", if dir & 1 != 0 { "in" } else { "" }));
            ("split", a)
        }
        17 => ("diamond", Vec::new()),
        18 => ("plus", Vec::new()),
        19 => ("wedge", Vec::new()),
        20 => ("push", one("dir", way())),
        21 => ("comb", vertical(dir == 1)),
        22 => ("newsflash", Vec::new()),
        23 => ("fade", Vec::new()),
        26 => {
            let n = if matches!(dir, 0 | 4) {
                String::new()
            } else {
                dir.to_string()
            };
            ("wheel", one("spokes", &n))
        }
        27 => ("circle", Vec::new()),
        _ => ("", Vec::new()),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::ppt::tests::rec;

    fn text(instance: u16, s: &str) -> Vec<u8> {
        let b: Vec<u8> = s.encode_utf16().flat_map(u16::to_le_bytes).collect();
        rec(0, instance, RT_CSTRING, &b)
    }

    fn document() -> Vec<u8> {
        let wav = b"RIFF\x04\0\0\0WAVE".to_vec();
        let sound = |id: &str, data: &[u8]| {
            let body = [
                text(0, "ding.wav"),
                text(1, ".WAV"),
                text(2, id),
                rec(0, 0, RT_SOUND_DATA_BLOB, data),
            ]
            .concat();
            rec(0x0F, 0, RT_SOUND, &body)
        };
        let show = |name: &str, ids: &[u32]| {
            let ids: Vec<u8> = ids.iter().flat_map(|i| i.to_le_bytes()).collect();
            let body = [text(0, name), rec(0, 0, RT_NAMED_SHOW_SLIDES_ATOM, &ids)].concat();
            rec(0x0F, 0, RT_NAMED_SHOW, &body)
        };
        [
            rec(
                0x0F,
                5,
                RT_SOUND_COLLECTION,
                &[sound("7", b"MThd"), sound("3", &wav)].concat(),
            ),
            rec(
                0x0F,
                0,
                RT_NAMED_SHOWS,
                &[show("One", &[258, 257, 999]), show("Two", &[])].concat(),
            ),
        ]
        .concat()
    }

    #[test]
    fn sounds_and_custom_shows_of_links() {
        let (ctx, sounds, shows) = ShowCtx::read(&document(), &[256, 257, 258]);
        // The one that is no WAV file is left out.
        assert_eq!(sounds.len(), 1);
        assert_eq!(sounds[0].name, "ding.wav");
        assert_eq!(shows[0].slides, [2, 1]);
        assert_eq!(
            ctx.show("Two", true).as_deref(),
            Some("ppaction://customshow?id=1&return=true")
        );
        assert_eq!(ctx.show("Three", false), None);
        let atom = |sound: u8, flags: u8| {
            let mut a = [0u8; 16];
            a[0] = sound;
            a[11] = flags;
            a
        };
        let link = |a: [u8; 16], l: Option<&str>| ctx.with_sound(l.map(str::to_owned), &a);
        assert_eq!(link(atom(0, 0), Some("#2")).as_deref(), Some("#2"));
        assert_eq!(link(atom(3, 0), Some("#2")).as_deref(), Some("#2\u{1F}0"));
        assert_eq!(
            link(atom(3, 0), None).as_deref(),
            Some("ppaction://noaction\u{1F}0")
        );
        assert_eq!(
            link(atom(0, 2), Some("#2")).as_deref(),
            Some("#2\u{1F}stop")
        );
        assert_eq!(link(atom(9, 0), None), None);
    }

    #[test]
    fn transitions_as_the_reference_app_writes_them() {
        let (ctx, ..) = ShowCtx::read(&document(), &[]);
        // Bytes of files the reference app saved.
        let slide = |a: [u8; 16]| ctx.slide(&rec(0, 0, RT_SLIDE_SHOW_SLIDE_INFO_ATOM, &a));
        // No transition; the slide after a wipe is left out of the show.
        let (t, hidden) = slide([0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 1, 0, 0, 0, 0, 0]);
        assert_eq!((t, hidden), (None, false));
        let (t, hidden) = slide([0, 0, 0, 0, 0, 0, 0, 0, 2, 0x0A, 5, 0, 2, 0, 0, 0]);
        assert!(hidden);
        assert_eq!(t.unwrap().attrs, [("dir", "r".to_owned())]);
        // Blinds, slow, after five seconds and not on a click.
        let (t, _) = slide([0x88, 0x13, 0, 0, 0, 0, 0, 0, 1, 2, 0, 4, 0, 0, 0, 0]);
        let t = t.unwrap();
        assert_eq!((t.effect, t.speed, t.attrs.len()), ("blinds", "slow", 0));
        assert_eq!((t.advance_after_ms, t.no_click), (Some(5000), true));
        // A checkerboard with a sound that goes round.
        let (t, _) = slide([0, 0, 0, 0, 3, 0, 0, 0, 1, 3, 0x51, 1, 1, 0, 0, 0]);
        let t = t.unwrap();
        assert_eq!((t.effect, t.sound), ("checker", Some((0, true))));
        assert!(!t.stop_sound && !t.no_click);
        assert_eq!(effect(26, 4), ("wheel", Vec::new()));
        assert_eq!(effect(13, 3).1.len(), 2);
    }
}
