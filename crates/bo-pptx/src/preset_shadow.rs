//! §20.1.8.49 prstShdw: one of twenty preset shadows (§20.1.10.52 ST_PresetShadowVal). The
//! specification only names them; what each looks like was measured on the reference app: a flat
//! shadow moved by `dist` along `dir`, most of them also scaled, leaning or lying in front.
//! The element stays as it is in the file; here it is read as the outer shadow it stands for.

use bo_model::slide::{OuterShadow, XmlElement};

/// Attribute of a shadow read by [`outer`] that has a second, lighter copy: how many times
/// `dist` that copy is away. Only drawing knows it; it is never written.
pub(crate) const SECOND: &str = "second";

/// Lean of the leaning ones, 60 000ths of a degree: 0.866 of the height sideways.
const LEAN: i32 = 2_453_608;

/// The outer shadow the preset shadow `x` stands for.
pub fn outer(x: &XmlElement) -> Option<OuterShadow> {
    if x.local() != "prstShdw" {
        return None;
    }
    let n: u32 = x.attr("prst")?.strip_prefix("shdw")?.parse().ok()?;
    // Width and height against the shape (1/1000 %), lean, and the point that stays put.
    let (sx, sy, kx, algn) = match n {
        3 | 11 => (100, 50, LEAN, "b"),
        4 | 12 => (100, 50, -LEAN, "b"),
        7 | 15 => (100, -50, LEAN, "b"),
        8 | 16 => (100, -50, -LEAN, "b"),
        9 => (75, 75, 0, "tl"),
        10 => (125, 125, 0, "br"),
        19 => (100, 50, 0, "b"),
        20 => (100, -100, 0, "b"),
        1..=20 => (100, 100, 0, "ctr"),
        _ => return None,
    };
    let mut attrs = Vec::new();
    let mut put = |k: &str, v: String| attrs.push((k.to_owned(), v));
    if sx != 100 {
        put("sx", (sx * 1000).to_string());
    }
    if sy != 100 {
        put("sy", (sy * 1000).to_string());
    }
    if kx != 0 {
        put("kx", kx.to_string());
    }
    put("algn", algn.to_owned());
    // It falls the same way however the shape is turned (measured).
    put("rotWithShape", "0".to_owned());
    match n {
        13 => put(SECOND, "2".to_owned()),
        17 | 18 => put(SECOND, "-1".to_owned()),
        _ => {}
    }
    Some(OuterShadow {
        blur_rad: None,
        dist: x.attr("dist").and_then(|v| v.parse().ok()),
        dir: x.attr("dir").and_then(|v| v.parse().ok()),
        color: x
            .elements()
            .find(|c| bo_drawingml::color::is_color_element(&c.name))
            .and_then(bo_drawingml::color::parse_color),
        attrs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(prst: &str) -> Option<OuterShadow> {
        let xml = format!(
            r#"<a:prstShdw prst="{prst}" dist="107763" dir="2700000"><a:srgbClr val="808080"/></a:prstShdw>"#
        );
        outer(&bo_drawingml::dom::parse(xml.as_bytes(), "/t.xml").unwrap())
    }

    #[test]
    fn every_preset_is_an_outer_shadow() {
        for n in 1..=20 {
            let s = read(&format!("shdw{n}")).unwrap();
            assert_eq!((s.dist, s.dir), (Some(107_763), Some(2_700_000)), "{n}");
            assert!(s.color.is_some() && s.blur_rad.is_none());
        }
        assert!(read("shdw0").is_none() && read("shdw21").is_none() && read("x").is_none());
        let at = |p: &str, k: &str| {
            let s = read(p).unwrap();
            s.attrs.iter().find(|a| a.0 == k).map(|a| a.1.clone())
        };
        assert_eq!(at("shdw9", "sx").as_deref(), Some("75000"));
        assert_eq!(at("shdw8", "sy").as_deref(), Some("-50000"));
        assert_eq!(at("shdw12", "kx").as_deref(), Some("-2453608"));
        assert_eq!(at("shdw17", SECOND).as_deref(), Some("-1"));
        assert_eq!(at("shdw1", SECOND), None);
    }
}
