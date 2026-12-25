//! Bookmarks as a file and as a contents page.
//!
//! The file is the XML the reference editor writes (black-box: an exported sample): nested
//! `ITEM` elements with the title, the 1-based page, the kind of view, colour, style and
//! action. A contents page lists the bookmarks with their page labels, each row a link
//! (ISO 32000-2 §12.5.6.5).
use crate::exchange_data::{parse_xml, xml_escape, Node};
use crate::field_props::FieldActionKind;
use crate::interp::{apply, invert};
use crate::objects::hex;
use crate::{page_matrix, LabelStyle, LinkTarget, OutlineItem, PdfDocument};
use std::fmt::Write as _;

/// Levels read from a file; deeper ones join the last.
const DEPTH: usize = 24;
/// Contents page metrics in points (measured on a page the reference made).
const ROW: f32 = 22.28;
const SIDE: f32 = 39.0;
const FIRST: f32 = 59.0;
const NEXT: f32 = 36.0;
const INDENT: f32 = 20.0;

/// A bookmark of a file with what it does.
struct Entry {
    item: OutlineItem,
    action: Option<FieldActionKind>,
    children: Vec<Entry>,
}

fn color_of(s: &str) -> Option<[f32; 3]> {
    let v: Vec<f32> = s
        .split(',')
        .filter_map(|c| c.trim().parse::<u8>().ok())
        .map(|c| f32::from(c) / 255.0)
        .collect();
    <[f32; 3]>::try_from(v.as_slice())
        .ok()
        .filter(|c| c.iter().any(|v| *v > 0.0))
}

fn action_text(a: &FieldActionKind) -> Option<String> {
    let (kind, v) = match a {
        FieldActionKind::WebLink(u) => ("uri", u),
        FieldActionKind::OpenFile(f) => ("file", f),
        FieldActionKind::JavaScript(s) => ("jscript", s),
        FieldActionKind::MenuItem(m) => ("named", m),
        _ => return None,
    };
    Some(format!("\"{kind}:{v}\""))
}

fn action_from(s: &str) -> Option<FieldActionKind> {
    let s = s.trim();
    let s = s.strip_prefix('"').unwrap_or(s);
    let s = s.strip_suffix('"').unwrap_or(s);
    let (kind, v) = s.split_once(':')?;
    let v = v.to_owned();
    Some(match kind.to_ascii_lowercase().as_str() {
        "uri" | "url" => FieldActionKind::WebLink(v),
        "http" | "https" | "mailto" => FieldActionKind::WebLink(s.to_owned()),
        "file" => FieldActionKind::OpenFile(v),
        "jscript" => FieldActionKind::JavaScript(v),
        "named" => FieldActionKind::MenuItem(v),
        _ => return None,
    })
}

impl PdfDocument {
    /// `items` (bookmarks of this document) as an XML file.
    #[must_use]
    pub fn export_bookmarks(&self, items: &[OutlineItem]) -> String {
        let mut s = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<BOOKMARKS>".to_owned();
        self.export_level(items, 0, &mut s);
        s.push_str("</BOOKMARKS>\n");
        s
    }

    fn export_level(&self, items: &[OutlineItem], depth: usize, s: &mut String) {
        for it in items {
            let (mut page, mut fit, mut rect) = (String::new(), "", String::new());
            if let Some(LinkTarget::Page { index, top }) = &it.target {
                page = (index + 1).to_string();
                fit = "Fit";
                let place = top.zip(self.pages.get(*index)).and_then(|(top, p)| {
                    Some(apply(invert(page_matrix(p.crop, p.rotate))?, 0.0, top))
                });
                if let Some((x, y)) = place {
                    fit = "XYZ";
                    rect = format!("Left={x:.6};Top={y:.6}");
                }
            }
            let c = it.color.unwrap_or_default();
            let action = match &it.target {
                Some(LinkTarget::Page { .. }) => None,
                Some(LinkTarget::Uri(u)) => action_text(&FieldActionKind::WebLink(u.clone())),
                None => it
                    .id
                    .and_then(|id| self.outline_action(id))
                    .as_ref()
                    .and_then(action_text),
            };
            let _ = write!(
                s,
                "<ITEM NAME=\"{}\" PAGE=\"{page}\" FITETYPE=\"{fit}\" ZOOM=\"0\" VIEWRECT=\"{rect}\" \
                 COLOR=\"{:.0},{:.0},{:.0}\" STYLE=\"{},{}\" ACTION=\"{}\" Open=\"{}\" INDENT=\"{depth}\"",
                xml_escape(&it.title),
                c[0] * 255.0,
                c[1] * 255.0,
                c[2] * 255.0,
                if it.bold { "bold" } else { "notbold" },
                if it.italic { "italic" } else { "notitalic" },
                xml_escape(&action.unwrap_or_default()),
                it.open || it.children.is_empty(),
            );
            if it.children.is_empty() {
                s.push_str("/>\n");
            } else {
                s.push('>');
                self.export_level(&it.children, depth + 1, s);
                s.push_str("</ITEM>\n");
            }
        }
    }

    fn entry_of(&self, n: &Node, depth: usize) -> Entry {
        let get = |k: &str| n.attr(k).unwrap_or("");
        // A page this document lacks: the bookmark comes without a place.
        let index = get("PAGE").trim().parse::<usize>().ok();
        let index = index.filter(|p| (1..=self.pages.len()).contains(p));
        let target = index.map(|p| {
            let part = |k: &str| {
                get("VIEWRECT")
                    .split(';')
                    .find_map(|x| x.trim().strip_prefix(k)?.trim().parse::<f32>().ok())
                    .filter(|v| v.is_finite())
            };
            let info = &self.pages[p - 1];
            let left = part("Left=").unwrap_or(info.crop[0]);
            let top = part("Top=").map(|y| {
                let (_, y) = apply(page_matrix(info.crop, info.rotate), left, y);
                y.clamp(0.0, info.height)
            });
            LinkTarget::Page { index: p - 1, top }
        });
        let style = get("STYLE");
        let has = |k: &str| style.split(',').any(|s| s.trim() == k);
        let mut children: Vec<Entry> = Vec::new();
        for k in n.children.iter().filter(|c| c.name == "ITEM") {
            if depth < DEPTH {
                children.push(self.entry_of(k, depth + 1));
            }
        }
        let title = get("NAME").split_whitespace().collect::<Vec<_>>().join(" ");
        Entry {
            item: OutlineItem {
                title,
                open: !children.is_empty() && get("Open").eq_ignore_ascii_case("true"),
                color: color_of(get("COLOR")),
                bold: has("bold"),
                italic: has("italic"),
                ..OutlineItem::default()
            },
            action: if target.is_none() {
                action_from(get("ACTION"))
            } else {
                None
            },
            children,
        }
        .at(target)
    }

    /// Add the bookmarks of an exported file after those of the document (one undo step);
    /// how many came in, children included.
    ///
    /// # Errors
    /// When the file holds no bookmarks.
    pub fn import_bookmarks(&mut self, bytes: &[u8]) -> Result<usize, String> {
        let text = String::from_utf8_lossy(bytes);
        let root = parse_xml(&text);
        let list = root
            .children
            .iter()
            .find(|n| n.name == "BOOKMARKS")
            .ok_or("the file holds no bookmarks")?;
        let new: Vec<Entry> = list
            .children
            .iter()
            .filter(|n| n.name == "ITEM")
            .map(|n| self.entry_of(n, 1))
            .collect();
        if new.is_empty() {
            return Err("the file holds no bookmarks".into());
        }
        let mut items = self.outline();
        let at = items.len();
        items.extend(new.iter().map(Entry::tree));
        self.begin_group("bookmarks");
        let r = self.set_outline(&items).and_then(|()| {
            let now = self.outline();
            let mut n = 0;
            self.give_actions(&new, now.get(at..).unwrap_or(&[]), &mut n)?;
            Ok(n)
        });
        self.end_group();
        if r.is_err() {
            self.undo();
        }
        r
    }

    fn give_actions(
        &mut self,
        new: &[Entry],
        now: &[OutlineItem],
        n: &mut usize,
    ) -> Result<(), String> {
        for (e, it) in new.iter().zip(now) {
            *n += 1;
            if let (Some(a), Some(id)) = (&e.action, it.id) {
                self.set_outline_action(id, Some(a))?;
            }
            self.give_actions(&e.children, &it.children, n)?;
        }
        Ok(())
    }

    /// Put a contents page (as many as needed) before the first page: `title`, then `items`
    /// down to `levels` levels with the labels of their pages, each row a link. One undo step;
    /// the number of pages added.
    ///
    /// # Errors
    /// Without bookmarks, or when a page cannot be written; nothing is changed then.
    pub fn add_contents_page(
        &mut self,
        title: &str,
        items: &[OutlineItem],
        levels: usize,
    ) -> Result<usize, String> {
        fn flat<'a>(
            items: &'a [OutlineItem],
            depth: usize,
            levels: usize,
            out: &mut Vec<(usize, &'a OutlineItem)>,
        ) {
            for it in items {
                out.push((depth, it));
                if depth + 1 < levels {
                    flat(&it.children, depth + 1, levels, out);
                }
            }
        }
        let mut rows = Vec::new();
        flat(items, 0, levels.clamp(1, DEPTH), &mut rows);
        if rows.is_empty() {
            return Err("the document has no bookmarks".into());
        }
        // The size of the first page unless it is too small for a list.
        let (w, h) = self
            .pages
            .first()
            .map(|p| (p.width, p.height))
            .filter(|(w, h)| *w >= 280.0 && *h >= 280.0)
            .unwrap_or((612.0, 792.0));
        let fits = |top: f32| (((h - NEXT - top) / ROW).floor().max(1.0)) as usize;
        let mut parts: Vec<&[(usize, &OutlineItem)]> = Vec::new();
        let (a, mut rest) = rows.split_at(fits(FIRST).min(rows.len()));
        parts.push(a);
        while !rest.is_empty() {
            let (a, b) = rest.split_at(fits(NEXT).min(rest.len()));
            parts.push(a);
            rest = b;
        }
        let labels = self.page_label_ranges();
        let numbers: Vec<String> = self.pages.iter().map(|p| p.label.clone()).collect();
        let count = parts.len();
        let before = self.edit_count();
        let mut r = (0..count).try_for_each(|i| self.insert_blank_page(i, w, h));
        // The rest in one step: a group sees the pages as they were before it.
        self.begin_group("contents page");
        r = r.and_then(|()| {
            for (i, part) in parts.iter().enumerate() {
                self.contents_page(i, title, part, (w, h), &numbers, count)?;
            }
            // The pages keep the labels they had; the contents pages get their own.
            let last = self.pages.len() - 1;
            self.set_page_labels(count, last, LabelStyle::Decimal, "", 1)?;
            for r in labels.iter().filter(|r| r.start + count <= last) {
                self.set_page_labels(r.start + count, last, r.style, &r.prefix, r.first)?;
            }
            self.set_page_labels(0, count - 1, LabelStyle::Decimal, "TOC-", 1)
        });
        self.end_group();
        self.merge_last_steps((self.edit_count() - before) as usize);
        if let Err(e) = r {
            self.undo();
            return Err(e);
        }
        Ok(count)
    }

    fn contents_page(
        &mut self,
        index: usize,
        title: &str,
        rows: &[(usize, &OutlineItem)],
        (w, h): (f32, f32),
        numbers: &[String],
        shift: usize,
    ) -> Result<(), String> {
        let sans = crate::fallback::SANS;
        let data = crate::fallback::face_data(sans).ok_or("no font to embed")?;
        let face = ttf_parser::Face::parse(data, 0).map_err(|e| e.to_string())?;
        let width = |s: &str, size: f32| crate::sigappear::advance(&face, s, size);
        let (sid, content) = self.page_stream(index)?;
        let (fid, _) = self.embed_text(sans, title)?;
        let font =
            String::from_utf8_lossy(&self.add_resource(index, b"Font", "BoF", fid)?).into_owned();
        let mut s = String::new();
        let mut links = Vec::new();
        let mut put = |doc: &mut Self, x: f32, y: f32, size: f32, ink: &str, text: &str| {
            let (_, bytes) = doc.embed_text(sans, text)?;
            let _ = writeln!(
                s,
                "BT {ink} rg /{font} {size} Tf {x:.2} {:.2} Td {} Tj ET",
                h - y,
                hex(&bytes)
            );
            Ok::<(), String>(())
        };
        let dark = "0.12 0.23 0.37";
        let mut top = NEXT;
        let mut bands = String::from("/Artifact BMC\n");
        if index == 0 {
            top = FIRST;
            put(
                self,
                (w - width(title, 17.0)) / 2.0,
                45.0,
                17.0,
                dark,
                title,
            )?;
            let _ = writeln!(
                bands,
                "0 0.36 0.6 rg {SIDE} {:.2} {:.2} 2 re f",
                h - 56.0,
                w - 2.0 * SIDE
            );
        }
        for (k, (depth, it)) in rows.iter().enumerate() {
            let y = top + ROW * k as f32;
            let shade = if k % 2 == 0 {
                "0.95 0.97 0.98"
            } else {
                "0.98 0.985 0.99"
            };
            let _ = writeln!(
                bands,
                "{shade} rg {SIDE} {:.2} {:.2} {ROW} re f",
                h - y - ROW,
                w - 2.0 * SIDE
            );
            let number = match it.target {
                Some(LinkTarget::Page { index, .. }) => numbers.get(index).map_or("", |s| s),
                _ => "",
            };
            let right = w - SIDE - 5.0;
            let x = (SIDE + 21.0 + INDENT * *depth as f32).min(w / 2.0);
            let room = right - width(number, 11.0) - 12.0 - x;
            let mut text = it.title.clone();
            if width(&text, 11.0) > room {
                while !text.is_empty() && width(&text, 11.0) + width("…", 11.0) > room {
                    text.pop();
                }
                text.push('…');
            }
            put(self, x, y + 15.0, 11.0, dark, &text)?;
            if !number.is_empty() {
                put(
                    self,
                    right - width(number, 11.0),
                    y + 15.0,
                    11.0,
                    "0 0 0",
                    number,
                )?;
            }
            let target = match &it.target {
                Some(LinkTarget::Page { index, top }) => Some(LinkTarget::Page {
                    index: index + shift,
                    top: *top,
                }),
                other => other.clone(),
            };
            if let Some(t) = target {
                links.push(([SIDE, y, w - SIDE, y + ROW], t));
            }
        }
        bands.push_str("EMC\n");
        bands.push_str(&s);
        self.write_page(sid, content, Vec::new(), bands.as_bytes());
        for (r, t) in links {
            // A bookmark to a page that is gone leaves a row without a link.
            if let LinkTarget::Page { index, .. } = &t {
                if *index >= self.pages.len() {
                    continue;
                }
            }
            self.add_link(index, r, &t)?;
        }
        Ok(())
    }
}

impl Entry {
    fn at(mut self, target: Option<LinkTarget>) -> Self {
        self.item.target = target;
        self
    }

    fn tree(&self) -> OutlineItem {
        OutlineItem {
            children: self.children.iter().map(Self::tree).collect(),
            ..self.item.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> PdfDocument {
        let b = include_bytes!("../testdata/page-references.pdf").to_vec();
        PdfDocument::open(b, crate::standard_fonts()).expect("open")
    }

    fn flat(items: &[OutlineItem], d: &PdfDocument, depth: usize, out: &mut Vec<String>) {
        for i in items {
            let a = i.id.and_then(|id| d.outline_action(id));
            out.push(format!(
                "{depth} {} {:?} {:?} {}{}{} {a:?}",
                i.title,
                i.target,
                i.color.map(|c| c.map(|v| (v * 50.0).round())),
                i.bold,
                i.italic,
                i.open
            ));
            flat(&i.children, d, depth + 1, out);
        }
    }

    fn links(d: &mut PdfDocument, page: usize) -> Vec<crate::Link> {
        let p = d.render(page, crate::RenderOptions::default());
        p.expect("page").links.clone()
    }

    fn list(d: &PdfDocument, from: usize) -> Vec<String> {
        let mut out = Vec::new();
        flat(&d.outline()[from..], d, 0, &mut out);
        out
    }

    #[test]
    fn exported_bookmarks_come_back_the_same() {
        let mut d = doc();
        let before = list(&d, 0);
        let n = d.outline().len();
        let xml = d.export_bookmarks(&d.outline());
        assert!(xml.contains("STYLE=\"bold,italic\"") && xml.contains("COLOR=\"255,0,0\""));
        assert!(xml.contains("ACTION=\"&quot;jscript:"));
        let count = d.import_bookmarks(xml.as_bytes()).expect("import");
        assert_eq!(count, before.len());
        assert_eq!(list(&d, n), before);
        assert_eq!(list(&d, 0)[..before.len()], before[..]);
        assert!(d.undo());
        assert_eq!(list(&d, 0), before);
    }

    #[test]
    fn a_file_of_the_other_form_and_a_wrong_one() {
        let mut d = doc();
        let n = d.outline().len();
        let xml = "<?xml version=\"1.0\"?><BOOKMARKS><ITEM NAME=\"a > b &amp; c\" PAGE=\"3\" \
            FITETYPE=\"FitH\" ZOOM=\"0\" VIEWRECT=\"Top=100.0\" COLOR=\"0,128,0\" \
            STYLE=\"notbold,italic\" ACTION=\"\" Open=\"true\" INDENT=\"0\"><ITEM NAME=\"far\" \
            PAGE=\"900\"/></ITEM></BOOKMARKS>";
        assert_eq!(d.import_bookmarks(xml.as_bytes()), Ok(2));
        let o = d.outline();
        assert_eq!(o[n].title, "a > b & c");
        assert!(o[n].italic && !o[n].bold && o[n].color.is_some() && o[n].open);
        assert!(
            matches!(o[n].target, Some(LinkTarget::Page { index: 2, top: Some(t) }) if t > 0.0)
        );
        assert_eq!(o[n].children[0].target, None);
        assert!(d.import_bookmarks(b"<xfdf/>").is_err());
        assert!(d.import_bookmarks(b"").is_err());
        // Nested without end: no crash.
        let deep = format!("<BOOKMARKS>{}", "<ITEM NAME=\"x\">".repeat(100_000));
        assert!(d.import_bookmarks(deep.as_bytes()).is_ok());
    }

    #[test]
    fn contents_page_lists_and_links_the_bookmarks() {
        let mut d = doc();
        let labels: Vec<String> = d.pages.iter().map(|p| p.label.clone()).collect();
        let items = d.outline();
        assert_eq!(d.add_contents_page("Contents", &items, 24), Ok(1));
        assert_eq!(d.page_count(), labels.len() + 1);
        assert_eq!(d.pages[0].label, "TOC-1");
        let now: Vec<String> = d.pages[1..].iter().map(|p| p.label.clone()).collect();
        assert_eq!(now, labels);
        let text: String = {
            let p = d.render(0, crate::RenderOptions::default()).expect("page");
            p.chars.iter().map(|c| c.text.as_str()).collect()
        };
        assert!(
            text.contains("Contents") && text.contains("Two closed"),
            "{text}"
        );
        // Every bookmark with a page has a row that opens it.
        fn pages(items: &[OutlineItem], out: &mut Vec<usize>) {
            for i in items {
                if let Some(LinkTarget::Page { index, .. }) = i.target {
                    out.push(index + 1);
                }
                pages(&i.children, out);
            }
        }
        let mut want = Vec::new();
        pages(&items, &mut want);
        let got: Vec<usize> = links(&mut d, 0)
            .into_iter()
            .filter_map(|l| match l.target {
                LinkTarget::Page { index, .. } => Some(index),
                LinkTarget::Uri(_) => None,
            })
            .collect();
        assert_eq!(got, want);
        // The bookmarks still open their pages.
        let mut after = Vec::new();
        pages(&d.outline(), &mut after);
        assert_eq!(after, want.iter().map(|p| p + 1).collect::<Vec<_>>());
        if let Ok(dir) = std::env::var("BO_WRITE_R27") {
            let _ = std::fs::write(format!("{dir}/our-contents.pdf"), d.save().expect("save"));
        }
        assert!(d.undo());
        assert_eq!(d.page_count(), labels.len());
    }

    #[test]
    fn a_long_list_takes_several_pages() {
        let mut d = doc();
        let items: Vec<OutlineItem> = (0..90)
            .map(|k| OutlineItem {
                title: format!("{k} {}", "long title ".repeat(20)),
                target: Some(LinkTarget::Page {
                    index: k % 6,
                    top: None,
                }),
                ..OutlineItem::default()
            })
            .collect();
        let n = d.add_contents_page("Contents", &items, 1).expect("pages");
        assert!(n > 1);
        let links: usize = (0..n).map(|i| links(&mut d, i).len()).sum();
        assert_eq!(links, 90);
        assert_eq!(d.pages[n - 1].label, format!("TOC-{n}"));
        assert_eq!(d.pages[n].label, "i");
    }
}
