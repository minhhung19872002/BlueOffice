"""Generates tests/corpus/external/doc: .docx files written by python-docx (MIT), an
independent WordprocessingML writer, so the import, layout and round-trip of BlueDoc are
checked on files BlueOffice did not produce itself.

python-docx is a development tool only (not shipped). All text is invented.

Usage: python scripts/gen-external-docx-corpus.py [out_dir]
Then:  node scripts/fidelity-report.mjs --corpus tests/corpus/external \
         --report docs/parity/docx-external-fidelity.md
"""

import io
import sys
from pathlib import Path

from docx import Document
from docx.enum.section import WD_ORIENT, WD_SECTION
from docx.enum.table import WD_TABLE_ALIGNMENT
from docx.enum.text import WD_ALIGN_PARAGRAPH, WD_BREAK, WD_COLOR_INDEX, WD_LINE_SPACING
from docx.enum.text import WD_TAB_ALIGNMENT, WD_TAB_LEADER, WD_UNDERLINE
from docx.oxml import OxmlElement
from docx.oxml.ns import qn
from docx.shared import Cm, Inches, Pt, RGBColor

OUT = Path(sys.argv[1] if len(sys.argv) > 1 else "tests/corpus/external/doc")

LOREM_VI = (
    "Báo cáo này tổng hợp kết quả thực hiện nhiệm vụ trong quý, nêu những việc đã làm được, "
    "những tồn tại và đề xuất hướng xử lý cho giai đoạn tiếp theo."
)
LOREM_EN = (
    "This report summarises the quarter's results, lists what was achieved, the open issues "
    "and the proposed next steps for the coming period."
)


def save(doc: Document, name: str) -> None:
    # Fixed core properties so the files do not change between runs.
    p = doc.core_properties
    p.author = "BlueOffice corpus"
    p.last_modified_by = "BlueOffice corpus"
    p.title = name
    p.revision = 1
    from datetime import datetime

    p.created = datetime(2026, 1, 1)
    p.modified = datetime(2026, 1, 1)
    buf = io.BytesIO()
    doc.save(buf)
    path = OUT / name
    path.write_bytes(fixed_zip(buf.getvalue()))
    print(path)


def fixed_zip(data: bytes) -> bytes:
    """The same package with a fixed timestamp on every entry (reproducible files)."""
    import zipfile

    out = io.BytesIO()
    with zipfile.ZipFile(io.BytesIO(data)) as src, zipfile.ZipFile(
        out, "w", zipfile.ZIP_DEFLATED
    ) as dst:
        for info in src.infolist():
            entry = zipfile.ZipInfo(info.filename, date_time=(2026, 1, 1, 0, 0, 0))
            entry.compress_type = zipfile.ZIP_DEFLATED
            body = src.read(info.filename)
            if info.filename == "word/comments.xml":
                # Comment dates (§17.13.4.2 w:date) are the time of the run.
                import re

                body = re.sub(rb'w:date="[^"]*"', b'w:date="2026-01-01T00:00:00Z"', body)
            dst.writestr(entry, body)
    return out.getvalue()


def png(width: int, height: int, color: tuple[int, int, int]) -> io.BytesIO:
    from PIL import Image, ImageDraw

    img = Image.new("RGB", (width, height), color)
    d = ImageDraw.Draw(img)
    d.rectangle([8, 8, width - 9, height - 9], outline=(255, 255, 255), width=4)
    d.line([0, 0, width, height], fill=(255, 255, 255), width=3)
    buf = io.BytesIO()
    img.save(buf, "PNG")
    buf.seek(0)
    return buf


def styles_headings() -> None:
    doc = Document()
    doc.add_heading("Báo cáo quý", 0)
    for level in range(1, 4):
        doc.add_heading(f"Đề mục cấp {level}", level)
        doc.add_paragraph(LOREM_VI)
    doc.add_paragraph("Trích dẫn nổi bật của báo cáo.", style="Intense Quote")
    doc.add_paragraph("Một đoạn kiểu Quote.", style="Quote")
    doc.add_paragraph("Phụ đề", style="Subtitle")
    save(doc, "ext-styles-01-headings.docx")


def run_formatting() -> None:
    doc = Document()
    p = doc.add_paragraph()
    p.add_run("Đậm ").bold = True
    p.add_run("nghiêng ").italic = True
    r = p.add_run("gạch chân đôi ")
    r.underline = WD_UNDERLINE.DOUBLE
    r = p.add_run("gạch ngang ")
    r.font.strike = True
    r = p.add_run("màu đỏ ")
    r.font.color.rgb = RGBColor(0xC0, 0x00, 0x00)
    r = p.add_run("tô sáng ")
    r.font.highlight_color = WD_COLOR_INDEX.YELLOW
    r = p.add_run("chữ hoa nhỏ ")
    r.font.small_caps = True
    r = p.add_run("H")
    r = p.add_run("2")
    r.font.subscript = True
    r = p.add_run("O x")
    r = p.add_run("2")
    r.font.superscript = True
    p = doc.add_paragraph()
    for name, size in [("Times New Roman", 14), ("Arial", 11), ("Courier New", 10), ("Calibri", 18)]:
        r = p.add_run(f"{name} {size} pt. ")
        r.font.name = name
        r.font.size = Pt(size)
    save(doc, "ext-text-01-runs.docx")


def paragraph_formatting() -> None:
    doc = Document()
    for align in [WD_ALIGN_PARAGRAPH.LEFT, WD_ALIGN_PARAGRAPH.CENTER, WD_ALIGN_PARAGRAPH.RIGHT,
                  WD_ALIGN_PARAGRAPH.JUSTIFY]:
        p = doc.add_paragraph(LOREM_VI)
        p.alignment = align
    p = doc.add_paragraph(LOREM_EN)
    f = p.paragraph_format
    f.left_indent = Cm(2)
    f.right_indent = Cm(1)
    f.first_line_indent = Cm(1.27)
    f.space_before = Pt(12)
    f.space_after = Pt(6)
    f.line_spacing_rule = WD_LINE_SPACING.ONE_POINT_FIVE
    p = doc.add_paragraph(LOREM_EN)
    p.paragraph_format.first_line_indent = Cm(-1)
    p.paragraph_format.left_indent = Cm(1)
    p.paragraph_format.line_spacing = Pt(20)
    p.paragraph_format.keep_with_next = True
    p = doc.add_paragraph("Mục\tTrang")
    p.paragraph_format.tab_stops.add_tab_stop(Cm(15), WD_TAB_ALIGNMENT.RIGHT, WD_TAB_LEADER.DOTS)
    p = doc.add_paragraph("Số tiền\t1.250.000,50")
    p.paragraph_format.tab_stops.add_tab_stop(Cm(12), WD_TAB_ALIGNMENT.DECIMAL)
    save(doc, "ext-para-01-formatting.docx")


def lists() -> None:
    doc = Document()
    doc.add_paragraph("Danh sách gạch đầu dòng:")
    for item in ["Chuẩn bị hồ sơ", "Gửi thư mời", "Tổ chức họp"]:
        doc.add_paragraph(item, style="List Bullet")
    doc.add_paragraph("Cấp hai", style="List Bullet 2")
    doc.add_paragraph("Danh sách đánh số:")
    for item in ["Bước một", "Bước hai", "Bước ba"]:
        doc.add_paragraph(item, style="List Number")
    doc.add_paragraph("Bước con", style="List Number 2")
    save(doc, "ext-lists-01-bullets-numbers.docx")


def tables() -> None:
    doc = Document()
    t = doc.add_table(rows=4, cols=4)
    t.style = "Table Grid"
    t.alignment = WD_TABLE_ALIGNMENT.CENTER
    for c, h in enumerate(["STT", "Hạng mục", "Số lượng", "Thành tiền"]):
        cell = t.cell(0, c)
        cell.text = h
        cell.paragraphs[0].runs[0].bold = True
    for r in range(1, 4):
        for c, v in enumerate([str(r), f"Hạng mục {r}", str(r * 3), f"{r * 1500:,}".replace(",", ".")]):
            t.cell(r, c).text = v
    # Merged cells: a row span and a column span.
    t2 = doc.add_table(rows=3, cols=3)
    t2.style = "Light Grid Accent 1"
    t2.cell(0, 0).merge(t2.cell(0, 2)).text = "Tiêu đề gộp ba cột"
    t2.cell(1, 0).merge(t2.cell(2, 0)).text = "Gộp hai hàng"
    t2.cell(1, 1).text = "a"
    t2.cell(1, 2).text = "b"
    t2.cell(2, 1).text = "c"
    t2.cell(2, 2).text = "d"
    # Column widths and a nested table.
    t3 = doc.add_table(rows=1, cols=2)
    t3.style = "Table Grid"
    t3.autofit = False
    t3.columns[0].width = Cm(4)
    t3.columns[1].width = Cm(11)
    t3.cell(0, 0).width = Cm(4)
    t3.cell(0, 1).width = Cm(11)
    t3.cell(0, 0).text = "Ngoài"
    inner = t3.cell(0, 1).add_table(rows=2, cols=2)
    inner.style = "Table Grid"
    inner.cell(0, 0).text = "Trong"
    save(doc, "ext-tables-01-merge-nested.docx")


def images() -> None:
    doc = Document()
    doc.add_paragraph("Ảnh nội dòng:")
    doc.add_picture(png(400, 240, (43, 87, 154)), width=Cm(8))
    p = doc.add_paragraph("Hai ảnh trong một đoạn: ")
    p.add_run().add_picture(png(120, 120, (192, 0, 0)), width=Cm(2))
    p.add_run(" và ")
    p.add_run().add_picture(png(120, 120, (0, 128, 0)), width=Cm(2))
    doc.add_picture(png(1600, 400, (90, 90, 90)), width=Cm(16))
    doc.paragraphs[-1].alignment = WD_ALIGN_PARAGRAPH.CENTER
    save(doc, "ext-images-01-inline.docx")


def sections() -> None:
    doc = Document()
    s = doc.sections[0]
    s.page_width, s.page_height = Cm(21), Cm(29.7)
    s.left_margin = Cm(3)
    s.right_margin = Cm(2)
    s.top_margin = Cm(2)
    s.bottom_margin = Cm(2)
    s.header.paragraphs[0].text = "Đầu trang phần một"
    s.footer.paragraphs[0].text = "Chân trang phần một"
    doc.add_heading("Phần dọc", 1)
    for _ in range(3):
        doc.add_paragraph(LOREM_VI)
    s2 = doc.add_section(WD_SECTION.NEW_PAGE)
    s2.orientation = WD_ORIENT.LANDSCAPE
    s2.page_width, s2.page_height = Cm(29.7), Cm(21)
    s2.header.is_linked_to_previous = False
    s2.header.paragraphs[0].text = "Đầu trang phần ngang"
    s2.different_first_page_header_footer = True
    s2.first_page_header.paragraphs[0].text = "Đầu trang đầu tiên"
    doc.add_heading("Phần ngang", 1)
    doc.add_paragraph(LOREM_EN)
    s3 = doc.add_section(WD_SECTION.CONTINUOUS)
    s3.orientation = WD_ORIENT.LANDSCAPE
    s3.page_width, s3.page_height = Cm(29.7), Cm(21)
    doc.add_paragraph("Phần liền mạch.")
    save(doc, "ext-sections-01-orientation-headers.docx")


def breaks_long() -> None:
    doc = Document()
    for i in range(1, 41):
        doc.add_paragraph(f"Đoạn {i}. {LOREM_VI}")
        if i % 13 == 0:
            doc.add_paragraph().add_run().add_break(WD_BREAK.PAGE)
    p = doc.add_paragraph("Dòng một")
    p.add_run().add_break(WD_BREAK.LINE)
    p.add_run("Dòng hai sau ngắt dòng")
    save(doc, "ext-breaks-01-long-document.docx")


def hyperlink(paragraph, url: str, text: str) -> None:
    # python-docx has no hyperlink API: ECMA-376 Part 1, §17.16.22 hyperlink with r:id.
    part = paragraph.part
    r_id = part.relate_to(
        url,
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink",
        is_external=True,
    )
    link = OxmlElement("w:hyperlink")
    link.set(qn("r:id"), r_id)
    run = OxmlElement("w:r")
    rpr = OxmlElement("w:rPr")
    style = OxmlElement("w:rStyle")
    style.set(qn("w:val"), "Hyperlink")
    rpr.append(style)
    run.append(rpr)
    t = OxmlElement("w:t")
    t.text = text
    run.append(t)
    link.append(run)
    paragraph._p.append(link)


def links_comments() -> None:
    doc = Document()
    p = doc.add_paragraph("Xem trang ")
    hyperlink(p, "https://example.com/bao-cao", "báo cáo trực tuyến")
    p.add_run(" để biết thêm.")
    p = doc.add_paragraph("Đoạn có ghi chú của người duyệt.")
    if hasattr(doc, "add_comment"):
        doc.add_comment(p.runs, text="Cần kiểm tra số liệu.", author="Người duyệt", initials="ND")
    save(doc, "ext-links-01-hyperlink-comment.docx")


def mixed_report() -> None:
    doc = Document()
    doc.add_heading("Biên bản họp", 0)
    t = doc.add_table(rows=2, cols=2)
    t.cell(0, 0).text = "Thời gian"
    t.cell(0, 1).text = "08:00, 15/12/2026"
    t.cell(1, 0).text = "Địa điểm"
    t.cell(1, 1).text = "Phòng họp số 2"
    doc.add_heading("Nội dung", 1)
    for item in ["Báo cáo tiến độ", "Thảo luận", "Kết luận"]:
        doc.add_paragraph(item, style="List Number")
    doc.add_paragraph(LOREM_VI)
    doc.add_picture(png(300, 150, (255, 192, 0)), width=Cm(6))
    p = doc.add_paragraph("Người lập biên bản")
    p.alignment = WD_ALIGN_PARAGRAPH.RIGHT
    save(doc, "ext-mixed-01-minutes.docx")


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    styles_headings()
    run_formatting()
    paragraph_formatting()
    lists()
    tables()
    images()
    sections()
    breaks_long()
    links_comments()
    mixed_report()


if __name__ == "__main__":
    main()
