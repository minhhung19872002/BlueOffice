//! Turning one page draws only that page and its thumbnail again.
use crate::editor_tests::{window, Fixed, Store};
use crate::reader_view::THUMB_KEY;
use crate::EditorWindow;

fn drawn(w: &mut EditorWindow) -> Vec<usize> {
    let mut store = Store::default();
    w.paint(&mut crate::editor_tests::Rec::default());
    while w.prepare(&mut store) {}
    let mut keys: Vec<usize> = store.keys.keys().map(|k| k % (1 << 26)).collect();
    keys.sort_unstable();
    keys
}

#[test]
fn a_chosen_page_has_a_band_behind_it() {
    let mut w = window(4);
    w.run("panel.pages", &Fixed);
    let bands = |w: &mut EditorWindow| {
        let mut r = crate::editor_tests::Rec::default();
        w.paint(&mut r);
        let c = bo_render::Rgba(112, 179, 230, 255);
        r.rects.iter().filter(|(_, x)| *x == c).count()
    };
    assert_eq!(bands(&mut w), 0);
    w.r.choose_thumbs31([1]);
    assert_eq!(bands(&mut w), 1);
    w.r.choose_thumbs31([0, 1]);
    assert_eq!(bands(&mut w), 2);
}

#[test]
fn only_the_turned_page_is_drawn_again() {
    let mut w = window(4);
    w.run("panel.pages", &Fixed);
    let first = drawn(&mut w);
    for i in 0..4 {
        assert!(first.contains(&(THUMB_KEY + i)), "{first:?}");
    }
    assert_eq!(drawn(&mut w), Vec::<usize>::new());
    let turn = |w: &mut EditorWindow| {
        w.with_doc(|d| d.rotate_pages(&[0], 1)).expect("turns");
        w.after_doc_edit();
    };
    turn(&mut w);
    let again = drawn(&mut w);
    assert!(
        again.contains(&0) && again.contains(&THUMB_KEY),
        "{again:?}"
    );
    assert!(!again.iter().any(|k| *k > THUMB_KEY), "{again:?}");
    w.undo(true);
    let back = drawn(&mut w);
    assert!(back.contains(&THUMB_KEY), "{back:?}");
    assert!(!back.iter().any(|k| *k > THUMB_KEY), "{back:?}");
}

#[test]
fn what_needs_two_pages_is_grey_with_one() {
    let ids = [
        "org.delete",
        "org.reverse",
        "org.move",
        "org.swap",
        "view.facing",
    ];
    let one = window(1);
    assert!(ids.iter().all(|id| !one.r.enabled(id)));
    let two = window(2);
    assert!(ids.iter().all(|id| two.r.enabled(id)));
}

#[test]
fn a_portfolio_is_made_from_the_convert_tab() {
    let mut w = window(1);
    w.show_tab(1, &Fixed);
    w.paint(&mut crate::editor_tests::Rec::default());
    w.run("conv.portfolio", &Fixed);
    let rows = w.r.menu_commands26();
    let commands: Vec<&str> = rows.iter().map(|r| r.1.as_str()).collect();
    assert_eq!(commands, ["folio28.files", "folio28.blank"]);
}
