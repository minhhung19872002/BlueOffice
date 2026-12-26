# BlueDoc: Shape Format và Picture Format (web + desktop Tauri)

Nhánh `wip/cloud-doc-shapes`, gốc `12258291`. Không làm menu Align và Selection Pane.

## Đã làm

| Phần | Nội dung | Test |
|---|---|---|
| Thêm hình | Mọi hình dựng sẵn của `SHAPE_GROUPS` + 9 đường (mũi tên, gấp khúc, cong); đường vẽ theo hướng kéo, có đầu mũi tên; Change Shape dùng cùng bảng | `shape-format.test.tsx`, `object-turn.test.ts`, E2E `doc-shape-format` |
| Kiểu hình | 56 kiểu (8 loại × 7 màu), một bước hoàn tác; chỉ đổi màu chữ khi hình có chữ | `shape-format.test.tsx`, E2E |
| Tô / viền | Màu, chuyển màu sáng và tối, ảnh từ tệp, độ trong suốt; độ dày, nét đứt, mũi tên | `shape-format.test.tsx`, E2E |
| Hiệu ứng, kiểu ảnh | Dùng lệnh engine có sẵn, thêm xem trước trên trang | E2E |
| WordArt, hiệu ứng chữ, Transform | 12 kiểu đúng như engine, bóng, phản chiếu, phát sáng, uốn chữ; chữ uốn giữ viền, chuyển màu, bóng, phát sáng, phản chiếu | `warpfx` (bo-layout), `shape-format.test.tsx`, E2E |
| Xem trước | Lệnh hỏi `drawingPreview`: vẽ vùng trang sau khi áp dụng, tài liệu không đổi | `the_preview_shows_the_change_without_making_it`, E2E |
| Xoay, đổi cỡ bằng chuột | Tay nắm xoay (Shift: bước 15°), kéo cạnh / góc theo trục của hình đã xoay, bấm trúng hình đã xoay | `object-turn.test.ts`, `a_turned_shape_is_hit_where_it_is_seen`, E2E |
| Hộp thoại Layout | Vị trí, bao chữ, cỡ trong một bước hoàn tác (`drawingLayout` / `setDrawingLayout`); mở được từ Position, Wrap Text và Size | `doc_shape_layout.rs`, `shape-format.test.tsx`, E2E |
| Bao chữ sát | Vùng bao theo đường viền của hình | `tight_text_follows_the_outline_of_a_shape` |
| Group / Ungroup, thứ tự lớp, lật | Lệnh và nút đã có sẵn; chỉ kiểm lại Group / Ungroup | E2E |

## Lỗi có sẵn đã sửa

- Menu hiệu ứng chữ gửi tên engine không biết (`badPreset`), nên không có tác dụng.
- Ô mẫu WordArt không khớp kiểu được áp dụng.
- Định dạng hình khi con trỏ đang trong chữ của hình: Ctrl+Z hoàn tác sai thứ tự và chữ gõ tiếp làm mất
  hiệu ứng chữ (`commands_on_a_shape_with_open_text_undo_in_order`, `text_typed_after_a_text_fill_keeps_it`).
- Hình đám mây kéo rộng vẽ lệch khỏi khung (`a_stretched_path_keeps_its_arcs_together`). Hình học này dùng chung:
  12 snapshot slide và 4 biểu tượng trong `shapeIcons.json` được sinh lại; mỗi snapshot chỉ đổi các nét của đám mây.

## Kết quả kiểm

- `cargo test` cho bo-model, bo-docx, bo-layout, bo-edit, bo-engine, bo-drawingml: chỉ 2 test đỏ, đỏ y hệt trên
  `12258291` (màu biểu đồ, vùng tránh nên không sửa): `recommended_charts_follow_the_data`,
  `slide_display_list_snapshots` (ảnh `slide-edit-charts-existing-1`). Bộ đầy đủ chạy trước lần sửa cuối ở
  `doc_drawing_layout.rs` / `doc_drawing_steps.rs`; sau lần sửa đó chỉ chạy lại `doc_shape_layout` (11 qua).
- clippy `-D warnings` và `cargo fmt` cho các crate trên: sạch.
- vitest: editor 655, ui 269, platform 218, script 164, hosted 72, canvas-host 57, i18n 5: qua. Lint các gói đã sửa,
  typecheck toàn kho: sạch.
- E2E mới `doc-shape-format.spec.ts`: 4/4 qua (áp dụng, xem trước, hoàn tác, lưu .docx, mở lại, xuất PDF).
- E2E cũ đã chạy: `doc-picture-format`, `doc-pictures`, `review-structure`, `doc-word-feel`, `doc-ribbon-height`,
  `ribbon-labels`, `a11y`, `doc-features`. Còn đỏ, không do nhánh này:
  - `ribbon-labels`: "Go To moves…", "Font set as default…", "Block selection…" cũng đỏ trên bản web và WASM dựng từ
    `12258291` (hai ca đầu 2/2 lần, ca thứ ba 1/2 lần).
  - `doc-features` "font picker…": chập chờn khi máy bận (bước Format Painter + Esc); chạy riêng qua 5/5 trên cả hai bản.
- Kỳ vọng của test cũ phải đổi theo tính năng mới: 14 → 156 ô hình; 8 → 9 tay nắm (thêm tay nắm xoay, kiểm riêng);
  độ dày viền nằm trong mục Weight.
- `bo-cli validate` (cấu trúc OPC) trên hai tệp do E2E lưu: 0 lỗi.

## Chưa kiểm

- OpenXmlValidator: máy không có .NET.
- Bản desktop Tauri: chưa dựng, chưa chạy; dùng chung `packages/editor` và `bo-engine`.
- Mở tệp trong Microsoft Word thật.
- Nút lật, đưa lên trước / ra sau: có sẵn từ trước, không có ca E2E mới riêng.
- Tô hình bằng ảnh từ tệp: chưa có ca E2E (lệnh engine có test sẵn).

## Lưu ý khi gộp

- `DOC_QUERY_COMMANDS` không bị sửa. Ba lệnh hỏi mới nằm ở `packages/platform/src/drawingQueries.ts`
  (`DRAWING_QUERY_COMMANDS`), dùng trong `hosted/readonly.ts`, `script/recorder.ts`, `editor/repeat.ts`.
- `PicturePositionDialog` và `DrawingSizeDialog` trong `DocDialogs.tsx` được thay bằng `shapeFormat/LayoutDialog.tsx`.

## Còn lại

- Sửa điểm bao chữ (Edit Wrap Points), sửa điểm của hình (Edit Points).
- Cỡ theo phần trăm và vị trí tương đối theo phần trăm trong hộp thoại Layout.
- Hoạ tiết (texture) cho tô hình.
- Bảng chuyển màu vẽ mẫu bằng màu mặc định, không theo màu hiện tại của hình; kết quả áp dụng thì đúng.
- Ô mẫu phản chiếu của WordArt dùng `-webkit-box-reflect`: Firefox không hiện phản chiếu trong ô mẫu.

## Tệp đã sửa

- `crates/bo-docx/src/reader.rs`
- `crates/bo-docx/src/writer.rs`
- `crates/bo-drawingml/src/geom.rs`
- `crates/bo-drawingml/tests/presets.rs`
- `crates/bo-edit/src/picture_tools.rs`
- `crates/bo-engine/src/doc_drawing_layout.rs`
- `crates/bo-engine/src/doc_drawing_steps.rs`
- `crates/bo-engine/src/doc_picture.rs`
- `crates/bo-engine/src/doc_preview.rs`
- `crates/bo-engine/src/edit.rs`
- `crates/bo-engine/src/lib.rs`
- `crates/bo-engine/src/nav.rs`
- `crates/bo-engine/src/slide_export/svg.rs`
- `crates/bo-engine/src/story.rs`
- `crates/bo-engine/src/textbox.rs`
- `crates/bo-engine/tests/doc_shape_layout.rs`
- `crates/bo-layout/src/lib.rs`
- `crates/bo-layout/src/shapestyle.rs`
- `crates/bo-layout/src/warpfx.rs`
- `crates/bo-model/src/lib.rs`
- `crates/bo-model/src/write.rs`
- `packages/canvas-host/src/DocumentView.ts`
- `packages/canvas-host/src/document-view.css`
- `packages/canvas-host/src/index.ts`
- `packages/editor/src/BlueEditor.tsx`
- `packages/editor/src/ContextTabs.module.css`
- `packages/editor/src/DocDialogs.tsx`
- `packages/editor/src/FontControls.tsx`
- `packages/editor/src/PictureStyles.tsx`
- `packages/editor/src/ShapesMenu.tsx`
- `packages/editor/src/controller.ts`
- `packages/editor/src/docContextTabs.tsx`
- `packages/editor/src/docRibbonTabs.tsx`
- `packages/editor/src/objectHandles.ts`
- `packages/editor/src/repeat.ts`
- `packages/editor/src/shapeFormat/LayoutDialog.tsx`
- `packages/editor/src/shapeFormat/ShapesGallery.tsx`
- `packages/editor/src/shapeFormat/catalog.ts`
- `packages/editor/src/shapeFormat/livePreview.tsx`
- `packages/editor/src/shapeFormat/looks.ts`
- `packages/editor/src/shapeFormat/panels.tsx`
- `packages/editor/src/shapeFormat/shapeFormat.module.css`
- `packages/editor/src/store.ts`
- `packages/editor/test/doc-ribbon-tabs.test.tsx`
- `packages/editor/test/object-turn.test.ts`
- `packages/editor/test/raw.d.ts`
- `packages/editor/test/shape-format.test.tsx`
- `packages/hosted/src/readonly.ts`
- `packages/i18n/src/locales/en-US.json`
- `packages/i18n/src/locales/vi-VN.json`
- `packages/platform/src/drawingQueries.ts`
- `packages/platform/src/index.ts`
- `packages/platform/src/picture.ts`
- `packages/platform/src/types.ts`
- `packages/platform/test/drawingQueries.test.ts`
- `packages/script/src/recorder.ts`
- `packages/ui/src/shapeIcons.json`
- `tests/e2e/specs/doc-shape-format.spec.ts`
- `tests/e2e/specs/doc-word-feel.spec.ts`
- `tests/e2e/specs/ribbon-labels.spec.ts`
- `crates/bo-engine/tests/snapshots/`: 12 snapshot slide có hình đám mây
