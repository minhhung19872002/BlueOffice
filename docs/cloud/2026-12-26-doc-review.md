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

## Kiểm
- `cargo clippy --workspace --exclude bo-desktop --all-targets -- -D warnings`: sạch.
- `cargo test -p bo-edit -p bo-engine`: qua, trừ 2 test màu biểu đồ `recommended_charts_follow_the_data`, `slide_display_list_snapshots`;
  hai test này cũng hỏng ở 12258291 và nằm trong vùng tránh.
- `bo-cli validate`: 12/12 tệp do test lưu ra hợp lệ (chỉ cấu trúc OPC). Lấy tệp: đặt `BO_KEEP_DOCX=<thư mục>` khi chạy test.
- Vitest: editor 648, canvas-host 58, platform 214, i18n 5, đều qua. ESLint, Prettier, typecheck sạch.
- E2E (Chromium, WASM release), qua: `mail-merge`, `doc-include`, `doc-review-lists`, `doc-views`, `doc-styles`, `review`,
  `review-markup`, `review-structure`, `fields`, `doc-features`, `doc-word-feel`, `doc-building-blocks`, `editing`, `file-backstage`,
  `office-feel-doc`, `a11y`, `a11y-keyboard`, `a11y-mirror`, `perf-renders`. Không chạy các spec khác.
- E2E lỗi chập chờn có từ trước: `fields-controls` "Shift+F9 shows the code of the field at the caret only" (đếm 2 từ thay vì 3 khi gõ
  nhanh): 12/18 lần hỏng ở 12258291, 9/18 lần ở nhánh này. Chưa sửa.
- `editing`, `file-backstage` cần locale UTF-8 (`LC_ALL=C.UTF-8`); thiếu thì tên tệp tải về thành "download".

## Chưa kiểm
- OpenXmlValidator (không có .NET); mở bằng Word; Windows; bản desktop Tauri (`bo-desktop` chưa biên dịch ở đây).
- Cộng tác nhiều người với các lệnh mới.

## Hạn chế và phần còn lại
- Kiểu dựng sẵn trong thẻ Table Design là định dạng trực tiếp, không tạo kiểu bảng, nên không hiện trong danh sách kiểu bảng.
- Sửa phần của kiểu bảng chưa đồng bộ khi cộng tác (`table_parts` không được tuần tự hoá). Organizer chép kiểu danh sách mất `styleLink`.
- Kiểu tự cập nhật chỉ áp trong thân văn bản.
- In vùng chọn không kèm đầu/chân trang; chưa đối chiếu với Word. Bảng rộng không co theo cột ở chế độ đọc.
- Đoạn bắt đầu bằng dấu cách (sau khi tách trong dàn ý) chưa sửa tại chỗ được.
- Lớp cho trình đọc màn hình đọc mọi trường là "Đối tượng" thay vì chữ của trường. Vùng trợ năng phải tránh, nên chỉ ghi lại.
- Khi gộp: thêm `listDefinition` và `tableStyleParts` vào `DOC_QUERY_COMMANDS` (vùng tránh nên chưa thêm).

## Chạm vào phần của phiên khác
- `bo-layout`: `style.rs` (`ListCounters::values`), `blocks.rs`, `flow.rs` (bộ lọc người sửa cho hàng và ảnh nổi), dữ liệu mẫu trong `tests/`.
- `bo-odf`: `odt_write.rs`, chỉ thêm trường mới vào dữ liệu mẫu của 2 test.

## Mọi tệp đã sửa
- `crates/bo-docx/src/reader.rs`
- `crates/bo-docx/src/writer.rs`
- `crates/bo-docx/tests/table_styles.rs`
- `crates/bo-edit/src/auto_style.rs`
- `crates/bo-edit/src/include.rs`
- `crates/bo-edit/src/lib.rs`
- `crates/bo-edit/src/list_change.rs`
- `crates/bo-edit/src/lists.rs`
- `crates/bo-edit/src/merge.rs`
- `crates/bo-edit/src/merge/listing.rs`
- `crates/bo-edit/src/moves.rs`
- `crates/bo-edit/src/outline.rs`
- `crates/bo-edit/src/para.rs`
- `crates/bo-edit/src/range_doc.rs`
- `crates/bo-edit/src/revisions.rs`
- `crates/bo-edit/src/section.rs`
- `crates/bo-edit/src/styles.rs`
- `crates/bo-edit/src/table_style_edit.rs`
- `crates/bo-edit/src/text_moves.rs`
- `crates/bo-edit/src/text_moves_tests.rs`
- `crates/bo-engine/src/doc_lists.rs`
- `crates/bo-engine/src/doc_styles.rs`
- `crates/bo-engine/src/edit.rs`
- `crates/bo-engine/src/fonts.rs`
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
- `crates/bo-engine/tests/include_file.rs`
- `crates/bo-engine/tests/lists_styles.rs`
- `crates/bo-engine/tests/print_selection.rs`
- `crates/bo-engine/tests/restrict.rs`
- `crates/bo-engine/tests/track_moves.rs`
- `crates/bo-layout/src/blocks.rs`
- `crates/bo-layout/src/flow.rs`
- `crates/bo-layout/src/style.rs`
- `crates/bo-layout/tests/incremental.rs`
- `crates/bo-layout/tests/word_fidelity.rs`
- `crates/bo-model/src/lib.rs`
- `crates/bo-model/src/table_style.rs`
- `crates/bo-model/src/write.rs`
- `crates/bo-odf/src/odt_write.rs`
- `packages/canvas-host/src/DocumentView.ts`
- `packages/canvas-host/src/document-view.css`
- `packages/canvas-host/src/markup.ts`
- `packages/canvas-host/src/ruleMarks.ts`
- `packages/canvas-host/test/markup.test.ts`
- `packages/canvas-host/test/rule-marks.test.ts`
- `packages/editor/src/BalloonThread.tsx`
- `packages/editor/src/BlueEditor.tsx`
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
- `packages/editor/src/docContextTabs.tsx`
- `packages/editor/src/goToRevision.ts`
- `packages/editor/src/includeFile.ts`
- `packages/editor/test/balloon-thread.test.tsx`
- `packages/editor/test/lists.test.tsx`
- `packages/editor/test/merge-rules.test.tsx`
- `packages/editor/test/table-style-dialog.test.tsx`
- `packages/editor/test/views.test.tsx`
- `packages/i18n/src/locales/en-US.json`
- `packages/i18n/src/locales/vi-VN.json`
- `packages/platform/src/docLists.ts`
- `packages/platform/src/docStyles.ts`
- `packages/platform/src/index.ts`
- `packages/platform/src/mailMerge.ts`
- `packages/platform/src/security.ts`
- `packages/platform/src/types.ts`
- `packages/platform/src/views.ts`
- `tests/e2e/specs/doc-include.spec.ts`
- `tests/e2e/specs/doc-review-lists.spec.ts`
- `tests/e2e/specs/doc-views.spec.ts`
- `tests/e2e/specs/docRibbon.ts`
- `tests/e2e/specs/mail-merge.spec.ts`
- `docs/cloud/2026-12-26-doc-review.md`
