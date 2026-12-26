//! Round 27 (a child of `reader_window`): pages of the File page with a middle list and a detail
//! at its right, as the reference shows them — Create, Export (BlueEditor), Save As with the
//! document's folder and the recent ones, Share (both windows) and Properties (BlueReader:
//! Description with editable fields, Security, Fonts, Advanced). Measured at 125 %: list rows as
//! the Open page's; the detail from x 676, its title 21 px, a 142 px square tile framed #E0E0E0
//! that runs the command, export kinds in a framed 626 × 292 box, two columns 254 px apart.
use super::{ReaderRequest, ReaderWindow};
use crate::reader_icons::{self, Ink};
use crate::reader_window::rounded;
use crate::{Painter, TextStyle};
use bo_render::Rgba;
use std::path::{Path, PathBuf};

const TEXT: Rgba = Rgba(0x22, 0x22, 0x22, 255);
const MUTED: Rgba = Rgba(0x70, 0x70, 0x70, 255);
const RULE: Rgba = Rgba(0xE0, 0xE0, 0xE0, 255);
const BAND: Rgba = Rgba(0xF3, 0xF3, 0xF3, 255);
const WHITE: Rgba = Rgba(255, 255, 255, 255);

/// Pages the arrow keys walk through, whichever of them the window has.
const PAGES: [&str; 10] = [
    "bs.open",
    "bs.properties",
    "bs.create",
    "bs.saveAs",
    "bs.optimizer",
    "bs.actionWizard",
    "bs.export",
    "bs.index",
    "bs.share",
    "bs.skins",
];

/// The chosen row of the middle list and of the box of kinds, for one page.
#[derive(Debug, Default)]
pub(crate) struct File27 {
    page: &'static str,
    sub: usize,
    pick: usize,
    /// Description: "Show More Information" is on.
    more: bool,
}

impl File27 {
    /// The chosen row of the middle list and of the box of kinds.
    pub(super) fn at31(&self) -> (usize, usize) {
        (self.sub, self.pick)
    }
}

/// Whether a command of the column shows a page.
pub(super) fn is_page31(id: &str) -> bool {
    PAGES.contains(&id)
}

/// One choice in the box of kinds: command, label key.
type Kind = (&'static str, &'static str);

/// A row of the middle list and what stands at its right.
struct Sub {
    icon: &'static str,
    label: &'static str,
    title: &'static str,
    /// Description under the title.
    hint: &'static str,
    /// The tile's label; its command is `run`, or the chosen kind's.
    tile: &'static str,
    run: &'static str,
    kinds: &'static [Kind],
}

const fn sub(
    icon: &'static str,
    label: &'static str,
    hint: &'static str,
    run: &'static str,
) -> Sub {
    Sub {
        icon,
        label,
        title: label,
        hint,
        tile: label,
        run,
        kinds: &[],
    }
}

const CREATE: [Sub; 9] = [
    Sub {
        title: "pdfFile27.blankTitle",
        ..sub(
            "blankPage",
            "pdfFile27.blank",
            "pdfFile27.blankHint",
            "conv.blank",
        )
    },
    Sub {
        tile: "pdfEditor.bsCreate",
        kinds: &[
            ("conv.template.A4", "pdfEditor.sizeA4"),
            ("conv.template.A3", "pdfEditor.sizeA3"),
            ("conv.template.A5", "pdfEditor.sizeA5"),
            ("conv.template.Letter", "pdfEditor.sizeLetter"),
            ("conv.template.Legal", "pdfEditor.sizeLegal"),
            ("conv.template.Tabloid", "pdfEditor.sizeTabloid"),
        ],
        ..sub(
            "template",
            "pdfFile27.template",
            "pdfFile27.templateHint",
            "",
        )
    },
    sub(
        "createPdf",
        "pdfFile27.fromFile",
        "pdfFile27.fromFileHint",
        "conv.create.file",
    ),
    sub(
        "createPdf",
        "pdfFile27.fromMultiple",
        "pdfFile27.fromMultipleHint",
        "conv9.fromMultiple",
    ),
    sub(
        "combine",
        "pdfFile27.combine",
        "pdfFile27.combineHint",
        "file.merge",
    ),
    sub(
        "fromClipboard",
        "pdfFile27.clipboard",
        "pdfFile27.clipboardHint",
        "conv.clipboard",
    ),
    sub("fromWeb", "pdfFile27.web", "pdfFile27.webHint", "conv.web"),
    Sub {
        tile: "pdfEditor.bsCreate",
        kinds: &[
            ("conv.form.file", "pdfEditor18.formFile"),
            ("conv.form.blank", "pdfEditor18.formBlank"),
        ],
        ..sub("formPdf", "pdfFile27.form", "pdfFile27.formHint", "")
    },
    Sub {
        tile: "pdfEditor.bsCreate",
        kinds: &[
            ("folio28.files", "pdfRound28.folioFiles"),
            ("folio28.blank", "pdfRound28.folioBlank"),
        ],
        ..sub("portfolio", "pdfRound28.folio", "pdfRound28.folioHint", "")
    },
];

/// Round 28: the pages of the full-text index and of the Action Wizard.
const INDEX: [Sub; 2] = [
    Sub {
        tile: "pdfRound28.indexTile",
        ..sub(
            "indexFile",
            "pdfRound28.indexRow",
            "pdfRound28.indexHint",
            "index28.open",
        )
    },
    sub(
        "indexManage",
        "pdfRound30.embedded",
        "pdfRound30.embeddedHint",
        "index30.open",
    ),
];

const ACTIONS: [Sub; 3] = [
    Sub {
        tile: "pdfEditor.bsCreate",
        ..sub(
            "actionNew",
            "pdfRound28.createAction",
            "pdfRound28.createHint",
            "act28.create",
        )
    },
    Sub {
        tile: "pdfRound28.manageTile",
        ..sub(
            "actionManage",
            "pdfRound28.manage",
            "pdfRound28.manageHint",
            "act28.manage",
        )
    },
    sub("actionRun", "pdfRound28.run", "pdfRound28.runHint", ""),
];

const EXPORT: [Sub; 4] = [
    Sub {
        title: "pdfFile27.imageTitle",
        hint: "pdfFile27.imageKinds",
        tile: "pdfReader.saveAs",
        kinds: &[
            ("conv.imageJpeg", "pdfEditor9.jpeg"),
            ("conv.image", "pdfEditor9.png"),
            ("conv9.jpeg2000", "pdfEditor9.jpeg2000"),
            ("conv9.tiff", "pdfEditor9.tiff"),
            ("conv9.bmp", "pdfEditor9.bmp"),
        ],
        ..sub("toImage", "pdfFile27.image", "", "")
    },
    Sub {
        title: "pdfFile27.officeTitle",
        hint: "pdfFile27.officeKinds",
        tile: "pdfReader.saveAs",
        kinds: &[
            ("conv.word", "pdfEditor9.toWord"),
            ("conv.excel", "pdfEditor9.toExcel"),
            ("conv.slides", "pdfEditor9.toPowerPoint"),
            ("conv9.xml2003", "pdfEditor9.toXml2003"),
            ("conv9.xps", "pdfEditor9.toXps"),
        ],
        ..sub("toOffice", "pdfFile27.office", "", "")
    },
    Sub {
        title: "pdfFile27.htmlTitle",
        tile: "pdfReader.saveAs",
        ..sub(
            "toHtml",
            "pdfFile27.html",
            "pdfFile27.htmlHint",
            "conv.html",
        )
    },
    Sub {
        title: "pdfFile27.otherTitle",
        hint: "pdfFile27.otherKinds",
        tile: "pdfReader.saveAs",
        kinds: &[
            ("conv.text", "pdfEditor9.toPlainText"),
            ("conv9.rtf", "pdfEditor9.toRichText"),
            ("conv9.accessible", "pdfEditor9.toAccessibleText"),
            ("conv9.xml", "pdfEditor9.toXml"),
        ],
        ..sub("toOther", "pdfFile27.other", "", "")
    },
];

const SHARE: [Sub; 3] = [
    sub("mail", "pdfShare.mail", "pdfShare.mailHint", "bs.shareMail"),
    sub("copy", "pdfShare.copy", "pdfShare.copyHint", "bs.shareCopy"),
    sub(
        "open",
        "pdfShare.folder",
        "pdfShare.folderHint",
        "bs.shareFolder",
    ),
];

/// Properties of BlueReader: icon, label.
const PROPS: [(&str, &str); 4] = [
    ("info", "pdfEditor12.pDescription"),
    ("secure", "pdfEditor12.pSecurity"),
    ("addText", "pdfEditor12.pFonts"),
    ("properties", "pdfEditor12.pAdvanced"),
];

/// Entries of the information dictionary that can be typed: key, label, placeholder.
pub(super) const INFO: [(&str, &str, &str); 6] = [
    ("Title", "pdfEditor12.title", "pdfEditor12.addTitle"),
    ("Subject", "pdfEditor12.subject", "pdfEditor12.addSubject"),
    ("Creator", "pdfEditor12.creator", "pdfEditor12.addCreator"),
    ("Author", "pdfEditor12.author", "pdfEditor12.addAuthor"),
    (
        "Producer",
        "pdfEditor12.producer",
        "pdfEditor12.addProducer",
    ),
    (
        "Keywords",
        "pdfEditor12.keywords",
        "pdfEditor12.addKeywords",
    ),
];

/// Folders of `recent` files, newest first, each once (Windows compares names without case).
fn folders(recent: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for dir in recent.iter().filter_map(|p| p.parent()) {
        let same = |o: &PathBuf| {
            o.to_string_lossy().to_lowercase() == dir.to_string_lossy().to_lowercase()
        };
        if !dir.as_os_str().is_empty() && !out.iter().any(same) {
            out.push(dir.to_path_buf());
        }
    }
    out
}

/// The page an arrow key goes to from `page`; `hits` are the boxes of the last paint.
pub(crate) fn step_file27(
    hits: &[([f32; 4], String)],
    page: &str,
    down: bool,
) -> Option<&'static str> {
    let mut list: Vec<&'static str> = Vec::new();
    for (_, cmd) in hits {
        if let Some(p) = PAGES.iter().find(|p| *p == cmd) {
            if !list.contains(p) {
                list.push(p);
            }
        }
    }
    let at = list.iter().position(|p| *p == page)?;
    let to = if down { at + 1 } else { at.checked_sub(1)? };
    list.get(to).copied()
}

/// What the painting needs of the window's scale.
struct Pen {
    sc: f32,
    item: TextStyle,
    small: TextStyle,
    row: TextStyle,
    head: TextStyle,
    ink: Ink,
}

impl Pen {
    fn px(&self, v: f32) -> f32 {
        (v * self.sc).round()
    }

    /// Top of a line of text centred on `yc`.
    fn mid(st: TextStyle, yc: f32) -> f32 {
        (yc - st.size * 1.33 / 2.0).round()
    }
}

impl ReaderWindow {
    /// Whether `page` is one of this module's in this window.
    pub(crate) fn is_file27(&self, page: &str) -> bool {
        match page {
            "bs.share" | "bs.saveAs" => true,
            "bs.create" | "bs.export" | "bs.index" | "bs.actionWizard" => self.profile.is_some(),
            "bs.properties" => self.profile.is_none(),
            _ => false,
        }
    }

    /// A click in the middle list or the box of kinds; false when `cmd` is another command.
    pub(crate) fn file27_command(&mut self, cmd: &str) -> bool {
        let Some(rest) = cmd.strip_prefix("f27.") else {
            return false;
        };
        if let Some(k) = rest.strip_prefix("sub").and_then(|k| k.parse().ok()) {
            self.file27.sub = k;
            self.file27.pick = 0;
        } else if let Some(k) = rest.strip_prefix("pick").and_then(|k| k.parse().ok()) {
            self.file27.pick = k;
        } else if rest == "more" {
            self.file27.more = !self.file27.more;
        } else if let Some(k) = rest
            .strip_prefix("info")
            .and_then(|k| k.parse::<usize>().ok())
        {
            self.ask_info27(k);
        } else {
            self.props28_command(rest);
        }
        true
    }

    /// The folder of a `bs.saveIn.` command: Save As starting there.
    pub(crate) fn save_in27(&mut self, cmd: &str) -> bool {
        let Some(dir) = cmd.strip_prefix("bs.saveIn.") else {
            return false;
        };
        self.requests
            .push(ReaderRequest::SaveAsIn(PathBuf::from(dir)));
        true
    }

    /// Paint one of the pages right of the File column (`mx`: left edge of the middle list).
    pub(crate) fn paint_file27(
        &mut self,
        p: &mut dyn Painter,
        page: &'static str,
        mx: f32,
        top: f32,
        hits: &mut Vec<([f32; 4], String)>,
    ) {
        if self.file27.page != page {
            self.file27 = File27 {
                page,
                ..File27::default()
            };
        }
        let sc = self.scale;
        let style = |v: f32| TextStyle {
            size: v / 1.375 * sc,
            bold: false,
        };
        let pen = Pen {
            sc,
            item: style(17.0),
            small: style(14.0),
            row: style(15.0),
            head: style(21.0),
            ink: Ink {
                ink: Rgba(0x40, 0x40, 0x40, 255),
                accent: self.theme.accent,
            },
        };
        let (title, rows): (&str, Vec<(&str, &str)>) = match page {
            "bs.create" => ("pdfEditor.bsCreate", names(&CREATE)),
            "bs.export" => ("pdfEditor.bsExport", names(&EXPORT)),
            "bs.index" => ("pdfEditor7.index", names(&INDEX)),
            "bs.actionWizard" => ("pdfEditor7.actionWizard", names(&ACTIONS)),
            "bs.share" => ("pdfShare.title", names(&SHARE)),
            "bs.saveAs" => (
                "pdfReader.saveAs",
                vec![("computer", "pdfBackstage.computer")],
            ),
            _ => ("pdfProps.menu", PROPS.to_vec()),
        };
        self.file27.sub = self.file27.sub.min(rows.len() - 1);
        self.list27(p, &pen, (title, &rows), (mx, top), hits);
        let x = pen.px(540.8);
        // From the rule: titles start a little left of `x`.
        let cx = pen.px(511.2);
        p.push_clip(cx, top, self.size.0 - cx, self.size.1 - top);
        match page {
            "bs.create" => self.detail27(p, &pen, &CREATE, (x, top), hits),
            "bs.export" => self.detail27(p, &pen, &EXPORT, (x, top), hits),
            "bs.index" => self.detail27(p, &pen, &INDEX, (x, top), hits),
            "bs.actionWizard" => self.detail27(p, &pen, &ACTIONS, (x, top), hits),
            "bs.share" => self.detail27(p, &pen, &SHARE, (x, top), hits),
            "bs.saveAs" => self.folders27(p, &pen, (x, top), hits),
            _ => self.props27(p, &pen, (x, top), hits),
        }
        p.pop_clip();
    }

    /// The page's title and its middle list.
    fn list27(
        &mut self,
        p: &mut dyn Painter,
        pen: &Pen,
        (title, rows): (&str, &[(&str, &str)]),
        (mx, top): (f32, f32),
        hits: &mut Vec<([f32; 4], String)>,
    ) {
        let label = self.t(title);
        let big = TextStyle {
            size: 26.0 / 1.375 * pen.sc,
            bold: false,
        };
        p.text(
            label.trim_end_matches(['.', '…']),
            mx - pen.px(0.8),
            top + pen.px(14.8),
            big,
            MUTED,
        );
        p.fill_rect(pen.px(510.4), top, 1.0, self.size.1 - top - 1.0, RULE);
        let editor = self.profile.is_some();
        let mut y = top + pen.px(85.6);
        for (k, (icon, key)) in rows.iter().enumerate() {
            let r = [mx - pen.px(9.6), y, pen.px(269.6), pen.px(34.4)];
            let chosen = k == self.file27.sub;
            if chosen {
                // The editor's rows are pills, the reader's boxes, like their columns.
                let (round, fill) = if editor {
                    (r[3] / 2.0, Rgba(0xD9, 0xD9, 0xD9, 255))
                } else {
                    (pen.px(3.2), Rgba(230, 233, 240, 255))
                };
                p.path(&rounded(r[0], r[1], r[2], r[3], round), Some(fill), None);
            }
            let is = pen.px(20.8);
            let iy = r[1] + (r[3] - is) / 2.0;
            reader_icons::draw(p, icon, r[0] + pen.px(16.0), iy, is, pen.ink);
            let col = if chosen { self.theme.accent_text } else { TEXT };
            p.text(
                self.t(key).trim_end_matches(['.', '…']),
                r[0] + pen.px(43.2),
                Pen::mid(pen.item, r[1] + r[3] / 2.0),
                pen.item,
                col,
            );
            hits.push((r, format!("f27.sub{k}")));
            y += pen.px(45.6);
        }
    }

    /// Title, description, kinds and the tile of a list row.
    fn detail27(
        &mut self,
        p: &mut dyn Painter,
        pen: &Pen,
        subs: &[Sub],
        (x, top): (f32, f32),
        hits: &mut Vec<([f32; 4], String)>,
    ) {
        let Some(s) = subs.get(self.file27.sub) else {
            return;
        };
        let title = self.t(s.title);
        p.text(
            title.trim_end_matches(['.', '…']),
            x,
            Pen::mid(pen.head, top + pen.px(33.6)),
            pen.head,
            TEXT,
        );
        if s.kinds.is_empty() {
            let y = Pen::mid(pen.item, top + pen.px(73.6));
            p.text(&self.t(s.hint), x, y, pen.item, MUTED);
            if s.run.is_empty() {
                // Run Action: a row for each action.
                for (k, name) in self.actions28.iter().enumerate() {
                    let y = top + pen.px(96.0) + pen.px(38.4) * k as f32;
                    let r = [x - pen.px(8.0), y, pen.px(500.0), pen.px(38.4)];
                    let is = pen.px(20.8);
                    let iy = r[1] + (r[3] - is) / 2.0;
                    reader_icons::draw(p, s.icon, x, iy, is, pen.ink);
                    let ty = Pen::mid(pen.item, r[1] + r[3] / 2.0);
                    p.text(name, x + pen.px(32.0), ty, pen.item, TEXT);
                    p.fill_rect(r[0], r[1] + r[3] - 1.0, r[2], 1.0, RULE);
                    hits.push((r, format!("act28.run.{k}")));
                }
                return;
            }
            let r = [x, top + pen.px(96.0), pen.px(113.6), pen.px(113.6)];
            let ready =
                !s.run.starts_with("bs.share") || s.run == "bs.shareMail" || self.path().is_some();
            self.tile27(p, pen, r, (s.icon, s.tile), ready);
            if ready {
                hits.push((r, s.run.to_owned()));
            }
            return;
        }
        // The framed box of kinds.
        let b = [x, top + pen.px(67.2), pen.px(500.0), pen.px(233.6)];
        p.fill_rect(b[0], b[1], b[2], b[3], RULE);
        p.fill_rect(b[0] + 1.0, b[1] + 1.0, b[2] - 2.0, b[3] - 2.0, WHITE);
        let band = pen.px(20.0);
        p.fill_rect(b[0] + 1.0, b[1] + 1.0, b[2] - 2.0, band, BAND);
        let bold = TextStyle {
            bold: true,
            ..pen.row
        };
        let ty = Pen::mid(bold, b[1] + 1.0 + band / 2.0);
        p.text(&self.t(s.hint), b[0] + pen.px(8.0), ty, bold, MUTED);
        self.file27.pick = self.file27.pick.min(s.kinds.len() - 1);
        for (k, (_, key)) in s.kinds.iter().enumerate() {
            let (col, line) = ((k % 2) as f32, (k / 2) as f32);
            let r = [
                b[0] + pen.px(4.0) + col * pen.px(246.4),
                b[1] + band + pen.px(5.6) + line * pen.px(53.6),
                pen.px(242.4),
                pen.px(48.0),
            ];
            if k == self.file27.pick {
                p.fill_rect(r[0], r[1], r[2], r[3], self.look.pressed);
            }
            let is = pen.px(24.0);
            let iy = r[1] + (r[3] - is) / 2.0;
            reader_icons::draw(p, s.icon, r[0] + pen.px(4.0), iy, is, pen.ink);
            let ty = Pen::mid(pen.row, r[1] + r[3] / 2.0);
            let label = self.t(key);
            let label = label.trim_end_matches(['.', '…']);
            p.text(label, r[0] + pen.px(34.0), ty, pen.row, TEXT);
            hits.push((r, format!("f27.pick{k}")));
        }
        let r = [x, top + pen.px(328.0), pen.px(113.6), pen.px(113.6)];
        let icon = if s.tile == "pdfReader.saveAs" {
            "saveAs27"
        } else {
            s.icon
        };
        self.tile27(p, pen, r, (icon, s.tile), true);
        if let Some(kind) = s.kinds.get(self.file27.pick) {
            hits.push((r, kind.0.to_owned()));
        }
    }

    /// The square button of a page: icon over a label of one or two lines.
    fn tile27(
        &mut self,
        p: &mut dyn Painter,
        pen: &Pen,
        r: [f32; 4],
        (icon, key): (&str, &str),
        on: bool,
    ) {
        const OFF: Rgba = Rgba(0xC1, 0xC1, 0xC1, 255);
        p.fill_rect(r[0], r[1], r[2], r[3], RULE);
        p.fill_rect(r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0, WHITE);
        let label = self.t(key);
        let label = label.trim_end_matches(['.', '…']);
        let room = r[2] - pen.px(8.0);
        let mut lines: Vec<String> = Vec::new();
        for word in label.split(' ') {
            let longer = lines.last().map(|l| format!("{l} {word}"));
            match longer {
                Some(l) if self.title_w27(&l, pen.item) <= room => {
                    if let Some(last) = lines.last_mut() {
                        *last = l;
                    }
                }
                _ => lines.push(word.to_owned()),
            }
        }
        let is = pen.px(24.0);
        let lh = pen.px(18.4);
        let gap = pen.px(6.0);
        let mut y = (r[1] + (r[3] - is - gap - lh * lines.len() as f32) / 2.0).round();
        let ink = if on {
            pen.ink
        } else {
            Ink {
                ink: OFF,
                accent: OFF,
            }
        };
        reader_icons::draw(p, icon, r[0] + ((r[2] - is) / 2.0).round(), y, is, ink);
        y += is + gap;
        for l in lines {
            let w = self.title_w27(&l, pen.item);
            let lx = (r[0] + (r[2] - w) / 2.0).round();
            p.text(&l, lx, y, pen.item, if on { MUTED } else { OFF });
            y += lh;
        }
    }

    /// Save As: the document's folder, the recent ones and Browse.
    fn folders27(
        &mut self,
        p: &mut dyn Painter,
        pen: &Pen,
        (x, top): (f32, f32),
        hits: &mut Vec<([f32; 4], String)>,
    ) {
        let h = self.size.1;
        let ty = Pen::mid(pen.head, top + pen.px(33.6));
        p.text(&self.t("pdfBackstage.computer"), x, ty, pen.head, TEXT);
        // Browse keeps the reference's place, or the bottom of a low window.
        let tile = pen.px(113.6);
        let ty = (top + pen.px(651.2)).min(h - tile - pen.px(16.0));
        let mut y = top + pen.px(65.0);
        let rh = pen.px(54.4);
        let here = self.path().and_then(Path::parent).map(Path::to_path_buf);
        if let Some(dir) = here {
            p.text(&self.t("pdfFile27.currentFolder"), x, y, pen.item, TEXT);
            y += pen.px(26.4);
            self.folder27(p, pen, &dir, [x, y, rh], hits);
            y += rh + pen.px(27.0);
        }
        let list = folders(&self.recent);
        if !list.is_empty() && y + pen.px(26.4) + rh < ty {
            p.text(&self.t("pdfFile27.recentFolders"), x, y, pen.item, TEXT);
            y += pen.px(26.4);
            for dir in list {
                if y + rh > ty - pen.px(8.0) {
                    break;
                }
                self.folder27(p, pen, &dir, [x, y, rh], hits);
                y += rh;
            }
        }
        let r = [x, ty, tile, tile];
        self.tile27(p, pen, r, ("computer", "pdfFile27.browse"), true);
        hits.push((r, "file.saveAs".to_owned()));
    }

    /// One folder row at `[x, y, height]`.
    fn folder27(
        &self,
        p: &mut dyn Painter,
        pen: &Pen,
        dir: &Path,
        [x, y, h]: [f32; 3],
        hits: &mut Vec<([f32; 4], String)>,
    ) {
        let w = (self.size.0 - x - pen.px(100.0)).min(pen.px(580.0));
        let is = pen.px(24.0);
        let iy = y + (h - is) / 2.0;
        reader_icons::draw(p, "open", x + pen.px(8.0), iy, is, pen.ink);
        let full = dir.to_string_lossy().into_owned();
        let name = dir
            .file_name()
            .map_or_else(|| full.clone(), |n| n.to_string_lossy().into_owned());
        p.push_clip(x, y, w, h);
        p.text(&name, x + pen.px(41.6), y + pen.px(8.0), pen.item, TEXT);
        p.text(&full, x + pen.px(41.6), y + pen.px(30.4), pen.small, MUTED);
        p.pop_clip();
        p.fill_rect(x, y + h - 1.0, w, 1.0, RULE);
        hits.push(([x, y, w, h], format!("bs.saveIn.{full}")));
    }

    /// BlueReader's Properties: the chosen of its four pages.
    fn props27(
        &mut self,
        p: &mut dyn Painter,
        pen: &Pen,
        (x, top): (f32, f32),
        hits: &mut Vec<([f32; 4], String)>,
    ) {
        let sub = self.file27.sub;
        let x = x - pen.px(4.8);
        let xv = pen.px(745.6);
        let ty = Pen::mid(pen.head, top + pen.px(33.6));
        p.text(&self.t(PROPS[sub.min(3)].1), x, ty, pen.head, TEXT);
        let mut y = top + pen.px(105.6);
        let step = pen.px(26.4);
        let row = pen.row;
        let line = |p: &mut dyn Painter, y: f32, k: &str, v: &str| {
            p.text(k, x, Pen::mid(row, y), row, TEXT);
            p.text(v, xv, Pen::mid(row, y), row, TEXT);
        };
        let section = |p: &mut dyn Painter, y: f32, s: &str| {
            p.text(s, x, Pen::mid(pen.item, y), pen.item, TEXT);
        };
        match sub {
            0 => {
                section(p, top + pen.px(69.0), &self.t("pdfEditor12.general"));
                for (k, v) in self.general27() {
                    line(p, y, &k, &v);
                    y += step;
                }
                let Some(info) = self.view().map(|v| v.doc().doc_info()) else {
                    return;
                };
                for (k, (key, label, empty)) in INFO.iter().enumerate() {
                    let v = info_value(&info, key);
                    p.text(&self.t(label), x, Pen::mid(row, y), row, TEXT);
                    let r = [xv, y - pen.px(10.4), pen.px(280.0), pen.px(20.8)];
                    p.fill_rect(r[0], r[1], r[2], r[3], Rgba(0xC7, 0xCC, 0xD9, 255));
                    p.fill_rect(r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0, WHITE);
                    let (text, col) = if v.is_empty() {
                        (self.t(empty), Rgba(0x70, 0x70, 0x70, 255))
                    } else {
                        (v, TEXT)
                    };
                    p.push_clip(r[0], r[1], r[2], r[3]);
                    p.text(&text, xv + pen.px(4.8), Pen::mid(row, y), row, col);
                    p.pop_clip();
                    hits.push((r, format!("f27.info{k}")));
                    y += step;
                }
                // The entries of one's own, and the link that adds one.
                let custom = self.view().map(|v| v.doc().custom_info());
                y += pen.px(13.0);
                let label = self.t("pdfEditor12.custom");
                let w = self.title_w27(&label, row);
                let link = self.theme.accent_text;
                p.text(&label, x, Pen::mid(row, y), row, link);
                p.fill_rect(x, y + pen.px(8.0), w, 1.0, link);
                let r = [x, y - pen.px(12.0), w, pen.px(24.0)];
                hits.push((r, "f27.custom".to_owned()));
                for (k, v) in custom.unwrap_or_default() {
                    y += step;
                    line(p, y, &k, &v);
                }
                y += pen.px(39.0);
                section(p, y, &self.t("pdfEditor12.relatedDates"));
                y += pen.px(36.0);
                for (key, v) in [
                    ("pdfEditor12.lastModified", &info.modified),
                    ("pdfEditor12.created", &info.created),
                ] {
                    line(p, y, &self.t(key), &super::props5::date(v));
                    y += step;
                }
                if self.file27.more {
                    for (k, v) in self.more27() {
                        line(p, y, &k, &v);
                        y += step;
                    }
                }
                y += pen.px(14.0);
                let label = self.t(if self.file27.more {
                    "pdfEditor12.showLess"
                } else {
                    "pdfEditor12.showMore"
                });
                let w = self.title_w27(&label, row);
                let link = self.theme.accent_text;
                p.text(&label, x, Pen::mid(row, y), row, link);
                p.fill_rect(x, y + pen.px(8.0), w, 1.0, link);
                let r = [x, y - pen.px(12.0), w, pen.px(24.0)];
                hits.push((r, "f27.more".to_owned()));
            }
            _ => self.paint_props28(p, sub, top, hits),
        }
    }

    /// First rows of Description.
    fn general27(&self) -> Vec<(String, String)> {
        let Some(t) = self.tabs.get(self.active) else {
            return Vec::new();
        };
        let doc = t.view.doc();
        let info = doc.doc_info();
        let yes_no = |b: bool| self.t(if b { "pdfProps.yes" } else { "pdfProps.no" });
        let file = t
            .path
            .as_ref()
            .map_or_else(|| t.name.clone(), |p| p.to_string_lossy().into_owned());
        let size = doc
            .page_info(t.view.current_page())
            .map_or_else(String::new, |i| {
                format!("[{:.2} * {:.2} inch]", i.width / 72.0, i.height / 72.0)
            });
        vec![
            (self.t("pdfEditor12.file"), file),
            (
                self.t("pdfEditor12.pdfVersion"),
                format!("PDF-{}", info.version),
            ),
            (self.t("pdfEditor12.fastWebView"), yes_no(info.linearized)),
            (self.t("pdfEditor12.taggedPdf"), yes_no(info.tagged)),
            (self.t("pdfEditor12.pageSize"), size),
            (self.t("pdfEditor12.pagesRow"), doc.page_count().to_string()),
        ]
    }

    /// "Show More Information": folder and size of the file.
    fn more27(&self) -> Vec<(String, String)> {
        let dir = self
            .path()
            .and_then(Path::parent)
            .map(|d| d.to_string_lossy().into_owned())
            .unwrap_or_default();
        let bytes = self.view().map_or(0, |v| v.doc().bytes().len());
        vec![
            (self.t("pdfEditor12.location"), dir),
            (
                self.t("pdfEditor12.fileSize"),
                super::props5::size_text(bytes),
            ),
        ]
    }

    /// Set an entry of the information dictionary (ISO 32000-2, 14.3.3).
    pub(super) fn set_info27(&mut self, k: usize, value: &str) {
        let (Some((key, _, _)), Some(t)) = (INFO.get(k), self.tabs.get_mut(self.active)) else {
            return;
        };
        match t.view.doc_mut().set_info(key, value.trim()) {
            Ok(()) => self.document_changed(),
            Err(e) => self.status = e,
        }
    }
}

/// The value of an [`INFO`] key.
pub(super) fn info_value(info: &bo_pdfread::DocInfo, key: &str) -> String {
    match key {
        "Title" => &info.title,
        "Subject" => &info.subject,
        "Creator" => &info.creator,
        "Author" => &info.author,
        "Producer" => &info.producer,
        _ => &info.keywords,
    }
    .clone()
}

fn names(subs: &'static [Sub]) -> Vec<(&'static str, &'static str)> {
    subs.iter().map(|s| (s.icon, s.label)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_come_once_and_in_order() {
        let recent = [
            "D:/a/one.pdf",
            "D:/b/two.pdf",
            "d:/A/three.pdf",
            "loose.pdf",
        ]
        .map(PathBuf::from);
        let got = folders(&recent);
        assert_eq!(got, [PathBuf::from("D:/a"), PathBuf::from("D:/b")]);
    }

    #[test]
    fn arrows_walk_the_pages_the_window_has() {
        let hits: Vec<([f32; 4], String)> = [
            "bs.open",
            "bs.properties",
            "file.save",
            "bs.saveAs",
            "bs.open",
        ]
        .iter()
        .map(|c| ([0.0; 4], (*c).to_owned()))
        .collect();
        assert_eq!(step_file27(&hits, "bs.open", true), Some("bs.properties"));
        assert_eq!(step_file27(&hits, "bs.properties", true), Some("bs.saveAs"));
        assert_eq!(step_file27(&hits, "bs.saveAs", true), None);
        assert_eq!(step_file27(&hits, "bs.open", false), None);
    }
}
