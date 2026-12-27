# Rà soát ảnh chuẩn (baseline) với bản đối chiếu

Mỗi dòng là trang 1 của một tệp corpus có ảnh chuẩn trong `tests/fidelity/baseline` lệch hơn 0,1 % so với bản dựng nay.
Trang đó được so với chính trang ấy do Word / PowerPoint cài trên máy xuất ra PDF (tệp corpus tự sinh, không đưa PDF vào kho).

- **Điểm ảnh**: sai khác trung bình (0–255) giữa ảnh ở cỡ ảnh chuẩn và trang đối chiếu, sau khi làm mờ 1 px; ảnh chuẩn cũ → bản
  dựng nay, phông đóng gói. "gần hơn" / "bằng": cả ba mức làm mờ (0; 1; 2,5 px) không xa hơn quá 1 %.
- **Cùng bộ vẽ** (cột ghi chú, cho trang "xa hơn" hoặc "lẫn lộn"): cả ba trang vẽ từ PDF bằng một chương trình, 144 dpi, mờ 2 px,
  phông cài trên máy. Phép đo điểm ảnh ở trên so hai bộ vẽ khác nhau nên vài trang ra "xa hơn" dù chữ gần hơn nhiều.
- **Chữ**: khoảng cách trung bình (pt) từ mỗi chữ của trang đối chiếu tới chữ ấy của ta (cắt ở 20 pt), phông cài trên máy;
  bản dựng trước vòng dàn trang 18 → bản dựng nay. "Thiếu": số chữ của đối chiếu không có trong PDF của ta.
- **Kết luận** "đổi": gần hơn hoặc bằng, hoặc có lý do ghi ở cột cuối. Ảnh chuẩn của các trang "đổi" đã được thay bằng ảnh của bản dựng `1c7d01589`.

| Trang | Kết luận | Điểm ảnh | Mức | Chữ (pt) | Thiếu | Bản dựng | Ghi chú |
|---|---|---|---|---|---|---|---|
| `doc/controls-06-repeating-rows` | đổi | xa hơn | 0,38 → 0,40 | 0,15 → 0,09 |  | `ec0e1db0f` | cùng bộ vẽ: gần hơn, 0,170 → 0,165 |
| `doc/doc-chart-1` | đổi | gần hơn | 3,63 → 0,67 | 0,32 → 0,12 |  | `ec0e1db0f` |  |
| `doc/doc-chart-2` | đổi | gần hơn | 6,92 → 1,38 | 0,21 → 0,18 |  | `ec0e1db0f` |  |
| `doc/doc-chart-3` | đổi | gần hơn | 7,11 → 0,48 | 7,70 → 1,29 | 19 | `1c7d01589` |  |
| `doc/office-08-anh-trong-bang` | đổi | gần hơn | 3,53 → 1,56 | 0,14 → 0,14 |  | `ec0e1db0f` |  |
| `doc/office-22-bao-cao-bieu-do` | đổi | xa hơn | 1,39 → 1,41 | 0,15 → 0,17 |  | `ec0e1db0f` | cùng bộ vẽ: xa hơn, 0,578 → 0,622; xa hơn không đáng kể; điều phối quyết định đổi |
| `doc/office-30-so-do-du-phong` | đổi | bằng | 1,42 → 1,41 | 0,15 → 0,15 | 52 | `ec0e1db0f` |  |
| `doc/office-38-bao-cao-tai-chinh` | đổi | gần hơn | 10,80 → 3,98 | 17,42 → 0,27 |  | `ec0e1db0f` |  |
| `doc/office-39-ke-hoach-gantt` | đổi | gần hơn | 4,12 → 4,12 | 0,13 → 0,13 |  | `ec0e1db0f` |  |
| `doc/r13-22-smartart` | đổi | xa hơn | 2,12 → 2,17 | 0,12 → 0,12 | 33 | `ec0e1db0f` | cùng bộ vẽ: xa hơn, 0,883 → 0,922; điểm ảnh xa hơn không đáng kể, chữ như cũ; điều phối quyết định đổi |
| `doc/r13-23-bieu-do` | đổi | gần hơn | 1,67 → 1,54 | 0,32 → 0,32 |  | `ec0e1db0f` |  |
| `doc/r14-05-hyphenation-auto-zone` | đổi | gần hơn | 3,44 → 2,42 | 2,79 → 0,12 |  | `ec0e1db0f` |  |
| `doc/r14-06-hyphenation-manual-narrow` | đổi | gần hơn | 8,69 → 2,96 | 12,87 → 0,16 | 38 | `ec0e1db0f` |  |
| `doc/r14-07-table-cell-text-direction` | đổi | gần hơn | 2,34 → 2,12 | 1,11 → 0,08 |  | `ec0e1db0f` |  |
| `doc/r14-10-rtl-arabic-hebrew` | đổi | bằng | 15,73 → 15,77 | 0,73 → 0,40 |  | `ec0e1db0f` |  |
| `doc/r13-16-hinh-sau-truoc-chu` | đổi | gần hơn | 3,34 → 2,48 | 0,13 → 0,13 |  | `1c7d01589` | hình không bao đi theo đoạn, đúng chỗ của đối chiếu (trước cao hơn 26,9 pt) |
| `doc/r14-12-east-asian-doc-grid` | đổi | xa hơn | 6,85 → 6,89 | 1,01 → 0,10 |  | `34ccf2aee` | điểm ảnh xa hơn không đáng kể (phông đóng gói), chữ gần hơn; cả 22 dòng ngắt như đối chiếu |
| `doc/r14-13-vertical-text-boxes` | đổi | gần hơn | 4,17 → 3,29 | 6,33 → 0,67 |  | `ec0e1db0f` |  |
| `doc/r14-21-bidi-table-hebrew-numbers` | đổi | gần hơn | 1,98 → 1,91 | 6,45 → 6,35 |  | `ec0e1db0f` |  |
| `doc/review-05-columns-cells` | đổi | gần hơn | 1,78 → 1,41 | 1,20 → 0,08 |  | `ec0e1db0f` |  |
| `doc/review-07-row-properties` | đổi | gần hơn | 1,36 → 0,82 | 8,89 → 0,07 |  | `ec0e1db0f` |  |
| `doc/smartart-03-grid` | đổi | bằng | 6,18 → 6,18 | 0,09 → 0,09 |  | `ec0e1db0f` |  |
| `doc/smartart-05-converted` | đổi | bằng | 0,28 → 0,28 | 0,07 → 0,07 | 24 | `ec0e1db0f` |  |
| `doc/smartart-06-assistant-rtl` | đổi | gần hơn | 1,27 → 1,22 | 0,39 → 0,39 | 102 | `ec0e1db0f` |  |
| `doc/tables-03-nested-borders` | đổi | gần hơn | 0,65 → 0,06 | 6,29 → 0,06 |  | `ec0e1db0f` |  |
| `doc/text-02-highlight-sup-caps` | đổi | gần hơn | 0,16 → 0,07 | 1,29 → 0,08 |  | `ec0e1db0f` |  |
| `doc/text-05-spacing-scale` | đổi | gần hơn | 0,20 → 0,12 | 0,71 → 0,11 |  | `ec0e1db0f` |  |
| `slide/slide-rec-narration` | đổi | bằng | 1,60 → 1,60 | 1,02 → 0,09 |  | `1c7d01589` |  |
| `slide/slide-rec-timings` | đổi | bằng | 1,60 → 1,59 | 1,02 → 0,09 |  | `1c7d01589` |  |
| `slide/slide-shapes-3d` | đổi | bằng | 2,06 → 2,07 | 0,52 → 0,08 |  | `1c7d01589` |  |
| `slide/slide-shapes-glow` | đổi | gần hơn | 0,33 → 0,23 | 0,38 → 0,05 |  | `1c7d01589` |  |
| `slide/slide-shapes-groups` | đổi | gần hơn | 0,58 → 0,36 | 0,41 → 0,08 |  | `1c7d01589` |  |
| `slide/slide-shapes-lines` | đổi | xa hơn | 0,28 → 0,29 | 0,43 → 0,10 |  | `1c7d01589` | cùng bộ vẽ: gần hơn, 0,326 → 0,113 |
| `slide/slide-shapes-presets` | đổi | gần hơn | 3,36 → 0,57 | 0,52 → 0,11 |  | `1c7d01589` |  |
| `slide/slide-smartart-cycle` | đổi | bằng | 24,14 → 24,18 | 0,56 → 0,16 |  | `1c7d01589` |  |
| `slide/slide-smartart-data-cycle` | đổi | bằng | 30,21 → 30,21 | 9,25 → 9,00 |  | `1c7d01589` | tệp mẫu chỉ có định nghĩa bố cục rút gọn nên đối chiếu vẽ danh sách khối mặc định, ta vẽ sơ đồ theo tên |
| `slide/slide-smartart-data-hierarchy` | đổi | bằng | 29,52 → 29,53 | 10,57 → 10,35 | 4 | `1c7d01589` | tệp mẫu chỉ có định nghĩa bố cục rút gọn nên đối chiếu vẽ danh sách khối mặc định, ta vẽ sơ đồ theo tên |
| `slide/slide-smartart-data-process` | đổi | bằng | 31,85 → 31,86 | 9,82 → 9,57 |  | `1c7d01589` | tệp mẫu chỉ có định nghĩa bố cục rút gọn nên đối chiếu vẽ danh sách khối mặc định, ta vẽ sơ đồ theo tên |
| `slide/slide-smartart-data-pyramid` | đổi | bằng | 19,66 → 19,66 | 10,00 → 9,77 |  | `1c7d01589` | tệp mẫu chỉ có định nghĩa bố cục rút gọn nên đối chiếu vẽ danh sách khối mặc định, ta vẽ sơ đồ theo tên |
| `slide/slide-smartart-hierarchy` | đổi | bằng | 28,69 → 28,71 | 0,54 → 0,13 |  | `1c7d01589` |  |
| `slide/slide-smartart-process` | đổi | bằng | 9,96 → 9,99 | 0,53 → 0,13 |  | `1c7d01589` |  |
| `slide/slide-tables-basic` | đổi | gần hơn | 0,33 → 0,26 | 0,34 → 0,08 |  | `1c7d01589` |  |
| `slide/slide-tables-margins` | đổi | gần hơn | 6,60 → 0,43 | 2,64 → 0,08 |  | `1c7d01589` |  |
| `slide/slide-tables-merge` | đổi | gần hơn | 3,54 → 0,27 | 0,42 → 0,08 |  | `1c7d01589` |  |
| `slide/slide-text-autofit` | đổi | gần hơn | 6,50 → 1,97 | 9,90 → 0,21 |  | `1c7d01589` |  |
| `slide/slide-text-bullets` | đổi | bằng | 1,60 → 1,59 | 1,02 → 0,09 |  | `1c7d01589` |  |
| `slide/slide-text-columns` | đổi | gần hơn | 4,70 → 0,52 | 9,65 → 0,10 |  | `1c7d01589` |  |
| `slide/slide-theme-colormap` | đổi | gần hơn | 5,01 → 1,50 | 1,10 → 0,13 |  | `1c7d01589` |  |
| `slide/slide-theme-fonts` | đổi | gần hơn | 2,12 → 1,63 | 1,17 → 0,11 |  | `1c7d01589` |  |
| `slide/slide-theme-hidden` | đổi | bằng | 5,11 → 5,11 | 20,00 → 20,00 | 22 | `1c7d01589` |  |
| `slide/slide-zoom-section` | đổi | gần hơn | 1,67 → 1,65 | 1,02 → 0,09 | 26 | `1c7d01589` |  |
| `slide/slide-zoom-slide` | đổi | gần hơn | 1,15 → 1,12 | 1,02 → 0,09 | 26 | `1c7d01589` |  |
| `slide/slide-zoom-summary` | đổi | bằng | 1,60 → 1,59 | 1,02 → 0,09 |  | `1c7d01589` |  |
| `slide/slide-action-buttons` | đổi | bằng | 1,65 → 1,65 | 1,02 → 0,09 |  | `1c7d01589` |  |
| `slide/slide-action-links` | đổi | bằng | 1,70 → 1,72 | 1,60 → 0,07 | 19 | `1c7d01589` |  |
| `slide/slide-action-unsafe` | đổi | bằng | 1,61 → 1,60 | 1,02 → 0,09 | 39 | `1c7d01589` |  |
| `slide/slide-album-outline` | đổi | bằng | 1,60 → 1,59 | 1,02 → 0,09 |  | `1c7d01589` |  |
| `slide/slide-album-photos` | đổi | bằng | 1,60 → 1,59 | 1,02 → 0,09 |  | `1c7d01589` |  |
| `slide/slide-album-reuse` | đổi | gần hơn | 3,36 → 0,57 | 0,52 → 0,11 |  | `1c7d01589` |  |
| `slide/slide-anim-fade-appear` | đổi | xa hơn | 0,12 → 0,13 | 0,36 → 0,06 |  | `1c7d01589` | cùng bộ vẽ: gần hơn, 0,175 → 0,010 |
| `slide/slide-anim-fly-wipe` | đổi | xa hơn | 0,11 → 0,13 | 0,31 → 0,06 |  | `1c7d01589` | cùng bộ vẽ: gần hơn, 0,111 → 0,032 |
| `slide/slide-anim-transitions` | đổi | lẫn lộn | 0,66 → 0,70 | 0,87 → 0,11 |  | `1c7d01589` | cùng bộ vẽ: gần hơn, 0,627 → 0,257 |
| `slide/slide-anim-unknown` | đổi | xa hơn | 0,23 → 0,28 | 0,37 → 0,07 |  | `1c7d01589` | cùng bộ vẽ: gần hơn, 0,287 → 0,092 |
| `slide/slide-chartex-funnel` | đổi | gần hơn | 5,08 → 0,37 | 10,10 → 0,34 |  | `1c7d01589` |  |
| `slide/slide-chartex-treemap` | đổi | gần hơn | 14,23 → 0,55 | 6,82 → 0,16 |  | `1c7d01589` |  |
| `slide/slide-chartex-waterfall` | đổi | gần hơn | 5,28 → 0,35 | 9,28 → 0,44 |  | `1c7d01589` |  |
| `slide/slide-charts-bar-stacked` | đổi | gần hơn | 7,06 → 0,52 | 1,27 → 0,12 |  | `1c7d01589` |  |
| `slide/slide-charts-column` | đổi | gần hơn | 6,91 → 0,86 | 0,81 → 0,12 |  | `1c7d01589` |  |
| `slide/slide-charts-line` | đổi | gần hơn | 4,48 → 0,67 | 0,80 → 0,12 |  | `1c7d01589` |  |
| `slide/slide-charts-pie` | đổi | gần hơn | 3,26 → 0,26 | 1,13 → 0,13 |  | `1c7d01589` |  |
| `slide/slide-edit-anim-build-elements` | đổi | bằng | 1,60 → 1,59 | 1,02 → 0,09 |  | `1c7d01589` |  |
| `slide/slide-edit-anim-text-paths` | đổi | bằng | 1,60 → 1,59 | 1,02 → 0,09 |  | `1c7d01589` |  |
| `slide/slide-edit-anim-unknown` | đổi | xa hơn | 0,23 → 0,28 | 0,37 → 0,07 |  | `1c7d01589` | cùng bộ vẽ: gần hơn, 0,287 → 0,092 |
| `slide/slide-edit-animations-all` | đổi | bằng | 1,60 → 1,59 | 1,02 → 0,09 |  | `1c7d01589` |  |
| `slide/slide-edit-animations` | đổi | gần hơn | 3,36 → 0,57 | 0,52 → 0,11 |  | `1c7d01589` |  |
| `slide/slide-edit-arrange` | đổi | gần hơn | 2,95 → 0,55 | 0,52 → 0,11 |  | `1c7d01589` |  |
| `slide/slide-edit-chartex` | đổi | gần hơn | 15,82 → 1,21 | 11,22 → 1,40 | 19 | `1c7d01589` |  |
| `slide/slide-edit-charts-existing` | đổi | gần hơn | 7,99 → 0,56 | 1,61 → 0,51 |  | `1c7d01589` |  |
| `slide/slide-edit-charts` | đổi | bằng | 1,60 → 1,59 | 1,02 → 0,09 |  | `1c7d01589` |  |
| `slide/slide-edit-clipboard` | đổi | xa hơn | 0,48 → 0,51 | 0,54 → 0,08 |  | `1c7d01589` | cùng bộ vẽ: gần hơn, 0,354 → 0,093 |
| `slide/slide-edit-connectors-flip-h` | đổi | gần hơn | 3,36 → 0,57 | 0,52 → 0,11 |  | `1c7d01589` |  |
| `slide/slide-edit-connectors-flip-hv` | đổi | gần hơn | 3,36 → 0,57 | 0,52 → 0,11 |  | `1c7d01589` |  |
| `slide/slide-edit-connectors-flip-v` | đổi | gần hơn | 3,36 → 0,57 | 0,52 → 0,11 |  | `1c7d01589` |  |
| `slide/slide-edit-connectors-rotated` | đổi | gần hơn | 3,36 → 0,57 | 0,52 → 0,11 |  | `1c7d01589` |  |
| `slide/slide-edit-connectors` | đổi | gần hơn | 3,36 → 0,57 | 0,52 → 0,11 |  | `1c7d01589` |  |
| `slide/slide-edit-media` | đổi | bằng | 1,60 → 1,59 | 1,02 → 0,09 |  | `1c7d01589` |  |
| `slide/slide-edit-paste-chart` | đổi | bằng | 1,60 → 1,59 | 1,02 → 0,09 |  | `1c7d01589` |  |
| `slide/slide-edit-paste-links` | đổi | gần hơn | 3,36 → 0,57 | 0,52 → 0,11 |  | `1c7d01589` |  |
| `slide/slide-edit-paste-other-deck` | đổi | bằng | 1,60 → 1,59 | 1,02 → 0,09 |  | `1c7d01589` |  |
| `slide/slide-edit-paste-resized` | đổi | gần hơn | 3,36 → 0,57 | 0,52 → 0,11 |  | `1c7d01589` |  |
| `slide/slide-edit-rich` | đổi | gần hơn | 2,01 → 1,70 | 1,99 → 0,10 |  | `1c7d01589` |  |
| `slide/slide-edit-slides` | đổi | gần hơn | 0,46 → 0,45 | 1,07 → 0,09 |  | `1c7d01589` |  |
| `slide/slide-edit-smartart-assistant-rtl` | đổi | bằng | 1,60 → 1,59 | 1,02 → 0,09 |  | `1c7d01589` |  |
| `slide/slide-edit-smartart-library` | đổi | bằng | 1,60 → 1,59 | 1,02 → 0,09 |  | `1c7d01589` |  |
| `slide/slide-edit-smartart-pictures` | đổi | bằng | 1,60 → 1,59 | 1,02 → 0,09 |  | `1c7d01589` |  |
| `slide/slide-edit-tables` | đổi | gần hơn | 0,33 → 0,26 | 0,34 → 0,08 |  | `1c7d01589` |  |
| `slide/slide-edit-text` | đổi | bằng | 7,14 → 7,17 | 0,68 → 0,10 |  | `1c7d01589` |  |
| `slide/slide-edit-transitions-all` | đổi | bằng | 1,60 → 1,59 | 1,02 → 0,09 |  | `1c7d01589` |  |
| `slide/slide-edit-transitions` | đổi | bằng | 1,60 → 1,59 | 1,02 → 0,09 |  | `1c7d01589` |  |
| `slide/slide-equation` | đổi | xa hơn | 0,11 → 0,11 | 1,27 → 0,77 |  | `1c7d01589` | cùng bộ vẽ: gần hơn, 0,168 → 0,088 |
| `slide/slide-images-crop` | đổi | xa hơn | 0,37 → 0,39 | 0,56 → 0,07 |  | `1c7d01589` | cùng bộ vẽ: gần hơn, 0,219 → 0,051 |
| `slide/slide-images-fill` | đổi | xa hơn | 0,98 → 1,00 | 0,42 → 0,07 |  | `1c7d01589` | cùng bộ vẽ: gần hơn, 1,082 → 0,996 |
| `slide/slide-images-shapes` | đổi | xa hơn | 0,46 → 0,50 | 0,52 → 0,11 |  | `1c7d01589` | cùng bộ vẽ: gần hơn, 0,493 → 0,349 |
| `slide/slide-media-audio` | đổi | xa hơn | 0,06 → 0,07 | 0,50 → 0,09 |  | `1c7d01589` | cùng bộ vẽ: gần hơn, 0,103 → 0,012 |
| `slide/slide-media-linked` | đổi | xa hơn | 0,32 → 0,35 | 0,51 → 0,09 |  | `1c7d01589` | cùng bộ vẽ: gần hơn, 0,420 → 0,236 |
| `slide/slide-media-video` | đổi | xa hơn | 0,25 → 0,27 | 0,50 → 0,08 |  | `1c7d01589` | cùng bộ vẽ: gần hơn, 0,288 → 0,213 |
| `slide/slide-model3d-cube` | đổi | bằng | 17,31 → 17,33 | 0,50 → 0,07 |  | `1c7d01589` |  |
| `slide/slide-model3d-handwritten` | đổi | xa hơn | 3,67 → 3,70 | 0,52 → 0,09 |  | `1c7d01589` | cùng bộ vẽ: gần hơn, 3,763 → 3,615 |
| `slide/slide-model3d-scenes` | đổi | bằng | 17,50 → 17,53 | 0,51 → 0,08 |  | `1c7d01589` |  |
| `slide/slide-notes-basic` | đổi | gần hơn | 0,46 → 0,45 | 1,07 → 0,09 |  | `1c7d01589` |  |
| `slide/slide-notes-multi` | đổi | bằng | 0,53 → 0,53 | 0,52 → 0,07 |  | `1c7d01589` |  |
| `slide/slide-notes-sparse` | đổi | xa hơn | 1,36 → 1,41 | 0,39 → 0,10 |  | `1c7d01589` | cùng bộ vẽ: gần hơn, 0,127 → 0,052 |
| `slide/slide-rec-camera-ink` | đổi | gần hơn | 3,25 → 0,74 | 0,52 → 0,11 |  | `1c7d01589` |  |
