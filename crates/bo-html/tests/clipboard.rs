//! Clipboard pages of a word processor and a spreadsheet (written by hand after the documented
//! `mso-` properties of office HTML).
#![allow(clippy::unwrap_used)]

use bo_html::read_clipboard;
use bo_model::{Block, Document, NumFormat, Paragraph, Twips};

fn paras(d: &Document) -> Vec<&Paragraph> {
    (d.sections[0].blocks.iter())
        .filter_map(Block::as_paragraph)
        .collect()
}

fn item(list: &str, marker: &str, text: &str) -> String {
    format!(
        "<p class=MsoListParagraph style='margin-left:.5in;text-indent:-.25in;mso-list:{list}'>\
         <![if !supportLists]><span style='mso-list:Ignore'>{marker}<span style='font:7.0pt \
         \"Times New Roman\"'>&nbsp;&nbsp;&nbsp; </span></span><![endif]>{text}<o:p></o:p></p>"
    )
}

#[test]
fn lists_written_as_paragraphs_are_lists() {
    let html = [
        "<html xmlns:o='urn:schemas-microsoft-com:office:office'><head><style><!-- \
         @list l0 {mso-list-id:1;} p.MsoListParagraph {margin:0in; font-size:11.0pt} --></style>\
         </head><body><!--StartFragment-->"
            .to_owned(),
        item("l0 level1 lfo1", "3.", "ba"),
        item("l0 level2 lfo1", "3.1.", "con"),
        item("l0 level1 lfo1", "4.", "bốn"),
        item("l1 level1 lfo2", "·", "chấm"),
        item("l2 level1 lfo3", "(iv)", "la mã"),
        "<p class=MsoNormal><o:p>&nbsp;</o:p></p><!--EndFragment--></body></html>".to_owned(),
    ]
    .concat();
    let page = read_clipboard(&html, Twips(280));
    assert!(page.ends_block);
    let d = page.doc;
    let p = paras(&d);
    let texts: Vec<String> = p.iter().map(|p| p.plain_text()).collect();
    assert_eq!(texts, ["ba", "con", "bốn", "chấm", "la mã", ""]);
    let level = |i: usize| {
        let n = p[i].props.num.unwrap();
        let a = d.numbering.abstract_of(n.num_id);
        let a = d.numbering.abstracts.iter().find(|x| Some(x.id) == a);
        let l = &a.unwrap().levels[usize::from(n.ilvl)];
        (n.num_id, l.format.clone(), l.text.clone(), l.start)
    };
    let first = level(0).0;
    assert_eq!(level(0), (first, NumFormat::Decimal, "%1.".into(), 3));
    assert_eq!(level(1), (first, NumFormat::Decimal, "%1.%2.".into(), 1));
    assert_eq!(level(2).0, first);
    assert_eq!(level(3).1, NumFormat::Bullet);
    assert_ne!(level(3).0, first);
    let roman = level(4);
    assert_eq!(
        (roman.1, roman.2.as_str(), roman.3),
        (NumFormat::LowerRoman, "(%1)", 4)
    );
    assert_eq!(p[5].props.num, None);
}

#[test]
fn cells_of_a_spreadsheet_are_a_table() {
    let html = "<html><head><style><!--table {mso-displayed-decimal-separator:\"\\.\";} \
        td {font-size:11.0pt; font-family:Calibri, sans-serif; border:none;} \
        .xl65 {font-weight:700; border:.5pt solid windowtext; background:yellow;} --></style></head>\
        <body><table border=0 cellpadding=0 cellspacing=0 width=192 \
        style='border-collapse:collapse;width:144pt'><!--StartFragment--> \
        <col width=128 style='width:96pt'><col width=64 style='width:48pt'>\
        <tr height=20 style='height:15.0pt'><td height=20 class=xl65 width=128>Tên</td>\
        <td align=right width=64>12</td></tr><!--EndFragment--></table></body></html>";
    assert!(!read_clipboard("a <b>b</b>", Twips(280)).ends_block);
    let d = read_clipboard(html, Twips(280)).doc;
    let [Block::Table(t)] = d.sections[0].blocks.as_slice() else {
        panic!("one table and nothing after it")
    };
    assert_eq!(t.grid, [Twips(1920), Twips(960)]);
    let c = &t.rows[0].cells[0];
    assert!(c.props.shading.is_some() && c.props.borders.is_some());
    let p = c.blocks[0].as_paragraph().unwrap();
    assert_eq!(p.runs[0].props.bold, Some(true));
    assert_eq!(p.runs[0].props.font.as_deref(), Some("Calibri"));
    assert_eq!(d.default_run, bo_model::RunProps::default());
}
