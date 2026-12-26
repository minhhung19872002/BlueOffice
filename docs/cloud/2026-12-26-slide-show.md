# BlueSlide: trình chiếu, ghi hình, trang cái, xuất tệp (phiên cloud 2026-12-26)

Nhánh `wip/cloud-slide-show`, gốc `12258291`. Máy Linux, không có Windows, PowerPoint hay .NET: chưa so với PowerPoint và chưa chạy OpenXmlValidator cho mục nào dưới đây.

## Đã làm

### SLIDE-SHOW-001
- Đã có sẵn trước phiên: thuyết minh tự phát trong cửa sổ trình chiếu chính, liên kết tới trình chiếu tùy chỉnh.
- Nét vẽ giữ lại khi thoát là đối tượng mực InkML (`p:contentPart` + `ppt/ink/inkN.xml`), không còn là hình tự do. Test: `slide_present.rs::kept_ink_becomes_ink_objects`, E2E `slide-show-tools.spec.ts` (kỳ vọng cũ `<a:custGeom>` đổi theo yêu cầu này).
- Màn hình người xem: nhận nét đang vẽ và nét đã có khi mở muộn, theo cài đặt thuyết minh. Thanh cuộn ở chế độ duyệt đi theo thứ tự phát. Test: `audienceShow.test.tsx` (7), E2E `slide-show-more.spec.ts`.
- Thoát từ màn hình kết thúc quay về slide cuối của thứ tự phát, không phải slide cuối tệp.

### SLIDE-REC-001
- Nét vẽ đã ghi phát lại từng điểm theo thời gian ghi, trong trình chiếu và trong video. Sửa kèm: trước đây nét đã ghi hiện ngay từ đầu slide vì đối tượng mực không được tách lớp. Nét bị xoay hoặc lật, hay có thêm hiệu ứng khác, vẫn hiện cả hình một lần.
- Lệnh "Chỉ ghi lại trang này" (`show.recordSlide`, menu Ghi). Khi ghi lại, slide phát với các lần bấm gốc và không có bản ghi cũ (lệnh engine `recordingShow`).
- Xóa thời gian trả lại cách bắt đầu của hiệu ứng, kể cả sau khi lưu và mở lại. Cách bắt đầu gốc nằm trong phần mở rộng riêng của slide (`p:extLst`). Bản ghi tạo trước thay đổi này không có dữ liệu đó nên không khôi phục được.
- Tự chuyển trang trừ thời gian hiệu ứng đã chạy (trước đây cộng thêm, slide đã ghi chạy lâu hơn lúc ghi).
- Test: `slide_record.rs` (10), `recordedShow.test.tsx` (3), E2E `slide-record.spec.ts`.

### SLIDE-MASTER-001
- Giãn dòng, khoảng cách đoạn, thụt lề và gạch đầu dòng trong trang cái ghi vào kiểu của master / layout. Test: `slide_master.rs::line_spacing_and_bullets_of_a_master_go_into_its_styles`.
- Chủ đề nhập từ `.pptx` / `.thmx` mang theo ảnh nền và ảnh trong kiểu tô; đổi chủ đề khác thì bỏ ảnh cũ; hoàn tác sau khi đóng trang cái bỏ cả phần ảnh. Test: `slide_theme_media.rs` (7).

### SLIDE-VIEW-001
- Phần đang thu gọn được lưu trong tệp (phần mở rộng riêng trong `p14:section/p14:extLst`; PowerPoint không có chỗ lưu trạng thái này). Thu gọn không phải bước hoàn tác và không đánh dấu tệp đã sửa: nó đi theo lần lưu kế tiếp. Test: `slide_views.rs::folded_sections_are_saved_with_the_deck`, E2E `slide-show-more.spec.ts`.
- Đổi hướng cho cả notes master và handout master đã có từ trước (test engine đạt); xem lỗi WASM ở dưới.

### SLIDE-EXPORT-001 / 002
- E2E xuất video chạy với bộ mã hóa thật của Chromium 159 rồi giải mã lại: kích thước, thời lượng, hình slide, có tiếng. Ca này không còn tự bỏ qua khi thiếu bộ mã hóa.
- Chromium này mã hóa được H.264, VP9, VP8, Opus nhưng không có AAC; trước đây bản xuất chọn MP4 và mất thuyết minh. Nay slide có thuyết minh thì xuất WebM + Opus khi không có AAC; không có thuyết minh thì vẫn MP4. Test: `packages/platform/test/webcodecs.test.ts`.
- Gói trình chiếu: tệp `.pptx` trong gói trỏ tới vị trí mới của media đã chép (mã hóa phần trăm); bài đang mở không đổi. Test: `slide_export.rs::package_copies_local_linked_clips_only`.

## Kết quả kiểm
- `bo-engine`: 564 test thư viện và mọi tệp test slide đạt, trừ `slides::slide_display_list_snapshots`. Test này lỗi y hệt trên `12258291` (màu biểu đồ trong `slide-edit-charts-existing-1`), không sửa.
- `bo-pptx`: đạt. Clippy (`bo-engine`, `bo-pptx`), `cargo fmt`, `pnpm typecheck`, vitest `slide-editor`, `platform`, `i18n`: đạt.
- E2E, chạy từng spec: `slide-show-more` (4), `slide-record` (3), `slide-show-tools` (3), `slide-show-media`, `slide-zoom`, `slide-actions`, `slide-captions`, `slide-anim-build`, `slide-anim-text-paths` đạt. `slide-views` lỗi một ca (dưới đây).
- `bo-cli validate --openxml off` (chỉ cấu trúc OPC): tệp ghi hình 9/9, dạng xem và gói 6/6, chủ đề 6/6 hợp lệ.

## Lỗi thấy nhưng không sửa
- `slide-views.spec.ts` "sections: add, rename…": mở handout master trên web làm WASM panic (`Lỗi: unreachable`). Nguyên nhân: `today_mdy` ở `slide_edit/page_master.rs:388` gọi `SystemTime::now()`, không có trên `wasm32-unknown-unknown`. Có từ trước, thuộc spec đỏ giao cho phiên khác. Tới khi sửa, đổi hướng handout master chưa dùng được trên web với bài chưa có handout master.
- Lưu chủ đề ra `.thmx` (`Engine::theme_file`) không ghi ảnh của chủ đề.

## Chưa kiểm, còn lại
- MP4 + AAC (trình duyệt này không có AAC), desktop Tauri, hai màn hình thật, Presentation API, micro và camera thật (E2E dùng thiết bị giả).
- Nhập chủ đề có ảnh qua giao diện: mới test ở engine.
- Màn hình người xem mở trong lúc đang ghi lại một slide vẫn dùng bản ghi cũ của slide đó.
- Web và desktop chưa chép media liên kết vào gói (chỉ `bo-cli convert --to zip` đọc được tệp ngoài).
- Không thêm bộ mã hóa video cho server hay desktop (chờ chọn giấy phép).

## Tệp đã sửa
- `crates/bo-engine/src/lib.rs`
- `crates/bo-engine/src/slide_edit/ink.rs`
- `crates/bo-engine/src/slide_edit/master.rs`
- `crates/bo-engine/src/slide_edit/mod.rs`
- `crates/bo-engine/src/slide_edit/picture.rs`
- `crates/bo-engine/src/slide_edit/present.rs`
- `crates/bo-engine/src/slide_edit/record.rs`
- `crates/bo-engine/src/slide_edit/record_ink.rs`
- `crates/bo-engine/src/slide_edit/record_timing.rs`
- `crates/bo-engine/src/slide_edit/sections.rs`
- `crates/bo-engine/src/slide_edit/show.rs`
- `crates/bo-engine/src/slide_edit/text.rs`
- `crates/bo-engine/src/slide_edit/theme_media.rs`
- `crates/bo-engine/src/slide_edit/video.rs`
- `crates/bo-engine/src/slide_edit/views.rs`
- `crates/bo-engine/src/slide_export/package.rs`
- `crates/bo-engine/src/variant.rs`
- `crates/bo-engine/tests/slide_export.rs`
- `crates/bo-engine/tests/slide_master.rs`
- `crates/bo-engine/tests/slide_present.rs`
- `crates/bo-engine/tests/slide_record.rs`
- `crates/bo-engine/tests/slide_theme_media.rs`
- `crates/bo-engine/tests/slide_views.rs`
- `crates/bo-pptx/src/lib.rs`
- `crates/bo-pptx/src/render.rs`
- `docs/cloud/2026-12-26-slide-show.md`
- `packages/i18n/src/locales/en-US.json`
- `packages/i18n/src/locales/vi-VN.json`
- `packages/platform/src/slideShow.ts`
- `packages/platform/src/slideViews.ts`
- `packages/platform/src/types.ts`
- `packages/platform/src/webcodecs.ts`
- `packages/platform/test/webcodecs.test.ts`
- `packages/slide-editor/src/AudienceView.tsx`
- `packages/slide-editor/src/BlueSlideEditor.tsx`
- `packages/slide-editor/src/ShowStage.tsx`
- `packages/slide-editor/src/SlideEditor.module.css`
- `packages/slide-editor/src/audience.ts`
- `packages/slide-editor/src/browseShow.module.css`
- `packages/slide-editor/src/browseShow.tsx`
- `packages/slide-editor/src/exportVideo.tsx`
- `packages/slide-editor/src/recordHelpTabs.tsx`
- `packages/slide-editor/src/recordedInk.ts`
- `packages/slide-editor/src/sections.tsx`
- `packages/slide-editor/src/showMedia.tsx`
- `packages/slide-editor/src/video/export.ts`
- `packages/slide-editor/test/audienceShow.test.tsx`
- `packages/slide-editor/test/recordedShow.test.tsx`
- `packages/slide-editor/test/views.test.tsx`
- `tests/e2e/specs/slide-record.spec.ts`
- `tests/e2e/specs/slide-show-more.spec.ts`
- `tests/e2e/specs/slide-show-tools.spec.ts`
- `tests/e2e/specs/slideRibbon.ts`
