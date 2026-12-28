//! Small files that declare huge counts, or repeat a big thing many times: chart points,
//! shared strings, repeated cells and rows, nested tables, spans. None holds much data;
//! a reader that trusts the numbers needs gigabytes or minutes.

#![allow(clippy::format_collect)] // short repeated XML, as in bo-cli::corpus

use super::{
    docx_pkg, noise, pptx_pkg, text_cell, wp, xlsx_pkg, zip, App, Case, Expect, Result, A_NS, R,
    SHEET_RELS, SLIDE_RELS,
};
use std::fmt::Write as _;
use std::io::{Cursor, Write};

/// `ST_UnsignedInt` values readers add to or multiply (ECMA-376 Part 1, §22.9.2.18).
const HUGE: u32 = 2_147_483_647;
/// Longest text of a cell.
const CELL_TEXT: usize = 32_767;
const CT_CHART: &str = "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";

fn case(name: &str, app: App, expect: Expect, threat: &'static str, bytes: Vec<u8>) -> Case {
    Case {
        name: name.into(),
        app,
        expect,
        threat,
        bytes,
        macros: false,
        macros_saved: false,
        keep_parts: vec![],
        keep_text: vec![],
    }
}

/// A small chart with sound counts.
pub(super) fn chart_of_counts() -> String {
    chart("barChart", 3, &[0, 1, 2])
}

/// A chart part (ECMA-376 Part 1, §21.2.2.27) of one group: three series that declare
/// `count` points (§21.2.2.144 `ptCount`) and hold those of `points`.
fn chart(group: &str, count: u32, points: &[u64]) -> String {
    let cats: String = points
        .iter()
        .map(|i| format!(r#"<c:pt idx="{i}"><c:v>C{i}</c:v></c:pt>"#))
        .collect();
    let vals: String = points
        .iter()
        .map(|i| format!(r#"<c:pt idx="{i}"><c:v>{}</c:v></c:pt>"#, 1 + i % 7))
        .collect();
    let (dir, axes) = match group {
        "barChart" => (r#"<c:barDir val="col"/><c:grouping val="stacked"/>"#, true),
        "pieChart" => (r#"<c:varyColors val="1"/>"#, false),
        _ => (r#"<c:grouping val="standard"/>"#, true),
    };
    let mut ser = String::new();
    for k in 0..3 {
        let _ = write!(
            ser,
            r#"<c:ser><c:idx val="{k}"/><c:order val="{k}"/><c:dLbls><c:showLegendKey val="0"/><c:showVal val="1"/><c:showCatName val="0"/><c:showSerName val="0"/><c:showPercent val="0"/><c:showBubbleSize val="0"/></c:dLbls><c:cat><c:strLit><c:ptCount val="{count}"/>{cats}</c:strLit></c:cat><c:val><c:numLit><c:formatCode>General</c:formatCode><c:ptCount val="{count}"/>{vals}</c:numLit></c:val></c:ser>"#
        );
    }
    let (ids, ax) = if axes {
        (
            r#"<c:axId val="1"/><c:axId val="2"/>"#,
            r#"<c:catAx><c:axId val="1"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="b"/><c:crossAx val="2"/></c:catAx><c:valAx><c:axId val="2"/><c:scaling><c:orientation val="minMax"/></c:scaling><c:delete val="0"/><c:axPos val="l"/><c:crossAx val="1"/></c:valAx>"#,
        )
    } else {
        ("", "")
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="{A_NS}" xmlns:r="{R}"><c:chart><c:autoTitleDeleted val="1"/><c:plotArea><c:layout/><c:{group}>{dir}{ser}{ids}</c:{group}>{ax}</c:plotArea><c:legend><c:legendPos val="r"/></c:legend><c:plotVisOnly val="1"/></c:chart></c:chartSpace>"#
    )
}

fn chart_deck(xml: String) -> Result<Vec<u8>> {
    let mut p = pptx_pkg(
        "",
        r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="2" name="Chart 1"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="500000" y="500000"/><a:ext cx="8000000" cy="4500000"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" r:id="rIdC"/></a:graphicData></a:graphic></p:graphicFrame>"#,
    )?;
    p.put("ppt/charts/chart1.xml", Some(CT_CHART), xml);
    p.rel(SLIDE_RELS, "rIdC", "chart", "../charts/chart1.xml", false);
    p.build()
}

fn chart_book(xml: String) -> Result<Vec<u8>> {
    let mut p = xlsx_pkg(
        "",
        &format!(r#"<row r="1">{}</row>"#, text_cell("A1", "Biểu đồ")),
        r#"<drawing r:id="rIdD"/>"#,
        "",
    );
    p.put(
        "xl/drawings/drawing1.xml",
        Some("application/vnd.openxmlformats-officedocument.drawing+xml"),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="{A_NS}"><xdr:twoCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>9</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>20</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="2" name="Chart 1"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr><xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:r="{R}" r:id="rIdC"/></a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:twoCellAnchor></xdr:wsDr>"#
        ),
    );
    p.rel(
        SHEET_RELS,
        "rIdD",
        "drawing",
        "../drawings/drawing1.xml",
        false,
    );
    p.put("xl/charts/chart1.xml", Some(CT_CHART), xml);
    p.rel(
        "xl/drawings/_rels/drawing1.xml.rels",
        "rIdC",
        "chart",
        "../charts/chart1.xml",
        false,
    );
    p.build()
}

/// `rows` rows of 1 000 cells that name one of ten shared strings of [`CELL_TEXT`]
/// characters each (ECMA-376 Part 1, §18.4.9 `sst`).
fn shared_string_book(rows: u32) -> Result<Vec<u8>> {
    let mut seed = 7u32;
    let mut xml = String::new();
    for r in 1..=rows {
        let _ = write!(xml, r#"<row r="{r}">"#);
        for _ in 0..1000 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let _ = write!(xml, r#"<c t="s"><v>{}</v></c>"#, (seed >> 16) % 10);
        }
        xml.push_str("</row>");
    }
    let mut p = xlsx_pkg("", &xml, "", "");
    let items: String = (0..10)
        .map(|k| format!("<si><t>{}</t></si>", noise(CELL_TEXT, 11 + k)))
        .collect();
    p.put(
        "xl/sharedStrings.xml",
        Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><sst xmlns="{}" count="{HUGE}" uniqueCount="{HUGE}">{items}</sst>"#,
            super::S_NS
        ),
    );
    p.rel(
        "xl/_rels/workbook.xml.rels",
        "rId9",
        "sharedStrings",
        "sharedStrings.xml",
        false,
    );
    p.build()
}

fn biff(out: &mut Vec<u8>, typ: u16, data: &[u8]) {
    out.extend_from_slice(&typ.to_le_bytes());
    out.extend_from_slice(&u16::try_from(data.len()).unwrap_or(0).to_le_bytes());
    out.extend_from_slice(data);
}

/// The same as [`shared_string_book`] in BIFF8 ([MS-XLS] §2.4.265 SST, §2.4.149 LabelSst):
/// one string of 8 000 characters.
fn shared_string_xls(cells: u32) -> Result<Vec<u8>> {
    // BOF: BIFF8, globals (5) or sheet (0x10).
    let bof = |dt: u16| {
        let mut b = vec![0u8; 16];
        b[..2].copy_from_slice(&0x0600u16.to_le_bytes());
        b[2..4].copy_from_slice(&dt.to_le_bytes());
        b
    };
    let text = noise(8000, 5);
    let mut sst = Vec::new();
    sst.extend_from_slice(&cells.to_le_bytes());
    sst.extend_from_slice(&1u32.to_le_bytes());
    sst.extend_from_slice(&8000u16.to_le_bytes());
    sst.push(0);
    sst.extend_from_slice(text.as_bytes());
    let name = b"Sheet1";
    let mut sheet = vec![0u8; 6];
    sheet.push(6);
    sheet.push(0);
    sheet.extend_from_slice(name);
    let mut b = Vec::new();
    biff(&mut b, 0x0809, &bof(5));
    let at = u32::try_from(b.len() + 4 + sheet.len() + 4 + sst.len() + 4)?;
    sheet[..4].copy_from_slice(&at.to_le_bytes());
    biff(&mut b, 0x0085, &sheet);
    biff(&mut b, 0x00FC, &sst);
    biff(&mut b, 0x000A, &[]);
    biff(&mut b, 0x0809, &bof(0x10));
    for i in 0..cells {
        let mut d = Vec::with_capacity(10);
        d.extend_from_slice(&u16::try_from(i / 256)?.to_le_bytes());
        d.extend_from_slice(&u16::try_from(i % 256)?.to_le_bytes());
        d.extend_from_slice(&[0; 6]);
        biff(&mut b, 0x00FD, &d);
    }
    biff(&mut b, 0x000A, &[]);
    let mut cf = cfb::CompoundFile::create(Cursor::new(Vec::new()))?;
    cf.create_stream("/Workbook")?.write_all(&b)?;
    cf.flush()?;
    Ok(cf.into_inner().into_inner())
}

/// An OpenDocument package (ODF 1.3 Part 2) whose `office:body` holds `body`.
fn odf(kind: &str, body: &str) -> Result<Vec<u8>> {
    let mime = match kind {
        "text" => "application/vnd.oasis.opendocument.text",
        "spreadsheet" => "application/vnd.oasis.opendocument.spreadsheet",
        _ => "application/vnd.oasis.opendocument.presentation",
    };
    let content = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" office:version="1.3"><office:body><office:{kind}>{body}</office:{kind}></office:body></office:document-content>"#
    );
    let manifest = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3"><manifest:file-entry manifest:full-path="/" manifest:media-type="{mime}"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#
    );
    zip(&[
        ("mimetype".to_owned(), mime.as_bytes().to_vec()),
        ("content.xml".to_owned(), content.into_bytes()),
        ("META-INF/manifest.xml".to_owned(), manifest.into_bytes()),
    ])
}

/// A table of `rows` × `cols` repeats of one cell holding `inner`.
fn repeated_table(rows: u32, cols: u32, inner: &str) -> String {
    format!(
        r#"<table:table table:name="T"><table:table-column table:number-columns-repeated="{cols}"/><table:table-row table:number-rows-repeated="{rows}"><table:table-cell table:number-columns-repeated="{cols}" office:value-type="string">{inner}</table:table-cell></table:table-row></table:table>"#
    )
}

fn odf_cases(out: &mut Vec<Case>) -> Result<()> {
    out.push(case(
        "count-table-repeats.odt",
        App::Doc,
        Expect::Either,
        "a table cell repeated two billion times in both directions",
        odf("text", &repeated_table(HUGE, HUGE, "<text:p>x</text:p>"))?,
    ));
    let mut nested = "<text:p>x</text:p>".to_owned();
    for _ in 0..6 {
        nested = repeated_table(20, 20, &nested);
    }
    out.push(case(
        "count-table-nested-repeats.odt",
        App::Doc,
        Expect::Either,
        "tables in repeated cells of tables, six deep: 400^6 cells",
        odf("text", &nested)?,
    ));
    out.push(case(
        "count-spaces.odt",
        App::Doc,
        Expect::Either,
        "text:s elements that stand for forty million spaces",
        odf(
            "text",
            &format!(
                "<text:p>{}</text:p>",
                r#"a<text:s text:c="2000000000"/>"#.repeat(4000)
            ),
        )?,
    ));
    out.push(case(
        "count-cell-text-repeats.ods",
        App::Sheet,
        Expect::Either,
        "one long text repeated over a million cells",
        odf(
            "spreadsheet",
            &repeated_table(
                1000,
                1000,
                &format!("<text:p>{}</text:p>", noise(CELL_TEXT, 21)),
            ),
        )?,
    ));
    let sheets: String = (0..400)
        .map(|_| repeated_table(1000, 1000, "<text:p>x</text:p>"))
        .collect();
    out.push(case(
        "count-cells-on-many-sheets.ods",
        App::Sheet,
        Expect::Either,
        "400 sheets of a million repeated cells each",
        odf("spreadsheet", &sheets)?,
    ));
    let frame = |table: &str| {
        format!(
            r#"<draw:page draw:name="p"><draw:frame svg:x="1cm" svg:y="1cm" svg:width="20cm" svg:height="10cm">{table}</draw:frame></draw:page>"#
        )
    };
    out.push(case(
        "count-table-repeats.odp",
        App::Slide,
        Expect::Either,
        "a slide table of one long text repeated 65 536 times",
        odf(
            "presentation",
            &frame(&repeated_table(
                1000,
                1000,
                &format!("<text:p>{}</text:p>", noise(CELL_TEXT, 22)),
            )),
        )?,
    ));
    Ok(())
}

fn sheet_cases(out: &mut Vec<Case>) -> Result<()> {
    out.push(case(
        "count-shared-string.xlsx",
        App::Sheet,
        Expect::Either,
        "200 000 cells naming ten shared strings of 32 767 characters",
        shared_string_book(200)?,
    ));
    out.push(case(
        "count-shared-string.xls",
        App::Sheet,
        Expect::Either,
        "400 000 cells naming one shared string of 8 000 characters",
        shared_string_xls(400_000)?,
    ));
    let all = "A1:XFD1048576";
    let cols: String = (0..20_000)
        .map(|k| {
            format!(
                r#"<col min="1" max="{HUGE}" width="{}" customWidth="1"/>"#,
                5 + k % 40
            )
        })
        .collect();
    let mut p = xlsx_pkg("", "", "", "");
    p.put(
        "xl/worksheets/sheet1.xml",
        Some(super::CT_SHEET),
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="{}"><dimension ref="{all}"/><cols>{cols}</cols><sheetData/></worksheet>"#,
            super::S_NS
        ),
    );
    out.push(case(
        "count-columns.xlsx",
        App::Sheet,
        Expect::Open,
        "20 000 column definitions, each for every column",
        p.build()?,
    ));
    let row = r#"<row r="1"><c r="A1"><v>1</v></c><c r="B1"><v>2</v></c></row><row r="1048576"><c r="XFD1048576"><v>3</v></c></row>"#;
    let rules: String = (1..=300)
        .map(|k| format!(r#"<conditionalFormatting sqref="{all}"><cfRule type="colorScale" priority="{k}"><colorScale><cfvo type="min"/><cfvo type="percentile" val="50"/><cfvo type="max"/><color rgb="FFF8696B"/><color rgb="FFFFEB84"/><color rgb="FF63BE7B"/></colorScale></cfRule><cfRule type="duplicateValues" priority="{}"/></conditionalFormatting>"#, k + 300))
        .collect();
    out.push(case(
        "count-rules-over-the-sheet.xlsx",
        App::Sheet,
        Expect::Open,
        "600 conditional formats over every cell of the sheet",
        xlsx_pkg("", row, &rules, "").build()?,
    ));
    let checks: String = (0..2000)
        .map(|k| format!(r#"<dataValidation type="list" allowBlank="1" showInputMessage="1" sqref="{all}"><formula1>$A$1:$XFD${}</formula1></dataValidation>"#, 1_048_576 - k))
        .collect();
    let links: String = (0..2000)
        .map(|k| format!(r#"<hyperlink ref="{all}" location="Sheet1!A{}"/>"#, k + 1))
        .collect();
    out.push(case(
        "count-areas-over-the-sheet.xlsx",
        App::Sheet,
        Expect::Open,
        "2 000 validations and 2 000 links over every cell of the sheet",
        xlsx_pkg(
            "",
            row,
            &format!(r#"<dataValidations count="{HUGE}">{checks}</dataValidations><hyperlinks>{links}</hyperlinks>"#),
            "",
        )
        .build()?,
    ));
    let sparks: String = (1..=200)
        .map(|k| {
            format!(
                "<x14:sparkline><xm:f>Sheet1!{all}</xm:f><xm:sqref>C{k}</xm:sqref></x14:sparkline>"
            )
        })
        .collect();
    out.push(case(
        "count-sparkline-ranges.xlsx",
        App::Sheet,
        Expect::Open,
        "200 sparklines of every cell of the sheet",
        xlsx_pkg(
            "",
            row,
            &format!(
                r#"<extLst><ext uri="{{05C60535-1F16-4fd2-B633-F4F36F0B64E0}}" xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main"><x14:sparklineGroups xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><x14:sparklineGroup><x14:colorSeries rgb="FF376092"/><x14:sparklines>{sparks}</x14:sparklines></x14:sparklineGroup></x14:sparklineGroups></ext></extLst>"#
            ),
            "",
        )
        .build()?,
    ));
    out.push(case(
        "count-data-table.xlsx",
        App::Sheet,
        Expect::Either,
        "a what-if table over every cell of the sheet",
        xlsx_pkg(
            "",
            r#"<row r="1"><c r="A1"><f>B1*2</f><v>1</v></c><c r="B1"><v>1</v></c></row><row r="2"><c r="B2"><f t="dataTable" ref="B2:XFD1048576" dt2D="1" dtr="1" r1="B1" r2="C1"/><v>0</v></c></row>"#,
            "",
            "",
        )
        .build()?,
    ));
    out.push(case(
        "count-array-in-a-circle.xlsx",
        App::Sheet,
        Expect::Either,
        "an array formula over 100 000 rows that reads its own cells, and one over every cell",
        xlsx_pkg(
            "",
            r#"<row r="1"><c r="B1"><f t="array" ref="A1:XFD1048576">1+1</f><v>1</v></c><c r="D1"><f t="array" ref="D1:D100000">INDIRECT(ADDRESS(ROW()+1,COLUMN()))</f><v>1</v></c><c r="H1"><f>SUM(1:1048576)</f><v>1</v></c></row>"#,
            "",
            "",
        )
        .build()?,
    ));
    Ok(())
}

/// Every sample of this module.
pub(super) fn cases(out: &mut Vec<Case>) -> Result<()> {
    out.push(case(
        "count-spans.docx",
        App::Doc,
        Expect::Open,
        "grid spans, page columns and skipped columns of two billion",
        docx_pkg(
            "",
            &format!(
                r#"<w:tbl><w:tblPr/><w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid>{}</w:tbl>{}<w:p><w:pPr><w:sectPr><w:cols w:num="{HUGE}" w:space="0"/></w:sectPr></w:pPr></w:p>"#,
                format!(r#"<w:tr><w:trPr><w:gridBefore w:val="{HUGE}"/><w:gridAfter w:val="{HUGE}"/></w:trPr><w:tc><w:tcPr><w:gridSpan w:val="{HUGE}"/><w:vMerge/></w:tcPr>{0}</w:tc><w:tc><w:tcPr><w:gridSpan w:val="{HUGE}"/></w:tcPr>{0}</w:tc></w:tr>"#, wp("ô")).repeat(50),
                wp("cột")
            ),
        )
        .build()?,
    ));
    sheet_cases(out)?;
    odf_cases(out)?;
    for (group, short) in [
        ("barChart", "bar"),
        ("lineChart", "line"),
        ("pieChart", "pie"),
    ] {
        out.push(case(
            &format!("count-chart-points-{short}.pptx"),
            App::Slide,
            Expect::Open,
            "a chart of three points that declares two billion",
            chart_deck(chart(group, HUGE, &[0, 1, 2]))?,
        ));
    }
    out.push(case(
        "count-chart-points.xlsx",
        App::Sheet,
        Expect::Open,
        "a chart of three points that declares two billion",
        chart_book(chart("barChart", HUGE, &[0, 1, 2]))?,
    ));
    out.push(case(
        "count-chart-far-point.pptx",
        App::Slide,
        Expect::Open,
        "a chart whose second point is number 199 999 and third is 2^64 - 1",
        chart_deck(chart("barChart", 3, &[0, 199_999, u64::MAX]))?,
    ));
    for (group, short) in [("lineChart", "line"), ("pieChart", "pie")] {
        out.push(case(
            &format!("count-chart-far-point-{short}.pptx"),
            App::Slide,
            Expect::Open,
            "a chart whose second point is number 199 999",
            chart_deck(chart(group, 3, &[0, 199_999]))?,
        ));
    }
    Ok(())
}
