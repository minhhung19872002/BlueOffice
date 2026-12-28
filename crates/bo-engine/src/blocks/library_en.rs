//! The English edition of the building block library ([`super::library`]): the names,
//! descriptions and placeholder texts an English interface shows and inserts. The
//! snippets of Vietnamese administrative documents keep their text (the decree sets the
//! wording); only their names and descriptions are in English.
//!
//! The entries, their order and their keys (`builtin:3`) are the same in both editions.

use super::library::{library, CATEGORY_ADMIN};
use bo_edit::blocks::for_each_paragraph_mut;
use bo_model::glossary::DocPart;
use bo_model::{Block, Document, RunContent};
use std::sync::Arc;

/// English text of every Vietnamese text of the library.
#[rustfmt::skip]
const TEXTS: &[(&str, &str)] = &[
    // Categories.
    ("Văn bản hành chính", "Vietnamese administrative documents"),
    // Headers.
    ("Đầu trang – Trống", "Header – Blank"),
    ("Một ô giữ chỗ bên trái", "One placeholder on the left"),
    ("Đầu trang – Ba cột", "Header – Three Columns"),
    ("Ba ô giữ chỗ: trái, giữa, phải", "Three placeholders: left, center, right"),
    ("Đầu trang – Tên tài liệu", "Header – Document Title"),
    ("Tên tài liệu bên trái, đường kẻ bên dưới", "Document title on the left with a line below"),
    ("Đầu trang – Cơ quan và ngày", "Header – Organization and Date"),
    ("Tên cơ quan bên trái, ngày bên phải, đường kẻ bên dưới", "Organization on the left, date on the right, line below"),
    ("Đầu trang – Dải nền", "Header – Shaded Band"),
    ("Tên tài liệu trên dải nền nhạt, số trang bên phải", "Document title on a light band, page number on the right"),
    // Footers.
    ("Chân trang – Trống", "Footer – Blank"),
    ("Chân trang – Ba cột", "Footer – Three Columns"),
    ("Chân trang – Tên tài liệu và số trang", "Footer – Document Title and Page Number"),
    ("Tên tài liệu bên trái, \"Trang X / Y\" bên phải, đường kẻ bên trên", "Document title on the left, \"Page X / Y\" on the right, line above"),
    ("Chân trang – Lưu hành nội bộ", "Footer – Internal Use Only"),
    ("Dòng \"Tài liệu lưu hành nội bộ\" và số trang ở giữa", "\"For internal use only\" and the page number, centered"),
    ("Chân trang – Thông tin liên hệ", "Footer – Contact Details"),
    ("Tên, địa chỉ, điện thoại của cơ quan ở giữa, đường kẻ bên trên", "Organization, address and phone number, centered, line above"),
    // Page numbers.
    ("Số trang – Dưới giữa", "Page Number – Bottom Center"),
    ("Số trang ở giữa chân trang", "Page number centered in the footer"),
    ("Số trang – Dưới phải", "Page Number – Bottom Right"),
    ("Số trang bên phải chân trang", "Page number on the right of the footer"),
    ("Số trang – Trang X / Y", "Page Number – Page X / Y"),
    ("\"Trang X / Y\" ở giữa chân trang", "\"Page X / Y\" centered in the footer"),
    ("Số trang – Gạch hai bên", "Page Number – Between Dashes"),
    ("\"– X –\" ở giữa chân trang", "\"– X –\" centered in the footer"),
    ("Số trang – Trên giữa", "Page Number – Top Center"),
    ("Số trang ở giữa lề trên (thể thức văn bản hành chính)", "Page number centered in the top margin"),
    ("Số trang – Trên phải", "Page Number – Top Right"),
    ("\"Trang X / Y\" bên phải đầu trang", "\"Page X / Y\" on the right of the header"),
    ("Số trang – Dưới trái", "Page Number – Bottom Left"),
    ("Số trang bên trái chân trang", "Page number on the left of the footer"),
    ("Số trang – Trên trái", "Page Number – Top Left"),
    ("Số trang bên trái đầu trang", "Page number on the left of the header"),
    ("Số trang – Lề trái", "Page Number – Left Margin"),
    ("Số trang giữa chiều cao trang, ở lề trái", "Page number half way down the page, in the left margin"),
    ("Số trang – Lề phải", "Page Number – Right Margin"),
    ("Số trang giữa chiều cao trang, ở lề phải", "Page number half way down the page, in the right margin"),
    ("Số trang", "Page number"),
    // Cover pages.
    ("Bìa – Đường kẻ đậm", "Cover – Bold Rule"),
    ("Tiêu đề lớn canh trái trên một đường kẻ đậm", "Large left-aligned title above a bold rule"),
    ("Bìa – Khung giữa", "Cover – Centered Frame"),
    ("Tiêu đề trong khung ở giữa trang", "Title in a frame in the middle of the page"),
    ("Bìa – Tối giản", "Cover – Minimal"),
    ("Tiêu đề canh phải với đường kẻ mảnh", "Right-aligned title with a thin rule"),
    // Pull quotes.
    ("Trích dẫn – Khung viền", "Quote – Outlined Box"),
    ("Khung trích dẫn bên phải, viền mảnh", "Quote box on the right with a thin outline"),
    ("Trích dẫn – Nền nhạt", "Quote – Light Fill"),
    ("Khung trích dẫn bên trái, nền nhạt không viền", "Quote box on the left with a light fill and no outline"),
    ("Trích dẫn – Dải ngang", "Quote – Wide Band"),
    ("Khung trích dẫn rộng ở giữa, kẻ trên và dưới", "Wide centered quote box with lines above and below"),
    ("Khung trích dẫn", "Quote box"),
    // Tables.
    ("Lịch tháng", "Calendar"),
    ("Lịch một tháng, tuần bắt đầu từ thứ Hai, chủ nhật màu đỏ", "One month, weeks start on Monday, Sundays in red"),
    ("Bảng – Ma trận", "Table – Matrix"),
    ("Ma trận phân công: công việc theo hàng, người thực hiện theo cột", "Assignment matrix: tasks in rows, people in columns"),
    ("Bảng – Có tiêu đề phụ", "Table – With Subheadings"),
    ("Bảng kê có các nhóm (tiêu đề phụ tô nền) và cột số căn phải", "Itemized list with shaded group headings and right-aligned numbers"),
    ("Bảng – Số liệu theo quý", "Table – Quarterly Figures"),
    ("Danh sách chỉ tiêu với số liệu bốn quý, chỉ có đường kẻ ngang", "Indicators with four quarters of figures, horizontal lines only"),
    ("Bảng – Danh sách", "Table – List"),
    ("Bảng ba cột có hàng tiêu đề: STT, nội dung, ghi chú", "Three columns with a header row: number, item, notes"),
    ("Bảng – Lịch công tác", "Table – Work Schedule"),
    ("Bảng bốn cột: thời gian, nội dung, chủ trì, địa điểm", "Four columns: time, activity, lead, location"),
    // Administrative snippets (names and descriptions only).
    ("Nơi nhận", "Recipients (Nơi nhận)"),
    ("Khối \"Nơi nhận\" (ô 9b): cỡ 12 đậm nghiêng, danh sách cỡ 11", "\"Nơi nhận\" block (box 9b): 12 pt bold italic, list in 11 pt"),
    ("Chữ ký", "Signature Block (Chữ ký)"),
    ("Quyền hạn, chức vụ, chữ ký và họ tên người ký (ô 7a–7c)", "Authority, position, signature and name of the signer (boxes 7a–7c)"),
    ("Nơi nhận và chữ ký", "Recipients and Signature"),
    ("Nơi nhận bên trái, khối chữ ký bên phải", "Recipients on the left, signature block on the right"),
    ("Quốc hiệu", "National Title (Quốc hiệu)"),
    ("Tên cơ quan, số ký hiệu bên trái; Quốc hiệu, Tiêu ngữ, địa danh và ngày bên phải", "Issuing body and number on the left; national title, motto, place and date on the right"),
    ("Kính gửi", "Addressee (Kính gửi)"),
    ("Dòng \"Kính gửi:\" cỡ 14", "\"Kính gửi:\" line in 14 pt"),
    ("Căn cứ", "Legal Basis (Căn cứ)"),
    ("Đoạn căn cứ ban hành văn bản, chữ nghiêng", "Legal basis paragraph in italics"),
    // Placeholder texts.
    ("Trang ", "Page "),
    ("[Nhập nội dung]", "[Type here]"),
    ("[Tên tài liệu]", "[Document title]"),
    (" [Tên tài liệu]", " [Document title]"),
    ("[TÊN TÀI LIỆU]", "[DOCUMENT TITLE]"),
    ("[TÊN CƠ QUAN, TỔ CHỨC]", "[ORGANIZATION NAME]"),
    ("[Ngày … tháng … năm …]", "[Date]"),
    ("Tài liệu lưu hành nội bộ", "For internal use only"),
    ("[Địa chỉ] · Điện thoại: [số điện thoại] · Email: [địa chỉ thư]", "[Address] · Phone: [phone number] · Email: [email address]"),
    ("[Phụ đề hoặc mô tả ngắn]", "[Subtitle or short description]"),
    ("[Tác giả]", "[Author]"),
    ("[Địa danh], tháng … năm 20…", "[Place], [month and year]"),
    ("[Địa danh], năm 20…", "[Place], [year]"),
    ("BÁO CÁO", "REPORT"),
    ("  ·  [Đơn vị]  ·  [Ngày … tháng … năm …]", "  ·  [Department]  ·  [Date]"),
    ("[Trích một câu đáng chú ý trong tài liệu để thu hút người đọc.]", "[Quote a striking sentence from the document to draw the reader in.]"),
    ("— [Nguồn]", "— [Source]"),
    ("Tháng 7 năm 2026", "July 2026"),
    ("T2", "Mon"), ("T3", "Tue"), ("T4", "Wed"), ("T5", "Thu"), ("T6", "Fri"), ("T7", "Sat"), ("CN", "Sun"),
    ("Công việc", "Task"),
    ("Trưởng phòng", "Manager"),
    ("Chuyên viên", "Specialist"),
    ("Kế toán", "Accountant"),
    ("Văn thư", "Clerk"),
    ("Lập kế hoạch", "Prepare the plan"),
    ("Dự toán kinh phí", "Estimate the budget"),
    ("Phát hành văn bản", "Issue the document"),
    ("Lưu hồ sơ", "File the records"),
    ("Hạng mục", "Item"),
    ("Số lượng", "Quantity"),
    ("Đơn giá", "Unit price"),
    ("Thành tiền", "Amount"),
    ("A. Thiết bị", "A. Equipment"),
    ("Máy tính xách tay", "Laptop"),
    ("Máy in", "Printer"),
    ("B. Dịch vụ", "B. Services"),
    ("Lắp đặt, cài đặt", "Installation and setup"),
    ("Bảo trì 12 tháng", "12-month maintenance"),
    ("Chỉ tiêu", "Indicator"),
    ("Quý I", "Q1"), ("Quý II", "Q2"), ("Quý III", "Q3"), ("Quý IV", "Q4"),
    ("Hồ sơ tiếp nhận", "Cases received"),
    ("Hồ sơ giải quyết đúng hạn", "Cases resolved on time"),
    ("Tỷ lệ đúng hạn (%)", "On-time rate (%)"),
    ("STT", "No."),
    ("Nội dung", "Description"),
    ("Ghi chú", "Notes"),
    ("Thời gian", "Time"),
    ("Chủ trì", "Lead"),
    ("Địa điểm", "Location"),
    ("Thứ Hai", "Monday"),
    ("Thứ Ba", "Tuesday"),
    ("Thứ Tư", "Wednesday"),
    ("Thứ Năm", "Thursday"),
    ("Thứ Sáu", "Friday"),
];

/// English text of `s`: its entry of [`TEXTS`], or a sample number with the English
/// separators (`74.000.000` → `74,000,000`, `96,6` → `96.6`).
fn english(s: &str) -> Option<String> {
    if let Some((_, en)) = TEXTS.iter().find(|(vi, _)| *vi == s) {
        return Some((*en).to_owned());
    }
    let number = s.starts_with(|c: char| c.is_ascii_digit())
        && s.chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '.' | ','))
        && s.contains(['.', ',']);
    number.then(|| {
        s.chars()
            .map(|c| match c {
                '.' => ',',
                ',' => '.',
                c => c,
            })
            .collect()
    })
}

fn translate(s: &mut String) {
    if let Some(en) = english(s) {
        *s = en;
    }
}

fn translate_part(p: &mut DocPart) {
    let keeps_text = p.props.category == CATEGORY_ADMIN;
    translate(&mut p.props.name);
    translate(&mut p.props.description);
    translate(&mut p.props.category);
    if keeps_text {
        return;
    }
    translate_blocks(&mut p.blocks);
}

fn translate_blocks(blocks: &mut [Block]) {
    for_each_paragraph_mut(blocks, &mut |p| {
        for c in p.runs.iter_mut().flat_map(|r| r.content.iter_mut()) {
            match c {
                RunContent::Text(t) => translate(t),
                RunContent::Image(img) => translate(&mut img.description),
                _ => {}
            }
        }
    });
}

/// The library with English names, descriptions and placeholder texts.
#[must_use]
pub fn library_en() -> Document {
    let mut doc = library();
    if let Some(g) = doc.glossary.as_mut() {
        for p in &mut Arc::make_mut(g).parts {
            translate_part(p);
        }
    }
    doc
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn vietnamese(s: &str) -> bool {
        s.chars().any(|c| {
            "ăâđêôơưĂÂĐÊÔƠƯ".contains(c)
                || ('\u{1EA0}'..='\u{1EF9}').contains(&c)
                || "àáãèéìíĩòóõùúũýÀÁÃÈÉÌÍĨÒÓÕÙÚŨÝ".contains(c)
        })
    }

    fn parts(d: &Document) -> Vec<DocPart> {
        d.glossary.as_ref().unwrap().parts.clone()
    }

    #[test]
    fn english_edition_has_no_vietnamese_text_outside_the_decree_snippets() {
        let (vi, en) = (parts(&library()), parts(&library_en()));
        assert_eq!(vi.len(), en.len());
        let names: BTreeSet<_> = en.iter().map(|p| p.props.name.clone()).collect();
        assert_eq!(names.len(), en.len());
        for (v, e) in vi.iter().zip(&en) {
            assert_eq!(v.props.guid, e.props.guid);
            assert_eq!(v.props.gallery, e.props.gallery);
            assert!(!e.props.name.contains(','), "{}", e.props.name);
            if v.props.category == CATEGORY_ADMIN {
                assert_eq!(v.blocks, e.blocks);
                assert_ne!(v.props.name, e.props.name);
                assert_ne!(v.props.description, e.props.description);
                continue;
            }
            let text = format!("{:?} {:?}", e.props, e.blocks);
            assert!(!vietnamese(&text), "{}: {text}", v.props.name);
        }
    }

    #[test]
    fn sample_numbers_use_english_separators() {
        assert_eq!(english("74.000.000").as_deref(), Some("74,000,000"));
        assert_eq!(english("96,6").as_deref(), Some("96.6"));
        assert_eq!(english("12"), None);
        assert_eq!(english("x"), None);
    }

    #[test]
    fn every_translation_is_used() {
        let all = format!("{:?}", library());
        for (vi, _) in TEXTS {
            assert!(all.contains(&format!("{vi:?}")), "unused: {vi}");
        }
    }
}
