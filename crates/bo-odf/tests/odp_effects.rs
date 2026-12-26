//! What ODF has no words for in a deck: transitions without a SMIL type keep their own name,
//! effects on paragraphs and calls to clips keep their target, deep outline levels their bullet.
#![allow(clippy::unwrap_used)]

mod support;

use bo_engine::Engine;
use bo_model::slide::{AnimClass, AnimTarget, Presentation, TransitionKind};
use support::with_content;

fn corpus(name: &str) -> Engine {
    let path = format!(
        "{}/../../tests/corpus/slide/{name}.pptx",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut e = Engine::with_bundled_fonts();
    e.open(&std::fs::read(path).unwrap(), "a.pptx").unwrap();
    e
}

fn reopened(odp: &[u8]) -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.open(odp, "a.odp").unwrap();
    e
}

type Tr = (Option<TransitionKind>, Option<String>, Option<u32>);

fn transitions(p: &Presentation) -> Vec<Tr> {
    p.slides
        .iter()
        .map(|s| {
            s.transition.as_ref().map_or((None, None, None), |t| {
                (t.kind.clone(), t.dir.clone(), t.dur_ms)
            })
        })
        .collect()
}

#[test]
fn transitions_without_a_smil_type_come_back() {
    let e = corpus("slide-edit-transitions-all");
    let before = transitions(e.presentation().unwrap());
    assert!(before
        .iter()
        .any(|t| matches!(&t.0, Some(TransitionKind::Other(n)) if n.starts_with("p15:"))));
    let odp = e.export_as("odp").unwrap();
    assert_eq!(transitions(reopened(&odp).presentation().unwrap()), before);
    // The file written from the .odp is a valid deck of its own.
    let mut again = Engine::with_bundled_fonts();
    again
        .open(&reopened(&odp).save_pptx().unwrap(), "b.pptx")
        .unwrap();
    assert_eq!(transitions(again.presentation().unwrap()), before);
}

#[test]
fn a_transition_changed_elsewhere_wins_over_the_kept_one() {
    let odp = corpus("slide-edit-transitions-all")
        .export_as("odp")
        .unwrap();
    // Another program sets a dissolve and leaves the attributes it does not know.
    let odp = with_content(&odp, |c| {
        c.replace(
            r#"smil:type="fade" smil:subtype="crossfade""#,
            r#"smil:type="dissolve" smil:subtype="default""#,
        )
    });
    let e = reopened(&odp);
    let kinds = transitions(e.presentation().unwrap());
    assert!(!kinds
        .iter()
        .any(|t| matches!(&t.0, Some(TransitionKind::Other(n)) if n.starts_with("p15:"))));
    // An effect name that is no effect is not written to the deck.
    let odp = with_content(&odp, |c| {
        c.replace(
            r#"bo:transition="p15:prstTrans""#,
            r#"bo:transition="p15:x/&gt;&lt;a""#,
        )
    });
    assert_eq!(transitions(reopened(&odp).presentation().unwrap()), kinds);
}

#[test]
fn effects_on_paragraphs_keep_them() {
    let e = corpus("slide-edit-anim-build-elements");
    let targets = |p: &Presentation| -> Vec<AnimTarget> {
        p.slides[1]
            .timing
            .iter()
            .flat_map(|t| &t.animations)
            .filter_map(|a| a.opts.target.clone())
            .collect()
    };
    let before = targets(e.presentation().unwrap());
    assert_eq!(before.len(), 5);
    let back = reopened(&e.export_as("odp").unwrap());
    let p = back.presentation().unwrap();
    assert_eq!(targets(p), before);
    // §19.5 bldP: the text is one build, by paragraph.
    assert_eq!(p.slides[1].timing.as_ref().unwrap().builds.len(), 1);
}

#[test]
fn clips_started_by_the_show_still_are() {
    let calls = |p: &Presentation| -> Vec<usize> {
        p.slides
            .iter()
            .map(|s| {
                s.timing
                    .iter()
                    .flat_map(|t| &t.animations)
                    .filter(|a| {
                        a.class == AnimClass::Other("mediacall".into())
                            && bo_engine::slide_edit::media_playback::media_cmd(a)
                                == Some("playFrom(0.0)")
                    })
                    .count()
            })
            .collect()
    };
    for name in ["slide-rec-narration", "slide-rec-camera-ink"] {
        let e = corpus(name);
        let before = calls(e.presentation().unwrap());
        assert!(before.iter().sum::<usize>() > 0);
        let back = reopened(&e.export_as("odp").unwrap());
        let p = back.presentation().unwrap();
        assert_eq!(calls(p), before, "{name}");
        // The node the clip plays in (§19.5 audio / video).
        assert!(p.slides[0].timing.iter().any(|t| !t.others.is_empty()));
    }
}

#[test]
fn outline_levels_below_the_third_keep_their_bullet() {
    let e = corpus("slide-edit-anim-build-elements");
    let bullets = |p: &Presentation| -> Vec<(u8, bool)> {
        bo_pptx::flatten(p).slides[1].shapes[1]
            .paragraphs
            .iter()
            .map(|p| (p.level, p.bullet))
            .collect()
    };
    let before = bullets(e.presentation().unwrap());
    assert!(before.contains(&(4, true)), "{before:?}");
    let back = reopened(&e.export_as("odp").unwrap());
    assert_eq!(bullets(back.presentation().unwrap()), before);
}
