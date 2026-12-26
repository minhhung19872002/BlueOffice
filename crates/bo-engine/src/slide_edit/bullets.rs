//! Bullets and numbering (ECMA-376 Part 1, §21.1.2.4): character, number or picture, its
//! size, colour and first number.

use super::ops::Tx;
use super::shape_paint::{add_picture, color_of, read_color, PaintColor};
use super::text::{FormatState, TextFormat};
use super::{refuse, SlideSel, R};
use bo_drawingml::color::ColorContext;
use bo_model::slide::{Bullet, ParaProps, Spacing, TextFont, XmlElement, XmlNode};
use serde::{Deserialize, Serialize};

/// What stands before a paragraph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BulletKind {
    /// §21.1.2.4.8 buNone.
    None,
    /// §21.1.2.4.3 buChar.
    Char,
    /// §21.1.2.4.1 buAutoNum.
    Number,
    /// §21.1.2.4.2 buBlip.
    Picture,
}

/// A bullet; in a command, what is left out stays as it is.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BulletFormat {
    /// Kind.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<BulletKind>,
    /// The character.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub char: Option<String>,
    /// Its typeface (§21.1.2.4.6 buFont); empty: that of the text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// §20.1.10.61 ST_TextAutonumberScheme.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scheme: Option<String>,
    /// First number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_at: Option<i32>,
    /// Base64 picture bytes (commands only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// Size, % of the text (25–400).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    /// Colour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<PaintColor>,
    /// The colour of the text instead (§21.1.2.4.5 buClrTx).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub text_color: bool,
    /// Relationship of the picture once it is part of the deck.
    #[serde(skip)]
    pub rid: Option<String>,
}

/// Hanging indent of a paragraph that had no bullet (0.375 in).
const STEP: i64 = 342_900;

/// Schemes numbers can be written in.
const SCHEMES: [&str; 16] = [
    "arabicPeriod",
    "arabicParenR",
    "arabicParenBoth",
    "arabicPlain",
    "romanUcPeriod",
    "romanUcParenR",
    "romanUcParenBoth",
    "romanLcPeriod",
    "romanLcParenR",
    "romanLcParenBoth",
    "alphaUcPeriod",
    "alphaUcParenR",
    "alphaLcPeriod",
    "alphaLcParenR",
    "alphaLcParenBoth",
    "circleNumDbPlain",
];

/// `f` ready to be applied: checked, the bytes of a picture bullet made a part of the deck.
pub(super) fn with_picture(
    tx: &mut Tx<'_>,
    sel: &SlideSel,
    f: &TextFormat,
    master: bool,
) -> R<TextFormat> {
    let mut f = f.clone();
    if let TextFormat::Bullet { bullet } = &mut f {
        if let Some(c) = &bullet.color {
            color_of(c)?;
        }
        if bullet
            .scheme
            .as_ref()
            .is_some_and(|s| !SCHEMES.contains(&s.as_str()))
            || bullet.char.as_ref().is_some_and(String::is_empty)
        {
            return refuse("badPreset");
        }
        if let Some(d) = bullet.picture.take() {
            if master {
                return refuse("masterView");
            }
            bullet.rid = Some(add_picture(tx, sel.slide, &d)?);
            bullet.kind = Some(BulletKind::Picture);
        }
    }
    Ok(f)
}

/// Applies `b` to paragraph properties of list level `lvl` (0-based).
pub(super) fn apply(pp: &mut ParaProps, lvl: i64, b: &BulletFormat, state: &FormatState) {
    match b.kind {
        Some(BulletKind::None) => {
            pp.bullet = Some(Bullet::None);
            // Without a bullet the first line begins where the others do.
            pp.indent = Some(0);
            if pp.mar_l.is_none_or(|m| m == STEP * (lvl + 1)) {
                pp.mar_l = Some(STEP * lvl);
            }
            return;
        }
        Some(BulletKind::Char) => {
            pp.bullet = Some(Bullet::Char(b.char.clone().unwrap_or_else(|| "•".into())));
        }
        Some(BulletKind::Number) => {
            pp.bullet = Some(Bullet::AutoNum {
                scheme: b.scheme.clone().unwrap_or_else(|| "arabicPeriod".into()),
                start_at: b.start_at.map(first_number).filter(|n| *n != 1),
            });
            // Numbers are written in the typeface of the text.
            pp.bu_font = None;
        }
        Some(BulletKind::Picture) => {
            if let Some(rid) = &b.rid {
                let mut blip = XmlElement::new("a:blip");
                blip.attrs.push(("r:embed".into(), rid.clone()));
                let mut x = XmlElement::new("a:buBlip");
                x.children.push(XmlNode::Element(blip));
                pp.bullet = Some(Bullet::Blip(x));
            }
        }
        None => {
            if let (Some(Bullet::AutoNum { start_at, .. }), Some(n)) = (&mut pp.bullet, b.start_at)
            {
                *start_at = Some(first_number(n)).filter(|n| *n != 1);
            }
        }
    }
    if let Some(f) = &b.font {
        pp.bu_font = (!f.is_empty()).then(|| {
            Some(TextFont {
                typeface: f.clone(),
                ..TextFont::default()
            })
        });
    }
    if let Some(s) = b.size {
        // §21.1.2.4.9 buSzPct: 25 % to 400 %.
        let pct = (s.clamp(25.0, 400.0) * 1000.0).round() as i32;
        pp.bu_sz = Some(Some(Spacing::Percent(pct)));
    }
    if b.text_color {
        pp.bu_clr = Some(None);
    } else if let Some(c) = b.color.as_ref().and_then(|c| color_of(c).ok()) {
        pp.bu_clr = Some(Some(c));
    }
    let hangs = state.paragraph.is_some_and(|p| p.first_line < 0.0);
    if b.kind.is_some() && !hangs {
        if pp.mar_l.is_none_or(|m| m == STEP * lvl) {
            pp.mar_l = Some(STEP * (lvl + 1));
        }
        if pp.indent.is_none_or(|i| i == 0) {
            pp.indent = Some(-STEP);
        }
    }
}

/// §21.1.2.4.1 buAutoNum `startAt`: 1 to 32 767.
fn first_number(n: i32) -> i32 {
    n.clamp(1, 32_767)
}

/// The bullet of a paragraph with the effective properties `pp`.
pub(super) fn read(pp: &ParaProps, cx: &ColorContext<'_>) -> BulletFormat {
    let mut b = BulletFormat {
        kind: Some(BulletKind::None),
        size: Some(match pp.bu_sz {
            Some(Some(Spacing::Percent(p))) => f64::from(p) / 1000.0,
            _ => 100.0,
        }),
        font: match &pp.bu_font {
            Some(Some(f)) => Some(f.typeface.clone()),
            _ => None,
        },
        ..BulletFormat::default()
    };
    match &pp.bu_clr {
        Some(Some(c)) => b.color = Some(read_color(c, cx)),
        _ => b.text_color = true,
    }
    match &pp.bullet {
        Some(Bullet::Char(c)) => {
            b.kind = Some(BulletKind::Char);
            b.char = Some(c.clone());
        }
        Some(Bullet::AutoNum { scheme, start_at }) => {
            b.kind = Some(BulletKind::Number);
            b.scheme = Some(scheme.clone());
            b.start_at = Some(start_at.unwrap_or(1));
        }
        Some(Bullet::Blip(_)) => b.kind = Some(BulletKind::Picture),
        Some(Bullet::None) | None => {}
    }
    b
}
