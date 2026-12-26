//! Lists of an `.odp` deck: one list per run of list paragraphs, marks and levels kept.
#![allow(clippy::unwrap_used)]

mod support;

use bo_odf::{read_odp_deck, write_odp_deck, OdpDeck, OdpParagraph, OdpRun, OdpShape, OdpSlide};
use support::with_content;

fn para(text: &str, level: u8, bullet: bool, numbered: bool) -> OdpParagraph {
    OdpParagraph {
        runs: vec![OdpRun {
            text: text.into(),
            ..OdpRun::default()
        }],
        level,
        bullet,
        numbered,
        ..OdpParagraph::default()
    }
}

fn deck(paragraphs: Vec<OdpParagraph>) -> OdpDeck {
    OdpDeck {
        width: 9_144_000,
        height: 6_858_000,
        slides: vec![OdpSlide {
            name: "Trang 1".into(),
            shapes: vec![OdpShape {
                geometry: "rect".into(),
                class: Some("outline".into()),
                cx: 6_350_000,
                cy: 3_175_000,
                paragraphs,
                ..OdpShape::default()
            }],
            ..OdpSlide::default()
        }],
    }
}

fn marks(d: &OdpDeck) -> Vec<(String, u8, bool, bool)> {
    d.slides[0].shapes[0]
        .paragraphs
        .iter()
        .map(|p| (p.runs[0].text.clone(), p.level, p.bullet, p.numbered))
        .collect()
}

#[test]
fn marks_and_levels_round_trip() {
    let d = deck(vec![
        para("mở đầu", 0, false, false),
        para("một", 0, true, true),
        para("chấm", 1, true, false),
        para("sâu", 3, true, false),
        para("số con", 1, true, true),
        para("hai", 0, true, true),
        para("chấm ngoài", 0, true, false),
        // Indented to a level without a mark (§5.3.3 text:list-header).
        para("thụt không dấu", 2, false, false),
        para("cấp chín", 8, true, false),
        para("kết", 0, false, false),
    ]);
    let back = read_odp_deck(&write_odp_deck(&d).unwrap()).unwrap();
    assert_eq!(marks(&back), marks(&d));
}

/// Every numbered paragraph in a list of its own starts again at 1 in other applications.
#[test]
fn numbered_paragraphs_share_one_list() {
    let d = deck(vec![
        para("một", 0, true, true),
        para("con", 1, true, true),
        para("hai", 0, true, true),
        para("ba", 0, true, true),
    ]);
    let odp = write_odp_deck(&d).unwrap();
    let mut lists = 0;
    with_content(&odp, |c| {
        lists = c.matches("<text:list ").count();
        c.to_owned()
    });
    assert_eq!(lists, 2, "the outer list and the nested one");
}

/// §5.3.4: the first paragraph of an item is preceded by its number or bullet, the others are not.
#[test]
fn only_the_first_paragraph_of_an_item_has_its_mark() {
    let odp = write_odp_deck(&deck(vec![para("một", 0, true, true)])).unwrap();
    let odp = with_content(&odp, |c| {
        c.replace(
            "</text:p></text:list-item>",
            "</text:p><text:p>tiếp</text:p></text:list-item>",
        )
    });
    assert_eq!(
        marks(&read_odp_deck(&odp).unwrap()),
        [
            ("một".to_owned(), 0, true, true),
            ("tiếp".to_owned(), 0, false, false)
        ]
    );
}

/// §6.1.7, §6.1.8: Impress drops the text of a `text:span` inside a `text:a`, so the link is
/// inside the span.
#[test]
fn a_formatted_link_is_inside_its_span() {
    let run = |text: &str, bold: bool, link: Option<&str>| OdpRun {
        text: text.into(),
        bold,
        link: link.map(str::to_owned),
        ..OdpRun::default()
    };
    let link = Some("https://example.vn/");
    let d = deck(vec![OdpParagraph {
        runs: vec![
            run("Xem ", false, None),
            run("trang", true, link),
            run("  này  nhé ", false, link),
            run("sau", false, None),
        ],
        ..OdpParagraph::default()
    }]);
    let odp = write_odp_deck(&d).unwrap();
    with_content(&odp, |c| {
        for a in c.split("<text:a ").skip(1) {
            let a = a.split("</text:a>").next().unwrap();
            assert!(!a.contains("<text:"), "{a}");
        }
        c.to_owned()
    });
    let got = read_odp_deck(&odp).unwrap();
    let runs = &got.slides[0].shapes[0].paragraphs[0].runs;
    let seen: Vec<_> = runs
        .iter()
        .map(|r| (r.text.as_str(), r.bold, r.link.as_deref()))
        .collect();
    assert_eq!(
        seen,
        [
            ("Xem ", false, None),
            ("trang", true, link),
            ("  này  nhé ", false, link),
            ("sau", false, None)
        ]
    );
}
