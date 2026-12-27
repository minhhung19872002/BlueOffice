//! With the feature `helper`: builds `blueocr` from the sources of Leptonica and Tesseract and
//! puts it beside the programs of the workspace. Every download is checked against its hash.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=helper");
    #[cfg(feature = "helper")]
    helper::build();
}

#[cfg(feature = "helper")]
mod helper {
    use sha2::{Digest, Sha256};
    use std::fmt::Write as _;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::{env, fs};

    /// Name, address and SHA-256 of what is downloaded.
    const SOURCES: [(&str, &str, &str); 4] = [
        (
            "leptonica-1.87.0.tar.gz",
            "https://github.com/DanBloomberg/leptonica/releases/download/1.87.0/leptonica-1.87.0.tar.gz",
            "c73363397f96eb1295602bf44d708a994ad42046c791bf03ea0505d829bdb6a7",
        ),
        (
            "tesseract-5.5.6.tar.gz",
            "https://github.com/tesseract-ocr/tesseract/archive/refs/tags/5.5.6.tar.gz",
            "0344a7f4dee60cb59aa3898537db71e704657e7ed5d1ab3d4abf21f15c8a6cdd",
        ),
        (
            "vie.traineddata",
            "https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/87416418657359cb625c412a48b6e1d6d41c29bd/vie.traineddata",
            "79df64caf7bcfb2a27df5042ecb6121e196eada34da774956995747636d5bfa1",
        ),
        (
            "eng.traineddata",
            "https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/87416418657359cb625c412a48b6e1d6d41c29bd/eng.traineddata",
            "7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2",
        ),
    ];

    /// No picture formats in Leptonica: the app sends plain dots.
    const LEPTONICA: [&str; 10] = [
        "-DSW_BUILD=OFF",
        "-DBUILD_PROG=OFF",
        "-DENABLE_ZLIB=OFF",
        "-DENABLE_PNG=OFF",
        "-DENABLE_GIF=OFF",
        "-DENABLE_JPEG=OFF",
        "-DENABLE_TIFF=OFF",
        "-DENABLE_WEBP=OFF",
        "-DENABLE_OPENJPEG=OFF",
        "-DCMAKE_POLICY_DEFAULT_CMP0091=NEW",
    ];
    const TESSERACT: [&str; 10] = [
        "-DBUILD_TRAINING_TOOLS=OFF",
        "-DBUILD_TESTS=OFF",
        "-DGRAPHICS_DISABLED=ON",
        "-DDISABLED_LEGACY_ENGINE=ON",
        "-DDISABLE_TIFF=ON",
        "-DDISABLE_ARCHIVE=ON",
        "-DDISABLE_CURL=ON",
        "-DINSTALL_CONFIGS=OFF",
        "-DENABLE_CCACHE=OFF",
        "-DWIN32_MT_BUILD=ON",
    ];

    fn run(c: &mut Command) {
        let done = c.status().unwrap_or_else(|e| panic!("{c:?}: {e}"));
        assert!(done.success(), "{c:?}: {done}");
    }

    fn hash(file: &Path) -> Option<String> {
        let mut out = String::new();
        for b in Sha256::digest(fs::read(file).ok()?) {
            let _ = write!(out, "{b:02x}");
        }
        Some(out)
    }

    /// CMake: configure `from`, build it in release and install it into `into`.
    fn cmake(from: &Path, work: &Path, into: &Path, options: &[&str]) {
        run(Command::new("cmake")
            .arg("-S")
            .arg(from)
            .arg("-B")
            .arg(work)
            .args(["-A", "x64", "-DBUILD_SHARED_LIBS=OFF"])
            .arg("-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded")
            .arg(format!("-DCMAKE_INSTALL_PREFIX={}", into.display()))
            .arg(format!("-DCMAKE_PREFIX_PATH={}", into.display()))
            .args(options));
        let mut build = Command::new("cmake");
        build
            .arg("--build")
            .arg(work)
            .args(["--config", "Release", "--parallel"]);
        run(&mut build);
    }

    pub fn build() {
        assert!(
            env::var("CARGO_CFG_WINDOWS").is_ok(),
            "blueocr is built for Windows only so far"
        );
        let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
        let here = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest folder"));
        let system = PathBuf::from(env::var_os("SystemRoot").expect("SystemRoot")).join("System32");
        for (name, from, want) in SOURCES {
            let file = out.join(name);
            if hash(&file).as_deref() != Some(want) {
                run(Command::new(system.join("curl.exe"))
                    .args(["-sSfL", "--retry", "6", "-o"])
                    .arg(&file)
                    .arg(from));
                assert_eq!(
                    hash(&file).as_deref(),
                    Some(want),
                    "{name} is not what it was"
                );
            }
            if name.ends_with(".gz") {
                run(Command::new(system.join("tar.exe"))
                    .current_dir(&out)
                    .args(["-xf", name]));
            }
        }
        let kit = out.join("kit");
        let install = |work: &Path| {
            run(Command::new("cmake")
                .arg("--install")
                .arg(work)
                .args(["--config", "Release"]));
        };
        for (name, options) in [
            ("leptonica-1.87.0", &LEPTONICA),
            ("tesseract-5.5.6", &TESSERACT),
        ] {
            let work = out.join(format!("{name}-build"));
            cmake(&out.join(name), &work, &kit, options);
            install(&work);
        }
        let work = out.join("blueocr-build");
        // Forward slashes: the path goes into a resource script.
        let models = format!("-DMODELS={}", out.display()).replace('\\', "/");
        cmake(&here.join("helper"), &work, &kit, &[models.as_str()]);
        // OUT_DIR is target/<profile>/build/<package>/out.
        let to = out
            .ancestors()
            .nth(3)
            .expect("target folder")
            .join("blueocr.exe");
        fs::copy(work.join("Release/blueocr.exe"), &to).expect("blueocr.exe");
        println!("cargo:rustc-env=BLUEOCR={}", to.display());
    }
}
