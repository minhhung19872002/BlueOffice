//! Appearances of visible signatures that people make for themselves (round 32), kept in the
//! file of digital IDs: what is drawn at the left (nothing, the name, a picture) and which
//! lines are written at the right. No key, password or certificate is part of one.
use std::path::PathBuf;

/// The left part.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Graphic {
    /// The text has the whole box.
    Nothing,
    /// The signer's name in large type.
    #[default]
    Name,
    /// A picture file (PNG or JPEG).
    Picture(PathBuf),
}

/// Lines an appearance can have, in the order they are written.
pub const LINES: [&str; 5] = ["name", "date", "reason", "location", "subject"];

/// An appearance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignLook {
    /// Its name in the list.
    pub name: String,
    /// The left part.
    pub graphic: Graphic,
    /// Which of [`LINES`] are written.
    pub lines: [bool; 5],
    /// Lines begin with what they are ("Date: …").
    pub labels: bool,
}

impl Default for SignLook {
    fn default() -> Self {
        Self {
            name: String::new(),
            graphic: Graphic::Name,
            lines: [true, true, true, true, false],
            labels: true,
        }
    }
}

/// What a look writes.
#[derive(Debug, Clone, Default)]
pub struct Facts<'a> {
    /// The signer.
    pub name: &'a str,
    /// Signing time.
    pub date: &'a str,
    /// Reason, may be empty.
    pub reason: &'a str,
    /// Place, may be empty.
    pub location: &'a str,
    /// The certificate's subject.
    pub subject: &'a str,
}

impl SignLook {
    /// The lines for `facts`; `label` gives the words before a line of [`LINES`].
    pub fn text(&self, facts: &Facts<'_>, label: impl Fn(&str) -> String) -> Vec<String> {
        let mut out = Vec::new();
        for (on, line) in self.lines.iter().zip(LINES) {
            let value = match line {
                "name" => facts.name,
                "date" => facts.date,
                "reason" => facts.reason,
                "location" => facts.location,
                _ => facts.subject,
            };
            if !on || value.is_empty() {
                continue;
            }
            match (self.labels, line) {
                (false, _) => out.push(value.to_owned()),
                (true, "name") => out.extend([label(line), value.to_owned()]),
                (true, _) => out.push(format!("{}: {value}", label(line))),
            }
        }
        out
    }

    /// One line of the user's file.
    #[must_use]
    pub fn to_line(&self) -> String {
        let clean = |s: &str| s.replace(['\t', '\r', '\n'], " ");
        let (kind, path) = match &self.graphic {
            Graphic::Nothing => ("none", String::new()),
            Graphic::Name => ("name", String::new()),
            Graphic::Picture(p) => ("picture", clean(&p.to_string_lossy())),
        };
        let mut words: Vec<&str> = self
            .lines
            .iter()
            .zip(LINES)
            .filter_map(|(on, l)| on.then_some(l))
            .collect();
        if self.labels {
            words.push("labels");
        }
        format!(
            "look\t{}\t{kind}\t{path}\t{}",
            clean(&self.name),
            words.join(",")
        )
    }

    /// Reads [`Self::to_line`].
    #[must_use]
    pub fn from_line(line: &str) -> Option<Self> {
        let c: Vec<&str> = line.split('\t').collect();
        let ["look", name, kind, path, words] = c.as_slice() else {
            return None;
        };
        let graphic = match *kind {
            "none" => Graphic::Nothing,
            "name" => Graphic::Name,
            "picture" => Graphic::Picture(PathBuf::from(path)),
            _ => return None,
        };
        let has = |w: &str| words.split(',').any(|x| x == w);
        Some(Self {
            name: (*name).to_owned(),
            graphic,
            lines: LINES.map(has),
            labels: has("labels"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_is_one_line_and_writes_its_facts() {
        let look = SignLook {
            name: "Chữ ký\tcông ty".into(),
            graphic: Graphic::Picture(PathBuf::from("D:/ký.png")),
            lines: [false, true, false, true, true],
            labels: true,
        };
        let back = SignLook::from_line(&look.to_line()).expect("reads");
        assert_eq!(back.name, "Chữ ký công ty");
        assert_eq!((&back.graphic, back.lines), (&look.graphic, look.lines));
        assert!(SignLook::from_line("look\tx\tother\t\t").is_none());
        assert!(SignLook::from_line("id\tfile\tx\t00").is_none());
        let facts = Facts {
            name: "An",
            date: "2026-12-26",
            location: "Huế",
            ..Facts::default()
        };
        assert_eq!(
            back.text(&facts, str::to_uppercase),
            ["DATE: 2026-12-26", "LOCATION: Huế"]
        );
        let plain = SignLook {
            labels: false,
            ..SignLook::default()
        };
        assert_eq!(
            plain.text(&facts, str::to_uppercase),
            ["An", "2026-12-26", "Huế"]
        );
    }
}
