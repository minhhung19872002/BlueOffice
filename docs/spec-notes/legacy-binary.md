# Định dạng nhị phân cũ (.doc / .xls / .xlsb / .ppt / VBA) — ghi chú đọc spec

Nguồn: Microsoft Open Specifications [MS-CFB], [MS-DOC], [MS-XLS], [MS-XLSB], [MS-PPT], [MS-OVBA], [MS-OFFMACRO2].
Ghi chú chỉ diễn giải và dẫn số mục, không chép nội dung spec. Crate: `crates/bo-binary` (chỉ đọc, kiểm biên; đầu vào hỏng
trả lỗi chứ không panic — `src/bytes.rs`).

## 1. Phạm vi đã cài

- **[MS-CFB] Compound File**: không tự cài — dùng crate `cfb` 0.14 (`crates/bo-binary/Cargo.toml`); chỉ tự kiểm chữ ký
  header §2.2 (`src/lib.rs`, `crates/bo-engine/src/lib.rs`).
- **[MS-DOC]** — `src/doc.rs`: FIB (FibBase §2.5.2, FibRgLw97 §2.5.5, cấu trúc §2.5.1) → table stream → CLX/piece table
  (§2.9.38 Clx, §2.9.177 PlcPcd, §2.9.178 Pcd) → CHPX/PAPX qua bin table và FKP (§2.9.31, §2.9.33, §2.9.166, §2.9.167,
  §2.9.175) → stylesheet STSH §2.9.271 (STD §2.9.260) → bảng font SttbfFfn §2.9.272 (FFN §2.9.88) → section PlcfSed §2.9.255
  / Sepx §2.9.252. Thuộc tính: Sprm §2.2.5.1, CHP §2.6.1 (toggle), SEP §2.6.4; danh sách LSTF/LVL/LVLF/LFO (§2.9.147,
  §2.9.150, §2.9.151, §2.9.131, PlfLst/PlfLfo §2.9.191/.192), MSONFC §2.9.158; màu Ico §2.9.119 / COLORREF §2.9.43.
  Sau khi đọc, chạy chuyển mã TCVN3/VNI → Unicode (`bo_encoding::convert_document`, tắt được — test
  `legacy_conversion_can_be_disabled`).
- **[MS-XLS] BIFF8** — `src/xls.rs`: substream globals §2.1.7.20.3 (BoundSheet8 §2.4.28, SST §2.4.265 + CONTINUE,
  Format §2.4.126, XF §2.4.353, Date1904 §2.4.77, SupBook/ExternSheet/ExternName §2.4.271/.106/.105, Lbl §2.4.150) và
  substream sheet §2.1.7.20.5 (Number, RK, MulRk, Label, LabelSst, RString, BoolErr, Formula §2.4.127, ShrFmla §2.4.260,
  String §2.4.268). Chuỗi XLUnicodeString §2.5.294, ShortXLUnicodeString §2.5.240.
- **Công thức** — `src/xls_formula.rs`, `src/ftab.rs`: Rgce §2.5.198 (BIFF8) và biến thể BIFF12 [MS-XLSB] §2.5.97 dùng chung
  token, khác độ rộng hàng/cột và mã hoá chuỗi (`Dialect`); bảng hàm Ftab [MS-XLS] §2.5.198.17 nối thêm phần mở rộng
  [MS-XLSB] §2.5.97.10. Kết quả là chuỗi công thức kiểu A1.
- **[MS-XLSB]** — `src/xlsb.rs`: gói OPC chứa luồng record BIFF12 (§2.1.4; header record §2.3): workbook (BrtBundleSh
  §2.4.302, BrtWbProp §2.4.304, BrtExternSheet, BrtName), shared strings, styles (BrtFmt, BrtXF), worksheet (BrtRowHdr,
  BrtCell*, BrtFmla*).
- **[MS-PPT]** — `src/ppt.rs`: `Current User` (CurrentUserAtom §2.3.2) → chuỗi UserEditAtom §2.3.3 qua `offsetLastEdit`
  → gộp PersistDirectoryAtom (§2.3.4, entry §2.3.5) → DocumentContainer §2.4.1 (DocumentAtom §2.4.2, khổ slide) →
  SlideListWithTextContainer §2.4.14.3 → SlideContainer §2.5.1 / NotesContainer §2.5.6; chữ lấy từ cặp TextHeaderAtom +
  TextCharsAtom/TextBytesAtom (TextTypeEnum §2.13.33).
- **[MS-OVBA] VBA** — `src/vba.rs`: phát hiện macro (part `vbaProject.bin`; storage `Macros`/`_VBA_PROJECT_CUR`; sheet
  macro XLM; `VBAInfoContainer` của PowerPoint), giải nén CompressedContainer §2.4.1 (chunk header §2.4.1.1.5, CopyToken
  §2.4.1.3.19.1), đọc danh sách module từ luồng `VBA/dir` §2.3.4.2. Test `decompress_spec_example` dùng ví dụ của §3.2.3.
  **Không biên dịch, không thực thi** (doc comment của `vba.rs` và `read_vba_project`).
- **Đường chuyển đổi** (đọc → OOXML/ODF; không ghi lại định dạng nhị phân):
  - `.doc` → `bo_model::Document`: mở trực tiếp trong BlueDoc (`bo-engine/src/lib.rs`), `bo-cli convert` sang
    docx/odt/txt/pdf; khi lưu docx, `vba::carry_over` chép project VBA và đổi content type sang bản macro-enabled (đuôi
    `.docm`) — `crates/bo-cli/src/convert.rs` `document_to_docx`, `bo-cli/src/main.rs`.
  - `.xls`/`.xlsb` → BlueSheet (`bo-engine/src/sheet.rs` `from_legacy`), `bo-cli convert` sang xlsx/csv/ods/pdf.
  - `.ppt` → mô hình chữ ODF (`deck_to_presentation`), chỉ `bo-cli convert --to odp`.
  - **Macro khi mở trong ứng dụng** (BlueDoc / BlueSheet / BlueSlide): tệp cũ có dự án VBA được lưu mặc định thành
    `.docm` / `.xlsm` / `.pptm`. `vba::legacy_project_bin` dựng `vbaProject.bin` từ storage dự án ([MS-OVBA]: storage
    `Macros` của .doc, `_VBA_PROJECT_CUR` của .xls, storage trong bản ghi `ExternalOleObjectStg` của .ppt có cấu trúc như
    gốc của `vbaProject.bin` — chép nguyên các stream/storage sang compound file mới); luồng chữ ký
    `DigitalSignature*` bị bỏ (không còn hợp lệ, `DocInfo.vbaSignatureDropped` → cảnh báo trên thanh macro).
    `vba::attach_project` thêm part, quan hệ `vbaProject` ([MS-OFFMACRO2]) và content type. Chọn `.docx`/`.xlsx` thì bỏ
    macro (hộp thoại Lưu thành cảnh báo trước).

## 2. Điểm mơ hồ & cách đã chọn

- **Grpprl có kích thước biến thiên** (`doc.rs`): sprmTDefTable dùng cb 2 byte; sprmPChgTabs với cb 255 (bố cục phức tạp)
  thì bỏ phần còn lại của grpprl thay vì đoán.
- **Nhãn danh sách** (`doc.rs` `next_label`): bộ đếm theo (lsid, cấp), cấp sâu hơn được đặt lại; LSTF.fSimpleList = một cấp;
  bullet font Symbol vùng private-use (vd U+F0B7) đổi sang ký tự Unicode tương ứng.
- **Font**: dùng sprmCRgFtc0 (font ASCII), không dùng fallback font Bi.
- **SST qua CONTINUE** (`xls.rs`): mỗi lần chuỗi ký tự tràn sang record CONTINUE thì đọc lại cờ `fHighByte` mới.
- **Sheet hỏng / chart nhúng**: substream sheet hỏng cho ra sheet rỗng thay vì làm hỏng cả workbook; substream chart nhúng
  chỉ theo dõi độ lồng BOF/EOF rồi bỏ qua; chart sheet và macro sheet bị bỏ qua (`sheet.rs`, `xlsb.rs`).
- **PPT thiếu persist directory** (`ppt.rs`): nếu không tìm được DocumentContainer qua persist directory thì quét record
  cấp cao nhất; test `fallback_without_current_user` cho thấy vẫn đọc được chữ của slide list. Hộp `OutlineTextRefAtom`
  bị bỏ để không lặp chữ của slide list.
- **Giới hạn chống bom**: số ô tối đa, số shared string, độ lồng substream (`xls.rs`, `xlsb.rs`), số ký tự thân `.doc`,
  độ sâu kế thừa style (`doc.rs`), cỡ giải nén tối đa 64 MiB mỗi luồng VBA (`vba.rs`).

## 3. Quan sát black-box

Phần lớn mẫu trong test được dựng bằng code (`sample_doc`, `sample_xls`, `sample_xlsb`, `sample_ppt`); mẫu do Office ghi từ
corpus tự sinh nằm ở `crates/bo-binary/tests/data/` (`doc-*.doc`, `xls-*.xls`). Fuzz:
`fuzz/fuzz_targets/{doc,xls,xls_formula,xlsb,ppt,vba}.rs`. Số đo so với Office: mục 5.

## 4. Chưa hỗ trợ

- File mã hoá: `.doc` có fEncrypted, `.xls` có FilePass §2.4.117 (RC4/XOR), `.ppt` có encryptSessionPersistIdRef đều trả
  `BinaryError::Encrypted` — RC4/CryptoAPI chưa cài (`xls.rs`, `doc.rs`, `ppt.rs`, `crates/bo-crypto/src/lib.rs`).
- `.ppt` chỉ lấy chữ: không shape/ảnh, không thành `bo_model::slide`, BlueSlide không mở, không lưu `.pptx`
  — `docs/REQUIREMENTS.md` 2.10, P5.4.
- Chuyển mã TCVN3/VNI chỉ áp dụng khi mở `.doc` — REQUIREMENTS 2.24.
- Cảnh báo macro chỉ có ở BlueDoc, chưa có ở BlueSheet/BlueSlide — REQUIREMENTS P5.15.
- Server `POST /convert` chưa nối doc→docx, xls→xlsx (chỉ có trong `bo-cli`) — REQUIREMENTS 6A.21.
- Không ghi ngược ra `.doc/.xls/.xlsb/.ppt` (crate chỉ có reader).

## 5. Đối chiếu với Office (2026-12-28)

Cách đo: Word / Excel (bản 16.0, chạy ẩn) lưu các tệp của corpus tự sinh thành `.doc` / `.xls`; `bo-cli convert` đọc các tệp đó
và ghi `.docx` / `.xlsx`; rồi chính Word / Excel mở cả bản gốc lẫn bản của ta và đếm. Mỗi tệp đếm đến khi hai lần liền nhau
giống nhau. Bản đo: `27bb5faa1`. OpenXmlValidator: 199/199 `.docx`, 184/184 `.xlsx`, 86/86 `.pptx` (từ `.ppt`) hợp lệ.

`.doc` → `.docx`, 199 tệp, Word mở được cả 199:

| Loại | Bản gốc | Bản của ta | Ghi chú |
|---|---|---|---|
| Đoạn / mục danh sách | 6545 / 291 | 6545 / 291 | |
| Bảng, section, dấu trang | 80, 241, 14 | 80, 241, 14 | |
| Chú thích cuối trang / cuối bài | 80 / 21 | 80 / 21 | |
| Bình luận, liên kết | 13, 17 | 13, 17 | |
| Hình nổi | 56 | 56 | |
| Đối tượng trong dòng | 120 | 96 | bản ảnh thứ hai của phương trình, một khung trống |
| Trường | 177 | 150 | trường QUOTE / SHAPE Word tự bọc khi ghi `.doc` |
| Thay đổi theo dõi | 44 | 40 | hàng chèn / xoá và đổi trang đọc từ `5969073b7`, chưa đếm lại |

`.xls` → `.xlsx`, 184 tệp, Excel mở được cả 184:

| Loại | Bản gốc | Bản của ta | Ghi chú |
|---|---|---|---|
| Công thức, biểu đồ, hình | 49, 52, 97 | 49, 52, 97 | |
| Bảng, bình luận, liên kết | 17, 12, 10 | 17, 12, 10 | |
| Tên | 24 | 21 | 3 tên ẩn `_FilterDatabase` của tệp không có bộ lọc |

`.ppt` → `.pptx`, 86 tệp (bản `4e4af63a5`), PowerPoint mở được cả 86. Bằng nhau ở mọi tệp: 349 trang chiếu, 1560 hình, 535 ô giữ
chỗ, 6 bảng, 12 ghi chú, 71 hiệu ứng chuyển trang, 4 âm thanh, 87 bản cái. Khác nhau:

| Loại | Bản gốc | Bản của ta | Ghi chú |
|---|---|---|---|
| Biểu đồ nhúng (Excel.Chart.8) | 9 | 4 biểu đồ, 5 ảnh | 5 ảnh không sửa được nữa |
| Nét mực | 2 | 1 | nét kia thành ảnh (`slide-rec-camera-ink`), mất một hiệu ứng |
| Hình có quầng sáng | 2 hình | 2 nhóm | `slide-shapes-glow` |
| Hành động khi bấm | 44 | 34 | nút phát của phim / âm thanh; hai tệp xem kỹ không còn dữ liệu phim |

Dàn trang trong Word, 199 tệp `.doc` (bản `27bb5faa1`): 379 trang ở bản gốc, 378 ở bản của ta; 198 tệp cùng số trang; 174 tệp giống
cả số trang, số dòng, chỗ bắt đầu từng trang và vị trí cuối. Bốn nguyên nhân đã sửa sau bản đo: `sprmTFCantSplit90` bị hiểu là
không cho tách hàng, thiếu lưới trang và hướng chữ của section, thiếu tuỳ chọn tương thích (Copts). Bảng bit Copts đã thử bằng
Word: 50 tuỳ chọn đổi đúng bit dự đoán, 14 tuỳ chọn còn lại Word luôn bật.

Đếm lại 25 tệp còn khác bằng bản `e8bbeacd9`: cả 25 cùng số trang (66) và cùng số dòng ở trang cuối; 14 tệp vẫn khác ở số dòng
(3 tệp), vị trí dòng cuối (7) hoặc chỗ bắt đầu trang (8). Từ đó đã sửa thêm: kiểu đoạn đặt khi đang theo dõi thay đổi
(`sprmPIstd` sau `sprmPWall`) và dòng báo chú thích còn tiếp (truyện thứ ba của Plcfhdd). Còn lại, chưa sửa:

- quấn sát quanh ảnh trong suốt không có đường bao lưu sẵn: Word tự tính từ ảnh, ta quấn theo khung;
- căn đều kiểu Kashida / Thái (`sprmPJc` 5, 7, 8, 9) thành căn đều thường;
- quanh nhóm hình có viền, Word chừa thêm 1–2 pt ở tệp cũ.

Hình xoay và lật (đo 36 hình trong mỗi loại `.doc`, `.xls`): hình lật đúng một chiều có góc ngược dấu trong tệp, và khung nằm
ngang tính theo góc trong tệp (`src/turn.rs`). Mật khẩu bảo vệ biểu mẫu: `.docx` của ta từ ba tệp `.doc` mở khoá được trong Word
bằng đúng mật khẩu và từ chối mật khẩu sai.

Giới hạn của phép đo: đếm số lượng và so chữ / giá trị; ngoài `.doc` không so dàn trang; phép đếm không xét AutoFilter.
Sáu tệp `.xls` (`ext-1..3`, `writer-sheet-1..3`) có bộ lọc nhưng không có tên ẩn `_FilterDatabase`; Excel vẫn hiện đúng vùng. Từ
`0e1733aca` ta suy vùng từ các nút mũi tên (hàng tiêu đề) và các hàng có dữ liệu bên dưới; bản đo ở trên còn mất bộ lọc này.
Định dạng cũ của bảng và ô có theo dõi thay đổi không có trong tệp Word ghi ra nên không đọc được.
