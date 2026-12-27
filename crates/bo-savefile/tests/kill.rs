//! A program ended from outside at any moment of a save leaves the old document or the new one.
//! The test starts itself again as the program that saves, and ends it.
#![allow(clippy::unwrap_used)]
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

const CHILD: &str = "BO_SAVEFILE_KILL";
const LEN: usize = 200_000;

/// Saves over the file named in the environment until it is ended; nothing without that name.
#[test]
fn saves_until_it_is_ended() {
    let Some(path) = std::env::var_os(CHILD).map(PathBuf::from) else {
        return;
    };
    for i in 0..u32::MAX {
        let letter = b'a' + u8::try_from(i % 26).unwrap();
        // Different lengths: a mix of two documents shows.
        let len = LEN + usize::try_from(i % 26).unwrap() * 1000;
        bo_savefile::write(&path, &vec![letter; len]).unwrap();
        if i == 0 {
            // Past the capture of the test harness.
            let mut out = std::io::stderr();
            writeln!(out, "saving").unwrap();
        }
    }
}

fn whole(path: &Path) -> Result<u8, String> {
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    let first = *b.first().ok_or("empty")?;
    if first == b'0' {
        return Ok(first);
    }
    let len = LEN + usize::from(first - b'a') * 1000;
    if b.len() != len || b.iter().any(|x| *x != first) {
        return Err(format!("{} bytes, begins with {first}", b.len()));
    }
    Ok(first)
}

#[test]
fn a_document_is_whole_whenever_the_program_is_ended() {
    let dir = std::env::temp_dir().join(format!("bo-savefile-kill-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.docx");
    std::fs::write(&path, b"0").unwrap();
    let mut bad = Vec::new();
    for round in 0..120 {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["saves_until_it_is_ended", "--exact", "--nocapture"])
            .env(CHILD, &path)
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stderr.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        assert_eq!(line.trim(), "saving", "round {round}");
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap();
        std::thread::sleep(Duration::from_micros(u64::from(
            now.subsec_nanos() / 7 % 40_000,
        )));
        child.kill().unwrap();
        child.wait().unwrap();
        if let Err(e) = whole(&path) {
            let names: Vec<_> = std::fs::read_dir(&dir)
                .unwrap()
                .map(|e| e.unwrap().file_name())
                .collect();
            bad.push(format!("round {round}: {e}; {names:?}"));
            std::fs::write(&path, b"0").unwrap();
        }
        // What was left goes, so that every round starts alike.
        for e in std::fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            if p != path {
                std::fs::remove_file(p).unwrap();
            }
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(bad, Vec::<String>::new());
}
