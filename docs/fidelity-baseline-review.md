# Rà soát ảnh chuẩn (baseline) với bản đối chiếu

Mỗi dòng là trang 1 của một tệp corpus có ảnh chuẩn trong `tests/fidelity/baseline` lệch hơn 0,1 % so với bản dựng nay.
Trang đó được so với chính trang ấy do Word / PowerPoint cài trên máy xuất ra PDF (tệp corpus tự sinh, không đưa PDF vào kho).

- **Điểm ảnh**: sai khác trung bình (0–255) giữa ảnh ở cỡ ảnh chuẩn và trang đối chiếu, sau khi làm mờ 1 px; ảnh chuẩn cũ → bản
  dựng nay, phông đóng gói. "gần hơn" / "bằng": cả ba mức làm mờ (0; 1; 2,5 px) không xa hơn quá 1 %.
- **Chữ**: khoảng cách trung bình (pt) từ mỗi chữ của trang đối chiếu tới chữ ấy của ta (cắt ở 20 pt), phông cài trên máy;
  bản dựng trước vòng dàn trang 18 → bản dựng nay. "Thiếu": số chữ của đối chiếu không có trong PDF của ta.
- **Kết luận** "đổi": gần hơn hoặc bằng, hoặc có lý do ghi ở cột cuối. Ảnh chuẩn do điều phối thay một lần, không thay ở đây.

| Trang | Kết luận | Điểm ảnh | Mức | Chữ (pt) | Thiếu | Bản dựng | Ghi chú |
|---|---|---|---|---|---|---|---|
| `doc/controls-06-repeating-rows` | đổi | xa hơn | 0,38 → 0,40 | 0,15 → 0,09 |  | `ec0e1db0f` | điểm ảnh xa hơn (khử răng cưa), chữ gần hơn |
| `doc/doc-chart-1` | đổi | gần hơn | 3,63 → 0,67 | 0,32 → 0,12 |  | `ec0e1db0f` |  |
| `doc/doc-chart-2` | đổi | gần hơn | 6,92 → 1,38 | 0,21 → 0,18 |  | `ec0e1db0f` |  |
| `doc/doc-chart-3` | đổi | gần hơn | 7,11 → 0,50 | 7,70 → 1,29 | 19 | `ec0e1db0f` |  |
| `doc/office-08-anh-trong-bang` | đổi | gần hơn | 3,53 → 1,56 | 0,14 → 0,14 |  | `ec0e1db0f` |  |
| `doc/office-22-bao-cao-bieu-do` | đổi | xa hơn | 1,39 → 1,41 | 0,15 → 0,17 |  | `ec0e1db0f` | xa hơn không đáng kể; điều phối quyết định đổi |
| `doc/office-30-so-do-du-phong` | đổi | bằng | 1,42 → 1,41 | 0,15 → 0,15 | 52 | `ec0e1db0f` |  |
| `doc/office-38-bao-cao-tai-chinh` | đổi | gần hơn | 10,80 → 3,98 | 17,42 → 0,27 |  | `ec0e1db0f` |  |
| `doc/office-39-ke-hoach-gantt` | đổi | gần hơn | 4,12 → 4,12 | 0,13 → 0,13 |  | `ec0e1db0f` |  |
| `doc/r13-22-smartart` | đổi | xa hơn | 2,12 → 2,17 | 0,12 → 0,12 | 33 | `ec0e1db0f` | điểm ảnh xa hơn không đáng kể, chữ như cũ; điều phối quyết định đổi |
| `doc/r13-23-bieu-do` | đổi | gần hơn | 1,67 → 1,54 | 0,32 → 0,32 |  | `ec0e1db0f` |  |
| `doc/r14-05-hyphenation-auto-zone` | đổi | gần hơn | 3,44 → 2,42 | 2,79 → 0,12 |  | `ec0e1db0f` |  |
| `doc/r14-06-hyphenation-manual-narrow` | đổi | gần hơn | 8,69 → 2,96 | 12,87 → 0,16 | 38 | `ec0e1db0f` |  |
| `doc/r14-07-table-cell-text-direction` | đổi | gần hơn | 2,34 → 2,12 | 1,11 → 0,08 |  | `ec0e1db0f` |  |
| `doc/r14-10-rtl-arabic-hebrew` | đổi | bằng | 15,73 → 15,77 | 0,73 → 0,40 |  | `ec0e1db0f` |  |
| `doc/r14-12-east-asian-doc-grid` | chưa đổi | bằng | 6,85 → 6,87 | 1,01 → 1,24 |  | `ec0e1db0f` | dòng đầu: đối chiếu cho "ー" đứng đầu dòng, ta thì không |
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
| `slide/slide-rec-narration` | đổi | bằng | 1,60 → 1,60 | 1,02 → 0,60 |  | `ec0e1db0f` |  |
| `slide/slide-rec-timings` | đổi | bằng | 1,60 → 1,59 | 1,02 → 0,60 |  | `ec0e1db0f` |  |
| `slide/slide-shapes-3d` | đổi | bằng | 2,06 → 2,07 | 0,52 → 0,08 |  | `ec0e1db0f` |  |
| `slide/slide-shapes-glow` | đổi | gần hơn | 0,33 → 0,23 | 0,38 → 0,05 |  | `ec0e1db0f` |  |
| `slide/slide-shapes-groups` | đổi | xa hơn | 0,58 → 0,60 | 0,41 → 0,08 |  | `ec0e1db0f` | điểm ảnh xa hơn (khử răng cưa), chữ gần hơn |
| `slide/slide-shapes-lines` | đổi | xa hơn | 0,28 → 0,29 | 0,43 → 0,10 |  | `ec0e1db0f` | điểm ảnh xa hơn (khử răng cưa), chữ gần hơn |
| `slide/slide-shapes-presets` | đổi | gần hơn | 3,36 → 2,09 | 0,52 → 0,11 |  | `ec0e1db0f` |  |
| `slide/slide-smartart-cycle` | đổi | bằng | 24,14 → 24,18 | 0,56 → 0,16 |  | `ec0e1db0f` |  |
| `slide/slide-smartart-data-cycle` | đổi | bằng | 30,21 → 30,21 | 9,25 → 9,00 |  | `ec0e1db0f` | tệp mẫu chỉ có định nghĩa bố cục rút gọn nên đối chiếu vẽ danh sách khối mặc định, ta vẽ sơ đồ theo tên |
| `slide/slide-smartart-data-hierarchy` | đổi | bằng | 29,52 → 29,53 | 10,57 → 10,35 | 4 | `ec0e1db0f` | tệp mẫu chỉ có định nghĩa bố cục rút gọn nên đối chiếu vẽ danh sách khối mặc định, ta vẽ sơ đồ theo tên |
| `slide/slide-smartart-data-process` | đổi | bằng | 31,85 → 31,86 | 9,82 → 9,57 |  | `ec0e1db0f` | tệp mẫu chỉ có định nghĩa bố cục rút gọn nên đối chiếu vẽ danh sách khối mặc định, ta vẽ sơ đồ theo tên |
| `slide/slide-smartart-data-pyramid` | đổi | bằng | 19,66 → 19,66 | 10,00 → 9,77 |  | `ec0e1db0f` | tệp mẫu chỉ có định nghĩa bố cục rút gọn nên đối chiếu vẽ danh sách khối mặc định, ta vẽ sơ đồ theo tên |
| `slide/slide-smartart-hierarchy` | đổi | bằng | 28,69 → 28,71 | 0,54 → 0,13 |  | `ec0e1db0f` |  |
| `slide/slide-smartart-process` | đổi | bằng | 9,96 → 9,99 | 0,53 → 0,13 |  | `ec0e1db0f` |  |
| `slide/slide-tables-basic` | đổi | gần hơn | 0,33 → 0,26 | 0,34 → 0,08 |  | `ec0e1db0f` |  |
| `slide/slide-tables-margins` | đổi | gần hơn | 6,60 → 0,43 | 2,64 → 0,08 |  | `ec0e1db0f` |  |
| `slide/slide-tables-merge` | đổi | gần hơn | 3,54 → 0,27 | 0,42 → 0,08 |  | `ec0e1db0f` |  |
| `slide/slide-text-autofit` | đổi | gần hơn | 6,50 → 1,97 | 9,90 → 0,21 |  | `ec0e1db0f` |  |
| `slide/slide-text-bullets` | đổi | bằng | 1,60 → 1,59 | 1,02 → 0,60 |  | `ec0e1db0f` |  |
| `slide/slide-text-columns` | đổi | gần hơn | 4,70 → 0,52 | 9,65 → 0,10 |  | `ec0e1db0f` |  |
| `slide/slide-theme-colormap` | đổi | gần hơn | 5,01 → 4,92 | 1,10 → 0,13 |  | `ec0e1db0f` |  |
| `slide/slide-theme-fonts` | đổi | gần hơn | 2,12 → 1,63 | 1,17 → 0,11 |  | `ec0e1db0f` |  |
| `slide/slide-theme-hidden` | đổi | bằng | 5,11 → 5,11 | 20,00 → 20,00 | 22 | `ec0e1db0f` |  |
| `slide/slide-zoom-section` | đổi | gần hơn | 1,67 → 1,65 | 1,02 → 0,60 | 26 | `ec0e1db0f` |  |
| `slide/slide-zoom-slide` | đổi | gần hơn | 1,15 → 1,12 | 1,02 → 0,60 | 26 | `ec0e1db0f` |  |
| `slide/slide-zoom-summary` | đổi | bằng | 1,60 → 1,59 | 1,02 → 0,60 |  | `ec0e1db0f` |  |
