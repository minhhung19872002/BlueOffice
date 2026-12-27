//! BlueReader round 22 (a child of `reader_window`): User Manual, Help Center and Command Line
//! Help open the built-in guide, a PDF made here from `help/bluereader.txt` (our own words; no
//! web links) with contents and bookmarks, each at its own chapter.
//!
//! The text's marks: `# ` chapter (new page), `## ` section, `- ` list item, `$ ` command,
//! `keys :: meaning` a row of two columns, anything else a paragraph.
use super::ReaderWindow;
use bo_pdfread::PdfDocument;
use std::fmt::Write as _;

/// The program and its guide.
const READER: (&str, &str) = ("BlueReader", include_str!("help/bluereader.txt"));
const EDITOR: (&str, &str) = ("BlueEditor", include_str!("help/blueeditor.txt"));

/// A4 with its margins, in points.
const PAGE: (f32, f32) = (595.0, 842.0);
const LEFT: f32 = 64.0;
const TOP: f32 = 772.0;
const BOTTOM: f32 = 64.0;
const WIDTH: f32 = PAGE.0 - 2.0 * LEFT;

/// Advance widths of Helvetica from the space to the tilde, thousandths of the size.
const WIDTHS: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

fn width(s: &str, size: f32) -> f32 {
    s.bytes()
        .map(|b| {
            let i = usize::from(b.saturating_sub(32));
            f32::from(WIDTHS.get(i).copied().unwrap_or(556))
        })
        .sum::<f32>()
        * size
        / 1000.0
}

fn wrap(s: &str, size: f32, room: f32) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for word in s.split_whitespace() {
        let longer = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if width(&longer, size) > room && !line.is_empty() {
            out.push(std::mem::replace(&mut line, word.to_owned()));
        } else {
            line = longer;
        }
    }
    out.push(line);
    out
}

/// A PDF string (ISO 32000-1 §7.3.4.2).
fn quoted(s: &str) -> String {
    let s = s
        .replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)");
    format!("({s})")
}

/// A heading: text, level (0 chapter, 1 section), page index, baseline.
struct Heading {
    text: String,
    level: u8,
    page: usize,
    y: f32,
}

/// Pages being written: the content stream of each and the headings.
struct Book {
    pages: Vec<String>,
    y: f32,
    heads: Vec<Heading>,
}

impl Book {
    fn page(&mut self) {
        self.pages.push(String::new());
        self.y = TOP;
    }

    /// Start a new page when `h` points do not fit.
    fn room(&mut self, h: f32) {
        if self.y - h < BOTTOM {
            self.page();
        }
    }

    fn text(&mut self, font: &str, size: f32, x: f32, y: f32, grey: f32, s: &str) {
        if let Some(p) = self.pages.last_mut() {
            let _ = writeln!(
                p,
                "BT {grey} g /{font} {size} Tf {x:.2} {y:.2} Td {} Tj ET",
                quoted(s)
            );
        }
    }

    fn fill(&mut self, r: [f32; 4], grey: f32) {
        if let Some(p) = self.pages.last_mut() {
            let _ = writeln!(
                p,
                "{grey} g {:.2} {:.2} {:.2} {:.2} re f",
                r[0], r[1], r[2], r[3]
            );
        }
    }

    fn lines(&mut self, s: &str, x: f32, room: f32) {
        for l in wrap(s, 10.5, room) {
            self.room(15.0);
            self.y -= 15.0;
            self.text("F1", 10.5, x, self.y, 0.15, &l);
        }
    }

    fn body(&mut self, line: &str) {
        if let Some(t) = line.strip_prefix("# ") {
            self.page();
            self.y -= 24.0;
            self.text("F2", 24.0, LEFT, self.y, 0.1, t);
            self.fill([LEFT, self.y - 12.0, WIDTH, 0.75], 0.7);
            self.head(t, 0);
            self.y -= 22.0;
        } else if let Some(t) = line.strip_prefix("## ") {
            // A heading stays with the lines after it.
            self.room(78.0);
            self.y -= 30.0;
            self.text("F2", 13.0, LEFT, self.y, 0.1, t);
            self.head(t, 1);
            self.y -= 4.0;
        } else if let Some(t) = line.strip_prefix("- ") {
            self.room(18.0);
            self.y -= 3.0;
            let y = self.y - 15.0 + 2.6;
            self.fill([LEFT + 5.0, y, 3.0, 3.0], 0.35);
            self.lines(t, LEFT + 16.0, WIDTH - 16.0);
        } else if let Some(t) = line.strip_prefix("$ ") {
            self.room(26.0);
            self.y -= 22.0;
            self.fill([LEFT, self.y - 6.0, WIDTH, 19.0], 0.94);
            self.text("F1", 9.5, LEFT + 6.0, self.y, 0.1, t);
            self.y -= 8.0;
        } else if let Some((k, v)) = line.split_once(" :: ") {
            self.room(18.0);
            self.y -= 18.0;
            self.text("F2", 10.5, LEFT, self.y, 0.15, k);
            self.text("F1", 10.5, LEFT + 170.0, self.y, 0.15, v);
            self.fill([LEFT, self.y - 5.0, WIDTH, 0.5], 0.86);
        } else if !line.is_empty() {
            self.room(18.0);
            self.y -= 3.0;
            self.lines(line, LEFT, WIDTH);
        }
    }

    fn head(&mut self, text: &str, level: u8) {
        self.heads.push(Heading {
            text: text.to_owned(),
            level,
            page: self.pages.len() - 1,
            y: self.y,
        });
    }

    /// Write the contents on the first page; gives its links: box and heading index.
    fn contents(&mut self, program: &str) -> Vec<([f32; 4], usize)> {
        let rows: Vec<(String, u8, String)> = self
            .heads
            .iter()
            .map(|h| (h.text.clone(), h.level, (h.page + 1).to_string()))
            .collect();
        let rest = self.pages.split_off(1);
        self.y = TOP - 26.0;
        self.text("F2", 26.0, LEFT, self.y, 0.1, &format!("{program} Help"));
        self.y -= 20.0;
        let mut links = Vec::with_capacity(rows.len());
        for (i, (text, level, page)) in rows.into_iter().enumerate() {
            let (font, x, step) = if level == 0 {
                ("F2", LEFT, 26.0)
            } else {
                ("F1", LEFT + 16.0, 16.0)
            };
            self.y -= step;
            self.text(font, 10.5, x, self.y, 0.15, &text);
            let right = LEFT + WIDTH;
            self.text(font, 10.5, right - width(&page, 10.5), self.y, 0.15, &page);
            links.push(([LEFT, self.y - 4.0, right, self.y + 11.0], i));
        }
        self.pages.extend(rest);
        links
    }
}

/// The guide as a PDF and the page (0-based) of each chapter.
fn guide((program, text): (&str, &str)) -> (Vec<u8>, Vec<usize>) {
    let mut w = Book {
        pages: vec![String::new()],
        y: TOP,
        heads: Vec::new(),
    };
    for line in text.lines() {
        w.body(line.trim_end());
    }
    let links = w.contents(program);
    let n = w.pages.len();
    for (i, p) in w.pages.iter_mut().enumerate() {
        let label = format!("{} / {n}", i + 1);
        let _ = writeln!(
            p,
            "BT 0.45 g /F1 9 Tf {:.2} 36 Td {} Tj ET",
            (PAGE.0 - width(&label, 9.0)) / 2.0,
            quoted(&label)
        );
    }
    // Objects: 1 catalog, 2 page tree, 3 information, 4-5 fonts, 6 outline, then two a page,
    // the outline items and the links.
    let page_obj = |i: usize| 7 + 2 * i;
    let item_obj = |i: usize| 7 + 2 * n + i;
    let link_obj = |i: usize| 7 + 2 * n + w.heads.len() + i;
    let dest = |h: &Heading| {
        format!(
            "[{} 0 R /XYZ null {:.1} null]",
            page_obj(h.page),
            h.y + 28.0
        )
    };
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", page_obj(i))).collect();
    let chapters: Vec<usize> = (0..w.heads.len())
        .filter(|&i| w.heads[i].level == 0)
        .collect();
    let (first, last) = (
        chapters.first().copied().unwrap_or(0),
        chapters.last().copied().unwrap_or(0),
    );
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R /Outlines 6 0 R /PageMode /UseOutlines /Lang (en) \
         /ViewerPreferences << /DisplayDocTitle true >> >>"
            .to_owned(),
        format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")),
        format!("<< /Title ({program} Help) /Producer ({program}) >>"),
    ];
    for font in ["Helvetica", "Helvetica-Bold"] {
        objs.push(format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /{font} /Encoding /WinAnsiEncoding >>"
        ));
    }
    objs.push(format!(
        "<< /Type /Outlines /First {} 0 R /Last {} 0 R /Count {} >>",
        item_obj(first),
        item_obj(last),
        chapters.len()
    ));
    for (i, p) in w.pages.iter().enumerate() {
        let annots: Vec<String> = if i == 0 {
            (0..links.len())
                .map(|k| format!("{} 0 R", link_obj(k)))
                .collect()
        } else {
            Vec::new()
        };
        objs.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Contents {} 0 R /Annots [{}] \
             /Resources << /Font << /F1 4 0 R /F2 5 0 R >> >> >>",
            PAGE.0,
            PAGE.1,
            page_obj(i) + 1,
            annots.join(" ")
        ));
        objs.push(format!(
            "<< /Length {} >>\nstream\n{p}\nendstream",
            p.len() + 1
        ));
    }
    // §12.3.3: chapters, folded, with their sections.
    for (i, h) in w.heads.iter().enumerate() {
        let mut s = format!("<< /Title {} /Dest {}", quoted(&h.text), dest(h));
        let next = |j: usize| w.heads.get(j).filter(|o| o.level == h.level).map(|_| j);
        if h.level == 0 {
            let at = chapters.iter().position(|&c| c == i).unwrap_or(0);
            s.push_str(" /Parent 6 0 R");
            if let Some(c) = at.checked_sub(1).and_then(|a| chapters.get(a)) {
                let _ = write!(s, " /Prev {} 0 R", item_obj(*c));
            }
            let end = chapters.get(at + 1).copied();
            if let Some(c) = end {
                let _ = write!(s, " /Next {} 0 R", item_obj(c));
            }
            let end = end.unwrap_or(w.heads.len());
            if end > i + 1 {
                let _ = write!(
                    s,
                    " /First {} 0 R /Last {} 0 R /Count -{}",
                    item_obj(i + 1),
                    item_obj(end - 1),
                    end - i - 1
                );
            }
        } else {
            let parent = chapters.iter().rev().find(|&&c| c < i).copied();
            let _ = write!(s, " /Parent {} 0 R", item_obj(parent.unwrap_or(first)));
            if let Some(j) = i.checked_sub(1).and_then(next) {
                let _ = write!(s, " /Prev {} 0 R", item_obj(j));
            }
            if let Some(j) = next(i + 1) {
                let _ = write!(s, " /Next {} 0 R", item_obj(j));
            }
        }
        s.push_str(" >>");
        objs.push(s);
    }
    for (r, i) in &links {
        objs.push(format!(
            "<< /Type /Annot /Subtype /Link /Border [0 0 0] /Rect [{:.1} {:.1} {:.1} {:.1}] /Dest {} >>",
            r[0],
            r[1],
            r[2],
            r[3],
            dest(&w.heads[*i])
        ));
    }
    let pages = chapters.iter().map(|&c| w.heads[c].page).collect();
    (file(&objs), pages)
}

/// The objects as a PDF file (§7.5).
fn file(objs: &[String]) -> Vec<u8> {
    let mut out = String::from("%PDF-1.7\n");
    let mut table = String::new();
    for (i, o) in objs.iter().enumerate() {
        let _ = writeln!(table, "{:010} 00000 n ", out.len());
        let _ = write!(out, "{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let (at, n) = (out.len(), objs.len() + 1);
    let _ = write!(
        out,
        "xref\n0 {n}\n0000000000 65535 f \n{table}trailer\n<< /Size {n} /Root 1 0 R /Info 3 0 R >>\n\
         startxref\n{at}\n%%EOF\n"
    );
    out.into_bytes()
}

impl ReaderWindow {
    /// Show the guide at `chapter` (0 manual, 1 questions, 2 command line), in the tab it is
    /// open in or in a new one.
    pub(crate) fn open_help22(&mut self, chapter: usize) {
        let of = if self.profile.is_some() {
            EDITOR
        } else {
            READER
        };
        let (bytes, pages) = guide(of);
        let name = format!("{} Help.pdf", of.0);
        let open = self
            .tabs
            .iter()
            .position(|t| t.path.is_none() && t.name == name);
        if let Some(i) = open {
            self.select_tab(i);
        } else {
            match PdfDocument::open(bytes, bo_pdfread::standard_fonts()) {
                Ok(doc) => self.open(doc, &name, None),
                Err(e) => {
                    self.set_status(&e);
                    return;
                }
            }
        }
        // The manual starts with the contents.
        let page = if chapter == 0 {
            0
        } else {
            pages.get(chapter).copied().unwrap_or(0)
        };
        if let Some(v) = self.view_mut() {
            v.go_to(page, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader_tests::Fixed;
    use crate::Input;

    fn reader() -> ReaderWindow {
        let mut w = ReaderWindow::new("en-US");
        w.handle(
            Input::Resize {
                width: 1500.0,
                height: 1100.0,
            },
            &Fixed,
        );
        w
    }

    #[test]
    fn the_guide_is_plain_text_without_web_links() {
        for (_, text) in [READER, EDITOR] {
            assert!(text.is_ascii());
            for bad in ["http", "www.", ".com"] {
                assert!(!text.contains(bad), "{bad}");
            }
            for l in text.lines().filter_map(|l| l.strip_prefix("$ ")) {
                assert!(width(l, 9.5) < WIDTH - 12.0, "{l}");
            }
        }
    }

    #[test]
    fn the_guide_has_bookmarks_for_every_heading() {
        for of in [READER, EDITOR] {
            let (bytes, pages) = guide(of);
            let doc = PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("pdf");
            assert_eq!(pages.len(), 3);
            assert!(doc.page_count() > pages[2] && pages[0] == 1);
            let titles: Vec<String> = doc.outline().iter().map(|b| b.title.clone()).collect();
            for h in of.1.lines().filter_map(|l| l.strip_prefix("# ")) {
                assert!(titles.iter().any(|t| t == h), "{h}: {titles:?}");
            }
        }
    }

    #[test]
    fn the_three_help_commands_open_one_document_at_their_chapters() {
        let mut w = reader();
        let (_, pages) = guide(READER);
        for (cmd, page) in [
            ("help.manual", 0),
            ("help.center", pages[1]),
            ("help.cli", pages[2]),
        ] {
            assert!(w.enabled(cmd), "{cmd}");
            w.run_command(cmd, &Fixed);
            assert_eq!(w.tab_count(), 1);
            assert_eq!(w.view().map(crate::ReaderView::current_page), Some(page));
        }
        // Nothing to save, and it is not a recent file.
        assert!(w.view().is_some_and(|v| !v.doc().modified()));
        assert_eq!(w.take_requests(), Vec::new());
    }
}
