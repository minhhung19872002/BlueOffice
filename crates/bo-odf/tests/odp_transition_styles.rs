//! Transitions that the reference application knows only by the older attribute
//! `presentation:transition-style` (ODF 1.3 Part 3, §20.239).
#![allow(clippy::unwrap_used)]

use bo_odf::{read_odp_deck, write_odp_deck, OdpDeck, OdpSlide, OdpTransition};
use std::io::{Cursor, Read, Write};

/// `odp` with `edit` applied to its content.
fn edited(odp: &[u8], edit: impl Fn(String) -> String) -> Vec<u8> {
    let mut old = zip::ZipArchive::new(Cursor::new(odp)).unwrap();
    let mut new = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..old.len() {
        let mut file = old.by_index(i).unwrap();
        let name = file.name().unwrap().into_owned();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        if name == "content.xml" {
            data = edit(String::from_utf8(data).unwrap()).into_bytes();
        }
        let options = zip::write::SimpleFileOptions::default();
        new.start_file(name, options).unwrap();
        new.write_all(&data).unwrap();
    }
    new.finish().unwrap().into_inner()
}

// source: the .odp the reference application writes of slide-edit-transitions-all.pptx, and what
// it reads of ours with and without the attribute.
#[test]
fn transitions_have_their_older_name_too() {
    for (smil_type, subtype, style) in [
        ("random", "random", "random"),
        ("dissolve", "default", "dissolve"),
        ("randomBarWipe", "vertical", "vertical-lines"),
        ("randomBarWipe", "horizontal", "horizontal-lines"),
        ("checkerBoardWipe", "down", "vertical-checkerboard"),
        ("checkerBoardWipe", "across", "horizontal-checkerboard"),
    ] {
        let deck = OdpDeck {
            width: 9_144_000,
            height: 6_858_000,
            slides: vec![OdpSlide {
                transition: Some(OdpTransition {
                    smil_type: smil_type.into(),
                    subtype: subtype.into(),
                    ..OdpTransition::default()
                }),
                ..OdpSlide::default()
            }],
            ..OdpDeck::default()
        };
        let odp = write_odp_deck(&deck).unwrap();
        let named = format!(r#"presentation:transition-style="{style}""#);
        let smil = format!(r#" smil:type="{smil_type}" smil:subtype="{subtype}""#);
        // Its own files have nothing but the older name.
        let odp = edited(&odp, |xml| {
            assert!(xml.contains(&named), "{style}");
            assert!(xml.contains(&smil), "{style}");
            xml.replace(&smil, "")
        });
        let back = read_odp_deck(&odp).unwrap();
        let t = back.slides[0].transition.as_ref().unwrap();
        assert_eq!(
            (t.smil_type.as_str(), t.subtype.as_str()),
            (smil_type, subtype)
        );
    }
}
