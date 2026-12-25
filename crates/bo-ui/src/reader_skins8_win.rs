//! BlueReader round 8 (a child of `reader_window`): the File page's Share and Skins, done with
//! our own code. Share: send by e-mail (a `mailto:` message naming the file), copy the file's
//! path, show it in its folder. Skins: our own palettes of the window's greys (Classic, the
//! measured greys; Light; Blue; Dark, round 9: the whole window painted through the dark
//! skin's palette function, `dark9`).
use super::{Look, ReaderRequest, ReaderWindow};
use bo_render::Rgba;

/// Skins: label key, palette (chrome, edge, canvas, nav, pressed, hover, strip); `None` for one
/// not available yet.
type Palette = [Rgba; 7];
pub(crate) const SKINS: [(&str, Option<Palette>); 11] = [
    ("pdfSkins.classic", None),
    (
        "pdfSkins.light",
        Some([
            Rgba(255, 255, 255, 255),
            Rgba(214, 214, 216, 255),
            Rgba(243, 243, 244, 255),
            Rgba(250, 250, 250, 255),
            Rgba(229, 229, 231, 255),
            Rgba(240, 240, 242, 255),
            Rgba(236, 236, 238, 255),
        ]),
    ),
    (
        "pdfSkins.blue",
        Some([
            Rgba(246, 249, 253, 255),
            Rgba(190, 204, 224, 255),
            Rgba(228, 236, 246, 255),
            Rgba(236, 242, 250, 255),
            Rgba(214, 226, 242, 255),
            Rgba(230, 238, 248, 255),
            Rgba(214, 226, 242, 255),
        ]),
    ),
    ("pdfSkins.dark", None),
    // Colours of the light mode (round 28).
    ("", Some(tint(43, 138, 138))),
    ("", Some(tint(74, 140, 82))),
    ("", Some(tint(178, 134, 40))),
    ("", Some(tint(196, 102, 74))),
    ("", Some(tint(186, 84, 122))),
    ("", Some(tint(128, 100, 180))),
    ("", Some(tint(98, 112, 132))),
];

/// Skin index of the dark skin, and its palette function.
use super::dark9::DARK;

/// The window's greys in a light shade of a colour.
const fn tint(r: u8, g: u8, b: u8) -> Palette {
    // Hundredths of the colour in white.
    const PARTS: [u16; 7] = [7, 36, 15, 11, 24, 14, 23];
    const fn part(c: u8, n: u16) -> u8 {
        (255 - (255 - c as u16) * n / 100) as u8
    }
    let mut out = [Rgba(255, 255, 255, 255); 7];
    let mut i = 0;
    while i < 7 {
        let n = PARTS[i];
        out[i] = Rgba(part(r, n), part(g, n), part(b, n), 255);
        i += 1;
    }
    out
}

/// The skin in the colour the user picked (round 29).
pub(crate) const OWN_SKIN: usize = SKINS.len();

/// Look of skin `k` (`own`: the user's colour) over the measured look `l`.
pub(crate) fn skin_look(k: usize, own: [u8; 3], mut l: Look) -> Look {
    let palette = if k == OWN_SKIN {
        Some(tint(own[0], own[1], own[2]))
    } else {
        SKINS.get(k).and_then(|s| s.1)
    };
    if let Some(p) = palette {
        l.chrome = p[0];
        l.edge = p[1];
        l.canvas = p[2];
        l.strip_bg = p[2];
        l.nav_bg = p[3];
        l.pressed = p[4];
        l.hover = p[5];
        l.strip = p[6];
    }
    l
}

/// `%XX` escapes for a `mailto:` field (RFC 6068).
pub(crate) fn mail_escape(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

impl ReaderWindow {
    /// Use skin `k`; BlueEditor has no dark one.
    pub(crate) fn apply_skin(&mut self, k: usize) {
        let own = self.prefs6.prefs.skin_own;
        let base = self.profile.as_ref().map_or(Look::READER, |p| p.look);
        if k > OWN_SKIN || self.profile.is_some() && k == DARK {
            return;
        }
        self.prefs6.prefs.skin = k;
        self.look = skin_look(k, own, base);
    }

    /// File page commands of Share and Skins; true when handled.
    pub(crate) fn backstage_command8(&mut self, cmd: &str) -> bool {
        let path = self.tabs.get(self.active).and_then(|t| t.path.clone());
        let name = self
            .tabs
            .get(self.active)
            .map(|t| t.name.clone())
            .unwrap_or_default();
        if self.skins28_command(cmd) {
            return true;
        }
        match cmd {
            "bs.shareMail" => {
                let mut url = format!("mailto:?subject={}", mail_escape(&name));
                if let Some(p) = &path {
                    url.push_str("&body=");
                    url.push_str(&mail_escape(&p.to_string_lossy()));
                }
                self.requests.push(ReaderRequest::OpenUrl(url));
            }
            "bs.shareCopy" => {
                if let Some(p) = &path {
                    self.requests
                        .push(ReaderRequest::Copy(p.to_string_lossy().into_owned()));
                    self.status = self.t("pdfShare.copied");
                }
            }
            "bs.shareFolder" => {
                if let Some(p) = &path {
                    self.requests.push(ReaderRequest::Command(format!(
                        "host.reveal:{}",
                        p.to_string_lossy()
                    )));
                }
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skins_and_mail_links() {
        let look = |k| skin_look(k, [200, 0, 0], Look::READER);
        assert_eq!(look(0), Look::READER);
        assert_eq!(look(1).chrome, Rgba(255, 255, 255, 255));
        assert_eq!(look(DARK), Look::READER);
        assert_eq!(look(OWN_SKIN).chrome, Rgba(252, 238, 238, 255));
        assert_eq!(mail_escape("a b&c.pdf"), "a%20b%26c.pdf");
    }
}
