//! The language of the texts charts generate (a process-wide choice: a test program of its own).

use bo_sheet::numfmt::{set_interface_language, Locale};

#[test]
fn generated_texts_follow_the_interface() {
    assert!(Locale::of_interface().vietnamese_names());
    set_interface_language("en-US");
    // Only the names change, the numbers keep their separators.
    assert!(!Locale::of_interface().vietnamese_names());
    assert_eq!(Locale::of_interface().decimal, Locale::VI_VN.decimal);
    set_interface_language("vi-VN");
    assert!(Locale::of_interface().vietnamese_names());
}
