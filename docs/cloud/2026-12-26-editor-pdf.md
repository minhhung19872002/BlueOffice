# BlueEditor — phiên cloud 2026-12-26

Nhánh `wip/cloud-editor-pdf`, gốc `12258291`. Nguồn việc: các dòng "Còn lại / Còn khác" của `docs/ui/REPORT-editor.md`.
Không có bản đối chiếu trên máy này: chỗ nào ghi "tự chọn" là chưa đo với bản đối chiếu.

## 1. Sửa chữ hằng ngày

- **Có sẵn**: đoạn gõ dài đẩy các đoạn cùng khung xuống khi Reflow Editing tắt, theo số đo trong báo cáo. Đoạn thuộc khung khác
  vẫn bị đè, cũng theo số đo (`growing_paragraph_pushes_its_box_and_overlaps_the_rest_with_reflow_off`).
- **Sửa: hoàn tác khi gõ tiếng Việt làm hỏng chữ của đoạn.** Test đỏ trước khi sửa: `undoing_a_vietnamese_letter_leaves_the_text_readable`.
- **Sửa: đổi kiểu chữ hay căn lề không thành bước hoàn tác riêng.** Test đỏ trước khi sửa:
  `a_style_or_alignment_is_an_undo_step_of_its_own`.
- Font nhúng thiếu ký tự: chỉ từ có chữ thiếu đổi font (tự chọn), và ký tự mà font con để trống không còn bị gõ thành chữ vô hình:
  `only_the_word_with_a_missing_letter_leaves_the_embedded_font`, `a_letter_the_subset_left_empty_is_not_typed_invisibly`,
  `a_font_of_the_same_name_on_the_page_shows_the_letter`, `combining_marks_join_the_letter_before_them`.
- Lưu rồi mở lại, hoàn tác và làm lại xen kẽ: `vietnamese_typed_undone_redone_and_saved` (đã xanh từ trước khi sửa),
  `undo_and_redo_walk_through_mixed_changes`, `trimmed_states_lead_back_step_by_step`.

## 2. Tốc độ gõ, trang 1.000 dòng

Đo bằng `long_page_typing_cost` (bị bỏ qua theo mặc định) trên máy Linux này, bản release không LTO, không GPU. p50 / p95 mỗi phím:

| Trang | Trước | Sau |
|---|---|---|
| Một khung 1.000 dòng | 53,2 / 55,4 ms | 10,3 / 37,8 ms |
| 1.000 đoạn riêng | 25,7 / 27,5 ms | 0,8 / 1,2 ms |

p95 của khung 1.000 dòng vẫn cao. Chưa đo trên Windows, nên không so trực tiếp với con số 30 ms của báo cáo.
Test: `each_key_changes_the_drawing_in_place`, `an_older_drawing_or_other_settings_are_refused`,
`a_band_keeps_what_it_shows_and_everything_turned`.

## 3. Chèn trang, gộp tệp

- **Sửa: Combine và nối tệp làm mất dấu trang, tệp đính kèm của tệp nguồn.** Bốn test đỏ trước khi sửa:
  `each_file_has_a_bookmark_over_its_own`, `the_first_file_is_treated_like_the_others`,
  `attached_files_and_fields_of_every_file_come_along`, `appending_a_file_brings_its_bookmarks_and_files`.
  Một dấu trang mang tên tệp đứng trên các dấu của tệp đó (tự chọn).
- **Có sẵn**: kéo thả sắp trang trong lưới Organize (`page_grid_select_delete_undo_and_drag`), Page Labels (`page_labels_round_trip`).
- Chưa kiểm: kéo trang trong bảng Pages bên trái; dấu trang khi trích trang "Into File".

## 4. Properties của trường, Create Multiple Copies

- **Sửa: chỉ cần dời một trường là mất dữ liệu có sẵn của trường đó.** Các thứ từng mất: giá trị xuất, hành động lạ hoặc nối tiếp,
  ảnh của nút, font riêng, nét đứt của viền, chọn đồng loạt, mặc định của nhóm. Giờ chỉ ghi phần đã đổi. Bảy trong tám test của
  `field_keep31_tests.rs` đỏ trước khi sửa.
- Hộp thoại không còn ép cỡ chữ, font, tiền tệ, dạng ngày lạ về mục gần nhất trong danh sách.
- Thêm vào hộp thoại: giá trị xuất và mặc định của lựa chọn, kiểu dấu, chọn đồng loạt, bố cục / nhãn / ảnh của nút, chọn hơn 12 trường
  để tính. Test ở `editor_fields31_tests.rs` (6) và `button_icon31.rs` (2). Các ô mới xếp theo ý mình.
- Không chạy JavaScript của tệp: lời gọi hàm chuẩn chỉ được đọc như chữ; hành động lạ hiện là "khác" và giữ nguyên.
- Create Multiple Copies: đọc lại mã, không thấy thiếu; không sửa.

## 5. Phần còn lại của danh sách

- **Có sẵn**: thư mục và Cover Sheet của danh mục PDF (`folders_are_made_entered_filled_and_removed`,
  `the_default_view_and_the_contents_are_in_the_file`); Custom Properties, XMP Fields, Structure Tags của Index
  (`editor_index29.rs`, chỉ đọc mã).
- **Mới: bảng Cross References**, mở ở View › Navigation Panels. Liệt kê liên kết tới trang trong tài liệu kèm chữ dưới liên kết, bấm thì
  tới chỗ đó, liên kết hỏng có màu riêng. Test: `links_inside_the_document_are_listed_with_their_text`,
  `the_panel_lists_links_and_follows_changes`. Tự chọn; tối đa 1.000 dòng, đọc chữ của 60 trang đầu có liên kết. Dùng chung chỗ với
  báo cáo Autotag nên mỗi lúc chỉ hiện một bảng.
- **Mới: Clip Path của Edit Object**, trong menu chuột phải: kéo khung để cắt ảnh, hình, form đang chọn; bỏ khung thì hiện lại đủ.
  Khung đi theo đối tượng khi dời, xoay, chép. Test: `a_shape_is_clipped_moved_with_its_clip_and_shown_whole_again`,
  `text_and_frames_beside_the_object_change_nothing`, `a_clipped_picture_stays_clipped_when_replaced`,
  `redaction_reaches_what_a_clip_hides`, `a_drawn_frame_clips_the_selected_shape`. Tự chọn.
  Giới hạn: chỉ khung chữ nhật, không cắt chữ, không bỏ được khung cắt do phần mềm khác tạo. Phần bị che **vẫn nằm trong tệp**.
- **Bỏ qua**: OCR, máy quét, JPEG 2000 (cần thư viện hoặc mô hình phải duyệt giấy phép).

## Đã kiểm

- `cargo test -p bo-pdfread`: 322 đạt, 0 lỗi, 3 bỏ qua. `cargo test -p bo-ui`: 1181 đạt, 0 lỗi, 18 bỏ qua.
- `cargo clippy -p bo-pdfread -p bo-ui --all-targets -- -D warnings` và `cargo fmt`: sạch.
- `cargo check --target x86_64-pc-windows-gnu -p bo-native-win`: qua. Đây chỉ là kiểm kiểu với đích gnu.
- Khóa vi-VN và en-US khớp nhau (so bằng script).

## Chưa kiểm

- Chưa chạy trên Windows: chưa build MSVC, chưa nhìn hộp thoại và bảng mới trên màn hình, chưa đo tốc độ.
- Chưa mở tệp kết quả bằng phần mềm PDF khác. Chưa chạy test của `packages/i18n` (không cài node_modules), `cargo deny`, các crate khác.

## Thấy nhưng không sửa

- Điền trường chọn ghi chữ hiển thị vào `/V` thay vì giá trị xuất (`forms.rs`, phía BlueReader).
- Properties: hướng chữ phải sang trái không được lưu; giãn dòng vẫn xám.
- Nút chỉ có ảnh trong hình vẽ (không có `/MK /I`): đổi màu thì vẽ lại mất ảnh.
- `cargo check -p bo-ui` không kèm `--tests` báo thiếu `with_bundled_fonts` (có từ trước).

## Tệp đã sửa (`*` = tệp mới)

- `Cargo.lock`; `packages/i18n/src/locales/en-US.json`, `vi-VN.json`; tệp này*
- `crates/bo-pdfread`: `Cargo.toml` (thêm `unicode-normalization`, đã có trong workspace và `THIRD_PARTY_NOTICES.md`); `src/`:
  `button_icon31.rs`*, `clip31.rs`*, `crossrefs31.rs`*, `field_keep31_tests.rs`*, `field_props.rs`, `field_write31.rs`*, `font.rs`,
  `lib.rs`, `objects.rs`, `paragraph.rs`, `paragraph31.rs`*, `paragraph31_tests.rs`*, `text.rs`, `typing31.rs`*, `typing31_tests.rs`*,
  `typing_fast.rs`, `widget_look15.rs`
- `crates/bo-ui/src`: `editor_arrange.rs`, `editor_ask29.rs`, `editor_check18.rs`, `editor_clip31.rs`*, `editor_combine31_tests.rs`*,
  `editor_combine9.rs`, `editor_edit.rs`, `editor_fields11.rs`, `editor_fields31.rs`*, `editor_fields31_tests.rs`*, `editor_marks27.rs`,
  `editor_objtext.rs`, `editor_report20.rs`, `editor_tools.rs`, `editor_tools_tests.rs`, `editor_typing31_tests.rs`*,
  `editor_window.rs`, `editor_xrefs31.rs`*, `lib.rs`, `reader_menus24_win.rs`, `reader_typed31.rs`*, `reader_view.rs`

Dễ xung đột khi gộp: `text.rs`, `lib.rs` (bo-pdfread) và `reader_view.rs`, `reader_menus24_win.rs` (BlueReader). `reader_view.rs` đổi khoảng 70 dòng, ba tệp kia ít hơn.

# Phần tiếp: việc phiên điều phối giao thêm

## Gộp nhánh `wip/cloud-reader`

Gộp `eadfe7f` vào nhánh này, git tự gộp không xung đột, giữ đủ hai phần. Kiểm sau khi gộp:

- `bo-pdfread`: 336 đạt, 3 bỏ qua. `bo-ui` (`reader_`, `pdf_`, `editor_`, i18n, tương phản): 265 + 266 đạt, 5 bỏ qua. Không có test lỗi.
- clippy `-D warnings` cho hai crate và fmt sạch. `packages/i18n` (vitest): 5 đạt. `cargo deny check licenses bans sources`: qua.
- Phần BlueDoc / BlueSheet / BlueSlide của bo-ui chưa chạy lại sau khi gộp; trước khi gộp mỗi nhánh đều đạt.
