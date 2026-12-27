//! RTF of other programs, and ours read back.

use bo_model::{
    Alignment, Block, Color, Document, HalfPoints, NumFormat, Paragraph, RunContent, Table, Twips,
    Underline, VMerge,
};

fn blocks(d: &Document) -> &[Block] {
    &d.sections[0].blocks
}

fn para(d: &Document, i: usize) -> &Paragraph {
    blocks(d)[i].as_paragraph().expect("a paragraph")
}

fn table(d: &Document, i: usize) -> &Table {
    match &blocks(d)[i] {
        Block::Table(t) => t,
        b => panic!("a table, not {b:?}"),
    }
}

fn cells(t: &Table) -> Vec<Vec<String>> {
    let text = |b: &Block| b.as_paragraph().map(Paragraph::plain_text);
    let cell = |c: &bo_model::Cell| {
        let all: Vec<String> = c.blocks.iter().filter_map(text).collect();
        all.join("/")
    };
    (t.rows.iter())
        .map(|r| r.cells.iter().map(cell).collect())
        .collect()
}

#[test]
fn text_with_its_formatting() {
    // As a simple editor writes it: Vietnamese in the code page of the font and as \u.
    let rtf = br"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0\fnil\fcharset0 Calibri;}{\f1\fnil\fcharset163 Calibri;}}
{\colortbl ;\red255\green0\blue0;}
{\*\generator Some 10.0;}\viewkind4\uc1
\pard\sa200\sl276\slmult1\qc\b\f0\fs22 a\{b\}\b0  \i\cf1 red\cf0\i0\par
\pard\ul\f1 \'f0\u7891?ng\ulnone\par
}";
    let d = bo_rtf::read(rtf);
    assert_eq!(blocks(&d).len(), 3);
    let p = para(&d, 0);
    assert_eq!(p.plain_text(), "a{b} red");
    assert_eq!(p.props.align, Some(Alignment::Center));
    assert_eq!(p.props.space_after, Some(Twips(200)));
    assert_eq!(p.runs[0].props.bold, Some(true));
    assert_eq!(p.runs[0].props.size, Some(HalfPoints(22)));
    let red = Some(Color { r: 255, g: 0, b: 0 });
    assert_eq!(p.runs.last().map(|r| r.props.color), Some(red));
    let p = para(&d, 1);
    assert_eq!(p.plain_text(), "\u{111}\u{1ed3}ng");
    assert_eq!(p.runs[0].props.underline, Some(Underline::Single));
    // The last paragraph has ended.
    assert_eq!(para(&d, 2).runs, Vec::<bo_model::Run>::new());
    assert_eq!(blocks(&bo_rtf::read(br"{\rtf1 a\par b}")).len(), 2);
}

#[test]
fn the_name_of_a_symbol_font_is_text() {
    let d = bo_rtf::read(br"{\rtf1{\fonttbl{\f1\fcharset2 Symbol;}}\f1 a}");
    let r = &para(&d, 0).runs[0];
    assert_eq!(r.props.font.as_deref(), Some("Symbol"));
    assert_eq!(r.content, [RunContent::Text("\u{f061}".into())]);
}

#[test]
fn lists_links_and_what_is_left_out() {
    let rtf = br#"{\rtf1\ansi{\fonttbl{\f0 Arial;}{\f1\fcharset2 Symbol;}}
{\stylesheet{\s1 heading 1;}{\*\cs10 heading 2;}}
{\*\listtable{\list{\listlevel\levelnfc0\levelstartat3{\leveltext\'02\'00.;}{\levelnumbers\'01;}\fi-360\li720}\listid7}}
{\*\listoverridetable{\listoverride\listid7\listoverridecount0\ls2}}
{\info{\author x}}{\*\unknown y}{\header z}
\pard\s1 H\par
\pard{\listtext 3.\tab}\ls2\li720 three\par
\pard{\pntext\f1\'B7\tab}{\*\pn\pnlvlblt\pnf1{\pntxtb\'B7}}bullet\par
\pard{\field{\*\fldinst{HYPERLINK "https://a.vn/x" \\l "p"}}{\fldrslt link}}{\field{\*\fldinst{HYPERLINK "file:///c:/x.exe"}}{\fldrslt no}}{\deleted gone}{\object{\*\objdata 0102}{\result shown}}\par}"#;
    let d = bo_rtf::read(rtf);
    let texts: Vec<String> = blocks(&d)
        .iter()
        .filter_map(|b| b.as_paragraph().map(Paragraph::plain_text))
        .collect();
    assert_eq!(texts, ["H", "three", "bullet", "linknoshown", ""]);
    assert_eq!(para(&d, 0).props.style.as_deref(), Some("Heading1"));
    let level = |i: usize| {
        let n = para(&d, i).props.num.expect("a list");
        d.numbering.level(n).expect("its level").clone()
    };
    assert_eq!((level(1).start, level(1).text.as_str()), (3, "%1."));
    assert_eq!(level(2).format, NumFormat::Bullet);
    let links: Vec<_> = (para(&d, 3).runs.iter())
        .map(|r| r.props.link.as_deref())
        .collect();
    assert_eq!(links, [Some("https://a.vn/x#p"), None]);
}

#[test]
fn tables_merged_and_in_cells() {
    let rtf = br"{\rtf1\ansi
\trowd\trgaph108\trleft-108\clbrdrt\brdrs\brdrw10\cellx1000\cellx3000
\pard\intbl a1\cell b1\cell\row
\trowd\trgaph108\trleft-108\clvmgf\cellx1000\cellx2000\cellx3000
\pard\intbl a2\cell b2\par more\cell c2\cell\row
\trowd\trgaph108\trleft-108\clvmrg\cellx1000\cellx3000
\pard\intbl\cell\pard\intbl\itap2 n1\nestcell n2\nestcell{\*\nesttableprops\trowd\cellx500\cellx900\nestrow}{\nonesttables\par}\pard\intbl\itap1 after\cell
\trowd\trgaph108\trleft-108\clvmrg\cellx1000\cellx3000\row
\pard end}";
    let d = bo_rtf::read(rtf);
    assert_eq!(blocks(&d).len(), 2);
    let t = table(&d, 0);
    let want: [&[&str]; 3] = [&["a1", "b1"], &["a2", "b2/more", "c2"], &["", "after"]];
    assert_eq!(cells(t), want);
    assert_eq!(t.grid, [Twips(1108), Twips(1000), Twips(1000)]);
    assert_eq!(t.rows[0].cells[1].props.grid_span, 2);
    assert_eq!(t.rows[1].cells[0].props.v_merge, Some(VMerge::Restart));
    assert_eq!(t.rows[2].cells[0].props.v_merge, Some(VMerge::Continue));
    let line = t.rows[0].cells[0].props.borders.as_ref();
    assert_eq!(line.and_then(|b| b.top.as_ref()).map(|b| b.size), Some(4));
    let Block::Table(n) = &t.rows[2].cells[1].blocks[0] else {
        panic!("a table in the cell")
    };
    assert_eq!(cells(n), [["n1", "n2"]]);
    assert_eq!(para(&d, 1).plain_text(), "end");
}

#[test]
fn pictures_and_notes() {
    let rtf = br"{\rtf1 a{\*\shppict{\pict\pngblip\picw10\pich10\picwgoal300\pichgoal150 89504e47
0d0a}}{\nonshppict{\pict\wmetafile8 0102}}{\super\chftn}{\footnote\pard\plain{\super\chftn} note}b}";
    let pictures = bo_rtf::pictures(rtf);
    assert_eq!(pictures.len(), 1);
    assert_eq!(pictures[0].bytes, b"\x89PNG\r\n");
    assert_eq!(
        (pictures[0].width, pictures[0].height),
        (Twips(300), Twips(150))
    );
    let d = bo_rtf::read(rtf);
    assert_eq!(d.footnotes.len(), 1);
    let content: Vec<&RunContent> = para(&d, 0).runs.iter().flat_map(|r| &r.content).collect();
    assert!(matches!(content[1], RunContent::Image(i) if d.media.contains_key(&i.media)));
    assert!(matches!(content[2], RunContent::FootnoteRef(1)));
}

#[test]
fn ours_is_read_back() {
    let rtf = br#"{\rtf1\ansi{\fonttbl{\f0 Arial;}}{\colortbl;\red1\green2\blue3;}
{\*\listtable{\list{\listlevel\levelnfc4{\leveltext\'02\'00);}{\levelnumbers\'01;}\fi-360\li720}\listid7}}
{\*\listoverridetable{\listoverride\listid7\ls1}}
\pard\plain\qr\sb120\f0\fs28\b\cf1 M\u7897?t \u-10179?\u-8704?\par
\pard\plain\ls1 item\par
\trowd\trgaph100\trleft-100\clcbpat1\clbrdrl\brdrdb\brdrw10\cellx1000\cellx3000\pard\plain\intbl x\cell
\pard\plain\intbl\itap2 n\nestcell{\*\nesttableprops\trowd\cellx500\nestrow}\pard\plain\intbl y\cell\row
\pard\plain {\field{\*\fldinst HYPERLINK "https://a.vn"}{\fldrslt t}}{\pict\pngblip\picwgoal300\pichgoal150 89504e47}}"#;
    let a = bo_rtf::read(rtf);
    let out = bo_rtf::write(&a, blocks(&a), false, &|_| None);
    assert!(out.is_ascii());
    let b = bo_rtf::read(&out);
    assert_eq!(blocks(&b).len(), blocks(&a).len());
    assert_eq!(para(&b, 0).plain_text(), "M\u{1ed9}t \u{1f600}");
    for i in [0, 3] {
        assert_eq!(para(&b, i), para(&a, i));
    }
    assert_eq!(cells(table(&b, 2)), cells(table(&a, 2)));
    let (x, y) = (
        &table(&b, 2).rows[0].cells[0],
        &table(&a, 2).rows[0].cells[0],
    );
    assert_eq!(x.props, y.props);
    let level = |d: &Document| {
        let n = para(d, 1).props.num.expect("a list");
        let l = d.numbering.level(n).expect("its level");
        (l.format.clone(), l.text.clone())
    };
    assert_eq!(level(&b), (NumFormat::LowerLetter, "%1)".to_owned()));
}

#[test]
fn nonsense_does_no_harm() {
    let deep = format!("{{\\rtf1 {}x{}", "{".repeat(5000), "}".repeat(5000));
    let tables = "{\\rtf1 \\pard\\intbl\\itap2000000000 x\\nestcell".to_owned();
    let mut all: Vec<Vec<u8>> = vec![deep.into_bytes(), tables.into_bytes()];
    for t in [
        "",
        "{",
        "}",
        "{\\rtf1",
        "{\\rtf1\\",
        "{\\rtf1\\'",
        "{\\rtf1\\'4",
        "{\\rtf1\\u",
        "{\\rtf1\\u-99999999999999 \\bin99999999999 x",
        "{\\rtf1\\bin-5 x}",
        "{\\rtf1\\cell\\row\\nestrow\\nestcell\\cell}",
        "{\\rtf1\\trowd\\cellx-5\\cellx-900000\\cell\\cell\\cell\\cell\\row}",
        "{\\rtf1{\\pict\\pngblip}{\\pict\\wmetafile8 01}{\\field{\\fldrslt x}}}",
        "{\\rtf1{\\footnote{\\footnote x}\\cell}{\\*\\listtable\\listlevel\\listid1}\\ls1\\ilvl99 x}",
        "{\\rtf1{\\*\\nesttableprops\\nestrow}{\\pn\\pnlvlblt}{\\leveltext\\'01}x}",
    ] {
        all.push(t.as_bytes().to_vec());
    }
    // Every start of a good file.
    let good =
        b"{\\rtf1{\\fonttbl{\\f0 A;}}\\pard\\intbl a\\'41\\u7891?\\cell\\trowd\\cellx900\\row b}";
    all.extend((0..good.len()).map(|i| good[..i].to_vec()));
    for b in all {
        let d = bo_rtf::read(&b);
        let _ = bo_rtf::write(&d, blocks(&d), true, &|_| None);
    }
}
