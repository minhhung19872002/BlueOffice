#[test]
fn dump() {
    let out = std::env::temp_dir().join("zz-decks");
    std::fs::create_dir_all(&out).unwrap();
    let ok = std::process::Command::new(env!("CARGO_BIN_EXE_bo-cli"))
        .arg("sample-slides")
        .arg(&out)
        .status()
        .unwrap();
    assert!(ok.success());
    let old = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/slide");
    for e in std::fs::read_dir(&out).unwrap() {
        let e = e.unwrap();
        let new = std::fs::read(e.path()).unwrap();
        if std::fs::read(old.join(e.file_name())).unwrap_or_default() != new {
            println!("ZZBEGIN {}", e.file_name().to_string_lossy());
            for c in new.chunks(500) {
                let s: String = c.iter().map(|b| format!("{b:02x}")).collect();
                println!("ZZ{s}");
            }
            println!("ZZEND");
        }
    }
}
