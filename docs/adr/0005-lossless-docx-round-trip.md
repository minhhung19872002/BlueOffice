# ADR-0005: Chiến lược round-trip lossless cho `.docx`

- Trạng thái: Chấp nhận · Ngày: 2026-11-07

## Bối cảnh
Prompt §5.1 yêu cầu phần tử/thuộc tính XML chưa hiểu phải giữ nguyên và ghi lại đúng chỗ; tiêu chí Phase 2 là
≥ 95 % corpus round-trip không mất dữ liệu. Mô hình hoá toàn bộ WordprocessingML (ECMA-376 Part 1 §17) là không khả thi
trong một phase, và việc *sinh lại* XML từ mô hình luôn có rủi ro làm rơi markup lạ (`w14:*`, `mc:AlternateContent`, rsid…).

## Quyết định
1. Reader lưu **XML gốc** (`Raw { xml, fingerprint }`) của từng block (`w:p`, `w:tbl`), của `w:sectPr`, của style
   và của ảnh (`w:drawing`), kèm fingerprint (FNV-1a) của phần đã mô hình hoá tại thời điểm đọc.
2. Writer xuất XML gốc **nguyên văn** khi fingerprint hiện tại trùng; chỉ block bị sửa mới được sinh lại.
   Khi sinh lại, con không hiểu của `pPr`/`rPr`/`tblPr`/`tcPr`/`trPr` (`unknown: Vec<Raw>`) được ghi lại theo đúng thứ
   tự schema; markup cấp đoạn (bookmark, comment range, permission, `proofErr`) là `RunContent::Markup` và được giữ.
3. Block không hiểu (`w:sdt`, `w:customXml`, …) là `Block::Opaque`. Part không thuộc tập sửa đổi được bo-opc chép
   nguyên byte; ảnh mới thêm → part `/word/media/*` + relationship + content type.
4. Tài liệu mới (không có package nguồn) được sinh đầy đủ: styles, numbering, settings, header/footer, footnotes/endnotes.

## Kiểm chứng
`crates/bo-docx/tests/corpus.rs` trên `tests/corpus/doc` (34 file): (a) mở → lưu: mọi part giống hệt sau chuẩn hoá XML;
(b) bỏ hết XML gốc → sinh lại toàn bộ → đọc lại: mô hình không đổi; (c) sửa 1 đoạn: mọi part khác giữ nguyên.

## Hệ quả
- Bộ nhớ tăng (giữ thêm XML nguồn của mỗi block) — chấp nhận được; có thể chuyển sang lưu offset vào bytes nguồn sau.
- Sửa một đoạn chứa markup lạ ở *bên trong run* (vd `mc:AlternateContent`) vẫn giữ markup đó dưới dạng `RunContent::Opaque`.
- Footnote/endnote, header/footer của tài liệu có nguồn chưa sửa được trong Phase 2 nên part của chúng luôn được giữ nguyên.
- Thân văn bản, ô, text box, chú thích, bình luận kết thúc bằng bảng được thêm một đoạn trống khi mở (đo black-box; đầu/chân trang
  thì không). Đoạn đó có XML gốc rỗng: tệp chưa sửa ghi lại như cũ, tệp đã sửa mới có `w:p` (`story_end.rs`).
- Bổ sung 2026-12-28: nội dung đã cắt, xoá hay thay (ảnh, biểu đồ kèm sổ dữ liệu, SmartArt, đối tượng nhúng, ink, đầu/chân trang)
  không được nằm lại trong tệp đã lưu. Khi lưu, quan hệ mà markup *từng* gọi tên và nay không gọi nữa bị bỏ, rồi bỏ mọi part không
  còn đường dẫn tới (`bo_opc::links`). Part không ai dùng hoặc không hiểu ngay từ lúc mở thì giữ nguyên. Hoàn tác không bị ảnh
  hưởng: package nguồn và media vẫn ở trong bộ nhớ của phiên.
  Quy tắc áp dụng cho cả `.pptx` và `.xlsx` (`as_read` của mô hình ghi những gì đã thừa lúc mở; `.xlsx` thêm cache pivot/slicer và ảnh
  trong ô); ảnh xem trước (`docProps/thumbnail`) và danh sách tiêu đề trong `docProps/app.xml` bị bỏ khi nội dung chúng cho thấy đã đổi.
  Liên kết tới sổ khác (`externalLinks`, có đường dẫn và giá trị đệm) bị bỏ khi công thức, tên hay biểu đồ cuối cùng dùng nó bị xoá,
  các liên kết sau đánh số lại; giá trị đệm không còn ai đọc cũng bị bỏ; kết nối dữ liệu bị bỏ cùng query table dùng nó (đo Excel black-box); truy vấn độc lập thì giữ.
  Phần đã thừa từ lúc mở được liệt kê ở Kiểm tra sự cố (`unusedParts`) và chỉ bị bỏ khi người dùng chọn xoá ở đó.

## Phương án đã loại
- DOM XML đầy đủ (giữ cây XML làm mô hình): mỗi thao tác chỉnh sửa phải đồng bộ hai biểu diễn, phức tạp và chậm.
- Chỉ mô hình hoá rồi sinh lại toàn bộ: không đạt yêu cầu lossless với extension không biết trước.
