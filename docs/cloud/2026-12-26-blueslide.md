# BlueSlide – vòng song song 2026-12-26

Nền: `12258291`. Nguồn: `docs/parity/office-behaviour-slide.md` dòng 30, 39, 56, 62, 68, 76.
Không có ứng dụng tham chiếu ở máy này: mọi hành vi dưới đây theo tài liệu, **chưa đo** với bản tham chiếu.

## Đã làm

| Mục | Kiểm thử |
| --- | --- |
| Ctrl+D sau khi dời bản sao: lặp lại đúng khoảng dời (đổi vùng chọn thì về 12 pt) | `slide_typing.rs` `duplicate_goes_on_with_the_distance_of_the_last_copy`; E2E `slide-typing.spec.ts` |
| Ctrl khi kéo nút đổi cỡ: giữ tâm; thêm Shift: giữ tỉ lệ (`resizeCenter`) | `ctrl_sizes_around_the_centre`, `geom::resize_around_the_centre`; E2E |
| Tự sửa khi gõ (dùng `bo_edit::autocorrect` như BlueDoc, chung tuỳ chọn đã lưu), cả ô bảng, danh sách "1." / "*", liên kết; Ctrl+Z chỉ bỏ phần sửa và học ngoại lệ; Xem lại › Chính tả ▾ › Tuỳ chọn tự động sửa | 6 ca trong `slide_typing.rs`, 2 ca trong `slide_edit::autocorrect`; E2E 3 ca (có ca gõ nhanh hơn engine) |
| Ctrl+Y không còn gì để làm lại thì lặp lệnh cuối, như F4 | `textKeys.test.ts`; E2E |
| Tab giữa đoạn gõ ký tự tab; đầu đoạn hoặc nhiều đoạn: đổi cấp; trong bảng: Ctrl+Tab. Bố cục, điểm dừng và lưu tab đã có sẵn | `a_tab_inside_a_text_stands_at_its_stop_and_is_saved`, `textKeys.test.ts`; E2E |
| Mũi tên lên / xuống theo dòng engine vẽ, giữ cột, Shift mở rộng | `the_lines_of_the_text_as_drawn`, `textKeys.test.ts`; E2E |

Engine: `slide_edit/autocorrect.rs`, `slide_edit/duplicate.rs` (mới). Giao diện: `textKeys.ts`, `autoCorrect.tsx` (mới).

## Lỗi CI

| Ca | Nguyên nhân | Kết quả |
| --- | --- | --- |
| `slide-views:140` | **Lỗi thật**: mở Tài liệu phát tay cái làm engine WASM dừng (`SystemTime::now()`), chỉ trên web | sửa trên `wip/cloud-slide-show` (`Engine::set_host_clock`); bản sửa riêng ở nhánh này đã gỡ, nên **ở riêng nhánh này ca vẫn đỏ** tới khi gộp |
| `slide-everyday:47` | Ctrl+M bấm khi chữ còn đang mở: ô soạn mở lại trên slide cũ | sửa |
| `slide-everyday:141` | phím gõ tới trước khi từ được chọn | sửa: phím chờ từ được chọn |
| `office-behaviour-slide:363`, `:1047` | hai Ctrl+nhấp nhanh thành nhấp đúp; nhấp sau dùng vùng chọn cũ; Ctrl+G / Ctrl+T bấm trước khi engine trả lời lệnh trước | sửa; cả tệp 36/36 |
| `copy-in-flight:59` | ca cũ: nhấp vào chữ nay đặt con trỏ, nên Ctrl+C không chép khung | sửa ca: Esc để chọn khung |
| `slide-rich:41` (CI không chạy tới) | ca cũ: nhấp vào chữ nay đặt con trỏ, bảng mới có con trỏ ở ô đầu | sửa một phần, **vẫn đỏ** ở dòng 143: sau khi mở lại, nhấp vào hộp chữ không mở chữ; chưa rõ nguyên nhân (nghi hộp va chạm của slide cũ còn dùng ngay sau khi đổi slide) |
| `ribbon-context:173` | nhấp vào phương trình không hiện thẻ Phương trình | **không đụng** (vùng tránh) |

## Chưa kiểm / còn lại

- Commit cuối (phím mất khi câu trả lời cũ được vẽ sau một lần tự sửa) **chưa biên dịch, chưa chạy**: máy hết chỗ đĩa. Lỗi thấy một lần: "wiht" thành "iht" ở `slide-typing.spec.ts:56`, các lần trước đạt. Cần chạy lại ca này và `:68` với `--repeat-each=10`.
- `slides.rs` `slide_display_list_snapshots` đỏ (màu biểu đồ trong ảnh chụp `slide-edit-charts-existing-1`), đã đỏ sẵn trên CI: vùng tránh, không sửa.
- `ribbon-context:173`: phần sau bước phương trình (mực, đối tượng nhúng) không chạy tới, chưa kiểm.
- Home / End trong đoạn xuống dòng vẫn theo ô nhập ẩn, chưa theo dòng engine vẽ.
- Chữ dọc và chữ quá 8000 ký tự: lên / xuống vẫn như cũ.
- Liên kết tự tạo bỏ qua ô bảng; `wip/cloud-slide-show` có liên kết trong ô, có thể bật sau khi gộp.
- Giao diện native (`bo-ui`) chưa nối `resizeCenter`, tự sửa và Ctrl+Y; chỉ kiểm là còn biên dịch. Ctrl+D dùng chung engine.
- Sửa tệp kiểm thử có sẵn: `slide.test.tsx` (Tab nay chỉ đổi cấp ở đầu đoạn), `copy-in-flight.spec.ts`, `slide-rich.spec.ts`.
- `office-behaviour-slide:739` cần `LC_ALL=C.UTF-8` trên máy này (tên tệp tải về có dấu).

## Tệp đã đụng (để gộp)

- `crates/bo-engine/src/ac_learn.rs`
- `crates/bo-engine/src/slide_edit/autocorrect.rs`
- `crates/bo-engine/src/slide_edit/duplicate.rs`
- `crates/bo-engine/src/slide_edit/geom.rs`
- `crates/bo-engine/src/slide_edit/mod.rs`
- `crates/bo-engine/src/slide_edit/rich.rs`
- `crates/bo-engine/src/slide_edit/text.rs`
- `crates/bo-engine/tests/slide_typing.rs`
- `packages/editor/src/index.ts`
- `packages/hosted/src/readonly.ts`
- `packages/platform/src/types.ts`
- `packages/slide-editor/src/BlueSlideEditor.tsx`
- `packages/slide-editor/src/SlideOverlay.tsx`
- `packages/slide-editor/src/autoCorrect.tsx`
- `packages/slide-editor/src/controller.ts`
- `packages/slide-editor/src/ribbonTabs.tsx`
- `packages/slide-editor/src/textKeys.ts`
- `packages/slide-editor/test/slide.test.tsx`
- `packages/slide-editor/test/textKeys.test.ts`
- `tests/e2e/specs/copy-in-flight.spec.ts`
- `tests/e2e/specs/slide-rich.spec.ts`
- `tests/e2e/specs/slide-typing.spec.ts`
