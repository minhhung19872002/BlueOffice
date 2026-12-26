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
| Edit Points | Sửa điểm, đoạn và tay nắm cong của hình (chuột hoặc phím); hình học ở `bo-engine/src/point_edit.rs`, BlueSlide dùng chung | `doc_points.rs` (5), `edit-points.test.tsx`, E2E `doc-edit-points` (2) |
| Edit Wrap Points | Sửa đường bao chữ (`wp:wrapPolygon`), cùng giao diện với Edit Points | như trên |
| Cỡ, vị trí theo % | Theo trang, lề, lề trái / phải / trên / dưới (`wp14:sizeRel*`, `pctPos*Offset`); đổi khổ trang thì hình đổi theo trong cùng bước hoàn tác | `doc_relative_size.rs` (5), E2E `doc-relative-size` |
| Khoá tỉ lệ | Đọc, ghi `a:graphicFrameLocks`; hình mặc định không khoá, ảnh theo tệp | như trên, `shape-format.test.tsx` |
| Tô hoạ tiết | 48 mẫu của chuẩn (`a:pattFill`), màu trước / màu nền, xem trước, đánh dấu mẫu đang dùng | `doc_shape_fills.rs` (3), `shape-format.test.tsx`, E2E `doc-shape-fills` |
| Tô ảnh từ tệp | Lệnh có từ trước; nay có ca E2E: chọn tệp, hoàn tác, làm lại, lưu, mở lại | E2E `doc-shape-fills` |
| Bàn phím | Xem mục dưới | `object-keys.test.ts` (7), E2E `a11y-keyboard`, `a11y` |

Ảnh: `docs/cloud/img/doc-pattern-fill.png`, `doc-edit-points.png`, `doc-relative-size.png`.

## Bàn phím thay cho kéo chuột

| Chuột | Bàn phím |
|---|---|
| Kéo để vẽ hình đã chọn | Enter: chèn cỡ mặc định tại con trỏ (thanh trạng thái có gợi ý) |
| Kéo hình | Mũi tên: 6 pt; Ctrl + mũi tên: 0,75 pt |
| Kéo tay nắm cỡ | Shift + mũi tên (lên: cao thêm; ảnh giữ tỉ lệ), hoặc hộp thoại Layout |
| Kéo tay nắm xoay | Alt + ← / →: 15°, hoặc hộp thoại Layout |
| Bấm vào chữ của hộp chữ | Enter |
| Bấm ra ngoài hình | Esc |
| Kéo điểm (Edit Points, Edit Wrap Points) | Tab chọn điểm, mũi tên dời, Insert / Delete, Esc xong |
| Chọn ô trong bảng hình, bảng tô | Mũi tên đi theo hàng, cột |

Chỉ áp dụng cho hình nổi; đối tượng nằm cùng dòng chữ vẫn để phím cho con trỏ văn bản.

## Lỗi có sẵn đã sửa

- Độ trong suốt của tô chuyển màu / ảnh bị tính hai lần trên màn hình cho tới khi mở lại tệp.
- Menu Shapes mở bằng bàn phím không nhận tiêu điểm nên không tới được các hình.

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

### Đợt 2 (sửa điểm, phần trăm, hoạ tiết, bàn phím)

- `cargo test` bo-drawingml, bo-model, bo-docx, bo-layout, bo-render, bo-pptx: qua. bo-engine đầy đủ: chỉ hai test đỏ
  nêu trên, vẫn đỏ như bản gốc. bo-edit chạy ở mục phần trăm: qua. clippy và fmt: sạch.
- vitest: editor 673, ui 269, platform 218 (có parity native / WASM), script 164, hosted 72, canvas-host 57, i18n 5: qua.
  slide-editor 381: một ca ("without an ODF policy…") đỏ một lần khi máy đang chạy cargo, chạy riêng tệp đó qua 41/41.
- typecheck toàn kho, eslint: sạch.
- E2E qua: `doc-shape-fills` 2, `doc-edit-points` 2, `doc-relative-size` 1, `doc-shape-format` 4, `doc-picture-format` 3,
  `a11y`, `a11y-keyboard`, `doc-word-feel`, `review-structure`, `doc-pictures`, `perf-renders`.
  `ribbon-labels`: vẫn đỏ đúng ba ca nêu trên. `doc-features` không chạy lại.
- `bo-cli validate` (cấu trúc OPC) trên 4 tệp E2E lưu ra (điểm, phần trăm, hoạ tiết, ảnh): 0 lỗi.

### Đợt 3 (gộp Draw và main, hai ca E2E đỏ trên CI)

- Gộp `wip/cloud-doc-draw` (`e7a8e322`) rồi `main` (`bd9cb3a8`): không có xung đột, locale không trùng khoá.
- `ribbon-context.spec.ts:173`: lỗi sản phẩm. Hộp chữ không tô chỉ có phương trình bị coi là rỗng, cú bấm đi xuyên qua nên
  tab Phương trình không hiện. Sửa ở `slide_edit/hit.rs`, test `an_unfilled_box_holding_an_equation_is_met_by_a_click`.
  Bấm vào chỗ trống trong hộp có phương trình nay cũng chọn hộp đó.
- `sheet-frames-excel.spec.ts:166`: test cũ. Chèn biểu đồ đã tách thành hộp thoại kiểu và hộp thoại dữ liệu
  (`slide-chartex.spec.ts` đã theo). Sửa các bước, giữ mọi điều kiện kiểm và thêm hai điều kiện.
- Hai ca trên chạy lặp 5 lần, không thử lại: 10/10 qua.
- Lỗi sản phẩm tìm thấy khi chạy `doc-include`: bật "chỉ đọc" hoặc "chỉ nhận xét" xong gõ tiếp ngay một ký tự thì ký tự vẫn vào
  tài liệu, vì nó nhập vào bước hoàn tác của từ gõ trước. Sửa ở `restrict.rs`, test
  `typing_on_after_the_restriction_started_is_refused` (đỏ khi chưa sửa).
- `a11y-keyboard`: hai ca BlueDoc đợi ribbon nhận tài liệu mới rồi mới dùng phím.
- `cargo test` bo-model, bo-drawingml, bo-docx, bo-pptx, bo-edit, bo-layout, bo-render, bo-odf, bo-cli, bo-engine: qua hết, kể cả hai test
  biểu đồ trước đây đỏ (main đã sửa). clippy toàn workspace (trừ bo-desktop, bo-native-win): sạch.
- vitest mọi gói, typecheck, lint: qua (chạy sau gộp, trước hai sửa engine; các sửa đó không đổi TypeScript).
- E2E `doc-*`, `office-behaviour-doc`, `ribbon-labels`, `ribbon-context`, `a11y*`, `slide-chartex`, `sheet-frames*`: 179 qua, 7 đỏ,
  không thử lại (CI cho thử lại một lần):
  - `a11y-keyboard` "BlueDoc keyboard walkthrough": đã sửa như trên, sau đó 6/6 qua.
  - `ribbon-labels` "Go To moves…", "Font set as default…": đỏ như ở các đợt trước; trên CI của main thì qua.
  - `doc-features` "font picker…": chập chờn như đã ghi ở đợt 1.
  - `doc-word-feel` "Ctrl+drag…": chạy lặp 6/6 qua. `office-behaviour-doc` "double click…", "Tab at the start…": 5/6 qua. Ba test này
    đo vị trí con trỏ ngay sau khi gõ, không đợi engine trả lời. Chưa sửa; chưa so được với bản main dựng tại đây.
- Sau đó gộp tiếp `main` (`5a18d92`) thành `28ee35b`: một xung đột ở `bo-docx/src/reader.rs` (main đổi `name()` sang trả lát cắt),
  gỡ tay, giữ cả hai phía. Kết quả trên bản này:
  - `cargo test` bo-model, bo-docx, bo-pptx, bo-edit, bo-layout, bo-opc, bo-xlsx, bo-sheet, bo-formula, bo-query, bo-cli, bo-engine: qua hết;
    clippy, typecheck, lint: sạch.
  - vitest: đỏ 1, `packages/ui/test/icons.test.tsx` "SOURCES.md lists the origin of every icon" (thiếu dòng `view.ownView` do main mang
    sang; main đã sửa ở `654f0f2`). `pnpm test` dừng ở gói đỏ đầu tiên, nên các gói chạy sau nó chưa được chạy lại trên bản này.
  - E2E cùng bộ, thử lại một lần như CI: 181 qua, 2 chập chờn, 3 đỏ. Hai ca CI chạy lặp 5 lần: 10/10 qua.
  - Đỏ: `office-behaviour-doc` "a drag past the first word…" (lặp lại 5/5 đỏ), "font size: Ctrl+]…" (3/5 đỏ),
    `ribbon-labels` "Font set as default…" (2/5 đỏ). Chập chờn: `ribbon-labels` "Go To…", `office-behaviour-doc` "line spacing…".
  - "a drag past…": `pointAt` của test đọc vị trí con trỏ khi các phím vừa bấm chưa xử lý xong (đo: tới 100 ms sau phím cuối con trỏ
    mới tới nơi; từng phím riêng mất 2–4 ms). Lỗi của test, chưa sửa.
  - "font size…": bấm Ctrl+Shift+> ngay sau khi nhập cỡ 14 thì ra 14 thay vì 16. Khớp với việc `format.growStep` tính từ cỡ đang hiện (13)
    khi lệnh trước chưa xong, tức có thể là lỗi sản phẩm. Chưa chứng minh bằng bản sửa, chưa sửa.
  - "Font set as default…", "Go To…": chưa rõ nguyên nhân. Nhập cỡ 20 rồi Enter trong một test riêng thì đúng 10/10.
- `copy-in-flight` (BlueSlide) đỏ khi chạy thử, đã có người làm nên không đụng tới.

## Chưa kiểm

- OpenXmlValidator: máy không có .NET.
- Bản desktop Tauri: chưa dựng, chưa chạy; dùng chung `packages/editor` và `bo-engine`.
- Mở tệp trong Microsoft Word thật.
- Nút lật, đưa lên trước / ra sau: có sẵn từ trước, không có ca E2E mới riêng.
- Tệp có cỡ / vị trí theo % và tô hoạ tiết chưa mở thử bằng Word; mới kiểm cấu trúc OPC và mở lại bằng BlueDoc.

## Lưu ý khi gộp

- `DOC_QUERY_COMMANDS` không bị sửa. Ba lệnh hỏi mới nằm ở `packages/platform/src/drawingQueries.ts`
  (`DRAWING_QUERY_COMMANDS`), dùng trong `hosted/readonly.ts`, `script/recorder.ts`, `editor/repeat.ts`.
- `PicturePositionDialog` và `DrawingSizeDialog` trong `DocDialogs.tsx` được thay bằng `shapeFormat/LayoutDialog.tsx`.
- `slide_edit/freeform.rs` của BlueSlide nay gọi `point_edit.rs` dùng chung (hành vi giữ nguyên, test slide cũ qua).
- `pattern.rs` chuyển từ `bo-pptx` sang `bo-drawingml`; `bo_pptx::pattern` vẫn dùng được (xuất lại).
- `controller.ts`: một dòng gọi `objectInput` ở đầu xử lý phím, sau Esc của công cụ vẽ. Selection Pane chọn hình thì các
  phím trên cũng tác dụng lên hình đó.

## Còn lại

- Hoạ tiết ảnh (texture: gỗ, giấy…) cho tô hình.
- Bảng chuyển màu vẽ mẫu bằng màu mặc định, không theo màu hiện tại của hình; kết quả áp dụng thì đúng.
- Ô mẫu phản chiếu của WordArt dùng `-webkit-box-reflect`: Firefox không hiện phản chiếu trong ô mẫu.

## Tệp đã sửa

- `crates/bo-docx/src/reader.rs`
- `crates/bo-docx/src/shape.rs`
- `crates/bo-docx/src/shapestyle.rs`
- `crates/bo-docx/src/writer.rs`
- `crates/bo-drawingml/src/geom.rs`
- `crates/bo-drawingml/src/lib.rs`
- `crates/bo-drawingml/src/pattern.rs`
- `crates/bo-drawingml/tests/presets.rs`
- `crates/bo-edit/src/lib.rs`
- `crates/bo-edit/src/picture_tools.rs`
- `crates/bo-engine/src/doc_drawing_layout.rs`
- `crates/bo-engine/src/doc_drawing_steps.rs`
- `crates/bo-engine/src/doc_objects.rs`
- `crates/bo-engine/src/doc_picture.rs`
- `crates/bo-engine/src/doc_points.rs`
- `crates/bo-engine/src/doc_preview.rs`
- `crates/bo-engine/src/doc_shapestyle.rs`
- `crates/bo-engine/src/edit.rs`
- `crates/bo-engine/src/lib.rs`
- `crates/bo-engine/src/nav.rs`
- `crates/bo-engine/src/point_edit.rs`
- `crates/bo-engine/src/slide_edit/freeform.rs`
- `crates/bo-engine/src/slide_export/svg.rs`
- `crates/bo-engine/src/story.rs`
- `crates/bo-engine/src/textbox.rs`
- `crates/bo-engine/tests/doc_points.rs`
- `crates/bo-engine/tests/doc_relative_size.rs`
- `crates/bo-engine/tests/doc_shape_fills.rs`
- `crates/bo-engine/tests/doc_shape_layout.rs`
- `crates/bo-layout/src/lib.rs`
- `crates/bo-layout/src/shapestyle.rs`
- `crates/bo-layout/src/types.rs`
- `crates/bo-layout/src/warpfx.rs`
- `crates/bo-model/src/lib.rs`
- `crates/bo-model/src/relative.rs`
- `crates/bo-model/src/shape_style.rs`
- `crates/bo-model/src/write.rs`
- `crates/bo-pptx/src/lib.rs`
- `crates/bo-render/src/lib.rs`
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
- `packages/editor/src/shapeFormat/EditPoints.tsx`
- `packages/editor/src/shapeFormat/EditShapeEntries.tsx`
- `packages/editor/src/shapeFormat/LayoutDialog.tsx`
- `packages/editor/src/shapeFormat/ShapesGallery.tsx`
- `packages/editor/src/shapeFormat/catalog.ts`
- `packages/editor/src/shapeFormat/gridKeys.ts`
- `packages/editor/src/shapeFormat/livePreview.tsx`
- `packages/editor/src/shapeFormat/looks.ts`
- `packages/editor/src/shapeFormat/objectKeys.ts`
- `packages/editor/src/shapeFormat/panels.tsx`
- `packages/editor/src/shapeFormat/shapeFormat.module.css`
- `packages/editor/src/store.ts`
- `packages/editor/test/doc-ribbon-tabs.test.tsx`
- `packages/editor/test/edit-points.test.tsx`
- `packages/editor/test/object-keys.test.ts`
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
- `tests/e2e/specs/a11y-keyboard.spec.ts`
- `tests/e2e/specs/a11y.spec.ts`
- `tests/e2e/specs/doc-edit-points.spec.ts`
- `tests/e2e/specs/doc-relative-size.spec.ts`
- `tests/e2e/specs/doc-shape-fills.spec.ts`
- `tests/e2e/specs/doc-shape-format.spec.ts`
- `tests/e2e/specs/doc-word-feel.spec.ts`
- `tests/e2e/specs/docShapes.ts`
- `tests/e2e/specs/ribbon-labels.spec.ts`
- `crates/bo-engine/src/slide_edit/hit.rs`
- `crates/bo-engine/src/restrict.rs`
- `crates/bo-engine/tests/restrict.rs`
- `crates/bo-engine/tests/slide_office_feel.rs`
- `tests/e2e/specs/sheet-frames-excel.spec.ts`
- `crates/bo-engine/tests/snapshots/`: 12 snapshot slide có hình đám mây

## Chưa xong (dừng theo yêu cầu, làm tiếp trên máy)

- `office-behaviour-doc` "a drag past the first word…" (`:166`): chưa xong. Test đọc con trỏ sớm; chưa kiểm sản phẩm có dùng hình học cũ
  khi bấm hoặc kéo ngay sau phím hay không.
- `office-behaviour-doc` "font size…" (`:276`): chưa xong. Nghi `format.growStep` / `shrinkStep` tính từ cỡ cũ khi lệnh trước chưa xong.
- `ribbon-labels` "Font set as default…" (`:1752`), "Go To…" (`:665`): chưa xong, chưa rõ nguyên nhân.
- vitest: các gói chạy sau `packages/ui` chưa chạy lại trên bản gộp `28ee35b`.
