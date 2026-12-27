//! Instructions of single key presses under callgrind (temporary).
#[path = "../tests/support/big_doc.rs"]
mod big_doc;

#[inline(never)]
fn timed_key(e: &mut bo_engine::Engine, cmd: bo_engine::Command) -> usize {
    big_doc::edit_and_fetch_visible(e, cmd)
}

fn main() {
    let which = std::env::args().nth(1).expect("name");
    if which == "layout" {
        let doc = big_doc::big_doc(300);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
        let mut fonts = bo_text::FontManager::new();
        fonts.add_fonts_from_dir(&dir);
        std::hint::black_box(
            bo_layout::layout_document(&doc, &mut fonts, &mut bo_layout::LayoutCache::new()).ok(),
        );
        return;
    }
    let mut e = big_doc::engine_with_big_doc();
    for (name, cmd, undo) in big_doc::edits() {
        if name == which {
            big_doc::prepare(&mut e, name);
            for _ in 0..5 {
                std::hint::black_box(timed_key(&mut e, cmd.clone()));
                big_doc::edit_and_fetch_visible(&mut e, undo.clone());
            }
        }
    }
}
