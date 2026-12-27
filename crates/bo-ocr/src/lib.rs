//! Text recognition of page pictures.
//!
//! The recognition itself (Tesseract, Apache-2.0, with Leptonica, BSD) is C++ and runs in a
//! program of its own, `blueocr`: a picture that brings it down does not take the document along,
//! and no unsafe code comes into the app. It gets grey dots through its input and answers with
//! words through its output; see `helper/main.cpp` for the lines they exchange.
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};

/// File name of the helper program.
pub const PROGRAM: &str = "blueocr.exe";
/// The languages inside the helper program.
pub const LANGUAGES: [&str; 2] = ["vie", "eng"];
/// Most dots of a picture (as in the helper).
const MOST: usize = 120_000_000;
/// Longest line of an answer taken, bytes.
const LINE: u64 = 1 << 16;
/// Most words of a page.
const WORDS: usize = 200_000;

/// A grey picture: 0 is black, rows from the top without gaps.
#[derive(Debug, Clone, Copy)]
pub struct Grey<'a> {
    /// Dots across.
    pub width: usize,
    /// Dots down.
    pub height: usize,
    /// `width * height` bytes.
    pub dots: &'a [u8],
    /// Dots per inch.
    pub dpi: u32,
}

/// A word, in dots of the picture from its top left corner.
#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    /// Left, top, right, bottom.
    pub rect: [f32; 4],
    /// How sure the recognition is, 0 to 100.
    pub confidence: f32,
    /// What it says.
    pub text: String,
}

/// A line of text.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Line {
    /// Two points of the baseline: x, y, x, y.
    pub baseline: [f32; 4],
    /// From the lowest to the highest letter.
    pub height: f32,
    /// How far letters go below the baseline (not negative).
    pub down: f32,
    /// How far tall letters go above the small ones (not negative).
    pub up: f32,
    /// Number of the block of the page it is in, from 0.
    pub block: usize,
    /// It starts a paragraph.
    pub starts: bool,
    /// Its words, in reading order.
    pub words: Vec<Word>,
}

/// Stops a recognition from another thread.
#[derive(Clone)]
pub struct Stop(Arc<Mutex<Child>>);

impl Stop {
    /// End the helper program; the reading in work fails.
    pub fn stop(&self) {
        let mut c = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = c.kill();
        let _ = c.wait();
    }
}

/// The running helper program; it reads page after page and ends with this value.
pub struct Reader {
    child: Stop,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.child.stop();
    }
}

/// The helper program beside this one, when it is there.
pub fn beside_app() -> Option<PathBuf> {
    let file = std::env::current_exe().ok()?.with_file_name(PROGRAM);
    file.is_file().then_some(file)
}

impl Reader {
    /// Start `program` for `languages` (of [`LANGUAGES`], the main one first).
    pub fn start(program: &Path, languages: &[&str]) -> Result<Self, String> {
        if languages.is_empty() || languages.iter().any(|l| !LANGUAGES.contains(l)) {
            return Err("unknown language".into());
        }
        let mut c = Command::new(program);
        c.arg(languages.join("+"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            /// No console window (`CREATE_NO_WINDOW`). Not below the app in turn: on a busy
            /// computer such a program gets no time for seconds.
            const QUIET: u32 = 0x0800_0000;
            c.creation_flags(QUIET);
        }
        let mut child = c.spawn().map_err(|e| e.to_string())?;
        let pipes = child.stdin.take().zip(child.stdout.take());
        let (input, output) = pipes.ok_or("no pipes")?;
        let mut r = Self {
            child: Stop(Arc::new(Mutex::new(child))),
            input,
            output: BufReader::new(output),
        };
        match r.line()?.as_str() {
            "ready" => Ok(r),
            other => Err(other.replace('\t', " ")),
        }
    }

    /// What ends the reading from elsewhere.
    pub fn stopper(&self) -> Stop {
        self.child.clone()
    }

    fn line(&mut self) -> Result<String, String> {
        let mut s = String::new();
        let n = (&mut self.output)
            .take(LINE)
            .read_line(&mut s)
            .map_err(|e| e.to_string())?;
        if n == 0 || !s.ends_with('\n') {
            return Err("the text recognition ended unexpectedly".into());
        }
        s.truncate(s.trim_end_matches(['\n', '\r']).len());
        Ok(s)
    }

    /// The lines of text of a picture. After an error the program is not usable any more.
    pub fn read(&mut self, g: &Grey<'_>) -> Result<Vec<Line>, String> {
        let dots = g.width.checked_mul(g.height).unwrap_or(0);
        let long = g.width.max(g.height) > 32_767;
        if dots == 0 || dots > MOST || dots != g.dots.len() || long {
            return Err("the picture is empty or too large".into());
        }
        writeln!(
            self.input,
            "page {} {} {}",
            g.width,
            g.height,
            g.dpi.clamp(70, 2400)
        )
        .and_then(|()| self.input.write_all(g.dots))
        .and_then(|()| self.input.flush())
        .map_err(|e| e.to_string())?;
        let mut page = Page::default();
        let size = [g.width as f32, g.height as f32];
        loop {
            let s = self.line()?;
            if s == "end" {
                break;
            }
            page.take(&s, size)?;
        }
        page.lines.retain(|l| !l.words.is_empty());
        Ok(page.lines)
    }
}

#[derive(Default)]
struct Page {
    lines: Vec<Line>,
    blocks: usize,
    starts: bool,
    words: usize,
}

/// `N` numbers between tabs, and what follows them.
fn numbers<const N: usize>(s: &str) -> Option<([f32; N], &str)> {
    let mut out = [0.0; N];
    let mut rest = s;
    for v in &mut out {
        let (n, r) = rest.split_once('\t').unwrap_or((rest, ""));
        *v = n.parse().ok().filter(|v: &f32| v.is_finite())?;
        rest = r;
    }
    Some((out, rest))
}

impl Page {
    fn take(&mut self, s: &str, size: [f32; 2]) -> Result<(), String> {
        let (kind, rest) = s.split_once('\t').unwrap_or((s, ""));
        let odd = || format!("the text recognition answered \"{kind}\"");
        match kind {
            "block" => self.blocks += 1,
            "par" => self.starts = true,
            "line" => {
                let ([x1, y1, x2, y2, height, down, up], _) = numbers(rest).ok_or_else(odd)?;
                self.lines.push(Line {
                    baseline: [x1, y1, x2, y2],
                    height: height.abs(),
                    down: down.abs(),
                    up: up.abs(),
                    block: self.blocks.saturating_sub(1),
                    starts: std::mem::take(&mut self.starts),
                    words: Vec::new(),
                });
            }
            "word" => {
                let ([l, t, r, b, confidence], text) = numbers(rest).ok_or_else(odd)?;
                self.words += 1;
                let line = self.lines.last_mut().ok_or_else(odd)?;
                if self.words > WORDS {
                    return Err("too many words".into());
                }
                let rect = [
                    l.clamp(0.0, size[0]),
                    t.clamp(0.0, size[1]),
                    r.clamp(0.0, size[0]),
                    b.clamp(0.0, size[1]),
                ];
                let text: String = text.chars().filter(|c| !c.is_control()).collect();
                if rect[2] > rect[0] && rect[3] > rect[1] && !text.trim().is_empty() {
                    line.words.push(Word {
                        rect,
                        confidence: confidence.clamp(0.0, 100.0),
                        text,
                    });
                }
            }
            "error" => return Err(format!("text recognition: {rest}")),
            _ => return Err(odd()),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_is_read_and_kept_within_the_picture() {
        let mut p = Page::default();
        for s in [
            "block\t0\t0\t90\t50",
            "par",
            "line\t10\t30\t80\t31\t20.5\t-4\t5",
            "word\t10\t12\t40\t34\t96.5\tTiếng",
            "word\t45\t12\t400\t34\t41\tViệt",
            "word\t45\t12\t45\t34\t41\tthin",
            "line\t10\t40\t80\t40\t20\t4\t5",
        ] {
            p.take(s, [90.0, 50.0]).expect(s);
        }
        let l = &p.lines[0];
        assert!(l.starts && !p.lines[1].starts);
        assert_eq!((l.down, l.block, l.words.len()), (4.0, 0, 2));
        assert_eq!(l.words[1].text, "Việt");
        assert_eq!(l.words[1].rect, [45.0, 12.0, 90.0, 34.0]);
        for bad in [
            "word\t1\t2",
            "word\tx\t1\t1\t1\t1\ta",
            "line\tNaN",
            "what",
            "error\tmemory",
        ] {
            assert!(p.take(bad, [90.0, 50.0]).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_word_needs_a_line_and_a_language_must_be_known() {
        let mut p = Page::default();
        assert!(p.take("word\t1\t1\t5\t5\t90\ta", [9.0, 9.0]).is_err());
        let none = Path::new("no such program");
        assert!(Reader::start(none, &["vie"]).is_err());
        assert!(Reader::start(none, &["--help"]).is_err());
        assert!(Reader::start(none, &[]).is_err());
    }
}
