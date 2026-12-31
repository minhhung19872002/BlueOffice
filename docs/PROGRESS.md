# Tiến độ

Cập nhật 2026-12-28 (app desktop), 2026-12-07 (bộ Blue; phần còn lại 2026-11-08). Theo yêu cầu của chủ dự án, các phase được làm liên tục, **không dừng chờ duyệt**
giữa các phase; ưu tiên bộ ứng dụng văn phòng (BlueDoc/BlueSheet/BlueSlide). Tích hợp BlueDrive giữ ở mức đã làm
(BOHP/WOPI + BlueDrive giả lập), không phát triển thêm cho tới khi có API thật.

## Phiên cloud 2026-12-26: đã lên `main`

| Phần | Báo cáo |
|---|---|
| BlueSlide trình chiếu, ghi hình | `docs/cloud/` (nhánh `wip/cloud-slide-show`, phần đầu) |
| ODF (.odt/.ods/.odp) | `docs/cloud/` |
| Tệp lớn, tệp hỏng; Treemap thiếu số liệu không làm hỏng ứng dụng | `docs/cloud/` |
| BlueDoc: tab Draw, Shape Format, soát xét, kiểu và danh sách | `docs/cloud/2026-12-26-doc-merge.md` |
| Dàn trang: phải sang trái, lưới ký tự, dàn trang từng phần, bong bóng khi in | `docs/cloud/2026-12-26-layout.md` |
| Kịch bản, test CI | `docs/cloud/2026-12-26-ci.md` |
| BlueSheet: dữ liệu, truy vấn, mô hình | `docs/cloud/2026-12-26-sheet-data.md` |
| BlueSlide: trình chiếu, gõ chữ | `docs/cloud/2026-12-26-slide-show.md` |
| BlueReader, BlueEditor | `docs/cloud/2026-12-26-editor-pdf.md` |
| ODF | `docs/cloud/2026-12-26-odf.md` |
| Giao diện Anh/Việt | `docs/cloud/2026-12-26-ui-language.md` |
| Tệp lớn, tệp hỏng | `docs/cloud/2026-12-26-robust-perf.md` |

Việc chưa gộp, test đỏ đã biết và việc phải thử trên Windows: [`docs/BAN-GIAO-CLOUD.md`](BAN-GIAO-CLOUD.md).

Chưa kiểm: so với ứng dụng tham chiếu, Windows/Tauri, OpenXmlValidator và server (.NET), E2E cộng tác.
Ca E2E chập chờn có sẵn trên máy chậm (cũng đỏ ở `bd9cb3a8`): `doc-features:51`, `fields-controls:87`,
`ribbon-labels:665/1752/1782`, `office-behaviour-doc:149/166/353`.

## Tạm dừng: năm app desktop giống bản đối chiếu (nhánh `merge/next4`, dừng 2026-12-28 11:00)

Chủ dự án yêu cầu làm song song BlueDoc, BlueSheet, BlueSlide, BlueReader, BlueEditor; desktop trước, web sau, giao diện
tiếng Anh. Mọi agent đã dừng, không còn việc nào chạy trên máy. `main` chưa có phần này (chờ chủ dự án xác nhận).

**Đã kiểm đạt:** `wip/cloud-handoff-merge-next3` = `7c797e18d` (run 52207586266: test Rust Linux, clippy Windows, vitest, lint,
typecheck; phần tự lưu thêm run 52204834338: `bo-desktop`, `bo-savefile`, E2E khôi phục và dán, trên `3d7fa5572`).
**Đã gộp, đang kiểm:** `wip/cloud-handoff-merge-next4` = `693a23557` (thêm mục lục `.odt`, ghi chú sau Accept All, biểu đồ đợt 4), run 52218379840.

Nhánh dở, đều có tiền tố `wip/cloud-handoff-`:

| Nhánh | Hash | Nội dung | Tình trạng |
|---|---|---|---|
| `robust-speed` | `70ff5f704` | BlueSheet tính lại phần đổi (3,9 s → 0,12 s mỗi lần sửa, sổ 1 triệu ô) | **đạt** (run 52211661624), gộp được |
| `slide-parity` | `1a51c71a7` | Hiển thị .ppt/.pptx, `.odp`; handouts, Presenter View | `9f7739df7` **đạt** (run 52210605849), gộp được; hai commit sau chưa kiểm |
| `pdf-round-40` | `1481c4a18` | PDF sang Word/Excel/PowerPoint, Edit Text, in ra PDF, bản quét mờ | clippy, test đạt; một bản dựng còn chạy (run 52214099180) |
| `slide-ui` | `74ac3f5d7` | Menu chuột phải dùng chung: chữ cái, Paste Options, tìm; Slide Sorter | tới `332d749e5` còn chờ run 52215865474; Slide Sorter chưa thử |
| `sheet-round-29` | `fac14f534` | Chiều cao hàng theo từng phần, một quy tắc nháy tên trang, phải sang trái | test đạt (run 52210435476), clippy phải chạy lại |
| `safe-save` | `178ec68fb` | Chỉ kịch bản thử tắt ngang | không cần gấp |
| `doc-round-8` | `ee99c0093` | Menu, phím tắt BlueDoc theo Word; sửa tràn ngăn xếp `hostile_files` | chưa kiểm lại sau khi sửa |
| `layout-word` | `690ac8381` | Bảng co theo nội dung, số thứ tự, SmartArt thành chữ trong PDF | chưa đạt lượt nào |
| `layout-text` | `46d3b89fb` | Chữ trong nhóm hình, sơ đồ theo quy tắc Word | không tự biên dịch; gộp `layout-word` vào trước |
| `charts-titles` | `7c8bd1cea` | `a:defRPr` trong tiêu đề để Excel lưu được `.ods` | đỏ; phải sinh lại `slide-edit-charts-existing.pptx` |
| `charts` | `a9c643df7` | Bảng số liệu, nhãn 3-D, Pareto | đỏ; hai snapshot và một phép thử cần số mới |
| `sheet-ui` | `c4d4caaa8` | BlueSheet giao diện vòng 8 | chưa thử trình duyệt (run 52218313759) |
| `office-notes` | `f6206b369` | Khai báo dấu phân cách chú thích trong `settings.xml` | clippy đỏ (`unwrap()` ở `bo-docx/tests/corpus.rs:416`) |
| `clipboard` | `cc7f439fa` | Chép hình, biểu đồ, SmartArt còn sửa được giữa BlueSlide, BlueDoc và Office | **không biên dịch** (`clip_drawing.rs:148`) |
| `robust-slides` | `0f893a401` | 300 slide: chỉ vẽ hình thu nhỏ đang thấy, Find nhanh | 4 E2E đỏ chưa rõ nguyên nhân |
| `robust-cell2` | `1fc7db803` | Ô đóng hộp trong bộ nhớ | để ngoài, chưa thử |

**Bộ exe chờ giao:** run 52204771855 (mã `3d7fa5572`), tắt ngang 11/12 lượt đều tốt; còn thiếu BlueSlide 300 slide ở giây 90 và ba lượt
"chữ đã xoá không còn trong bản dự phòng". `out/desktop` giữ bản cũ: `bluedoc`, `blueslide` từ `2af963e41`; `bluesheet` từ `4d86b3277`;
`bluereader-native`, `blueeditor-native`, `blueocr` từ `5bac240e9`.

**Lỗi đã biết trong bản đang dùng:**
- Chép từ BlueSlide sang PowerPoint chỉ còn chữ trơn; PowerPoint sang BlueSlide thành ảnh; BlueSheet sang Excel mất công thức, định dạng có điều kiện, biểu đồ.
- BlueDoc, BlueSlide: chuyển một dãy sang trục phụ có thể chọn nhầm dãy; số trên trục, nhãn bị cắt còn hai chữ số (đã sửa trong `7c797e18d`).
- BlueDoc: Enter trong ô kích thước của ribbon tách đoạn văn (sửa ở `doc-round-8`); nội dung đã xoá có thể còn trong tệp (sửa trong `7c797e18d`).
- Excel không lưu sang `.ods` sổ có tiêu đề biểu đồ của mình (sửa ở `charts-titles`).
- BlueSheet: chữ Ả Rập trong ô sai thứ tự; `MATCH` tìm nhị phân trên dữ liệu chưa xếp khác Excel.
- Chữ trong SmartArt kiểu viền không hiện (`outline#3`, `crates/bo-pptx/src/render.rs`, một dòng).

**Làm tiếp theo thứ tự:** gộp `robust-speed`, `slide-parity` (`9f7739df7`), `pdf-round-40`; đọc các run còn chạy; kiểm lại cả bản; bốn lượt tắt
ngang còn thiếu rồi giao exe; sửa `clipboard` (mất nội dung nặng nhất); các nhánh còn lại.

**Chờ chủ dự án:** đẩy `main`; secret `BLUEID_PACKAGES_TOKEN`; 16 tệp server/engine/E2E chưa commit ở thư mục chính; duyệt ảnh mẫu
`tests/visual`, `tests/fidelity/baseline`; hoạ tiết tô nền (`wip/win-patterns`, chỉ có trên máy); xoá nhánh cũ.
**Chưa chạy:** E2E đủ bộ, `dotnet test`, E2E desktop, parity WASM trên bản mới.

- Yêu cầu của BlueAdmin: P-OFFICE-14 xong (`eb2b5ad9`, chưa thử với BlueAdmin thật); P-OFFICE-15 (add-in), 16 (số liệu theo
  web/máy tính), 17 (thông điệp của tổ chức, hợp đồng mục 2.6) chưa làm, không gấp.
  P-OFFICE-15: khuôn đã chốt với BlueAdmin ngày 2026-12-26 (docs/05 mục 9.2 của BlueAdmin), chưa viết route (404 không mã = "chưa hỗ trợ"):
  `/blueadmin/v1/addins`, id = id manifest, chỉ nhận nội dung manifest JSON; thêm `trusted`, `permissions`, `allowedOrigins`;
  `assignment` `EVERYONE|SPECIFIC` = ai thấy và cài được, không tự cài, không thay bước đồng ý quyền; tính năng tắt → 409 `addins_disabled`.

## Tổng quan

| Phase | Nội dung | Trạng thái | Kế hoạch / hạn chế |
|---|---|---|---|
| 1 | Nền tảng: workspace, OPC, text, layout, render, PDF/PNG, WASM, PAL, shell UI, CI | ✅ | [`plan/phase-1.md`](plan/phase-1.md) |
| 2 | BlueDoc MVP: `.docx` lossless, layout đầy đủ, `bo-edit`, editor (IME, clipboard, tìm/thay, lưu, PDF, tự lưu) | ✅ | [`plan/phase-2.md`](plan/phase-2.md) |
| 3 | BlueSheet: `.xlsx` lossless, định dạng số, `bo-formula` (276 hàm), lưới canvas, định dạng ô, sort/filter, CF/DV, chart, tìm/thay, in | ✅ | [`plan/phase-3-xlsx.md`](plan/phase-3-xlsx.md), [`plan/phase-3-formula.md`](plan/phase-3-formula.md) |
| 4 | BlueSlide: `.pptx` lossless, 187 preset shape, render, chỉnh sửa (di chuyển/đổi cỡ/xoay/nhóm/căn/smart guide/sửa chữ), các chế độ xem, trình chiếu, presenter | ✅ | [`plan/phase-4.md`](plan/phase-4.md) |
| 5 | `.doc/.xls/.xlsb/.ppt` đọc, ODF r/w, mật khẩu, VBA giữ nguyên, TCVN3/VNI; track changes, comment, TOC/caption/cross-ref, mail merge, SmartArt fallback, bảng tổng hợp (pivot) | ✅ | [`plan/phase-5.md`](plan/phase-5.md) |
| 6 | Server ASP.NET Core (file, version, chia sẻ, audit, OIDC, Yjs relay, worker chuyển đổi), `bo-collab`, ký số PAdES/OOXML, desktop (deep link, nhiều cửa sổ, updater), on-prem Docker | ✅ (cộng tác trực tiếp: văn bản BlueDoc, ô BlueSheet, đối tượng BlueSlide) | [`plan/phase-6.md`](plan/phase-6.md), [`deploy/`](deploy/README.md) |
| 6A | BOHP + WOPI, BlueDrive giả lập, `editor-sdk` (postMessage), chế độ nhúng `/edit`, deep link desktop | ✅ theo mô tả prompt | [`bohp.md`](bohp.md) |
| 7 | BlueForm, BlueNote | 📝 chỉ kế hoạch | [`plan/phase-7.md`](plan/phase-7.md) |
| Blue | Tích hợp bộ Blue (theo phiên điều phối, từ 2026-12-07; parity tạm dừng): .NET 10; BlueID 1.26/1.27 (BFF web, desktop là ứng dụng gốc loopback + PKCE, đa tenant ở mọi bảng, phiên soạn thảo/phòng cộng tác theo tenant, sự kiện + đăng xuất kênh sau, kho thu hồi dùng chung khi nhiều nút); BlueAdmin 1.0 (`/blueadmin/v1`, cài đặt tổ chức áp dụng ở server, web và desktop, `OFFICE_ADMIN`) | ✅ BlueID, BlueAdmin · ⏳ BlueDrive thật (WOPI/BOHP) chờ phiên Drive | [`deploy/blueid.md`](deploy/blueid.md), [`deploy/blueadmin.md`](deploy/blueadmin.md) |
| Parity | Đối chiếu tính năng bộ office thương mại (`BlueOffice-PARITY-PROMPT.md`): xong chính tả Việt/Anh + ngữ pháp, phương trình (font toán STIX Two Math + bảng MATH, căn jc, nhập UnicodeMath/LaTeX, sửa, tuyến tính ↔ chuyên nghiệp), SmartArt (tự dựng từ data model; BlueSlide: tạo/sửa/màu/chuyển hình), biểu đồ (một bộ vẽ chung; 100 %, bubble, radar, stock, of-pie, surface, chartex, thành phần, 3D), hình 3D thật (đùn, bevel, phối cảnh, ánh sáng), BlueDoc: so sánh/kết hợp, field (công thức, định dạng, khoá, mã trường), content control biểu mẫu | 🔄 đang làm | [`parity/BACKLOG.md`](parity/BACKLOG.md), [`parity/MATRIX.md`](parity/MATRIX.md) |

## Kết quả kiểm thử (Windows 11, 2026-11-08, `main`)

| Bộ | Kết quả |
|---|---|
| `cargo test --workspace` | **898** test ✅ (proptest undo/redo doc + slide + track changes, proptest hội tụ cộng tác, round-trip corpus, ~920 dòng bảng công thức) |
| `cargo clippy --workspace --all-targets -D warnings` (pedantic) · `cargo fmt --check` · clippy wasm32 · `cargo deny` | ✅ |
| `pnpm test` (Vitest) | **211** test ✅ — gồm parity WASM ↔ native, 2 engine + 2 bản sao `bo-collab` thật qua relay (doc, sheet, slide) |
| `pnpm lint` · `pnpm typecheck` · `pnpm license-check` | ✅ |
| Playwright E2E (web) | **48** test ✅ — doc (gõ tiếng Việt, định dạng, font/Format Painter, bảng, header, thước kẻ, page setup, mẫu NĐ30, track changes/comment, chú thích sửa trên trang, chèn hàng có theo dõi), bảng tính (SUM, định dạng, sort, pivot, nhóm ngày/bố cục/% tổng), slide (kéo shape, định dạng một phần chữ, copy/paste, ô bảng trên canvas, dán slide sang deck khác) — đều lưu rồi mở lại |
| Playwright E2E cộng tác (server thật) | **9** test ✅ — `BlueOffice.Api` + BlueDrive giả lập + web sau proxy, 2 trình duyệt: gõ/định dạng/caret, lưu thành version (editors 2 người), offline rồi gộp lại, thu hồi quyền giữa chừng, xung đột offline; công thức BlueSheet và kéo shape BlueSlide |
| E2E desktop (Tauri WebDriver, `bluedoc.exe` thật) | **15** test ✅ — mở file từ tham số dòng lệnh, gõ chữ, công thức BlueSheet (engine native), BlueSlide, deep link `bluedoc://` → phiên server → cộng tác với người dùng web |
| `dotnet test` | **155** test ✅ (BOHP với BlueDrive giả lập, 2 người cùng phiên, thu hồi quyền, xung đột offline, WOPI, job chuyển đổi) |
| Fidelity ([`fidelity-report.md`](fidelity-report.md)) | mở + lưu 100 % corpus; OpenXmlValidator (file ra): docx 66/67, xlsx 81/84, pptx 54/54; visual diff 206 trang, 0 vượt ngưỡng so với baseline — phần còn lại là hạn chế đã biết của validator (`tests/fidelity/known-issues.txt`) |

Round-trip lossless (XML chuẩn hoá): `.docx` 52/52, `.xlsx` 54/54, `.pptx` 100 % part (corpus tự sinh, README ghi nguồn).

## Benchmark
| Phép đo | Kết quả | Mục tiêu (§5) |
|---|---|---|
| Layout nguội 300 trang (criterion) | 0,73 s | < 3 s ✅ |
| Gõ phím / Enter / Backspace / đậm ở tài liệu 308 trang (layout tăng dần) | 1,4–2,0 ms native · 2,9–3,9 ms WASM (trước: 46–79 ms) | < 16 ms ✅ |
| Bảng tính 1 triệu ô / 100k công thức: mở + tính | 0,80 s (release; trước 1,96 s) | < 5 s ✅ |
| Sửa 1 ô (~5 000 phụ thuộc) | 5,2 ms (release) | < 100 ms ✅ |
| Sửa 1 ô trong sheet 100k công thức (`LiveCalc`) | ~6 ms (debug), chỉ 6 ô tính lại | < 100 ms ✅ |
| Sửa 1 ô có 10 000 phụ thuộc VLOOKUP / chuỗi 10 000 ô | 26 ms / 27 ms (release; trước 169 / 153 ms) | < 100 ms ✅ |

## Ảnh chụp
- BlueDoc: [`screenshots/phase2-web-editing.png`](screenshots/phase2-web-editing.png)
- BlueSheet: [`screenshots/bluesheet-web.png`](screenshots/bluesheet-web.png)
- BlueSlide: [`screenshots/blueslide-web.png`](screenshots/blueslide-web.png), presenter [`screenshots/blueslide-presenter.png`](screenshots/blueslide-presenter.png)
- Phase 1 web/desktop/CLI: `screenshots/phase1-*.png`

## Hạn chế đã biết (ưu tiên tiếp theo)
- **Điều kiện trước khi triển khai WOPI 1.2 (2026-12-24):** chuyển OOXML → ODF → OOXML còn mất: .odt viền ô
  gộp, thụt bảng, kiểu ký tự; .odp liên kết trong chữ, slide ẩn, nhóm hình. Vì vậy discovery chỉ khai `view` cho odt/ods/odp và server
  chặn ghi ba loại này. docx/xlsx/pptx: mở rồi lưu không mất gì với bộ mẫu của BlueDrive (`tests/office-roundtrip`).
Rà soát lại theo code và test ngày 2026-11-08; các mục đã làm (bảng Word cộng tác từng ô, style/comment/chú thích/
master slide, định dạng và chèn-xoá hàng cột BlueSheet, ô địa chỉ server trên desktop, track changes cột/ô/gộp-tách/
header/chú thích/ảnh nổi, chú thích dài tràn trang, biểu đồ pivot, `calculatedItems`, nhóm thủ công, lọc ngày, kéo chart
neo tuyệt đối, dán slide sang deck khác, connector trong nhóm lật) đã bỏ khỏi danh sách.
1. **Cộng tác** (`plan/phase-6.md`): bảng ở thân văn bản, trong ô bảng, header/footer, chú thích và comment đều gộp theo từng ô;
   BlueSheet: mọi vùng (CF/DV, hyperlink, bộ lọc,
   bảng, biểu đồ, vùng in, pivot, freeze pane) theo id hàng/cột; nhiều instance server: xem mục 9.
2. **Hiệu năng**: đổi style mặc định, style/danh sách dùng trong header/footer/chú thích/comment/text box, thiết lập
   trang của section đầu tiên, số trang bắt đầu hay thuộc tính chú thích của section vẫn dàn lại toàn bộ; đổi style,
   numbering khác hoặc khổ giấy/lề/cột/kiểu ngắt của section sau chỉ dàn lại từ chỗ bị ảnh hưởng
   (`bo_edit::ops::record_ops`). NUMPAGES,
   header/footer và chú thích đánh số theo trang đã tăng dần, chỉ dàn lại toàn bộ khi số trang / chiều cao header /
   trang của chú thích đổi.
3. **BlueDoc**: thông báo "tiếp theo" của chú thích tràn trang được ghi lại và chia sẻ khi cộng tác; wrap tight lấy bề
   ngang của đa giác trong dải mỗi dòng (chữ vào được chỗ lõm mở sang hai bên, không vào lỗ kín bên trong hình).
4. **BlueSheet**: ngày gõ thiếu năm (`15 Mar`) cố ý để dạng chữ (kết quả sẽ phụ thuộc ngày hiện tại).
5. **BlueSlide**: PDF vẽ blur/glow bằng ảnh mặt nạ (không vector); hình 3D (`scene3d`/`sp3d`) dựng xấp xỉ 2D
   (`bo-pptx/src/three_d.rs`: mặt trước xoay theo camera, phần đùn, vát cạnh trên, contour, sáng/tối theo hướng
   `lightRig`, điểm sáng cho vật liệu bóng) — góc camera preset là ước lượng (spec chỉ nêu tên preset); không dựng
   lưới 3D thật (bevel dưới, mặt bên cong của bevel, phản xạ theo vật liệu chi tiết).
6. **Desktop**: E2E Tauri WebDriver 15/15 xanh (`pnpm test:e2e:desktop`); bộ test Rust của `bo-desktop` cần GTK trên Linux.
7. **Fidelity**: visual diff đã chạy (`docs/fidelity-visual.md`, baseline tự sinh 205 trang); `bo-cli validate` / `bo-cli fidelity-report`; so với phần mềm gốc cần người dùng đặt ảnh vào `tests/fidelity/reference/`.
8. **Ký số**: đã có PAdES B-T / XAdES-T, kiểm tra chuỗi tới CA gốc cấu hình, thu hồi qua CRL và OCSP (nạp sẵn
   hoặc tải/hỏi trực tuyến theo chứng thư), PAdES B-LT / B-LTA (`bo-cli ltv [--tsa]`: DSS + dấu thời gian
   tài liệu; không ghi VRI vì tuỳ chọn); web kiểm tra thu hồi qua proxy của server (CORS); dấu thời gian tài liệu làm bằng
   chứng tồn tại cho chữ ký không có dấu thời gian riêng; POE lan theo chuỗi gia hạn B-LTA; thuật toán yếu theo thời
   gian (SHA-1, RSA < 2048 trước 2014-01-01, `weakAlgorithm`, mốc cấu hình được `--sunset`); thu hồi xét tại thời
   điểm POE (ADR-0007). Ký và kiểm tra RSA và ECDSA P-256/P-384 (PAdES + OOXML, kiểm chéo `openssl cms -verify`);
   chữ ký OOXML của phần mềm khác kiểm được (C14N/Exclusive C14N, RelationshipTransform, kiểm chéo lxml + OpenSSL).
9. **Server**: chạy được nhiều instance `api` (lease phòng trong Redis, mã 4009, id phiên mang id instance, nginx băm
   theo file — `docker-compose.multi.yml`, `docs/deploy/README.md`; thu hồi BlueID và sự kiện đã xử lý dùng chung qua
   `BlueId:SharedStore=Database|Redis`); phiên vẫn ở bộ nhớ instance tạo ra nó. Schema bằng EF Core migrations (PostgreSQL + SQLite;
   database cũ tạo bằng `EnsureCreated` được nhận tự động, `docs/deploy/upgrade.md`). Npgsql dùng PostgreSQL License — chấp nhận theo [ADR-0009](adr/0009-npgsql-postgresql-license.md).
11. **Bộ Blue** (nhánh `feat/blueid`): WOPI client theo hợp đồng [`wopi-bluedrive.md`](wopi-bluedrive.md) đã làm
    (discovery view/edit/editnew, trang `POST /edit` cho iframe của host, token JWT có `tid`, khoá + phòng cộng tác theo
    tenant + tệp, tự lưu 45 s và khi đóng, 409/412/401/404, `DisablePrint`/`DisableExport`) và thử với host WOPI giả lập
    trong bộ nhớ (`WopiTests`). E2E chung 2026-12-08 đạt:
    - BlueMail: tệp Word đính kèm mở chỉ xem.
    - BlueDrive dev: xem, sửa, Ctrl+S tạo phiên bản mới, đóng quay về tệp.
    Bản thật `https://office.bluestar.com.vn` chạy trên VM dùng chung ([`deploy/vm.md`](deploy/vm.md)), host BlueDrive WOPI đã
    bật; chưa có đăng nhập BlueID (BlueID thật 1.21 chưa có tài nguyên Office, chờ chủ dự án duyệt nâng cấp). Web mặc định
    tiếng Anh; `?lang=` / `ui=` của host thắng, lựa chọn ở BlueDoc được nhớ. Bộ kiểm Microsoft WOPI Validator (wopi-validator-core, MIT, không phải dependency) kiểm **host**, không
    kiểm client, nên chỉ chạy được với host giả lập: `WOPI_VALIDATOR_DLL=<…/Microsoft.Office.WopiValidator.dll> dotnet test
    --filter WopiValidatorRun` — 32/32 ca đạt ở các nhóm CheckFileInfoSchema, BaseWopiViewing, Locks, GetLock, EditFlows,
    FileVersion (2026-12-07). Nhóm ProofKeys không chạy được: bản dòng lệnh ký bằng khoá tự sinh, không phải khoá của
    discovery, nên host có kiểm proof luôn trượt 3 ca (chỉ validator trên mạng của Microsoft dùng được, cần đăng ký CSPP);
    proof của BlueOffice được thử trong `WopiTests`. WOPI PostMessage và đổi tên từ giao diện đã có (2026-12-08, [`wopi-bluedrive.md`](wopi-bluedrive.md) §8a). Sửa ODF qua WOPI (hợp đồng 1.1, 2026-12-13): discovery có `edit`/`editnew` cho `.odt`/`.ods`/`.odp`; trình soạn vẫn lưu OOXML, server chuyển sang đúng loại tệp bằng bo-cli trước khi PutFile (`OdfSaving`: lưu tay, tự lưu của phòng cộng tác, đồng bộ offline; nội dung đã đúng ODF ghi nguyên; không chuyển được thì không ghi, 422 / `save-error`). Định dạng mặc định ODF của tổ chức áp dụng cho `.odt`/`.ods`/`.odp` (bộ ghi ODF giữ đoạn văn, định
    dạng chữ (định dạng từ style được làm phẳng), bảng — gộp ô, viền, nền, hàng tiêu đề, bảng lồng — ảnh (inline, nổi có vị trí/bao chữ) danh sách (nhiều cấp, bullet, tiếp tục sau đoạn chen), đầu trang/chân trang (trang đầu, chẵn/lẻ, trường số trang), chú thích cuối trang/cuối văn bản, liên kết, hộp văn bản và hình (draw:frame/draw:text-box, draw:custom-shape theo kiểu preset; nền, viền, lề chữ, căn dọc, lật; nhóm hình là draw:g, nhóm lồng được làm phẳng), chữ hoa thả (đoạn `w:framePr w:dropCap` + đoạn sau ↔ một đoạn có `style:drop-cap`: `style:length` số ký tự, `style:lines`, `style:distance` = `w:hSpace`, `style:style-name` kiểu chữ của chữ cái kèm font/cỡ; đọc lại tách thành đoạn drop cap `keepNext`, cỡ chữ ước theo số dòng khi kiểu không có; `margin` thành `drop`), đánh số dòng (`w:lnNumType` của section đầu có đánh số ↔ `text:linenumbering-configuration` duy nhất: `text:increment`, `text:offset`, `text:restart-on-page`; section không đánh số ↔ `text:number-lines="false"` trên mọi đoạn, đánh số lại `newSection`/`w:start` ↔ `text:line-number` ở đoạn đầu section; bước số / khoảng cách riêng của section sau không giữ), đánh số trang của section (`w:pgNumType/@w:start` ↔ `style:page-number` trên kiểu đoạn/bảng mở master page, `@w:fmt` ↔ `style:num-format` của page layout: a/A/i/I, `numberInDash` thành số thường), chia cột (`w:cols` ↔ `style:columns` của page layout: số cột, khoảng cách, `style:column-sep`, cột không đều thành `style:column` với `style:rel-width` + thụt đầu/cuối nửa khoảng cách); section liền trang (`continuous`, cùng trang, viền, đầu/chân trang) ↔ `text:section` với kiểu họ `section` mang cột riêng, khối sau `text:section` mở section liền trang mới, trường (PAGE/NUMPAGES ↔ `text:page-number`/`text:page-count`, NUMWORDS/NUMCHARS ↔ `text:word-count`/`text:character-count`, AUTHOR/LASTSAVEDBY ↔ `text:initial-creator`/`text:creator`, TITLE/SUBJECT/KEYWORDS, DATE/TIME không có `\@` ↔ `text:date`/`text:time`, FILENAME [`\p`] ↔ `text:file-name`, REF/PAGEREF ↔ `text:bookmark-ref` dạng `text`/`page`, đọc lại kèm `\h`; trường khác và trường có định dạng riêng thành chữ kết quả), dấu trang (`w:bookmarkStart`/`w:bookmarkEnd` ↔ `text:bookmark-start`/`text:bookmark-end`, đọc cả `text:bookmark` tại điểm; dấu trang trong đầu/chân trang không ghi), bình luận (`office:annotation` với `dc:creator` / `dc:date` / `meta:creator-initials` ở đầu vùng, `office:annotation-end` ở cuối vùng, bình luận không có vùng tại điểm; chữ làm phẳng thành đoạn, trả lời thành bình luận riêng vì ODF 1.3 không có luồng), viền và nền đoạn, viền trang; thay đổi đang theo dõi: chữ chèn / xoá ↔ `text:tracked-changes` (`text:changed-region` với `text:insertion` / `text:deletion` + `office:change-info` người sửa, thời điểm; `text:change-start`/`text:change-end` quanh chữ chèn, `text:change` nơi chữ bị xoá, chữ xoá làm phẳng trong vùng), di chuyển thành xoá + chèn; thay đổi định dạng, dấu đoạn, hàng bảng, ảnh và trong đầu/chân trang vẫn ghi ở trạng thái đã chấp nhận; cả 199 tệp corpus doc qua schema ODF 1.3 và đọc lại qua OpenXmlValidator; hợp lệ theo schema ODF 1.3 / giá trị, công thức, định dạng số (mã §18.8.31 ↔ kiểu dữ liệu §16.29 `number:number-style`/`percentage-style`/`date-style`/`time-style`/`text-style`, nhiều phần và điều kiện `[<0]` qua `style:map`, màu `[Red]` qua `style:text-properties`; phần chữ thứ tư không giữ), ô ngày/giờ ghi `office:date-value`/`office:time-value` và mở lại thành số serial, kiểu ô (viền `fo:border-*` theo độ dày/kiểu nét/màu, đường chéo `style:diagonal-*`, căn dọc `style:vertical-align`, gạch ngang, xoay chữ `style:rotation-angle` / chữ xếp dọc `style:direction="ttb"`, thụt lề `fo:margin-left` (10 pt mỗi mức), co chữ `style:shrink-to-fit`; nét gạch-chấm thành nét gạch), độ rộng cột (`style:column-width`, giữ đúng số pixel), chiều cao hàng cố định (`style:use-optimal-row-height="false"`), hàng/cột ẩn (`table:visibility`), ô gộp (`table:number-columns/rows-spanned` + `table:covered-table-cell`), ghi chú ô (`office:annotation` + `dc:creator`, chữ làm phẳng), trang tính ẩn (`table:display="false"`), liên kết ô (`text:a xlink:href`: URL hoặc `#Trang.A1`; vùng thành liên kết từng ô, tooltip không giữ), định dạng có điều kiện (`style:map` trên style ô: so sánh giá trị / giữa hai giá trị, luật công thức và các luật chữ / ô trống / lỗi / thời gian qua `is-true-formula`; định dạng áp dụng là style chung trong styles.xml; ODF áp điều kiện khớp đầu tiên nên khi đọc lại các luật được đánh `stopIfTrue`; thang màu, thanh dữ liệu, bộ biểu tượng, top 10, trên trung bình, trùng lặp không có trong ODF 1.3; chỉ ô có trong mô hình mang style), thiết lập trang (`style:page-layout` + `style:master-page` trong styles.xml: khổ giấy, hướng, lề, tỉ lệ / vừa trang, số trang đầu, in lưới / tiêu đề, căn giữa; đầu trang / chân trang ba vùng với trường số trang, tổng trang, ngày, giờ, tên trang tính, tên tệp, khác trang chẵn lẻ / trang đầu; mã định dạng chữ trong đầu trang không giữ), vùng in (`table:print-ranges`), bộ lọc tự động (`table:database-range` có nút lọc; điều kiện giá trị/tuỳ chỉnh/Top 10 qua `table:filter`, thứ tự sắp xếp qua `table:sort`; lọc động/màu/biểu tượng không có trong ODF), kiểm tra dữ liệu (`table:content-validations`: số nguyên/thập phân/ngày/giờ/độ dài/danh sách/công thức, thông báo nhập và báo lỗi; `imeMode` không có trong ODF), tên định nghĩa (`table:named-expressions`, tên theo trang nằm trong bảng; tên dựng sẵn `_xlnm.*` không ghi), bảng tổng hợp (`table:data-pilot-table` trên `table:source-cell-range`: trường hàng / cột / giá trị với `table:function` / trang với mục đã chọn theo nhãn cột, trường bố cục dữ liệu, `table:grand-total`; khi đọc, dựng lại bằng `create_pivot` tại góc trên trái của vùng đích; nhóm, trường tính toán, nguồn ngoài và bố cục báo cáo không giữ), biểu đồ (đối tượng con `Object N/content.xml` với `office:chart`/`chart:chart` trong `draw:frame` + `draw:object` neo ô: loại cột/thanh/đường/vùng/tròn/vành khuyên/phân tán/radar/bong bóng/chứng khoán/bề mặt, xếp chồng / 100 %, 3-D, tiêu đề biểu đồ và trục, vị trí chú giải, tên chuỗi, nhãn trục, giá trị X / kích thước bong bóng qua `chart:domain`, trục phụ, biểu đồ kết hợp theo `chart:class` của chuỗi, màu chuỗi; khi đọc, bộ đệm dữ liệu tính lại từ ô; biểu đồ chartex như thác nước, hộp, bản đồ không ghi), hình vẽ (`xdr:sp` dạng có sẵn của drawing và nhóm một hình đã chèn ↔ `draw:custom-shape` + `draw:enhanced-geometry@draw:type`, kiểu dựng sẵn khác đi dưới dạng `ooxml-<prst>`; chữ các đoạn, màu tô và màu viền qua kiểu `graphic` tự động, màu chủ đề đổi ra RGB; tên, chữ thay thế; nhóm nhiều hình kể cả nhóm lồng nhau ↔ `draw:g` với các hình theo toạ độ trang tính, khi đọc khung nhóm lấy từ ô neo và `table:end-cell-address`; hình tô ảnh trong nhóm nhiều hình chưa ghi), ảnh trong trang tính (`xdr:pic` của drawing và ảnh đã chèn ↔ `draw:frame` + `draw:image` neo vào ô, ô cuối `table:end-cell-address`, tên, chữ thay thế `svg:desc`; ảnh giống nhau lưu một tệp `Pictures/`; khi đọc thành nhóm hình tô ảnh giữ tên và chữ thay thế, khung dọn về mép ô gần nhất), bảng (§18.5) ↔ `table:database-range` có tên (`table:contains-header`, nút lọc kèm điều kiện lọc `table:filter`; hàng tổng thành ô thường, kiểu bảng không giữ), chữ nhiều định dạng trong ô (`text:span` + kiểu tự động họ `text`: đậm, nghiêng, gạch, font, cỡ, màu, chỉ số trên/dưới), nhóm hàng/cột (`table:table-row-group` / `table:table-column-group` lồng theo cấp, nhóm ẩn hết ghi `table:display="false"`; khi đọc, hàng/cột tổng sau nhóm ẩn được đánh `collapsed`), bảo vệ (`table:protected` / `table:structure-protected` + `table:protection-key`: mã kiểm tra 16-bit cũ dùng URI `legacy-hash-excel`, băm SHA-512 lặp có muối giữ trong URN riêng; ô `style:cell-protect`), thiết lập hiển thị trong `settings.xml` (thu phóng `ZoomValue`, ẩn lưới `ShowGrid`, ẩn tiêu đề hàng/cột `HasColumnRowHeaders`, màu thẻ `TabColor`, trang tính đang mở `ActiveTable`) và trang tính phải sang trái (`style:writing-mode="rl-tb"` trên style bảng), cố định hàng/cột (`settings.xml` §3.10: `HorizontalSplitMode`/`VerticalSplitMode` = 2 và vị trí) / trình chiếu `.odp` (2026-12-13): slide được làm phẳng như đang hiển thị (`bo_pptx::flatten`: kế thừa placeholder, màu theme, fillRef/lnRef, hình nền của master/layout) rồi ghi bằng `bo_odf::write_odp_deck` — hình preset có tên ODF, đường, ảnh, xoay, nền, đoạn/danh sách (gạch đầu dòng, đánh số), định dạng chữ, bảng (`table:table` trong `draw:frame`: cột, hàng, ô gộp, nền/viền/lề ô theo kiểu bảng đã làm phẳng; `.odp` có bảng của nơi khác cũng mở được thành bảng), SmartArt thành các hình của bản vẽ dự phòng, biểu đồ thành ảnh PNG vẽ như trên slide (`Engine::export_odp`), tô chuyển sắc của hình và nền (`draw:gradient` có tên trong `styles.xml`: tuyến tính, đối xứng hai đầu, toả tròn quanh tâm; mở lại thành `a:gradFill`; gradient nhiều điểm dừng giữ màu đầu/cuối), hoa văn nét (`draw:hatch`: kẻ đơn/chéo theo góc và mật độ của preset, mở lại đúng preset; hoa văn chấm thành màu pha theo tỉ lệ), hình tự do, preset không có tên ODF và connector gấp khúc/cong thành `draw:enhanced-path` (mở lại thành `a:custGeom`), lật hình (`draw:mirror-*`, đường thẳng theo hai đầu đã xoay/lật; xoay/lật của nhóm và khung SmartArt cộng vào hình con), nét đứt (`draw:stroke-dash` theo % độ dày nét, mở lại đúng `prstDash`) và đầu mũi tên (`draw:marker` tam giác/stealth/hở/thoi/tròn, rộng và dài theo độ dày nét), hiệu ứng xuất hiện/biến mất của chuỗi chính (`anim:par` gốc thời gian → `anim:seq` main-sequence, mỗi lần bấm/mỗi mốc bắt đầu một `anim:par`, hiệu ứng có `presentation:preset-class`/`node-type`, `anim:set` visibility + `anim:transitionFilter` hoặc `anim:animate` x/y cho bay vào; hình được đặt `xml:id`; hiệu ứng nhấn mạnh theo tên `preset-id` (xoay bằng `anim:animateTransform`), đường chuyển động bằng `anim:animateMotion svg:path`, mở lại thành đường tự vẽ giữ `presetID` của catalog), video/âm thanh nhúng (`draw:plugin` trỏ tệp trong `Media/` kèm ảnh poster, mở lại thành `videoFile`/`audioFile` + `p14:media`; tệp liên kết ngoài gói bỏ qua), chuyển trang (`smil:type`/`subtype`/`direction` trên kiểu trang, tốc độ, tự chuyển sau `presentation:duration`; các kiểu cổ điển đi-về đúng, kiểu mở rộng p14/p15 thành mờ dần), bóng đổ (`draw:shadow`: lệch, màu, độ mờ đục; ODF 1.3 không có độ nhoè nên mở lại thành bóng cứng), ghi chú; chưa giữ phát sáng, viền mềm, 3-D, kiểu số khác "1."; `bo-cli convert deck.pptx --to odp` cùng đường này); desktop đọc cài đặt tổ
    chức khi khởi động và khi đăng nhập/đăng xuất (cả ở cửa sổ khác), cửa sổ soạn thảo đang mở áp dụng ngay (2026-12-12). Nhận database PostgreSQL ≤ 0.6
    (2026-12-12): `IHistoryRepository.ExistsAsync` của Npgsql báo có bảng lịch sử dù chưa có nên database cũ không được
    nhận; `DatabaseMigrator` giờ hỏi thẳng catalog, phép thử `PostgresMigrationsAndAdoptionWhenConfigured` dựng lại đúng
    database ≤ 0.6 (migration đầu, không lịch sử, không `CollabLog`) và xanh trên PostgreSQL 16.
    Đã chạy thử bản desktop release thật (2026-12-07, `bluedoc.exe`, BlueID dev 1.28, API dev 5300): nút Đăng nhập mở trang
    authorize của BlueID (client `blueoffice-desktop`, PKCE S256, `resource`, redirect loopback `127.0.0.1:<cổng>/oauth/callback`);
    sau khi đăng nhập `ana.nguyen@acme.test`, app tự đổi mã lấy token, hiện tên "Nguyễn Ana" và gọi `GET /api/org/policy`
    bằng bearer (CORS 204 → 200). Chrome trên máy dev không tin CA dev của BlueID nên phần trình duyệt (điền form đăng nhập,
    trả mã về cổng loopback của app) chạy bằng script; phần của app là thật.
10. **Mã hoá**: Agile Encryption đã kiểm chéo hai chiều với một cài đặt độc lập (msoffcrypto-tool, `crates/bo-crypto/tests/interop.rs`).

## Lịch sử
- 2026-12-15: bảng đối chiếu BlueDoc với Word theo từng tab / nhóm / lệnh (`docs/parity/word-comparison.md`, 194 dòng,
  đếm bằng `python scripts/word-comparison-count.py`): từ 74 % lên 89 % trong ngày. Thêm ở BlueDoc (chỉ TypeScript):
  hộp thoại Paragraph (Home / Layout), Borders and Shading cho đoạn, Sort / Show-Hide ¶ / Shading / Borders ở Home ›
  Paragraph, menu kiểu gạch chân, Text Effects and Typography, menu Breaks (Layout), Blank Page, Comment ở Insert, hộp
  thoại Date and Time, Style set (7 bộ kiểu tài liệu của engine) tách khỏi Paragraph spacing, Add Text (mục lục), One Page /
  Multiple Pages / hộp thoại Zoom (cả từ số % ở thanh trạng thái), Gridlines, Page Movement dọc / ngang, Mailings First /
  Last / ô số bản ghi / Update Labels. Web hẹp (điện thoại, máy tính bảng dọc) mở tài liệu ở mức vừa chiều rộng trang.
  Còn cần engine Rust: bookmark, ngắt cột, Wrap Text / thứ tự lớp / Selection Pane, Picture
  Format, tab Draw. Sau đó: Address Block / Greeting Line / Find Recipient, Go To (Ctrl+G), Next Footnote, hộp thoại
  Sort Text, Tabs…, Mirror indents, màu gạch chân, Switch Windows, Save a Copy, Send a copy / PDF (Web Share),
  trang Home của File, Insert › Screenshot + Screen Clipping, gallery kiểu bảng + Table Style Options + bút viền
  bảng, nút Editor ở Home; hộp thoại Paragraph / Borders and Shading hiện giá trị đang có (sửa lỗi: chỉ đổi tô nền
  không còn tự thêm viền hộp). Tiếp: Options › Display / Save (tự khôi phục mỗi N phút), Info › Recover unsaved
  documents, Text from File (.txt/.html), Update Table / Update Index, Match Fields, trình hướng dẫn trộn thư 5 bước,
  Quick Tables, Horizontal Line; kiểm E2E không nút ribbon nào hiện key i18n thô.
  Rồi: trộn thư ra email không cần máy chủ (bản nháp .eml trong .zip), Help › Show training, Border Painter; corpus
  .docx do python-docx ghi (`tests/corpus/external`, `docs/parity/docx-external-corpus.md`: 10/10 round-trip,
  phát hiện dấu đầu dòng phông Symbol U+F0B7 hiện ô vuông — cần sửa Rust); kiểm 375–1920 px sáng/tối có tài liệu mở.
  Tiếp: Design › Set as Default, Mailings › Check for Errors, Text from File nhận .docx, Options › Proofing /
  Advanced / Trust Center, Insert › Online Video (ảnh xem trước + liên kết).
  Rồi: nhóm Arrange cho ảnh (wrap, lớp, căn, xoay — lệnh engine sẵn có), Remove TOC, Delete all comments.
  Sau đó (lệnh engine sẵn có, chưa có giao diện): AutoFormat Now, dấu tách kiểu, Font › Set As Default, chọn khối
  (Alt+kéo, Ctrl+Shift+F8), kéo-thả chữ đang chọn, Insert › Shapes (14 hình) / Text Box / WordArt (6 kiểu riêng), tab
  Shape Format (tô, viền, độ dày, đổi hình), kéo thân hình để dời và góc để đổi cỡ.
  Rồi: vẽ hình / hộp chữ bằng kéo trên trang (con trỏ chữ thập, Esc huỷ), Text Box thành dropdown lớn (4 hộp dựng
  sẵn + Draw Text Box). Tổng so với Word: 89 %.
  **Tạm dừng cuối ngày 2026-12-15 (theo yêu cầu chủ dự án).** Đã đẩy hết lên `feat/blueid` (tới `f3207034`).
  Đang dở: `cargo test` theo từng crate (chạy bằng vòng `cargo test -p <crate>`, xoá `.pdb` sau mỗi crate vì ổ D đầy) —
  8/39 crate xanh (bo-binary, bo-encoding, bo-model, bo-opc, bo-cli, bo-crypto, bo-docx, bo-drawingml), dừng ở
  bo-engine; chạy cả workspace một lần làm đầy ổ D (PDB ~18 GB) và hết RAM khi link. Cây làm việc vẫn có thay đổi
  chưa commit của phiên khác (Rust page_master / spell / slide_edit / edit.rs, chuỗi server) — test Rust chạy trên chúng.
  Tiếp theo: chạy nốt test Rust từ bo-engine; hàng còn "Chưa" / "Một phần" chỉ TS: Select Objects / Selection Pane.
  Chờ người dùng: "build desktop" / "chạy tiếp" cho việc Rust (dấu đầu dòng U+F0B7, Cover page, Picture styles,
  bookmark, Arrange cho hình, `canUndo` trong hộp chữ, gõ đè vùng chọn thành 2 bước hoàn tác); "commit server" cho
  chuỗi tiếng Anh ở server. Lỗi chập chờn đã biết: E2E "Next footnote" (~1/12), "Block selection" (1 lần).
  Chưa commit (dở, chưa chạy kiểm): Text from File nhận `.odt` — `packages/editor/src/odtToHtml.ts`, test
  `packages/editor/test/odt-to-html.test.ts`, nối vào `insert.textFromFile` trong `BlueEditor.tsx`. Mai: chạy tsc +
  vitest + E2E ribbon-labels, sửa nếu đỏ, rồi commit. Lần chạy tiếp test Rust bị bộ phân loại an toàn chặn: cần
  người dùng nói lại "chạy tiếp test rust".
  **Tạm dừng 2026-12-16 (phiên tổng hợp yêu cầu).** Đã đẩy tới `b0a5197e`: `.odt` cho Text from File, Set as Default
  giữ màu/phông chủ đề, Page Border trong Borders and Shading, Draw Table, thẻ Insert xếp nhóm như Word (một hàng
  ribbon; thẻ Developer mới cho Content control / XML mapping / Classic forms; công cụ phương trình sang thẻ Equation),
  biểu tượng Sort / ¶ / Go To. `out\desktop\bluedoc.exe` là bản 15:32 (chưa có thẻ Insert mới): lần build lại bị dừng vì
  thiếu RAM. Tiếp theo: "build desktop" rồi chụp thẻ Insert cạnh Word; test Rust từ bo-engine; a11y BlueSheet bị quá
  thời gian một lần (chưa chạy lại).
  **2026-12-19/20:** `bd4db166` — ribbon desktop Windows thấp như Word (nút 24 px, nút lớn 58 px khi chưa chọn mật
  độ), tên nút lớn hai từ xuống dòng dưới biểu tượng (rộng tối đa 72 px), nhóm Symbols đủ chữ ở 1282 px. Bản
  `out\desktop\bluedoc.exe` build lại 2026-12-20 06:40 (có `bd4db166`), đã chụp thẻ Insert cạnh Word: chiều cao ribbon,
  thứ tự nhóm và nhãn khớp; còn thiếu 3D Models / Screenshot (desktop), Links là một nút thay vì menu.
  **2026-12-21:** test Rust xanh ở mọi crate còn lại (bo-engine 1.153, 28 crate sau 2.741 test; chạy từng crate với
  `CARGO_PROFILE_DEV_DEBUG=0` vì `.pdb` của bo-engine làm đầy ổ D); a11y BlueSheet qua; Insert › Links thêm
  Cross-reference. Sau đó: dấu đầu dòng phông Symbol/Wingdings (U+F0B7…) hiện đúng; Remove Current Cover Page (bìa từ
  thư viện vào control trang bìa); hộp thoại Bookmark (lệnh `bookmark*` qua cầu JSON); biểu tượng ribbon màu riêng
  (`packages/ui/src/icons/color.tsx`, thẻ Insert + Clipboard/Editing/Dictate), nút lớn 32 px, nút nhỏ desktop 16 px;
  Home desktop bỏ nhóm History, Font hai hàng + nút góc, dãy Styles hiện trên ribbon ở 1294 px. Còn: nhãn
  Find/Replace/Select, Arrange, Selection Pane, kiểu ảnh. Tiếp theo: các mục Word cần engine (bullet U+F0B7, xoá trang bìa, kiểu ảnh, bookmark, Arrange, Selection Pane).
- 2026-12-14: giao diện mặc định tiếng Anh ở mọi app; web BlueDoc theo dáng bản online (thanh tiêu đề sáng, tên tệp bên
  trái, ribbon một hàng giữ đủ nhóm Paragraph — nhóm cuối vào "…" trước khi nhóm nào gập lại — và ô chọn kiểu, không
  thước; `blueoffice.webLayout=classic` trả dáng cũ); ribbon/thanh trạng thái dùng được ở cửa sổ hẹp (375–1920 px);
  `.odt` giữ đánh số dòng và chữ hoa thả. Sửa: nút tuỳ chọn dán còn sau khi dán dạng ảnh. Bộ E2E web chạy theo lô: các
  spec lỗi thời theo số đo cũ được chỉnh (thời gian chuyển động 80 ms, bình luận ở "đánh dấu đơn giản" vẫn là bong bóng,
  chú thích dài của notes-05 nằm trọn trang 2, ảnh không tính là từ — đối chiếu lại bằng Word qua COM).
  Ribbon BlueDoc đo cạnh Word desktop ở cửa sổ 1366 px (125 %): Paragraph hai hàng (không còn gập), thư viện dấu đầu
  dòng / đánh số cạnh nút danh sách, Insert tách nhóm Text khỏi Equation và xếp chồng menu Header & footer / Building
  blocks, Tracking hai hàng, Layout có ô thụt lề / giãn cách, nút nhỏ xếp cột ba hàng cạnh nút lớn và hiện tên khi còn
  chỗ (Views, Page setup, Mailings, References), tên nhóm sát đáy ribbon ở mọi tab, phần rộng thừa trả lại cho nhóm bên
  trái; tab Design có menu Colors / Fonts / Effects. Bản desktop Tauri (bluedoc/bluesheet/blueslide.exe) build lại, mặc
  định tiếng Anh. Bộ mẫu kiểu (Style Set) ở tab Design là ô trang thu nhỏ; nút mũi tên thư viện danh sách đủ 24 px (WCAG). Còn thiếu so với Word: nhóm Arrange ở tab Layout (cần lệnh engine bao chữ / thứ tự lớp cho tài liệu).
- 2026-12-07: tích hợp bộ Blue theo phiên điều phối (parity tạm dừng, nhánh `feat/blueid`): .NET 10; đăng nhập BlueID
  (web qua máy chủ — cookie `__Host-bo_session`, thẻ ở máy chủ; desktop là ứng dụng gốc `blueoffice-desktop`, chuyển hướng
  loopback `127.0.0.1:{cổng}/oauth/callback` + PKCE + `resource`, HTTP tới BlueID qua Rust `ureq`); lọc mọi bảng theo
  `tid`, phiên soạn thảo và phòng cộng tác ghi đúng tenant (thẻ host BOHP mang `tid` khi `TenantFromToken`); sự kiện
  BlueID + đăng xuất kênh sau, kho thu hồi dùng chung CSDL/Redis cho nhiều nút (phép thử hai nút trên SQLite, PostgreSQL,
  Redis thật); BlueAdmin 1.0 `/blueadmin/v1` (BlueAdmin đã kiểm hợp đồng), `OFFICE_ADMIN` của BlueID 1.27; cài đặt tổ chức
  áp dụng ở web và desktop (tắt BlueScript/ký số, URL dấu thời gian, định dạng mặc định ODT/ODS). Cổng dev web 5310
  (5173 dành cho BlueChat/BlueMail). Kết quả: .NET 313, platform 196, editor 499, sheet-editor 309.
- 2026-11-11: hoàn tất mọi hạng mục `[ ]` P2 còn lại ở mức `[x]`/`[p]` (BlueAI, add-in, REST API, BlueScript theo lịch trên máy chủ, VBA → BlueScript + xem mã macro, từ đồng nghĩa, mực → hình, album/dàn ý/dùng lại slide, điều khiển từ điện thoại + chiếu trực tuyến, gợi ý thiết kế + phân tích nhanh, biểu đồ bản đồ, xoá nền ảnh, sửa phương trình tại chỗ, định dạng phụ SYLK/DIF/PRN/DBF/EPUB/mở PDF, tab ngữ cảnh + ribbon tự ẩn, thư viện biểu tượng, trình đọc tập trung, nợ kỹ thuật MISC-002/003/004). Rà soát định kỳ lần 6 (fidelity: mở + lưu 100 %, lỗi validator còn lại đều đã biết). Vòng rà soát cuối đã bắt đầu: kiểm WCAG 2.2 AA tự động (axe) + đi bằng bàn phím (18 lỗi đã sửa), bộ tệp độc hại 49 mẫu (`bo-cli sample-hostile`, 3 lỗi engine đã sửa), chế độ fuzz soak (`BO_FUZZ_SECONDS`). Đang làm: CI xanh (PR #1), lớp văn bản cho trình đọc màn hình, giữ macro khi lưu tệp cũ, vòng hoàn thiện các mục `[p]` P0.
- 2026-11-10 (đêm, phiên mới): SHEET-FN-CUBE xong (hàm cube/RTD giữ công thức + giá trị cache); gộp SLIDE-ACTION-001 (hyperlink & action — một phần), CORE-CITE-001 (trích dẫn & tài liệu tham khảo — một phần), CORE-FMT-003 (HTML/MHT/Flat OPC/Excel XML 2003 — một phần); `docs/user-guide/` (hướng dẫn người dùng tiếng Việt, bản đầu); gom hàm GUID (CORE-MISC-006). Regression đầy đủ trên `main`: fmt, clippy, `cargo test --workspace`, deny, WASM, typecheck, lint, license, `pnpm test`, .NET 207, E2E web 138 (130 + 8 clipboard, chạy tuần tự), cộng tác 9/9 — xanh sau khi sửa hai kỳ vọng E2E lỗi thời (locator ngăn Kiểu, danh sách định dạng Lưu thành).
- 2026-11-10 (tối, bàn giao — chi tiết ở `docs/parity/HANDOFF.md`): gộp thêm CORE-SCRIPT-001/002 (BlueScript sandbox QuickJS + ghi macro), CORE-COLLAB-001 (đối tượng mới + hiện ai đang sửa), CORE-UI-002/003/004/005 (màn hình Tệp, menu chuột phải + thanh nổi, KeyTips + phím tắt + F4, tuỳ biến ribbon/QAT), SHEET-PERF-001/002 (1 triệu dòng: sort 1,84 s, lọc 1,01 s, pivot 2,38 s qua engine), CORE-PERF-001 (.docx 1.000 trang 3,9 s native / 4,6 s WASM; sửa rò rỉ cache), CORE-LANG-001/002 (dịch, đọc chính tả qua provider), SHEET-PQ-001 (Lấy & biến đổi dữ liệu, crate `bo-query`), SHEET-DM-001 (data model, measure, pivot nhiều bảng), SLIDE-REC-001 (ghi thuyết minh/camera/nét vẽ/thời gian), CORE-3DMODEL-001 (glTF/OBJ/STL, crate `bo-model3d`), SLIDE-ZOOM-001, DOC-STYLE-001. Rà soát định kỳ lần 5: fidelity .docx 98,8 % / .xlsx 98,1 % / .pptx 100 %, làm mới 15 baseline (thay đổi có chủ đích). E2E desktop 15/15 (msedgedriver 157) sau khi cập nhật test cho màn hình Tệp. BACKLOG: 66 `[x]`, 75 `[p]`, 28 `[ ]`; MATRIX: Chung 54 %, BlueDoc 69 %, BlueSheet 57 %, BlueSlide 67 % (tính ở lần rà soát 5). Còn dở: E2E web tuần tự + desktop cho hai mục gộp cuối; nhánh chưa gộp SLIDE-ACTION-001, CORE-CITE-001; nhánh dở CORE-FMT-003, DOC-BB-001, CORE-UI-007.
- 2026-11-10 (phiên tiếp): gộp CORE-EMBED-001 (nhúng/liên kết workbook, OLE — một phần), CORE-VERSION-001 (so sánh phiên bản Doc/Sheet/Slide + Hiện thay đổi — một phần), CORE-LANG-003 (đọc to + tô từ — một phần), CORE-SMART-005 (SmartArt trong BlueDoc/BlueSheet), CORE-FMT-002 (PDF/A-1b/2b/3b, PDF có thẻ, dấu trang — một phần, chưa veraPDF), DOC-TPL-002 (kiểm tra + sửa thể thức NĐ 30 cho tài liệu bất kỳ), CORE-MISC-005 (`RefShift` chung: điều khiển biểu mẫu, sparkline, khung, comment luồng, kịch bản dịch theo chèn/xoá hàng cột), CORE-COMMENT-001 (@mention + thông báo + giao việc), CORE-UI-001 (tab ngữ cảnh, ribbon đơn giản, Ctrl+F1), CORE-UI-006 (ngăn tác vụ dock/float — một phần). Sửa: đồng hồ do host đặt (`set_clock_ms`) không còn bị giờ hệ thống ghi đè; nhấp đúp vào lề không còn đóng header ngay (kết quả `oleInfo` mang trạng thái story); `autoCorrect`/`proofOptions` và các lệnh truy vấn mới không đánh dấu tệp host là chưa lưu. Regression: Rust, TS, .NET 161, E2E web 108/108 (chạy tuần tự; song song lúc máy tải nặng có ca hết giờ), E2E cộng tác 9/9. Dọn 45 GB `.pdb` cũ trong `target/`.
- 2026-11-10 — rà soát định kỳ lần 4 (sau 51 mục): fidelity .docx 98,8 %, .xlsx 98,0 %, .pptx 100 % (lỗi còn lại đều đã biết); làm mới baseline các trang biểu đồ (bộ vẽ dùng định dạng trong file); MATRIX: Chung 40 %, BlueDoc 61 %, BlueSheet 55 %, BlueSlide 62 %; sửa `bo-cli roundtrip` ghi .xlsx/.pptx đúng định dạng (trước ghi thành .docx); BACKLOG thêm CORE-MISC-003/004/005 (clipboard bất đồng bộ, tên lệnh trùng, đối chiếu số mục spec, đối tượng neo ô khi chèn hàng/cột).
- 2026-11-09: giao diện (BlueOffice-UI-PROMPT): `docs/ui/` (DESIGN, glossary, shortcuts, BACKLOG); token thiết kế sinh tự động (brand tạm #1F6FEB, màu nhấn chàm/xanh ngọc/hồng san hô theo `data-app`, thang xám 12 bậc, trạng thái, light/dark/tương phản cao, mật độ, chuyển động), bộ icon theo command id + SOURCES.md, font UI Be Vietnam Pro. Parity: tìm/thay nâng cao (CORE-FIND-001), Flash Fill (SHEET-FLASH-001, một phần), công cụ phân tích thống kê (SHEET-ATP-001, một phần; nhãn kết quả viết lại theo cách diễn đạt riêng), danh sách đa cấp mới + liên kết heading + đặt giá trị (DOC-LIST-001, một phần). Đợt 2: Quản lý kịch bản + báo cáo (SHEET-WHATIF-003), Tự động sửa khi gõ (CORE-AUTOCORR-001, một phần). Đợt 3: công cụ bảng BlueDoc (DOC-TABLE-001, một phần), ENCODEURL/FILTERXML/WEBSERVICE (SHEET-FN-WEB, một phần; 508/515 hàm), bảng ký tự Unicode dùng chung 3 app (CORE-SYMBOL-001). Khung cửa sổ chung (UI-FRAME-001: thanh tiêu đề 40px theo màu nhấn app + thanh truy cập nhanh, thanh trạng thái 24px). Đợt 4: chế độ hiển thị sửa đổi, bong bóng lề, ngăn danh sách (DOC-REVIEW-001, một phần). Ô tìm lệnh Ctrl+Q/Alt+Q (UI-FRAME-003). Kiểu/màu/bố cục nhanh/mẫu biểu đồ (CORE-CHART-007, một phần), viền trang + màu trang + hình mờ + chủ đề (DOC-PAGE-001, một phần). Đợt 5: Solver phi tuyến/tiến hoá + báo cáo (SHEET-SOLVER-002), kiểm tra tài liệu/trợ năng/tương thích (CORE-INSPECT-001, một phần), trường biểu mẫu cũ + chỉ điền biểu mẫu (DOC-FORM-001, một phần), tuỳ chọn dán + lịch sử clipboard (CORE-PASTE-001, một phần). Đợt 6: chính tả theo w:lang + hộp thoại F7 (CORE-SPELL-005), 8 mẫu văn bản hành chính NĐ 30 + kiểm tra thể thức (DOC-TPL-001); một phần: điều khiển biểu mẫu BlueSheet (SHEET-FORMCTL-001), bảo vệ/nhãn độ mật (CORE-SEC-001), chế độ xem BlueDoc (DOC-VIEW-001), drop cap/cột/đánh số dòng/gạch nối/chữ dọc (DOC-LAYOUT-001), xuất video/GIF (SLIDE-EXPORT-001). Sửa: từ chối mật khẩu kiểu cũ của bảo vệ biểu mẫu thay vì chấp nhận mọi mật khẩu. Đợt 7: sắp xếp/lọc nâng cao + Advanced Filter (SHEET-DATA-001); một phần: công cụ dữ liệu + dàn ý (SHEET-DATA-002), sparkline (SHEET-SPARK-001), handout/ảnh/gói trình chiếu (SLIDE-EXPORT-002), dòng chữ ký (CORE-SIGLINE-001). Sửa: chữ gõ sớm khi tài liệu đang mở không còn bị mất; E2E dùng clipboard chạy tuần tự (project `clipboard`). Đợt 8: soát chính tả trong ô BlueSheet và text BlueSlide (CORE-SPELL-006), audio/video trim/fade/bookmark/phụ đề (SLIDE-MEDIA-001); một phần: custom show + công cụ trình chiếu (SLIDE-SHOW-001), thuộc tính ký tự nâng cao + ruby (DOC-FMT-001), reflection/soft edge/text warp (CORE-SHAPE-002). Sửa: ô sửa chữ slide bỏ qua kết quả engine dội về muộn. Đợt 9 (một phần): chế độ xem bảng tính — Page Break Preview, Page Layout, Custom Views, Show Formulas (SHEET-VIEW-001); theo dõi di chuyển + định dạng + khoá mật khẩu (DOC-REVIEW-002); mẫu/biến thể macro + .thmx (CORE-FMT-001); Custom XML + data binding (DOC-CC-002). Đợt 10 (một phần): trộn thư mở rộng (DOC-MERGE-001), checkbox/ảnh trong ô + IMAGE (SHEET-CELL-001), luồng in chung + bảng In (CORE-PRINT-001), ink InkML + thẻ Vẽ BlueSlide (CORE-INK-001). UI: ribbon hiện icon theo command id (UI-ICONS-002). Đợt 8: CF đầy đủ (SHEET-CF-001), tham chiếu nâng cao (DOC-REF-001), bảng (SHEET-TABLE-001); một phần: kiểm tra công thức (SHEET-AUDIT-001), sửa master/layout/theme (SLIDE-MASTER-001), công cụ ảnh (CORE-PIC-001), in bảng tính (SHEET-PRINT-001), các dạng xem BlueSlide (SLIDE-VIEW-001). Đợt 9: định dạng số lịch âm/DBNum/xoay chữ (SHEET-NUMFMT-001); một phần: sửa điểm + ghép hình + connector (CORE-SHAPE-001). Sửa: dạng xem dàn ý giữ dòng đang gõ khi engine trả lại chính thay đổi của nó; kiểm tra lúc biên dịch cho hình dạng lệnh sheet. Agent song song trong worktree (CARGO_TARGET_DIR riêng).
- 2026-11-08 (phiên cuối): hợp nhất nhánh `wip/misc-formats` còn dở (comment luồng BlueSheet [MS-XLSX] threadedComments,
  comment hiện đại BlueSlide [MS-PPTX] p188, vẽ SmartArt fallback trong BlueSheet/BlueSlide, chuyển TCVN3/VNI khi mở
  .docx/.xlsx, nhóm corpus slide-notes/theme/smartart ≥ 3 file) — giữ thanh cảnh báo macro, mật khẩu, bảo vệ sheet của
  `main`. `bo-cli validate` (OPC + OpenXmlValidator) và `bo-cli fidelity-report` (prompt §4). Cộng tác: bảng trong
  header/footer/chú thích/comment gộp theo từng ô. BlueDoc: giữ thông báo tiếp trang của chú thích khi ghi lại.
  Sửa: hàng chèn vào bảng có ô chờ xoá (track changes) không còn rỗng; Hộp tên BlueSheet chuyển tiêu điểm ngay (ký tự
  gõ liền sau Enter không bị mất); locator E2E "Xuất PDF". Baseline visual diff làm mới (bản render trước merge giống
  hệt từng pixel — lệch do các thay đổi layout trước đó). E2E cộng tác 9/9 (kể cả `collab-embed` export-pdf trước đây đỏ).
  Tiếp theo trong phiên: nhóm corpus `binary-doc` đủ 3 file; server chạy nhiều instance (lease phòng Redis, 4009,
  `docker-compose.multi.yml`); hình 3D slide (mặt xoay, đùn, vát, contour, ánh sáng); ký số: thuật toán yếu theo thời gian
  (`--sunset`), POE theo chuỗi gia hạn B-LTA, kiểm tra ECDSA P-256/P-384.
- 2026-11-08 (cuối phiên): Cộng tác — bảng lồng trong ô bảng BlueDoc gộp theo từng ô (`rebuild_nested`); BlueSlide
  master/layout/theme khoá theo id ổn định (part tạo trong phiên có khoá theo client, tham chiếu `lk`/`@m`/`@t`/`@l`) nên
  hai người dán slide từ deck khác cùng lúc giữ cả hai thiết kế; tên part mới (ảnh, media…) của replica cộng tác có hậu
  tố chữ theo client (`build::salt_names`) nên ảnh dán đồng thời không đè nhau. E2E cộng tác: 8/9 xanh; test chèn hàng
  sửa để mở nhóm ribbon bị thu gọn. **Còn đỏ**: `collab-embed.spec.ts` "export-pdf" — tên file tải về là `download`
  thay vì `Nhúng SDK.pdf` (có thể do bản Chromium trong container khác bản Playwright 1.64 cần; chưa xác minh trên CI).
  Việc tiếp theo: các mục 1, 5, 8, 9 của "Hạn chế đã biết".
- 2026-11-08 (sau cùng): BlueSheet nhận ngày gõ có tên tháng (`15 Mar 2024`, `March 15, 2024`, `15 tháng 3 năm 2024`,
  `15/Thg3/2024`, `tháng 3/2024`) → số serial + định dạng dựng sẵn 15/17/22. Ký số: kiểm tra thu hồi bằng CRL
  (`bo-cli verify --crl`). Gói zip ghi ra giống hệt nhau trên Windows và Linux (corpus slide hết lệch). Thanh công
  thức hiện ngày cho mọi định dạng ngày. Wrap tight ôm theo cạnh đa giác `wp:wrapPolygon` (giữ đủ đỉnh khi lưu).
  Rà soát lại "Hạn chế đã biết". Sửa lỗi cache layout không theo định nghĩa style (đổi style/undo/mở tài liệu khác hiện
  cỡ chữ cũ); đổi style / numbering / thiết lập trang của section chỉ dàn lại phần bị ảnh hưởng. Ký số: OCSP
  (`bo-cli verify --ocsp FILE | --ocsp-fetch`), kiểm chéo với `openssl ocsp`; tự tải CRL (`--crl-fetch`); PAdES B-LT
  (`bo-cli ltv`, kiểm chéo với pyHanko); đọc được CRL v1; PAdES B-LTA (`ltv --tsa`). Server: EF Core migrations
  thay `EnsureCreated`; `bo-desktop` build/test được trên Linux (gói GTK/WebKitGTK).
  Cộng tác: comment/chú thích thêm đồng thời không còn trùng id (trước đó một comment bị mất); chèn hàng + cột đồng
  thời không còn để hàng mới thiếu ô; BlueSheet: vùng CF/DV thêm trong lúc người khác chèn hàng dịch đúng.
  BlueSheet: chèn/xoá hàng cột giờ dịch cả biểu đồ (ô neo + tham chiếu series; trước đó biểu đồ trỏ sai dữ liệu), ghi
  lại vào file chỉ sửa `<c:f>` và `<xdr:row>/<xdr:col>` (lossless, OpenXmlValidator hợp lệ). Tương tự pivot: vị trí
  báo cáo và nguồn cache dịch theo (trước đó refresh ghi báo cáo đè lên vị trí cũ); freeze pane: chèn/xoá hàng cột
  trong vùng đóng băng đổi số hàng/cột đóng băng. Ký số trên web: CRL/OCSP qua `POST /api/revocation/fetch` (chống
  SSRF) — trình duyệt không gọi thẳng CA được.
- 2026-11-08 (khuya): pivot đầy đủ (tổng phụ, 3 bố cục, nhóm ngày/số, trường tính toán, 14 kiểu "hiển thị giá trị",
  lọc/top-N, kiểu); E2E cộng tác với server thật + desktop cộng tác qua deep link (sửa lỗi caret người vào sau nhảy cuối
  tài liệu); chú thích sửa trên trang, header/footer liên kết section trước, track changes bảng/ảnh/page setup; ô bảng
  slide trên canvas, connector giữ xoay/lật, dán slide sang deck khác, blur/glow thật trong PDF.
- 2026-11-05: Phase 1 hoàn thành; đổi tên sản phẩm BlueWrite → BlueDoc (ADR-0006).
- 2026-11-07: Phase 2–6A phần cốt lõi trên các nhánh song song, hợp nhất vào `main`; `bo-sign`, `bo-collab`,
  `editor-sdk`, `bo-validate`, fidelity CI.
- 2026-11-08 (tối): layout tăng dần (< 16 ms), công thức 10k phụ thuộc 26 ms, pivot, UI BlueDoc còn thiếu (font, Format
  Painter, thước kẻ, page setup, header/footer, bảng, mẫu NĐ30), BlueSlide (rich text, clipboard, connector, bảng,
  màn hình khán giả), visual diff, E2E desktop.
- 2026-11-08: BlueSheet/BlueSlide UI đầy đủ, chỉnh sửa slide, tính năng tài liệu Phase 5, chế độ nhúng, cộng tác trực tiếp
  doc/sheet/slide; build release desktop `bluedoc.exe` (33,7 MB) chạy thử mở `.docx` qua tham số dòng lệnh.
