# BlueSlide: trình chiếu, ghi hình, trang cái, xuất tệp (phiên cloud 2026-12-26)

Nhánh `wip/cloud-slide-show`, gốc `12258291`. Máy Linux, không có Windows, PowerPoint hay .NET: chưa so với PowerPoint và chưa chạy OpenXmlValidator cho mục nào dưới đây.

## Đã làm

### SLIDE-SHOW-001
- Đã có sẵn trước phiên: thuyết minh tự phát trong cửa sổ trình chiếu chính, liên kết tới trình chiếu tùy chỉnh.
- Nét vẽ giữ lại khi thoát là đối tượng mực InkML (`p:contentPart` + `ppt/ink/inkN.xml`), không còn là hình tự do. Test: `slide_present.rs::kept_ink_becomes_ink_objects`, E2E `slide-show-tools.spec.ts` (kỳ vọng cũ `<a:custGeom>` đổi theo yêu cầu này).
- Màn hình người xem: nhận nét đang vẽ và nét đã có khi mở muộn, theo cài đặt thuyết minh. Thanh cuộn ở chế độ duyệt đi theo thứ tự phát. Mở giữa lúc ghi lại một slide thì bỏ bản ghi cũ của slide đó. Test: `audienceShow.test.tsx`, E2E `slide-show-more.spec.ts`.
- Thoát từ màn hình kết thúc quay về slide cuối của thứ tự phát, không phải slide cuối tệp.

### SLIDE-REC-001
- Nét vẽ đã ghi phát lại từng điểm theo thời gian ghi, trong trình chiếu và trong video. Sửa kèm: trước đây nét đã ghi hiện ngay từ đầu slide vì đối tượng mực không được tách lớp. Nét bị xoay hoặc lật, hay có thêm hiệu ứng khác, vẫn hiện cả hình một lần.
- Lệnh "Chỉ ghi lại trang này" (`show.recordSlide`, menu Ghi). Khi ghi lại, slide phát với các lần bấm gốc và không có bản ghi cũ (lệnh engine `recordingShow`).
- Xóa thời gian trả lại cách bắt đầu của hiệu ứng, kể cả sau khi lưu và mở lại. Cách bắt đầu gốc nằm trong phần mở rộng riêng của slide (`p:extLst`). Bản ghi tạo trước thay đổi này không có dữ liệu đó nên không khôi phục được.
- Tự chuyển trang trừ thời gian hiệu ứng đã chạy (trước đây cộng thêm, slide đã ghi chạy lâu hơn lúc ghi).
- Test: `slide_record.rs` (10), `recordedShow.test.tsx` (3), E2E `slide-record.spec.ts`.

### SLIDE-MASTER-001
- Giãn dòng, khoảng cách đoạn, thụt lề và gạch đầu dòng trong trang cái ghi vào kiểu của master / layout. Test: `slide_master.rs::line_spacing_and_bullets_of_a_master_go_into_its_styles`.
- Chủ đề nhập từ `.pptx` / `.thmx` mang theo ảnh nền và ảnh trong kiểu tô; đổi chủ đề khác thì bỏ ảnh cũ; hoàn tác sau khi đóng trang cái bỏ cả phần ảnh. Test: `slide_theme_media.rs` (8), E2E `slide-links-zoom.spec.ts` "a theme with a picture…" (nhập `.pptx` có ảnh nền qua giao diện, lưu, xuất `.thmx`, nhập lại vào bài khác).
- Lưu `.thmx` (BlueSlide và `bo-cli convert --to thmx`) kèm ảnh của chủ đề. Test: `slide_theme_media.rs::a_saved_theme_file_holds_the_picture_of_the_theme`.
- Mở Handout Master / Notes Master trên web không còn sập: WASM không có đồng hồ, nay máy chủ web truyền giờ và múi giờ (`setHostClock`) trước mỗi lệnh slide. Test: `page_master::…::dates_come_from_the_clock_told`, E2E `slide-views.spec.ts` (6/6 đạt).

### SLIDE-VIEW-001
- Phần đang thu gọn được lưu trong tệp (phần mở rộng riêng trong `p14:section/p14:extLst`; PowerPoint không có chỗ lưu trạng thái này). Thu gọn không phải bước hoàn tác và không đánh dấu tệp đã sửa: nó đi theo lần lưu kế tiếp. Test: `slide_views.rs::folded_sections_are_saved_with_the_deck`, E2E `slide-show-more.spec.ts`.
- Đổi hướng cho cả notes master và handout master đã có từ trước (test engine đạt).

### SLIDE-EXPORT-001 / 002
- E2E xuất video chạy với bộ mã hóa thật của Chromium 159 rồi giải mã lại: kích thước, thời lượng, hình slide, có tiếng. Ca này không còn tự bỏ qua khi thiếu bộ mã hóa.
- Chromium này mã hóa được H.264, VP9, VP8, Opus nhưng không có AAC; trước đây bản xuất chọn MP4 và mất thuyết minh. Nay slide có thuyết minh thì xuất WebM + Opus khi không có AAC; không có thuyết minh thì vẫn MP4. Test: `packages/platform/test/webcodecs.test.ts`.
- Gói trình chiếu: tệp `.pptx` trong gói trỏ tới vị trí mới của media đã chép (mã hóa phần trăm); bài đang mở không đổi. Test: `slide_export.rs::package_copies_local_linked_clips_only`.

### SLIDE-ACTION-001
- Liên kết trên chữ trong ô bảng: đặt, sửa, gỡ, vùng bấm khi trình chiếu, lưu. Con trỏ nằm trong một liên kết thì hộp thoại sửa cả liên kết đó. Test: `slide_action.rs::text_of_a_table_cell_takes_links`, `the_caret_in_a_link_means_the_whole_link`, E2E `slide-links-zoom.spec.ts`.
- Menu chuột phải (hình, chữ, ảnh, bảng): Liên kết / Sửa liên kết, Mở liên kết, Bỏ liên kết. Mở theo chính sách như khi trình chiếu: trong bài thì nhảy, web và thư hỏi trước, chương trình và tệp không mở. Test: `linkMenu.test.ts`, E2E `slide-links-zoom.spec.ts`.
- `mailto:` trên desktop: chỉ nhận `subject`, `body`, `cc`, `bcc`; từ chối `attach`. Test: `shell.rs::opens_plain_mail_links`.
- Màn hình người xem: chữ liên kết đã theo đổi màu, chớp sáng và âm thanh của hành động (chỉ kêu trên màn hình ở máy khác). Test: `audienceShow.test.tsx` cho màu và chớp; phần âm thanh chưa có test. Bấm trên màn hình người xem không theo liên kết: người trình bày điều khiển.

### SLIDE-ZOOM-001
- Chọn lại các phần của thu phóng tổng quan (nút "Sửa phần tổng quan…", lệnh `zoomSummarySections`): phần giữ lại giữ tùy chọn và ảnh, một bước hoàn tác. Test: `slide_zoom.rs::the_sections_of_a_summary_zoom_are_picked_again`, `zoom.test.ts`, E2E `slide-links-zoom.spec.ts`.
- Thu phóng trong nhóm nhận tùy chọn: đã chạy sẵn, thêm test `a_zoom_in_a_group_takes_options`.
- Sửa lỗi: thu phóng tổng quan vừa di chuyển thì hình vẽ và vùng bấm vẫn ở chỗ cũ tới khi lưu. Test: `the_areas_of_a_moved_summary_zoom_follow`.
- Chế độ người trình bày: E2E bấm thu phóng, màn hình người xem đi theo và quay về. Hình thu nhỏ của phần vẫn lấy từ slide đầu của phần.

## Kết quả kiểm
- Toàn bộ test `bo-engine` và `bo-pptx`: đạt trừ hai ca, cả hai lỗi y hệt trên `12258291`, đều về biểu đồ, không sửa: `slides::slide_display_list_snapshots` (`slide-edit-charts-existing-1`) và `sheet_quick_analysis::recommended_charts_follow_the_data`.
- Clippy (`bo-engine`, `bo-pptx`), `cargo fmt`, vitest `platform` 216, `ui` 269, `i18n` 5: đạt. `slide-editor` 398: lần chạy cả bộ có 1 ca lỗi trong `slide.test.tsx` (cảnh báo bỏ macro, lúc máy đang biên dịch Rust); chạy lại riêng tệp đó đạt.
- `apps/desktop/src-tauri/src/shell.rs`: 14 test đạt khi biên dịch riêng tệp này. Cả ứng dụng desktop chưa biên dịch (máy thiếu WebKitGTK).
- E2E cả bộ web (600 ca): 574 đạt, 23 đỏ, 3 bỏ qua. Dựng lại bản web từ `12258291` và chạy lại 23 ca trên cả hai bản: 17 ca đỏ trên cả hai; 6 ca lúc đỏ lúc xanh, đạt khi chạy lại trên nhánh này (`a11y-keyboard:130`, `fields-controls:27`, `office-behaviour-slide:297`, `ribbon-labels:1782`, `sheet-grid-feel:404`, `slide-everyday:141`).
- 17 ca đỏ có sẵn: `copy-in-flight:59`, `editing:12`, `file-backstage:26`, `office-behaviour-slide:363, 739, 802`, `ribbon-context:173`, `ribbon-labels:665`, `secondary-formats:114, 169`, `sheet-frames-excel:166`, `sheet-notes:19`, `sheet-pivot-extras:45`, `sheet-shapes:237`, `sheet:22`, `slide-album:204`, `slide-everyday:47`.
- `bo-cli validate --openxml off` (chỉ cấu trúc OPC): tệp ghi hình 9/9, dạng xem và gói 6/6, chủ đề 6/6, thu phóng 9/9 hợp lệ. Với `.thmx`, lệnh này chỉ báo kiểu phần chính không phải tài liệu.

## Lỗi thấy nhưng không sửa
- `SheetEngine::theme_file` (BlueSheet) vẫn không ghi ảnh của chủ đề.
- Ảnh nền đặt riêng trên master (không nằm trong chủ đề) không đi theo `.thmx`.

## Chưa kiểm, còn lại
- MP4 + AAC (trình duyệt này không có AAC), desktop Tauri, hai màn hình thật, Presentation API, micro và camera thật (E2E dùng thiết bị giả).
- Màu, chớp sáng và âm thanh của liên kết trên màn hình người xem: mới test bằng vitest, chưa có E2E.
- Web và desktop chưa chép media liên kết vào gói (chỉ `bo-cli convert --to zip` đọc được tệp ngoài).
- Không thêm bộ mã hóa video cho server hay desktop (chờ chọn giấy phép).

## Tệp đã sửa
- `apps/desktop/src-tauri/src/shell.rs`
- `crates/bo-cli/src/main.rs`
- `crates/bo-engine/src/edit.rs`
- `crates/bo-engine/src/lib.rs`
- `crates/bo-engine/src/slide_edit/action.rs`
- `crates/bo-engine/src/slide_edit/ink.rs`
- `crates/bo-engine/src/slide_edit/master.rs`
- `crates/bo-engine/src/slide_edit/mod.rs`
- `crates/bo-engine/src/slide_edit/page_master.rs`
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
- `crates/bo-engine/src/slide_edit/zoom.rs`
- `crates/bo-engine/src/slide_edit/zoom_summary.rs`
- `crates/bo-engine/src/slide_export/package.rs`
- `crates/bo-engine/src/theme_file.rs`
- `crates/bo-engine/src/variant.rs`
- `crates/bo-engine/tests/slide_action.rs`
- `crates/bo-engine/tests/slide_export.rs`
- `crates/bo-engine/tests/slide_master.rs`
- `crates/bo-engine/tests/slide_present.rs`
- `crates/bo-engine/tests/slide_record.rs`
- `crates/bo-engine/tests/slide_theme_media.rs`
- `crates/bo-engine/tests/slide_views.rs`
- `crates/bo-engine/tests/slide_zoom.rs`
- `crates/bo-pptx/src/lib.rs`
- `crates/bo-pptx/src/render.rs`
- `crates/bo-pptx/src/zoom.rs`
- `crates/bo-wasm/src/lib.rs`
- `docs/cloud/2026-12-26-slide-show.md`
- `packages/i18n/src/locales/en-US.json`
- `packages/i18n/src/locales/vi-VN.json`
- `packages/platform/src/slideShow.ts`
- `packages/platform/src/slideViews.ts`
- `packages/platform/src/slideZoom.ts`
- `packages/platform/src/types.ts`
- `packages/platform/src/web/engine.worker.ts`
- `packages/platform/src/webcodecs.ts`
- `packages/platform/test/webcodecs.test.ts`
- `packages/slide-editor/src/AudienceView.tsx`
- `packages/slide-editor/src/BlueSlideEditor.tsx`
- `packages/slide-editor/src/ShowStage.tsx`
- `packages/slide-editor/src/SlideEditor.module.css`
- `packages/slide-editor/src/WatchView.tsx`
- `packages/slide-editor/src/audience.ts`
- `packages/slide-editor/src/browseShow.module.css`
- `packages/slide-editor/src/browseShow.tsx`
- `packages/slide-editor/src/exportVideo.tsx`
- `packages/slide-editor/src/linkMenu.ts`
- `packages/slide-editor/src/recordHelpTabs.tsx`
- `packages/slide-editor/src/recordedInk.ts`
- `packages/slide-editor/src/sections.tsx`
- `packages/slide-editor/src/showLinks.tsx`
- `packages/slide-editor/src/showMedia.tsx`
- `packages/slide-editor/src/video/export.ts`
- `packages/slide-editor/src/zoom.tsx`
- `packages/slide-editor/test/audienceShow.test.tsx`
- `packages/slide-editor/test/linkMenu.test.ts`
- `packages/slide-editor/test/recordedShow.test.tsx`
- `packages/slide-editor/test/views.test.tsx`
- `packages/slide-editor/test/zoom.test.ts`
- `packages/ui/src/contextMenus.ts`
- `tests/e2e/specs/slide-links-zoom.spec.ts`
- `tests/e2e/specs/slide-record.spec.ts`
- `tests/e2e/specs/slide-show-more.spec.ts`
- `tests/e2e/specs/slide-show-tools.spec.ts`
- `tests/e2e/specs/slideRibbon.ts`
- `tests/e2e/specs/zip.ts`
