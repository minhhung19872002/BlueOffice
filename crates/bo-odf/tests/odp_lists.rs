//! Lists of an `.odp` deck: one list per run of list paragraphs, marks and levels kept.
#![allow(clippy::unwrap_used)]

mod support;

use bo_odf::{
    read_odp_deck, write_odp_deck, OdpAutofit, OdpDeck, OdpParagraph, OdpRun, OdpShape, OdpSlide,
};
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
        ..OdpDeck::default()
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

fn placed(text: &str, margin: i64, indent: i64, number: Option<(&str, i32)>) -> OdpParagraph {
    OdpParagraph {
        margin_left: Some(margin),
        indent: Some(indent),
        number_scheme: number
            .map(|n| n.0.to_owned())
            .filter(|s| s != "arabicPeriod"),
        number_start: number.map(|n| n.1).filter(|n| *n != 1),
        ..para(text, 0, number.is_some(), number.is_some())
    }
}

/// §20.435, §20.433, §20.207, §20.225: margins and first lines, with and without a mark.
#[test]
fn indents_round_trip() {
    let bullet = |text: &str, margin, indent, level| OdpParagraph {
        level,
        bullet: true,
        ..placed(text, margin, indent, None)
    };
    let d = deck(vec![
        placed("thường", 0, 0, None),
        placed("thụt đầu dòng", 254_000, 127_000, None),
        placed("treo", 508_000, -254_000, None),
        bullet("dấu", 342_900, -342_900, 0),
        bullet("dấu xa hơn", 685_800, -228_600, 0),
        bullet("dấu lùi vào", 127_000, 254_000, 0),
        bullet("cấp hai", 1_143_000, -228_600, 1),
        OdpParagraph {
            level: 2,
            ..placed("không dấu cấp ba", 914_400, -127_000, None)
        },
    ]);
    let back = read_odp_deck(&write_odp_deck(&d).unwrap()).unwrap();
    assert_eq!(
        back.slides[0].shapes[0].paragraphs,
        d.slides[0].shapes[0].paragraphs
    );
}

/// §19.504, §19.506, §19.507, §19.874: every DrawingML scheme and the first number.
#[test]
fn number_schemes_and_starts_round_trip() {
    let schemes = [
        ("alphaLcParenR", "", "a", ")"),
        ("alphaUcPeriod", "", "A", "."),
        ("romanLcParenBoth", "(", "i", ")"),
        ("romanUcPeriod", "", "I", "."),
        ("arabicPlain", "", "1", ""),
        ("arabicPeriod", "", "1", "."),
        // No format of ODF: digits elsewhere, the scheme kept beside.
        ("circleNumDbPlain", "", "1", ""),
        ("thaiNumParenR", "", "1", ")"),
    ];
    let paras: Vec<_> = schemes
        .iter()
        .zip(1..)
        .map(|(s, i)| placed(s.0, 342_900, -342_900, Some((s.0, i))))
        .collect();
    let d = deck(paras);
    let odp = write_odp_deck(&d).unwrap();
    let back = read_odp_deck(&odp).unwrap();
    assert_eq!(
        back.slides[0].shapes[0].paragraphs,
        d.slides[0].shapes[0].paragraphs
    );
    with_content(&odp, |c| {
        for (_, prefix, format, suffix) in schemes {
            let want = format!(
                r#"style:num-prefix="{prefix}" style:num-suffix="{suffix}" style:num-format="{format}""#
            );
            assert!(c.contains(&want), "{want}");
        }
        c.to_owned()
    });
}

/// Numbers go on in one list when only the indents of a paragraph differ.
#[test]
fn other_indents_do_not_restart_the_numbers() {
    let n = Some(("alphaLcParenR", 1));
    let d = deck(vec![
        placed("a", 342_900, -342_900, n),
        placed("b", 685_800, -342_900, n),
        placed("c", 342_900, -342_900, n),
    ]);
    let odp = write_odp_deck(&d).unwrap();
    with_content(&odp, |c| {
        assert_eq!(c.matches("<text:list ").count(), 1);
        c.to_owned()
    });
    assert_eq!(
        read_odp_deck(&odp).unwrap().slides[0].shapes[0].paragraphs,
        d.slides[0].shapes[0].paragraphs
    );
}

/// Lists as other applications write them: a level without a number (§19.504), one with the
/// position of §17.20, an item that starts again (§19.874.3).
#[test]
fn list_levels_of_other_applications() {
    let odp = write_odp_deck(&deck(vec![
        placed("một", 342_900, -342_900, Some(("arabicPeriod", 1))),
        placed("hai", 342_900, -342_900, Some(("arabicPeriod", 1))),
        placed("ba", 342_900, -342_900, Some(("arabicPeriod", 1))),
    ]))
    .unwrap();
    let read = |f: &dyn Fn(&str) -> String| {
        read_odp_deck(&with_content(&odp, |c| f(c))).unwrap().slides[0].shapes[0]
            .paragraphs
            .clone()
    };
    let none = read(&|c| c.replace(r#"style:num-format="1""#, r#"style:num-format="""#));
    assert!(none.iter().all(|p| !p.bullet && !p.numbered));

    let aligned = read(&|c| {
        let a = c.find("<style:list-level-properties").unwrap();
        let b = a + c[a..].find("/>").unwrap() + 2;
        c.replacen(
            &c[a..b],
            r#"<style:list-level-properties text:list-level-position-and-space-mode="label-alignment"><style:list-level-label-alignment text:label-followed-by="listtab" fo:margin-left="36pt" fo:text-indent="-18pt"/></style:list-level-properties>"#,
            1,
        )
    });
    assert_eq!(aligned[0].margin_left, Some(457_200));
    assert_eq!(aligned[0].indent, Some(-228_600));

    let again = read(&|c| {
        c.replacen(
            "</text:list-item><text:list-item>",
            r#"</text:list-item><text:list-item text:start-value="5">"#,
            1,
        )
    });
    let starts: Vec<_> = again.iter().map(|p| p.number_start).collect();
    assert_eq!(starts, [None, Some(5), Some(5)]);
}

/// §20.360, §20.98: how the text and its shape fit each other.
#[test]
fn autofit_round_trips() {
    for fit in [
        None,
        Some(OdpAutofit::None),
        Some(OdpAutofit::Grow),
        Some(OdpAutofit::Shrink {
            font_scale: None,
            line_reduction: None,
        }),
        Some(OdpAutofit::Shrink {
            font_scale: Some(62_500),
            line_reduction: Some(20_000),
        }),
    ] {
        let mut d = deck(vec![para("chữ", 0, false, false)]);
        d.slides[0].shapes[0].autofit = fit;
        let odp = write_odp_deck(&d).unwrap();
        assert_eq!(
            read_odp_deck(&odp).unwrap().slides[0].shapes[0].autofit,
            fit
        );
        // Impress grows a shape that does not say it stays.
        let grow = fit == Some(OdpAutofit::Grow);
        with_content(&odp, |c| {
            assert!(c.contains(&format!(r#"draw:auto-grow-height="{grow}""#)));
            c.to_owned()
        });
    }
}
