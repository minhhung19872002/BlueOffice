# BlueDoc: soát xét, kiểu, danh sách, trường, trộn thư (phiên cloud 2026-12-26)

Nhánh `wip/cloud-doc-review`, gốc 12258291. Máy Linux, không có Windows, Word hay .NET.

## Đã làm

### 1. DOC-REVIEW-001/002
- Cắt-dán và kéo-thả khi đang theo dõi thành một lần di chuyển (`w:moveFrom`/`w:moveTo`), chỉ lần dán đầu; sao chép thì không; văn bản
  mới của chính tác giả được dời thật. `bo-edit/src/text_moves_tests.rs` (8 test), `text_drag.rs`.
- Vạch và bong bóng cho thay đổi trong đầu/chân trang và chú thích: `story_markup_tests.rs` (3 test). Bấm bong bóng thì mở đúng nơi
  (`balloon-thread.test.tsx`).
- Trả lời, giải quyết, xoá ngay trong bong bóng: `balloon-thread.test.tsx`, E2E `doc-review-lists` "a comment is answered in its balloon".
- Hàng bảng và ảnh nổi của người bị ẩn trong bộ lọc theo đúng bộ lọc đó (`bo-layout`). Chưa có test riêng.
- Đã có từ trước, chỉ thêm test: khoá theo dõi áp cho đầu/chân trang và chú thích (`restrict.rs` `locked_tracking_holds_in_headers_and_notes`).

### 2. DOC-STYLE-001 (`crates/bo-engine/tests/lists_styles.rs`)
- Kiểu tự cập nhật: `a_self_updating_style_follows_direct_formatting`.
- Chọn mọi chỗ dùng kiểu, nhiều vùng: `formatting_reaches_every_instance_of_a_style`.
- Sửa từng phần của kiểu bảng (hàng đầu, cột cuối, dải…): `a_table_style_changes_part_by_part`, `table-style-dialog.test.tsx`, E2E.
- Kiểu danh sách (`styleLink`/`numStyleLink`): `a_list_style_survives_the_file_and_numbers_its_lists`.

### 3. DOC-LIST-001, CORE-AUTOCORR-001
- Hộp thoại nạp danh sách tại con trỏ; căn số, ký tự sau số, font số:
  `the_list_at_the_caret_is_loaded_changed_and_kept_in_the_file`, `lists.test.tsx`, E2E.
- Tự sửa khi gõ trong đầu trang, chú thích, hộp chữ: `typing_in_a_header_and_a_note_is_corrected`. Không sửa mã autocorrect dùng chung.

### 4. DOC-FIELD-001/002
- INDEX, TOA, NOTEREF `\p \f`: đã có và có test (`refs_tests.rs`, `references.rs`), bỏ qua.
- INCLUDETEXT (cả tệp hoặc một dấu trang) và INCLUDEPICTURE: người dùng chọn tệp, nội dung thành kết quả của trường. Engine chỉ nhận byte,
  không mở tệp hay địa chỉ nào; F9 giữ nguyên nội dung; chỉ lưu tên tệp, không lưu thư mục. Muốn làm mới: đặt con trỏ trong
  nội dung rồi chèn lại. `tests/include_file.rs`, E2E `doc-include`.

### 5. CORE-SEC-001, DOC-FORM-001
- Chế độ chỉ đọc / chỉ bình luận áp cho mọi lệnh sửa, gồm chú thích, đầu trang, hộp chữ, kiểu, trang; vùng ngoại lệ theo người vẫn sửa được:
  `tests/restrict.rs` (5 test).
- Bảng Protect chọn được "Comments only" (trước đây chỉ ghi được `readOnly`):
  `comments_only_protection_started_here_is_enforced_and_saved`, E2E `doc-include`.

### 6. DOC-VIEW-001, CORE-PRINT-001 (`tests/print_selection.rs`)
- Chế độ đọc dàn theo cột, đổi cỡ chữ, quay lại đúng chỗ: `read_mode_flows_into_columns_and_keeps_the_place`, E2E `doc-views`.
- Enter trong dàn ý tách đề mục, một bước hoàn tác: `enter_in_the_outline_splits_a_heading_into_two`, E2E.
  Test E2E cũ gửi dòng bằng Enter nay gửi bằng ↑, vì Enter đã đổi nghĩa theo yêu cầu.
- In vùng chọn, giữ số danh sách: `prints_only_the_selected_text_with_its_numbers`, E2E `doc-review-lists`.

### 7. DOC-MERGE-001
- Quy tắc không có chữ (SKIPIF, NEXT, SET, ASK…) hiện dấu trên trang; hộp thoại liệt kê, đi tới, xoá:
  `silent_merge_rules_are_marked_listed_and_removed`, `merge-rules.test.tsx`, `rule-marks.test.ts`.
- Sửa lỗi: quy tắc chèn liên tiếp bị đảo thứ tự (`bo-edit/src/para.rs` `insert`; test đỏ trước khi sửa).
- E2E trộn thư mới: `mail-merge.spec.ts` (CSV → SKIPIF → trường → xem trước → tài liệu trộn, bản ghi bị bỏ không có trang).

## Đợt hai

### 1. "Shift+F9 shows the code of the field…" chập chờn
- Sửa ở sản phẩm, không nới test. Trước khi sửa: hỏng 9/18 lần (12/18 ở gốc). Sau khi sửa: qua 20/20 lần chạy lặp.

### 2. Kiểu bảng
- Kiểu dựng sẵn ở Table Design tạo kiểu bảng thật (`bo-edit/src/table_look.rs`): `a_look_is_a_style_that_fills_the_same_cells`,
  `options_change_the_table_and_a_changed_style_stays`, `a_quick_look_is_a_table_style_in_the_file_and_filled_in_other_formats`.
- `table_parts` đồng bộ khi cộng tác: `table_styles_and_their_parts_converge`.
- Organizer giữ `styleLink`: `a_list_style_copied_by_the_organizer_stays_linked_to_its_levels`.

### 3. DOC-CC-001/002, DOC-FORM-001
- Control gắn dữ liệu trong đầu/chân trang và chú thích đồng bộ với thân; gắn được control cấp khối:
  `controls_of_headers_and_notes_are_in_step_with_the_body`, `a_block_level_control_is_bound`.
- Mục lặp theo dòng bảng: xoá khi đang theo dõi, khung bao đủ dòng: `delete_row_items_as_a_tracked_change`,
  `the_frame_covers_the_rows_of_the_section`. Sửa kèm: xoá/chấp nhận xoá dòng làm lệch cặp mở-đóng control.
- Tắt/bật tô nền trường (`doNotShadeFormData`): `form_field_shading_is_a_setting_of_the_document`.
- Trong lúc bảo vệ đang bật, không hoàn tác được các bước trước đó; bỏ bảo vệ thì có lại:
  `undo_steps_wait_for_the_end_of_the_protection`.
- E2E mới `doc-controls-data`: gắn control với XML, tô nền trường.

### 4. DOC-PAGE-001, DOC-FMT-001, DOC-BB-001
- `clrSchemeMapping` áp cho màu chữ theo chủ đề: `the_colour_scheme_mapping_applies_to_theme_colours`.
- Hình mờ DrawingML (vật nổi sau chữ, tên có "watermark") được nhận, thay, xoá: `a_drawingml_watermark_is_replaced_and_removed`.
- Viền chữ chuyển màu tuyến tính và phản chiếu mờ: `gradient_outline_and_blurred_reflection`. Vẽ bằng 12 dải, chưa so với Word.
- Gợi ý AutoText khi gõ từ 4 ký tự (Enter/F3 nhận, Esc bỏ; tắt trong Building Blocks Organizer):
  `a_name_being_typed_suggests_its_block`, `auto-text-tip.test.tsx`, E2E.
- 32 khối dựng sẵn có tên tiếng Anh trên giao diện. F3 và gợi ý vẫn khớp theo tên gốc tiếng Việt trong thư viện.
- Khối dựng sẵn của tài liệu đồng bộ khi cộng tác (trước đây không): `document_building_blocks_converge`.

### Lỗi có từ trước, sửa kèm
- Mở lại tệp với nhiều ngăn tác vụ: ngăn vừa chọn bằng phím tắt bị ngăn khác che. `packages/ui/src/TaskPanes.tsx` (dùng chung cho cả ba
  ứng dụng), test "panes that come back keep the tab in front…" (đỏ trước khi sửa). E2E `doc-styles` "modify Heading 1" dưới tải:
  hỏng 2/24 trước, qua 32/32 sau.

## Đợt ba: gắn dữ liệu cho ảnh, phần lặp, nhóm (DOC-CC-002)
- Phần lặp (`custom_xml/sections.rs`): đọc và ghi `w15:dataBinding`; mỗi nút một mục, cho cả phần lặp quanh đoạn văn lẫn hàng của bảng,
  cả lồng nhau và ở đầu/chân trang. Thêm, chép, đổi chỗ, xoá mục trong văn bản thì nút trong dữ liệu theo cùng, chung một bước hoàn tác.
- Gắn một control trong một mục thì control cùng chỗ ở các mục khác cũng được gắn, mỗi mục với nút của nó.
- Ảnh (`custom_xml/picture.rs`): nút chứa ảnh dạng base64 (PNG, JPEG, GIF, BMP). Đổi ảnh thì nút đổi, đổi nút thì ảnh đổi và vừa khung cũ;
  nút rỗng hiện ô xám.
- Nhóm: không có `dataBinding` riêng. Chọn một phần tử thì các control bên trong có thẻ (hoặc tiêu đề) trùng tên phần tử con hay thuộc
  tính được gắn. Phần lặp cũng gắn theo tên như vậy.
- Khung "XML data mapping": gợi ý theo loại control, lỗi mới (`notPicture`, `notRepeating`, `noMatch`), tự đọc lại cây khi văn bản đổi,
  giá trị dài (ảnh) chỉ ghi số ký tự.
- Lựa chọn của ta khi đặc tả không nói: không có nút nào thì giữ nguyên các mục; mục không có control nào được gắn thì xoá mục không xoá
  dữ liệu; phần lặp trên 5.000 mục thì để nguyên; xoá có theo dõi thay đổi giữ nút tới khi chấp nhận; khi gắn phần lặp, số mục theo
  dữ liệu nên mục thừa bị bỏ (hoàn tác được).
- Test: `bo-model/tests/bound_sections.rs`, `bo-edit/tests/bind_controls.rs`, `bo-docx/tests/custom_xml.rs`,
  `bo-engine/tests/custom_xml.rs`, `packages/editor/test/xml-mapping.test.tsx`, E2E `doc-controls-data.spec.ts`.

## Gộp nhánh và kiểm bản gộp
- Đã gộp `main` (5a18d92a), `wip/cloud-doc-draw` (e7a8e322), `wip/cloud-doc-shapes` (28ee35bc) vào nhánh này; chưa đưa vào `main`.
- Xung đột giải tay: `web_formats.rs` (nét vẽ thành ảnh và nền kiểu bảng, áp cả hai), `bo-edit/src/lib.rs`, `bo-docx/src/reader.rs`,
  `bo-engine/tests/restrict.rs`. Sửa thêm: `bo-edit/src/design.rs` (trường mới trong test), `packages/ui` SOURCES.md (thiếu dòng
  `view.ownView`, có từ `main`), `DOC_QUERY_COMMANDS` thêm `listDefinition`, `tableStyleParts`, `customXmlParts`.
- Trên 9d0cef85: clippy, `cargo test` cả workspace trừ `bo-desktop` và bỏ các test `mutated_*`, typecheck, lint: qua. Vitest qua, trừ
  test SOURCES.md, qua sau khi sinh lại. E2E 109/109 (`doc-*`, control, a11y, `perf-renders`, `review*`, `editing`,
  `office-feel-doc`, `file-backstage`, `mail-merge`, `fields*`); không chạy spec riêng của bảng tính, trình chiếu, PDF, `paste`, cộng tác.
- `bo-cli validate --openxml off`: 15/15 tệp hợp lệ, chỉ xét cấu trúc OPC.
- 4 commit cuối của nhánh hình gộp sau lượt kiểm trên.

## Kiểm (sau đợt hai)
- `cargo clippy --workspace --exclude bo-desktop --all-targets -- -D warnings`: sạch; sau vài sửa nhỏ cuối chỉ chạy lại cho `bo-engine`: sạch.
- `cargo test` cho `bo-model`, `bo-edit`, `bo-docx`, `bo-engine`, `bo-layout`, `bo-render`, `bo-html`, `bo-odf`, `bo-ui`, `bo-raster`, `bo-pdf`:
  qua, trừ 2 test màu biểu đồ `recommended_charts_follow_the_data`, `slide_display_list_snapshots`; hai test này cũng hỏng ở 12258291 và
  nằm trong vùng tránh. Bản cuối của `bo-model`, `bo-edit` chỉ chạy test thư viện. `fuzz_smoke`: chạy riêng phần `.docx`, qua.
- `bo-cli validate --openxml off`: 13/13 tệp do test lưu ra hợp lệ, chỉ xét cấu trúc OPC. Không gồm tệp có `clrSchemeMapping` hay khối
  dựng sẵn mới.
- Vitest: editor 656, platform 214, i18n 5, ui 270, đều qua. ESLint, typecheck, Prettier trên các tệp đã sửa: sạch.
- E2E (Chromium, WASM release): 79/79 qua, gồm `doc-*`, `review*`, `fields-controls`, `content-controls`, `mail-merge`, `editing`,
  `office-feel-doc`, `file-backstage`, `a11y*`, `perf-renders`. Không chạy các spec khác.
- `editing`, `file-backstage` cần locale UTF-8 (`LC_ALL=C.UTF-8`); thiếu thì tên tệp tải về thành "download".

## Chưa kiểm
- OpenXmlValidator (không có .NET); mở bằng Word; Windows; bản desktop Tauri (`bo-desktop` chưa biên dịch ở đây).
- Cộng tác chỉ thử giữa hai bản engine trong test Rust, chưa qua máy chủ thật hay E2E cộng tác.

## Hạn chế và phần còn lại
- DOC-CC: `w15:dataBinding` của loại khác phần lặp (văn bản định dạng) chỉ giữ nguyên; control gắn dữ liệu lồng nhau theo control ngoài;
  control quanh ô bảng hoặc hàng (không phải phần lặp) chưa đồng bộ; ảnh EMF/WMF/SVG không ghi vào nút.
- DOC-PAGE: `w:frame` của viền trang chưa vẽ (bộ vẽ chưa phân biệt mặt trong/ngoài của nét kép, không có bản đối chiếu); xuất PDF không
  qua In vẫn giữ màu trang; `clrSchemeMapping` chỉ áp cho màu chữ.
- DOC-FMT: ligature mặc định khi thiếu `w14:ligatures`, combine qua nhiều run, định dạng run bên trong ruby (thuộc `bo-text`/`bo-layout`,
  agent khác giữ); viền chuyển màu dạng toả tròn vẫn vẽ màu đầu.
- DOC-BB: kho khối người dùng chưa đồng bộ máy chủ (không được sửa `apps/server`); chưa thử trên desktop.
- BACKLOG đã cũ ở vài chỗ: phần XML, bảo vệ biểu mẫu, màu trang và chủ đề đã đồng bộ khi cộng tác từ trước (`collab_objects.rs`).
- Kiểu tự cập nhật chỉ áp trong thân văn bản.
- In vùng chọn không kèm đầu/chân trang; chưa đối chiếu với Word. Bảng rộng không co theo cột ở chế độ đọc.
- Đoạn bắt đầu bằng dấu cách (sau khi tách trong dàn ý) chưa sửa tại chỗ được.
- Lớp cho trình đọc màn hình đọc mọi trường là "Đối tượng" thay vì chữ của trường. Vùng trợ năng phải tránh, nên chỉ ghi lại.

## Chạm vào phần của phiên khác
- `bo-layout`: `style.rs` (`ListCounters::values`), `blocks.rs`, `flow.rs` (bộ lọc người sửa cho hàng và ảnh nổi), `paragraph.rs` (điều kiện
  tô nền trường), `charfx.rs` (thêm bán kính mờ của phản chiếu), dữ liệu mẫu trong `tests/`. Không đổi thuật toán dàn trang.
- `bo-odf`: `odt_write.rs`, chỉ thêm trường mới vào dữ liệu mẫu của 2 test.
- `packages/ui/src/TaskPanes.tsx`: xem mục "Lỗi có từ trước".

## Mọi tệp đã sửa
- `crates/bo-docx/src/reader.rs`
- `crates/bo-docx/src/writer.rs`
- `crates/bo-docx/tests/custom_xml.rs`
- `crates/bo-docx/tests/page_design.rs`
- `crates/bo-docx/tests/table_styles.rs`
- `crates/bo-edit/src/auto_style.rs`
- `crates/bo-edit/src/bind_controls.rs`
- `crates/bo-edit/src/blocks.rs`
- `crates/bo-edit/src/controls.rs`
- `crates/bo-edit/src/custom_xml.rs`
- `crates/bo-edit/src/design.rs`
- `crates/bo-edit/src/forms.rs`
- `crates/bo-edit/src/forms_tests.rs`
- `crates/bo-edit/src/include.rs`
- `crates/bo-edit/src/lib.rs`
- `crates/bo-edit/src/list_change.rs`
- `crates/bo-edit/src/lists.rs`
- `crates/bo-edit/src/merge.rs`
- `crates/bo-edit/src/merge/listing.rs`
- `crates/bo-edit/src/moves.rs`
- `crates/bo-edit/src/outline.rs`
- `crates/bo-edit/src/para.rs`
- `crates/bo-edit/src/picture_tools.rs`
- `crates/bo-edit/src/range_doc.rs`
- `crates/bo-edit/src/revisions.rs`
- `crates/bo-edit/src/row_controls.rs`
- `crates/bo-edit/src/section.rs`
- `crates/bo-edit/src/styles.rs`
- `crates/bo-edit/src/table.rs`
- `crates/bo-edit/src/table_look.rs`
- `crates/bo-edit/src/table_style_edit.rs`
- `crates/bo-edit/src/table_tools.rs`
- `crates/bo-edit/src/table_tools_tests.rs`
- `crates/bo-edit/src/text_moves.rs`
- `crates/bo-edit/src/text_moves_tests.rs`
- `crates/bo-edit/tests/bind_controls.rs`
- `crates/bo-engine/src/blocks/mod.rs`
- `crates/bo-engine/src/collab/mod.rs`
- `crates/bo-engine/src/collab/parts.rs`
- `crates/bo-engine/src/doc_lists.rs`
- `crates/bo-engine/src/doc_styles.rs`
- `crates/bo-engine/src/edit.rs`
- `crates/bo-engine/src/fonts.rs`
- `crates/bo-engine/src/form_shading.rs`
- `crates/bo-engine/src/include_file.rs`
- `crates/bo-engine/src/lib.rs`
- `crates/bo-engine/src/markup.rs`
- `crates/bo-engine/src/math_edit.rs`
- `crates/bo-engine/src/merge_cmd.rs`
- `crates/bo-engine/src/merge_rules_view.rs`
- `crates/bo-engine/src/notes.rs`
- `crates/bo-engine/src/perm.rs`
- `crates/bo-engine/src/print/doc.rs`
- `crates/bo-engine/src/print/mod.rs`
- `crates/bo-engine/src/print/selection.rs`
- `crates/bo-engine/src/ranges.rs`
- `crates/bo-engine/src/restrict.rs`
- `crates/bo-engine/src/security.rs`
- `crates/bo-engine/src/security_cmd.rs`
- `crates/bo-engine/src/story.rs`
- `crates/bo-engine/src/story_markup.rs`
- `crates/bo-engine/src/story_markup_tests.rs`
- `crates/bo-engine/src/text_drag.rs`
- `crates/bo-engine/src/textbox.rs`
- `crates/bo-engine/src/views.rs`
- `crates/bo-engine/src/web_formats.rs`
- `crates/bo-engine/tests/building_blocks.rs`
- `crates/bo-engine/tests/char_effects.rs`
- `crates/bo-engine/tests/collab.rs`
- `crates/bo-engine/tests/custom_xml.rs`
- `crates/bo-engine/tests/include_file.rs`
- `crates/bo-engine/tests/lists_styles.rs`
- `crates/bo-engine/tests/print_selection.rs`
- `crates/bo-engine/tests/restrict.rs`
- `crates/bo-engine/tests/track_moves.rs`
- `crates/bo-layout/src/blocks.rs`
- `crates/bo-layout/src/charfx.rs`
- `crates/bo-layout/src/flow.rs`
- `crates/bo-layout/src/paragraph.rs`
- `crates/bo-layout/src/style.rs`
- `crates/bo-layout/tests/incremental.rs`
- `crates/bo-layout/tests/word_fidelity.rs`
- `crates/bo-model/src/custom_xml/binding.rs`
- `crates/bo-model/src/custom_xml/mod.rs`
- `crates/bo-model/src/custom_xml/picture.rs`
- `crates/bo-model/src/custom_xml/sections.rs`
- `crates/bo-model/src/custom_xml/xpath.rs`
- `crates/bo-model/src/index.rs`
- `crates/bo-model/src/lib.rs`
- `crates/bo-model/src/table_style.rs`
- `crates/bo-model/src/theme_color.rs`
- `crates/bo-model/src/write.rs`
- `crates/bo-model/tests/bound_sections.rs`
- `crates/bo-odf/src/odt_write.rs`
- `crates/bo-render/src/textfx.rs`
- `docs/cloud/2026-12-26-doc-review.md`
- `packages/canvas-host/src/DocumentView.ts`
- `packages/canvas-host/src/document-view.css`
- `packages/canvas-host/src/markup.ts`
- `packages/canvas-host/src/ruleMarks.ts`
- `packages/canvas-host/test/markup.test.ts`
- `packages/canvas-host/test/rule-marks.test.ts`
- `packages/editor/src/AutoTextTip.tsx`
- `packages/editor/src/BalloonThread.tsx`
- `packages/editor/src/BlueEditor.tsx`
- `packages/editor/src/BuildingBlocks.module.css`
- `packages/editor/src/BuildingBlocks.tsx`
- `packages/editor/src/DocDialogs.tsx`
- `packages/editor/src/Editor.module.css`
- `packages/editor/src/ListDialogs.tsx`
- `packages/editor/src/ListFromCaret.tsx`
- `packages/editor/src/MergeDialogs.tsx`
- `packages/editor/src/MergeRulesDialog.tsx`
- `packages/editor/src/OtherStyles.tsx`
- `packages/editor/src/OutlineView.tsx`
- `packages/editor/src/ProtectionPanels.tsx`
- `packages/editor/src/ReadMode.tsx`
- `packages/editor/src/ReviewPanel.tsx`
- `packages/editor/src/StylesPane.tsx`
- `packages/editor/src/TableStyleDialog.tsx`
- `packages/editor/src/XmlMappingPane.tsx`
- `packages/editor/src/builtinBlocks.ts`
- `packages/editor/src/controller.ts`
- `packages/editor/src/docContextTabs.tsx`
- `packages/editor/src/fieldBraces.ts`
- `packages/editor/src/goToRevision.ts`
- `packages/editor/src/includeFile.ts`
- `packages/editor/test/auto-text-tip.test.tsx`
- `packages/editor/test/balloon-thread.test.tsx`
- `packages/editor/test/field-braces.test.ts`
- `packages/editor/test/lists.test.tsx`
- `packages/editor/test/merge-rules.test.tsx`
- `packages/editor/test/table-style-dialog.test.tsx`
- `packages/editor/test/views.test.tsx`
- `packages/editor/test/xml-mapping.test.tsx`
- `packages/i18n/src/locales/en-US.json`
- `packages/i18n/src/locales/vi-VN.json`
- `packages/platform/src/buildingBlocks.ts`
- `packages/platform/src/customXml.ts`
- `packages/platform/src/docLists.ts`
- `packages/platform/src/docStyles.ts`
- `packages/platform/src/index.ts`
- `packages/platform/src/mailMerge.ts`
- `packages/platform/src/security.ts`
- `packages/platform/src/types.ts`
- `packages/platform/src/views.ts`
- `packages/ui/src/TaskPanes.tsx`
- `packages/ui/test/taskPanes.test.tsx`
- `tests/e2e/specs/doc-controls-data.spec.ts`
- `tests/e2e/specs/doc-include.spec.ts`
- `tests/e2e/specs/doc-review-lists.spec.ts`
- `tests/e2e/specs/doc-views.spec.ts`
- `tests/e2e/specs/docRibbon.ts`
- `tests/e2e/specs/mail-merge.spec.ts`
