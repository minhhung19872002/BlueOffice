//! Round 38: scan presets. From Scanner lists Scan…, the presets and Manage Presets…; a preset
//! says what is done with the pictures once they are there (colour, resolution, blank pages,
//! asking for more). Which scanner and how it scans stays with the system's scan window.
use crate::editor_dlg8::FormWhat;
use crate::editor_dlg8b::{esc, presets_file, unesc};
use crate::editor_form8::{button, check, combo, edit, label, rlabel, Ctl, Form, On, Val};
use crate::editor_policies36::Dlg36;
use crate::editor_window::EditorWindow;
use crate::popup::{Choice, MenuItem};
use bo_raster::codecs::Rgba;

/// Most dots per inch, by the place in the list; 0 leaves them.
const DPI: [f32; 5] = [0.0, 150.0, 200.0, 300.0, 400.0];
/// Rows of the list shown at once.
const ROWS: usize = 10;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Preset {
    pub name: String,
    /// 0 as scanned, 1 grey, 2 black and white.
    pub colour: usize,
    /// Place in [`DPI`].
    pub dpi: usize,
    /// Pages with nothing on them are left out.
    pub blank: bool,
    /// Asks for more pages after each go.
    pub more: bool,
}

#[derive(Default)]
pub(crate) struct Scans38 {
    list: Vec<Preset>,
    loaded: bool,
    sel: usize,
    first: usize,
    /// The preset being changed; none: a new one.
    editing: Option<usize>,
}

/// The file of the presets: a line each.
fn text_of(list: &[Preset]) -> String {
    let line = |p: &Preset| {
        let (blank, more) = (u8::from(p.blank), u8::from(p.more));
        let name = esc(&p.name);
        format!("{name}\t{}\t{}\t{blank}\t{more}", p.colour, p.dpi)
    };
    let mut lines = vec!["BlueScans 1".to_owned()];
    lines.extend(list.iter().map(line));
    lines.join("\n") + "\n"
}

/// The presets of a file; lines that are not understood are left out.
fn parse(text: &str) -> Vec<Preset> {
    let one = |line: &str| {
        let f: Vec<&str> = line.split('\t').collect();
        let [name, colour, dpi, blank, more] = f[..] else {
            return None;
        };
        Some(Preset {
            name: unesc(name),
            colour: colour.parse().ok().filter(|c| *c < 3)?,
            dpi: dpi.parse().ok().filter(|d| *d < DPI.len())?,
            blank: blank == "1",
            more: more == "1",
        })
    };
    text.lines().skip(1).filter_map(one).collect()
}

fn file() -> Option<std::path::PathBuf> {
    presets_file().map(|f| f.with_file_name("editor-scans.txt"))
}

/// Smaller by the whole factor or part `k` (over 1), each pixel the mean of those it covers.
fn shrunk(img: &Rgba, k: f32) -> Rgba {
    let (w, h) = (img.width as usize, img.height as usize);
    let to = |n: usize| ((n as f32 / k).round() as usize).clamp(1, n.max(1));
    let (nw, nh) = (to(w), to(h));
    let mut pixels = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        let (y0, y1) = (y * h / nh, ((y + 1) * h / nh).max(y * h / nh + 1));
        for x in 0..nw {
            let (x0, x1) = (x * w / nw, ((x + 1) * w / nw).max(x * w / nw + 1));
            let mut sum = [0usize; 4];
            for row in y0..y1 {
                let line = &img.pixels[(row * w + x0) * 4..(row * w + x1) * 4];
                for p in line.chunks_exact(4) {
                    for (s, v) in sum.iter_mut().zip(p) {
                        *s += usize::from(*v);
                    }
                }
            }
            let n = (y1 - y0) * (x1 - x0);
            pixels.extend(sum.map(|s| (s / n) as u8));
        }
    }
    Rgba {
        width: nw as u32,
        height: nh as u32,
        pixels,
    }
}

fn grey(p: &[u8]) -> u8 {
    ((u32::from(p[0]) * 299 + u32::from(p[1]) * 587 + u32::from(p[2]) * 114) / 1000) as u8
}

/// The grey that parts ink from paper (Otsu: the two sides differ the most).
fn threshold(img: &Rgba) -> u8 {
    let mut count = [0f64; 256];
    for p in img.pixels.chunks_exact(4) {
        count[usize::from(grey(p))] += 1.0;
    }
    let n: f64 = count.iter().sum();
    let all: f64 = count.iter().enumerate().map(|(v, c)| v as f64 * c).sum();
    let (mut below, mut sum, mut best) = (0.0, 0.0, (0.0, 127));
    for (v, c) in count.iter().enumerate() {
        below += c;
        sum += v as f64 * c;
        let above = n - below;
        if below > 0.0 && above > 0.0 {
            let apart = sum / below - (all - sum) / above;
            let score = below * above * apart * apart;
            if score > best.0 {
                best = (score, v);
            }
        }
    }
    // Paper alone has no two sides: all of it stays white.
    best.1.min(200) as u8
}

/// Whether hardly anything is on the page (1 in 2000 pixels darker than light grey), its edges
/// left out.
fn is_blank(img: &Rgba) -> bool {
    let (w, h) = (img.width as usize, img.height as usize);
    let (mx, my) = (w / 25, h / 25);
    let (mut dark, mut all) = (0usize, 0usize);
    for y in my..h.saturating_sub(my) {
        for x in mx..w.saturating_sub(mx) {
            let at = (y * w + x) * 4;
            dark += usize::from(img.pixels.get(at..at + 3).is_some_and(|p| grey(p) < 170));
            all += 1;
        }
    }
    dark * 2000 < all
}

/// The picture as `p` wants it, scanned at `dpi`, with the resolution it has now; none for a
/// page left out.
pub(crate) fn treated(mut img: Rgba, dpi: f32, p: &Preset) -> Option<(Rgba, f32)> {
    if p.blank && is_blank(&img) {
        return None;
    }
    let most = DPI[p.dpi.min(DPI.len() - 1)];
    let mut now = dpi;
    if most > 0.0 && dpi > most * 1.02 {
        img = shrunk(&img, dpi / most);
        now = most;
    }
    if p.colour > 0 {
        let cut = (p.colour == 2).then(|| threshold(&img));
        for px in img.pixels.chunks_exact_mut(4) {
            let g = grey(px);
            let v = cut.map_or(g, |c| if g > c { 255 } else { 0 });
            px[..3].fill(v);
        }
    }
    Some((img, now))
}

impl EditorWindow {
    fn load38(&mut self) {
        if !std::mem::replace(&mut self.scans38.loaded, true) {
            if let Some(text) = file().and_then(|f| std::fs::read_to_string(f).ok()) {
                self.scans38.list = parse(&text);
            }
        }
    }

    fn store38(&mut self) {
        let Some(f) = file() else { return };
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(f, text_of(&self.scans38.list)) {
            self.set_status(&e.to_string());
        }
    }

    /// The menu of From Scanner under button `id`.
    pub(crate) fn scan_menu38(&mut self, id: &'static str) {
        self.load38();
        let Some(r) = self.r.control_rect(id) else {
            return;
        };
        let item = |label: String, cmd: String| MenuItem {
            label,
            choice: Choice::Command(cmd),
            checked: false,
            dim: false,
        };
        let mut items = vec![item(self.t("pdfScan38.scan"), "scan38.go".into())];
        for (i, p) in self.scans38.list.iter().enumerate() {
            items.push(item(p.name.clone(), format!("scan38.use.{i}")));
        }
        items.push(item(self.t("pdfScan38.manage"), "scan38.manage".into()));
        let n = items.len();
        let mut lines = vec![1];
        if n > 2 {
            lines.push(n - 1);
        }
        let mut icons = vec![None; n];
        icons[0] = Some("scanner");
        let menu = self
            .menu_open9(items, r)
            .with_decor(icons, lines)
            .with_icon_fn(crate::reader_icons::menu_icon_editor);
        self.r.set_menu9(menu, id);
    }

    /// The preset of command `scan38.use.<i>`.
    pub(crate) fn preset38(&mut self, cmd: &str) -> Option<Preset> {
        self.load38();
        let i: usize = cmd.strip_prefix("scan38.use.")?.parse().ok()?;
        self.scans38.list.get(i).cloned()
    }

    /// Manage Scan Presets.
    pub(crate) fn manage38(&mut self) {
        self.load38();
        let n = self.scans38.list.len();
        let s = &mut self.scans38;
        s.sel = s.sel.min(n.saturating_sub(1));
        s.first = s.first.min(s.sel).max((s.sel + 1).saturating_sub(ROWS));
        let (sel, first) = (s.sel, s.first);
        let t = |k: &str| self.t(k);
        let rows = (self.scans38.list.iter().skip(first).take(ROWS))
            .map(|p| vec![p.name.clone()])
            .collect();
        let when = |b: bool| if b { On::Always } else { On::Never };
        let mut c = vec![Ctl::Table {
            r: [16.0, 48.0, 280.0, 290.0],
            cols: vec![(t("pdfIds25.name"), 280.0)],
            rows,
        }];
        for (k, (id, key, on)) in [
            ("new", "pdfScan38.create", true),
            ("edit", "pdfPolicies36.edit", n > 0),
            ("remove", "pdfIds25.delete", n > 0),
            ("up", "pdfScan38.up", sel > 0),
            ("down", "pdfScan38.down", sel + 1 < n),
        ]
        .into_iter()
        .enumerate()
        {
            let r = [312.0, 48.0 + 38.0 * k as f32, 112.0, 28.0];
            c.push(button(id, r, t(key), when(on)));
        }
        let close = [312.0, 310.0, 112.0, 28.0];
        c.push(button("cancel", close, t("pdfIds25.close"), On::Always));
        let mut f = Form::new(t("pdfScan38.title"), (440.0, 354.0), c);
        if n > 0 {
            f.set("row", Val::Pick(sel - first));
        }
        f.default = "cancel";
        match self.form8.last_mut() {
            Some(top) if matches!(top.1, FormWhat::D36(Dlg36::Scans)) => top.0 = f,
            _ => self.form8.push((f, FormWhat::D36(Dlg36::Scans))),
        }
    }

    /// Buttons of the manager.
    pub(crate) fn manage38_button(&mut self, id: &str, row: usize) {
        let at = self.scans38.sel;
        let n = self.scans38.list.len();
        match id {
            "row" => {
                let to = self.scans38.first + row;
                if to < n {
                    self.scans38.sel = to;
                }
            }
            "new" => return self.preset_form38(None),
            "edit" if at < n => return self.preset_form38(Some(at)),
            "remove" if at < n => {
                self.scans38.list.remove(at);
                self.store38();
            }
            "up" if at > 0 && at < n => {
                self.scans38.list.swap(at, at - 1);
                self.scans38.sel = at - 1;
                self.store38();
            }
            "down" if at + 1 < n => {
                self.scans38.list.swap(at, at + 1);
                self.scans38.sel = at + 1;
                self.store38();
            }
            "cancel" => {
                self.form8.pop();
                return;
            }
            _ => return,
        }
        self.manage38();
    }

    fn preset_form38(&mut self, at: Option<usize>) {
        let t = |k: &str| self.t(k);
        let p = at.and_then(|i| self.scans38.list.get(i).cloned());
        let p = p.unwrap_or_else(|| Preset {
            name: t("pdfScan38.newName"),
            colour: 0,
            dpi: 0,
            blank: false,
            more: true,
        });
        let as_is = t("pdfScan38.asScanned");
        let colours = [
            as_is.clone(),
            t("pdfScan38.grey"),
            t("pdfScan38.blackWhite"),
        ];
        let dpi = DPI.map(|d| match d {
            d if d > 0.0 => format!("{d:.0} dpi"),
            _ => as_is.clone(),
        });
        let field = |y: f32| [170.0, y - 14.0, 250.0, 28.0];
        let mut c = vec![
            rlabel(162.0, 62.0, t("pdfPolicies36.name"), On::Always),
            edit("name", field(62.0), On::Always),
            rlabel(162.0, 98.0, t("pdfScan38.colour"), On::Always),
            combo("colour", field(98.0), colours.to_vec(), On::Always),
            rlabel(162.0, 134.0, t("pdfScan38.dpi"), On::Always),
            combo("dpi", field(134.0), dpi.to_vec(), On::Always),
            check("blank", 170.0, 168.0, t("pdfScan38.blank")),
            check("more", 170.0, 194.0, t("pdfScan38.more")),
            label(24.0, 224.0, t("pdfScan38.note")),
        ];
        c.extend(self.ok_cancel(250.0, 253.0));
        let title = t(if at.is_some() {
            "pdfScan38.editTitle"
        } else {
            "pdfScan38.newTitle"
        });
        let f = Form::new(title, (464.0, 294.0), c)
            .with("name", Val::Text(p.name))
            .with("colour", Val::Pick(p.colour))
            .with("dpi", Val::Pick(p.dpi))
            .with("blank", Val::Pick(usize::from(p.blank)))
            .with("more", Val::Pick(usize::from(p.more)))
            .focused("name");
        self.scans38.editing = at;
        self.form8.push((f, FormWhat::D36(Dlg36::ScanPreset)));
    }

    /// Buttons of one preset's dialog.
    pub(crate) fn preset38_button(&mut self, id: &str) {
        if id == "ok" {
            let Some((f, _)) = self.form8.last() else {
                return;
            };
            let name = f.text("name").trim().to_owned();
            if name.is_empty() {
                return;
            }
            let p = Preset {
                name,
                colour: f.pick("colour").min(2),
                dpi: f.pick("dpi").min(DPI.len() - 1),
                blank: f.pick("blank") == 1,
                more: f.pick("more") == 1,
            };
            match self.scans38.editing {
                Some(i) if i < self.scans38.list.len() => self.scans38.list[i] = p,
                _ => {
                    self.scans38.list.push(p);
                    self.scans38.sel = self.scans38.list.len() - 1;
                }
            }
            self.store38();
        } else if id != "cancel" {
            return;
        }
        self.form8.pop();
        self.manage38();
    }
}

#[cfg(test)]
mod tests {
    use super::{is_blank, parse, text_of, treated, Preset};
    use crate::editor_form8::Val;
    use crate::editor_tests::{window, Fixed};
    use bo_raster::codecs::Rgba;

    fn preset() -> Preset {
        Preset {
            name: "Hợp đồng\t1".into(),
            colour: 2,
            dpi: 1,
            blank: true,
            more: false,
        }
    }

    /// A sheet of light paper, `ink` pixels of dark blue in its middle.
    fn sheet(ink: usize) -> Rgba {
        let mut pixels = [240, 238, 230, 255].repeat(300 * 400);
        for i in 0..ink {
            let at = ((200 + i / 40) * 300 + 100 + i % 40) * 4;
            pixels[at..at + 3].copy_from_slice(&[20, 30, 90]);
        }
        Rgba {
            width: 300,
            height: 400,
            pixels,
        }
    }

    #[test]
    fn presets_are_kept_as_text() {
        let list = [preset()];
        assert_eq!(parse(&text_of(&list)), list);
        assert_eq!(parse("BlueScans 1\nx\t9\t0\t0\t0\ny\t1\n"), []);
    }

    #[test]
    fn a_preset_treats_the_pictures() {
        assert!(is_blank(&sheet(3)) && !is_blank(&sheet(800)));
        assert!(treated(sheet(0), 300.0, &preset()).is_none());
        let (img, dpi) = treated(sheet(800), 300.0, &preset()).expect("kept");
        assert_eq!((img.width, img.height), (150, 200));
        assert!((dpi - 150.0).abs() < 0.1);
        let mut seen: Vec<u8> = img.pixels.chunks_exact(4).map(|p| p[0]).collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen, [0, 255]);
        assert_eq!(&img.pixels[..4], [255; 4]);
        let plain = Preset {
            colour: 0,
            dpi: 0,
            blank: false,
            ..preset()
        };
        let (img, _) = treated(sheet(9), 300.0, &plain).expect("kept");
        assert_eq!(img.pixels, sheet(9).pixels);
    }

    #[test]
    fn presets_are_made_changed_and_listed() {
        let mut w = window(1);
        w.run("ed.scanner", &Fixed);
        assert!(w.take_requests().is_empty(), "a menu, not the scanner");
        assert_eq!(w.r.menu_labels9(), ["Scan...", "Manage Presets..."]);
        w.run("scan38.manage", &Fixed);
        for name in ["Letters", "Photos"] {
            w.form8_button("new");
            let f = &mut w.form8.last_mut().expect("dialog").0;
            f.set("name", Val::Text(name.into()));
            f.set("colour", Val::Pick(1));
            w.form8_button("ok");
        }
        w.form8_button("up");
        w.form8_button("edit");
        let f = &mut w.form8.last_mut().expect("dialog").0;
        assert_eq!((f.text("name"), f.pick("colour")), ("Photos".into(), 1));
        f.set("name", Val::Text("Pictures".into()));
        w.form8_button("ok");
        w.form8_button("cancel");
        assert!(w.form8.is_empty());
        w.run("ed.scanner", &Fixed);
        let want = ["Scan...", "Pictures", "Letters", "Manage Presets..."];
        assert_eq!(w.r.menu_labels9(), want);
        assert_eq!(w.preset38("scan38.use.1").expect("one").name, "Letters");
        w.run("scan38.manage", &Fixed);
        w.form8_button("remove");
        assert!(w.preset38("scan38.use.1").is_none());
    }
}
