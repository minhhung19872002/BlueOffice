//! Enclosed characters: one or two characters inside a ring, square, triangle or diamond. The
//! format has no element of its own for them: they are an EQ field (ECMA-376 Part 1,
//! §17.16.5.17) that overstrikes (`\o`) a frame character and the text, centred (`\ac`):
//! `EQ \o\ac(○,字)`.
//!
//! The frame is either the size of the text around it, with smaller text raised to its middle
//! by a script switch (`EQ \o\ac(○,\s\up 2(字))`), or larger than the text. In the document
//! model the field is one item with the size of the text around it; the sizes of its parts
//! follow from it ([`Enclosed::parts`]), so growing or shrinking the text keeps the shape.

use serde::{Deserialize, Serialize};

/// Frame of an enclosed character.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EncloseShape {
    /// ○
    Circle,
    /// □
    Square,
    /// △
    Triangle,
    /// ◇
    Diamond,
}

impl EncloseShape {
    /// The frame character written in the field.
    #[must_use]
    pub fn symbol(self) -> char {
        match self {
            EncloseShape::Circle => '○',
            EncloseShape::Square => '□',
            EncloseShape::Triangle => '△',
            EncloseShape::Diamond => '◇',
        }
    }

    fn of(c: char) -> Option<EncloseShape> {
        Some(match c {
            '○' | '◯' | '〇' => EncloseShape::Circle,
            '□' | '◻' | '☐' => EncloseShape::Square,
            '△' | '▵' => EncloseShape::Triangle,
            '◇' | '◊' | '⋄' => EncloseShape::Diamond,
            _ => return None,
        })
    }

    /// Size of the text over the size of the frame.
    #[must_use]
    pub fn text_share(self) -> f32 {
        match self {
            EncloseShape::Circle => 0.65,
            EncloseShape::Square => 0.75,
            EncloseShape::Triangle | EncloseShape::Diamond => 0.5,
        }
    }
}

/// An enclosed character.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Enclosed {
    /// The text in the frame.
    pub text: String,
    /// The frame.
    pub shape: EncloseShape,
    /// The frame grows around the text (`false`: the text shrinks to fit in the frame).
    pub enlarge: bool,
}

/// A piece of the field code with the formatting that differs from the field's own.
#[derive(Debug, Clone, PartialEq)]
pub struct EnclosePart {
    /// Field code text.
    pub code: String,
    /// Size in half-points.
    pub half_points: u32,
    /// Baseline moved by so many half-points (§17.3.2.24 position).
    pub position: Option<i32>,
    /// The frame character (East Asian font slot, §17.18.41 `ST_Hint`).
    pub frame: bool,
}

/// `s` with the characters that have a meaning in EQ codes escaped.
fn escaped(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | ',' | ';' | '(' | ')') {
            o.push('\\');
        }
        o.push(c);
    }
    o
}

/// One argument: its text up to an unescaped `,` / `;` / `)`, and the rest from there.
fn argument(s: &str) -> Option<(String, &str)> {
    let mut o = String::new();
    let mut it = s.char_indices();
    while let Some((i, c)) = it.next() {
        match c {
            ',' | ';' | ')' => return Some((o, &s[i..])),
            '(' => return None,
            '\\' => {
                let (_, n) = it.next()?;
                if n.is_ascii_alphanumeric() {
                    // A switch: not plain text.
                    return None;
                }
                o.push(n);
            }
            _ => o.push(c),
        }
    }
    None
}

/// `prefix` of `s`, letter case ignored, and the rest after spaces.
fn eat<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| s[prefix.len()..].trim_start())
}

/// `\s\up n(text)` or plain text: the text, whether it is raised, and the rest.
fn text_argument(s: &str) -> Option<(String, bool, &str)> {
    let Some(rest) = eat(s, "\\s") else {
        return argument(s).map(|(t, r)| (t, false, r));
    };
    let rest = eat(rest, "\\up").or_else(|| eat(rest, "\\do"))?;
    let open = rest.find('(')?;
    if !rest[..open]
        .trim()
        .chars()
        .all(|c| c.is_ascii_digit() || c == '.')
    {
        return None;
    }
    let (t, r) = argument(&rest[open + 1..])?;
    Some((t, true, r.strip_prefix(')')?.trim_start()))
}

impl Enclosed {
    /// Read a field code; `None` for any other field or EQ code.
    #[must_use]
    pub fn parse(instr: &str) -> Option<Enclosed> {
        let mut s = eat(eat(instr.trim(), "EQ")?, "\\o")?;
        // Only the centred overstrike (`\ac`, also what `\o` does by itself).
        if let Some(r) = eat(s, "\\ac") {
            s = r;
        }
        let s = s.strip_prefix('(')?;
        let frame = |t: &str| {
            let mut cs = t.trim().chars();
            match (cs.next(), cs.next()) {
                (Some(c), None) => EncloseShape::of(c),
                _ => None,
            }
        };
        let (a, a_up, rest) = text_argument(s)?;
        let (b, b_up, rest) = text_argument(rest.strip_prefix([',', ';'])?)?;
        if rest.strip_prefix(')')?.trim() != "" {
            return None;
        }
        // The frame comes first; other producers may write it last.
        let (shape, text, up) = match (frame(&a), frame(&b)) {
            (Some(f), _) if !a_up => (f, b, b_up),
            (_, Some(f)) if !b_up => (f, a, a_up),
            _ => return None,
        };
        (!text.trim().is_empty()).then_some(Enclosed {
            text,
            shape,
            enlarge: !up,
        })
    }

    /// Sizes of the frame and of the text for a field of `size` half-points.
    #[must_use]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub fn sizes(&self, size: u32) -> (u32, u32) {
        let s = size.clamp(2, 3276) as f32;
        let k = self.shape.text_share();
        if self.enlarge {
            ((s / k).round().min(3276.0) as u32, size.clamp(2, 3276))
        } else {
            (size.clamp(2, 3276), (s * k).round().max(2.0) as u32)
        }
    }

    /// The field code in the pieces it is written in, for a field of `size` half-points.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn parts(&self, size: u32) -> Vec<EnclosePart> {
        let (frame, text) = self.sizes(size);
        let code = |code: String, half_points: u32| EnclosePart {
            code,
            half_points,
            position: None,
            frame: false,
        };
        // Both are centred about 0.36 em above their baselines (the middle of an em box).
        let off = (frame.abs_diff(text)) as f32 * 0.36;
        let ring = EnclosePart {
            code: self.shape.symbol().to_string(),
            half_points: frame,
            position: self.enlarge.then(|| -(off.round() as i32)),
            frame: true,
        };
        let (before, after) = if self.enlarge {
            (",".to_owned(), ")")
        } else {
            // `\up` counts points, the sizes are half-points.
            (
                format!(",\\s\\up {}(", (off / 2.0).round().max(1.0) as i32),
                "))",
            )
        };
        vec![
            code("EQ \\o\\ac(".into(), size),
            ring,
            code(before, size),
            code(escaped(&self.text), text),
            code(after.into(), size),
        ]
    }

    /// The whole field code for a field of `size` half-points.
    #[must_use]
    pub fn instr(&self, size: u32) -> String {
        self.parts(size).into_iter().map(|p| p.code).collect()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn codes_round_trip() {
        for shape in [
            EncloseShape::Circle,
            EncloseShape::Square,
            EncloseShape::Triangle,
            EncloseShape::Diamond,
        ] {
            for enlarge in [false, true] {
                for text in ["字", "10", "),"] {
                    let e = Enclosed {
                        text: text.into(),
                        shape,
                        enlarge,
                    };
                    assert_eq!(Enclosed::parse(&e.instr(24)), Some(e));
                }
            }
        }
    }

    #[test]
    fn other_producers_and_other_codes() {
        let e = Enclosed::parse(" eq \\o\\ac(○,1) ").unwrap();
        assert_eq!((e.text.as_str(), e.enlarge), ("1", true));
        let e = Enclosed::parse("EQ \\o(a;□)").unwrap();
        assert_eq!((e.text.as_str(), e.shape), ("a", EncloseShape::Square));
        for other in [
            "EQ \\o(O,+)",
            "EQ \\o\\ac(○,\\f(1,2))",
            "EQ \\o\\ac(○,1",
            "EQ \\o\\ac(○,1)x",
            "EQ \\o\\ac(○,a,b)",
            "EQ \\f(1,2)",
            "PAGE",
            "",
        ] {
            assert_eq!(Enclosed::parse(other), None, "{other}");
        }
    }

    #[test]
    fn sizes_follow_the_field() {
        let mut e = Enclosed {
            text: "1".into(),
            shape: EncloseShape::Circle,
            enlarge: false,
        };
        assert_eq!(e.sizes(24), (24, 16));
        assert_eq!(e.instr(24), "EQ \\o\\ac(○,\\s\\up 1(1))");
        e.enlarge = true;
        assert_eq!(e.sizes(24), (37, 24));
        assert_eq!(e.parts(24)[1].position, Some(-5));
    }
}
