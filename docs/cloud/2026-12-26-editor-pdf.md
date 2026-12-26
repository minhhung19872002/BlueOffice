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
- Kéo trang trong bảng Pages và dấu trang của "Into File": xem phần tiếp.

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
- Chưa chạy test của các crate khác. (Phần mềm PDF khác, `packages/i18n`, `cargo deny`: xem phần tiếp.)

## Thấy nhưng không sửa

- Điền trường chọn ghi chữ hiển thị vào `/V` thay vì giá trị xuất (`forms.rs`, phía BlueReader).
- Properties: hướng chữ phải sang trái không được lưu; giãn dòng vẫn xám.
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

## Nút biểu mẫu và dữ liệu trợ năng

- **Sửa: nút trong BlueEditor chạy đường cũ.** Nút Reset xóa rỗng mọi trường thay vì đưa về mặc định đúng những trường nó nêu, nút
  chuyển trang không làm gì, nút có JavaScript không báo gì. Nay dùng chung đường với BlueReader (`press_button31`, `reset_form31`),
  mã cũ đã bỏ. Ba test đỏ trước khi sửa: `a_reset_button_resets_only_its_fields`, `a_button_turns_the_page`,
  `a_script_button_says_that_it_does_not_run`; thêm `a_hidden_field_takes_no_click`. JavaScript của tệp vẫn không chạy.
- **Mới: BlueEditor đưa phần tử, tiêu điểm và chữ ra qua `PdfWindow`** (hàm có sẵn trong trait, host không phải đổi): ribbon, bảng bên,
  trường, menu, hộp thoại, câu hỏi khi đóng, lưới Organize. Mật khẩu không được đọc ra; phần nằm dưới hộp thoại không bấm được.
  Test: `ribbon_page_and_text_are_there`, `a_form_dialog_is_read_and_used`, `a_question_and_the_page_grid`.
- **Mới: trang File, ngăn Format, chuyển trang, More Colors, bảng màu nhỏ, thanh độ mờ, kiểu nét và máy tính** cũng đưa phần tử ra, có tên,
  giá trị và trạng thái. Tab ribbon vẫn bấm được khi trang File mở. Máy tính nằm cạnh tài liệu: chỉ phần nó che là không bấm được.
  Ô chọn màu tự do và thanh màu của tab Custom không có phần tử riêng vì ba ô số Red / Green / Blue làm cùng việc. Test:
  `every_page_of_the_file_tab_is_told`, `values_of_the_properties_page_are_read_and_changed`, `skins_are_told_by_their_colour`,
  `the_format_pane_is_told_with_its_values`, `the_pane_of_objects_shapes_and_notes`, `the_palette_and_the_slider_of_the_pane`,
  `page_transitions_are_chosen_by_their_elements`, `the_calculator_is_worked_by_its_elements`.
- **Sửa: nút Layers và Signatures ở cột bên không có tên.** Các test trên đòi mọi phần tử phải có tên nên lộ ra. Hai nút nay cũng có chú giải khi rê chuột.
- Còn lại: trang File của BlueReader thuộc phiên khác, chưa làm ở đây.

## Trang

- **Mới: kéo trang trong bảng Pages** để đổi chỗ, có vạch chỉ nơi thả, tự cuộn ở hai đầu, Esc để bỏ, một bước hoàn tác.
  Test: `a_page_is_dragged_to_another_place`, `a_click_or_escape_moves_nothing`. Tự cuộn chưa có test.
- **Mới: chọn nhiều trang trong bảng Pages** bằng Ctrl và Shift, kéo cả nhóm trong một bước hoàn tác; nút và menu của bảng làm trên các trang
  đang chọn. Test: `several_pages_are_chosen_and_dragged_together`, `the_panels_tools_and_menu_take_the_chosen_pages`.
- **"Into File" mang theo dấu trang** mở các trang được lấy, nằm dưới một dấu mang tên tài liệu (tự chọn, chưa đo với bản đối chiếu). Test:
  `picked_pages_bring_the_bookmarks_that_open_them`, `pages_go_into_another_file`. Tệp đính kèm không đi theo. Extract Pages thường vẫn
  không mang dấu trang.

## Nút chỉ có ảnh trong hình vẽ

- **Sửa: đổi màu làm mất ảnh.** Ảnh, vị trí và vùng cắt được lấy từ hình vẽ cũ; nền, viền và chữ cũ bị bỏ. Thử với ảnh trực tiếp,
  ảnh trong form lồng và ảnh inline, đổi màu 12 lần liền, rồi xóa ảnh. Test đỏ trước khi sửa:
  `a_picture_that_is_only_drawn_stays_when_the_button_is_recoloured`.
- **Sửa: hình vector nằm thẳng trong hình vẽ của nút cũng được giữ** (`button_art31.rs`). Nét nằm sát mép ô được coi là nền hoặc viền và vẽ lại,
  phần còn lại là hình. Đây là phán đoán: hình chỉ gồm nét chạy sát mép ô vẫn bị coi là viền. Test đỏ trước khi sửa:
  `a_picture_of_paths_stays_when_the_button_is_recoloured`; thêm `ground_and_frame_alone_are_no_picture`. Tệp kết quả: qpdf không lỗi, mutool vẽ đúng.

## Mở tệp kết quả bằng phần mềm khác

qpdf 11.9.0 (`--check`), mutool 1.23.10 (vẽ mọi trang), pdftotext 24.02.0, trên 14 tệp do và test của hai mục trên
ghi ra (`BO_WRITE_R31=<thư mục>`): chữ tiếng Việt gõ thêm, trang đã chuyển, nhãn trang, dấu trang, liên kết, đủ loại trường, nút có ảnh,
bình luận và trả lời, ảnh bị cắt, che chữ, "Into File". Đa số nội dung được lưu ba kiểu: thường, ghi lại cả tệp, nén object stream.

- **Lỗi nặng tìm ra và đã sửa: tệp nén object stream (Reduce File Size / Optimize) hỏng bảng tra.** Tệp thử có 400 liên kết: cả ba phần mềm
  đều báo lỗi, vì object stream không có trong bảng. BlueEditor vẫn mở được nên trước đây không lộ. Nguyên nhân ở `lopdf` 0.38;
  bổ sung bảng sau khi ghi. Test đỏ trước khi sửa: `a_packed_file_lists_every_object_and_opens_elsewhere`.
  Tệp đã nén bằng bản cũ nên được lưu lại.
- Sau khi sửa: qpdf 14/14 không lỗi, không cảnh báo. mutool 14/14 không báo lỗi tệp. pdftotext 13/14 sạch; `into-file.pdf` có một cảnh báo "Bad annotation
  destination": liên kết tới trang không được lấy theo, đích để `null` có chủ ý.
- Nhìn bằng mắt sáu trang do mutool vẽ: đúng. Phần còn lại chỉ kiểm bằng lệnh. Chưa thử tệp có mật khẩu bằng các phần mềm này.

## Lỗi khác gặp trên đường

- **Sửa: bình luận nhập từ XFDF mất tên và ngày gốc** (`exchange.rs`), nên trả lời gửi về không gắn lại đúng bình luận. Lộ ra khi
  `a_reply_joins_the_comment_the_document_already_has` (nhánh BlueReader) thỉnh thoảng đỏ, khoảng 2 trong 60 lần. Test đỏ trước khi sửa:
  `an_imported_comment_keeps_its_name_and_date`. Sau khi sửa chạy lại test kia 300 lần, không lần nào đỏ.

## Kiểm lần cuối

- `bo-ui` chạy đủ, gồm cả BlueDoc / BlueSheet / BlueSlide: 1222 đạt, 19 bỏ qua, 1 lỗi: `a_button_takes_a_picture_layout_and_captions`.
  Lỗi thật, do phần nhận hình vector: nút mới tạo vẽ nhãn bằng đường nét nên nhãn bị coi là hình và nằm lại dưới nhãn mới. Đã sửa, test đỏ
  trước khi sửa: `a_caption_drawn_as_shapes_is_no_picture`.
- Sau khi sửa chạy lại phần PDF: `bo-ui` (`reader_`, `pdf_`, `editor_`, i18n, tương phản) 265 + 285 đạt, 5 bỏ qua; `bo-pdfread` 346 đạt, 3 bỏ qua.
  Không có test lỗi. Phần còn lại của `bo-ui` không chạy lại vì chỉ `bo-pdfread` đổi.
- clippy `-D warnings` cho hai crate và fmt sạch. `packages/i18n`: 5 đạt. `cargo deny` không chạy lại (không thêm thư viện).
- `cargo check --target x86_64-pc-windows-gnu -p bo-native-win`: qua trước lần sửa cuối ở `bo-pdfread`; chỉ là kiểm kiểu.
- Chưa kiểm: chạy trên Windows, trình đọc màn hình thật.

## Gộp `main` và BlueReader mới

Gộp `main` (`bd9cb3a8`) rồi `wip/cloud-reader` (`4d4b3ffb`). Hai xung đột nhỏ (`exchange.rs`, `reader_access31_win.rs`): hai nhánh sửa cùng một
lỗi theo cùng một cách, giữ bản của nhánh này. Kiểm trên kết quả gộp:

- `bo-ui` chạy đủ: 1235 đạt, 20 bỏ qua. `bo-pdfread`: 348 đạt, 3 bỏ qua. Không có test lỗi.
- clippy `-D warnings` sạch cho `bo-ui`, `bo-pdfread` và `bo-native-win` (đích `x86_64-pc-windows-gnu`, chỉ biên dịch, không chạy). fmt sạch. i18n: 5 đạt.
- Chưa chạy test của các crate khác mà `main` mang vào (`bo-odf`, `bo-engine`...), test web và e2e.

## Tệp đã sửa trong phần tiếp (`*` = tệp mới)

- `packages/i18n/src/locales/en-US.json`, `vi-VN.json`; tệp này
- `crates/bo-pdfread/src`: `button_art31.rs`*, `button_drawn31.rs`*, `button_icon31.rs`, `edit.rs`, `exchange.rs`, `exchange31.rs`, `extractmarks31.rs`*,
  `lib.rs`
- `crates/bo-ui/src`: `editor_access31.rs`*, `editor_access31_tests.rs`*, `editor_actions.rs`, `editor_backstage.rs`,
  `editor_bsprops12.rs`, `editor_buttons31_tests.rs`*, `editor_calc14.rs`, `editor_calc31.rs`*, `editor_close.rs`,
  `editor_colors17.rs`, `editor_colors31.rs`*, `editor_dialogs31.rs`*, `editor_dlg8.rs`, `editor_form31.rs`*, `editor_form8.rs`,
  `editor_format.rs`, `editor_format16.rs`, `editor_look18.rs`, `editor_look31.rs`*, `editor_menus26.rs`, `editor_menus26_tests.rs`,
  `editor_more2.rs`, `editor_panes31.rs`*, `editor_panes31_tests.rs`*, `editor_thumbs31.rs`*, `editor_trans7.rs`, `editor_window.rs`,
  `heard31.rs`*, `lib.rs`, `pdf_window.rs`,
  `reader_access31_win.rs`, `reader_fill11_win.rs`, `reader_marks9_win.rs`, `reader_panels26_win.rs`, `reader_skins28_win.rs`,
  `reader_thumbs31_win.rs`*, `reader_window.rs`
