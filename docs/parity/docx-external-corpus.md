# Corpus .docx từ bộ ghi độc lập (python-docx)

Mục đích: kiểm BlueDoc trên tệp **không do BlueOffice tạo**. Corpus chính (`tests/corpus/doc`, 204 tệp) do
`bo-cli corpus` sinh, nên chỉ kiểm được những gì chính mình viết ra. Ở đây tệp do python-docx (MIT, chỉ dùng
làm công cụ sinh tệp thử, không đóng gói vào sản phẩm) ghi: mẫu mặc định của nó mang theo `styles.xml`,
`numbering.xml`, chủ đề và cách đánh số giống tài liệu tạo từ trình soạn thảo phổ biến.

- Sinh lại: `python scripts/gen-external-docx-corpus.py` → `tests/corpus/external/doc` (10 tệp, nội dung
  giả định, thời gian cố định nên sinh lại ra đúng từng byte).
- Round-trip + OpenXmlValidator: `node scripts/fidelity-report.mjs --corpus tests/corpus/external
  --history out/ext-history.csv --report out/docx-external-fidelity.md` (dùng tệp lịch sử riêng để không
  lẫn vào xu hướng của `docs/fidelity-report.md`).
- Dựng trang: `bo-cli render <tệp> --out out/ext-render/<tên>-%d.png`.
- Thư mục này **không** nằm trong `tests/corpus/doc` nên test Rust `corpus` (ngưỡng lossless) không quét.

## Kết quả 2026-12-15 (bo-cli debug 2026-12-14)

| Tệp | Nội dung | Round-trip + hợp lệ | Dựng trang |
|---|---|---|---|
| ext-styles-01-headings | Title, Heading 1–3, Quote, Intense Quote, Subtitle | Đạt | Đúng |
| ext-text-01-runs | đậm, nghiêng, gạch chân đôi, gạch ngang, màu, tô sáng, chữ hoa nhỏ, chỉ số, 4 phông | Đạt | Đúng |
| ext-para-01-formatting | 4 kiểu căn lề, thụt lề, thụt treo, giãn dòng 1,5 / chính xác, tab phải có dấu chấm, tab thập phân | Đạt | Đúng (tab thập phân căn ở dấu `.` đầu tiên) |
| ext-lists-01-bullets-numbers | List Bullet 1–2, List Number 1–2 | Đạt | **Sai: dấu đầu dòng hiện ô vuông** (xem dưới) |
| ext-tables-01-merge-nested | Table Grid, căn giữa bảng, gộp 3 cột / 2 hàng, độ rộng cột, bảng lồng | Đạt | Đúng |
| ext-images-01-inline | ảnh nội dòng, hai ảnh trong một đoạn, ảnh rộng hơn cột | Đạt | Đúng |
| ext-sections-01-orientation-headers | 3 section: dọc, ngang trang mới, ngang liền mạch; đầu/chân trang, trang đầu khác | Đạt | Đúng (2 trang) |
| ext-breaks-01-long-document | 40 đoạn, 3 ngắt trang, ngắt dòng | Đạt | Đúng (4 trang) |
| ext-links-01-hyperlink-comment | siêu liên kết ngoài, ghi chú | Đạt | Đúng |
| ext-mixed-01-minutes | biên bản: bảng, danh sách số, ảnh, căn phải | Đạt | Đúng |

Tổng: 10/10 round-trip hợp lệ; 9/10 dựng trang đúng.

## Phát hiện

1. **Dấu đầu dòng phông Symbol hiện ô vuông.** Danh sách gạch đầu dòng mặc định ghi `w:lvlText` = U+F0B7
   với `w:rFonts w:ascii="Symbol"` (ký tự vùng riêng của phông ký hiệu, ECMA-376 Part 1 §17.3.2.26 `w:sym`
   / §17.9.11 `lvlText`). BlueDoc không có phông Symbol và không ánh xạ U+F020–U+F0FF của Symbol (và
   Wingdings) sang ký tự Unicode tương ứng (U+F0B7 → U+2022 •), nên hiện ô thiếu chữ. Mọi tài liệu dùng dấu
   đầu dòng mặc định của trình soạn thảo phổ biến đều bị. Cần sửa trong `bo-text` / `bo-layout` (bảng ánh xạ
   Symbol → Unicode khi phông không có) — việc Rust, làm khi chủ dự án cho chạy lại phần engine.
