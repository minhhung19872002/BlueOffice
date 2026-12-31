# Báo cáo thị giác desktop BlueOffice

Trạng thái: **đang thực hiện, checklist chưa sạch**. Mục tiêu, phạm vi và các ngoại lệ được
cập nhật tại đây; số đo hiệu năng nằm trong [RESULTS.md](../perf/RESULTS.md).

## Nền tảng đang chuyển đổi

- Đã thêm Fluent UI React v9 và Fluent System Icons, dùng giấy phép MIT; xem
  [THIRD_PARTY_NOTICES.md](../../THIRD_PARTY_NOTICES.md). Logo và icon ứng dụng BlueOffice giữ nguyên.
- Đã tạo theme Fluent riêng theo màu nhấn của từng ứng dụng cho light/dark và theme tương phản
  cao; giữ font/token BlueOffice ở gốc. Thanh truy cập nhanh đã dùng Fluent Button và ba icon
  Fluent. Ribbon, dialog, menu và các điều khiển khác **chưa** được chuyển đầy đủ.
- [Ảnh trước, 125%](screens/before-125/manifest.json): ba app, light/dark, các tab ribbon và
  màn hình Tệp trên WebView2 thật. DPR trong WebView là 1,375 vì thang Windows 125% và zoom
  WebView. Các ảnh dùng tài liệu mới trống; chưa phải bộ ảnh kiểm tra chữ tài liệu mẫu.
- Bộ [ảnh sau, 125%](screens/after-125/manifest.json) đã chụp lại với thư mục khôi phục
  cách ly. Ví dụ: BlueDoc [trước](screens/before-125/doc-light-home.png) /
  [sau](screens/after-125/doc-light-home.png), BlueSheet
  [trước](screens/before-125/sheet-light-home.png) / [sau](screens/after-125/sheet-light-home.png),
  BlueSlide [trước](screens/before-125/slide-light-home.png) /
  [sau](screens/after-125/slide-light-home.png). Ảnh sau ban đầu có banner khôi phục không được sử dụng.

## Rà soát ban đầu

| Kiểm tra | Kết quả hiện tại |
|---|---|
| Nền, font và màu thương hiệu | Đã sửa Fluent không ghi đè font web và nền BlueOffice; đã chụp lại trên bản desktop mới; cần rà đầy đủ các màn hình. |
| Viền và độ sắc ở 100/125/150/200% | Chưa xác nhận; hiện mới chụp 125%. Chưa có màn hình thứ hai để thử kéo qua DPI khác. |
| Trang tài liệu | Đã sửa dải đen ở đầu trang: con trỏ có `position: static` và rộng bằng trang do CSS lớp phủ tạo động không được áp dụng trong desktop. Đưa toàn bộ CSS lớp phủ vào stylesheet đóng gói; [ảnh sau sửa](screens/fix-caret-125/doc-light-home.png) trên release Windows 125% không còn dải đen. Đã thêm kiểm thử kích thước/vị trí con trỏ vào desktop E2E. |
| Khoảng cách và cắt chữ | Một số nhãn nhóm ribbon thu gọn như “Giọn…”; chưa hoàn thành rà tất cả tab và sửa. |
| Dialog, menu, tooltip | Đã chụp 10 ảnh đại diện light/dark ở 125%: [manifest](screens/dialogs-125/manifest.json), ví dụ [BlueDoc](screens/dialogs-125/doc-light-dialog-font-effects.png), [BlueSheet](screens/dialogs-125/sheet-light-dialog-chart.png), [BlueSlide](screens/dialogs-125/slide-light-menu-table.png). Bộ mới đã chụp các lệnh đại diện bị thu gọn; tooltip và các dialog còn lại chưa được bao phủ. |
| DirectWrite và renderer GPU native | Chưa triển khai; xem [ADR-0017](../adr/0017-desktop-document-rendering.md). |
| Visual regression CI | Đã thêm lệnh chụp/so sánh tab, màn hình Tệp và một số dialog/menu; chỉ so khi có artifact baseline CI cùng viewport/DPR. Lần đầu hoặc thiếu artifact chỉ báo cáo; nhiều dialog/menu, tooltip và DPI khác chưa được bao phủ. |

Script [capture-desktop-ui.mjs](../../scripts/capture-desktop-ui.mjs) xác nhận tab được chọn
trước mỗi ảnh và ghi DPR vào manifest. [compare-desktop-ui.mjs](../../scripts/compare-desktop-ui.mjs)
từ chối so sánh khi kích thước hoặc DPR khác. Không dùng ảnh mô phỏng làm bằng chứng cho DPI thật.

## Kiểm tra tiếp theo

- Màn hình Tệp BlueSheet: nền hover được làm tối để chữ trắng đạt tương phản; bài kiểm tra
  accessibility BlueSheet đã qua trên bản web build lại. Test chuyển theme chờ trạng thái
  sáng ổn định trước khi đổi lần tiếp theo.
- Ảnh sửa con trỏ được chụp với executable SHA-256
  `4629ac6dd15d4ae8dbe7ea93348b04522ec5860de9baeb0bf3f31aec1331ba5c`.
  Bộ ảnh này mới có BlueDoc light 125%; không thay thế bộ ảnh đủ màn hình và DPI.

Script chụp có thêm các dialog/menu đại diện và báo cảnh báo khi không mở được điều khiển.
Ở bộ ban đầu, Giãn dòng và Thay thế của BlueDoc cùng Định dạng ô của BlueSheet bị thu gọn;
bộ mới đã mở được chúng qua nhóm ribbon và phím tắt. Hộp thoại hiệu ứng/giãn cách ký tự
không đại diện toàn bộ hộp thoại phông chữ.

## Ảnh bản release đo 10 lượt

[Bộ 80 ảnh](screens/after-immediate-125/manifest.json) được chụp ở Windows 125% trên
cùng SHA-256 `75e9508742bbb0f8fdaab4de7a2f8b7bc0d9e5dca759697d118820b222acda56`
như phép đo hiệu năng: ba app, light/dark, các tab và một số dialog/menu. Trước mỗi màn
hình, script đặt lại lựa chọn trong profile WebDriver tạm để trạng thái ngăn của app trước
không lọt sang ảnh sau. Ảnh BlueSlide dark đã được chụp lại sau khi phát hiện ngăn hiệu ứng
còn mở từ phiên trước. Chưa thể kết luận checklist sạch: vẫn thiếu nhiều dialog/menu, tooltip, tài liệu chữ mẫu,
các DPI khác và so sánh màn hình thứ hai.

Một thay đổi tiếp theo cho nhãn nhóm ribbon đã qua kiểm tra web trên các tab của ba app ở
độ rộng 720, 900, 1.164 và 1.366 CSS px; không còn nhãn nhóm bị cắt trong phép thử này.
Đây là kiểm tra trình duyệt, chưa xác nhận ảnh desktop mới hay các DPI vật lý.

Kiểm tra lại ngày 2026-11-14: build web và hai bài E2E Chromium cho nhãn ribbon và
menu tùy chọn dán đều đạt. Kiểm thử đơn vị mô phỏng đổi chế độ dán bất đồng bộ và
mở lại menu trong lúc chờ; E2E xác nhận luồng mở lại menu sau khi chọn chế độ.

## Độ nét giao diện Rust tự vẽ so với trình soạn thảo desktop (2026-11-14)

So sánh black-box `bluedoc-native.exe` với một trình soạn thảo văn bản desktop mở cùng
`tests/corpus/doc/phase1-sample.docx`, cùng máy (Windows 125%, ClearType bật), zoom 100%,
chụp cửa sổ 1500×1102 px vật lý rồi phóng 4× từng vùng.

| Hạng mục | Trước | Sau |
| --- | --- | --- |
| Icon ribbon | nét 1,67 px trải trên hai hàng pixel → nhòe | nét làm tròn xuống số pixel nguyên, căn vào tâm/biên pixel; chấm vẽ thành ô vuông đặc |
| B / I / U / abc / x₂ / x² / A▴ / A▾ | hình nét mảnh | chữ thật theo định dạng nó áp dụng, chỉ số và mũi tên màu nhấn |
| Ô phông chữ / cỡ chữ | không có mũi tên | tam giác ▾ bên phải |
| Chữ trong trang | ClearType giảm màu (độ phủ mực 0,115, có viền màu) | xám + khớp lưới dọc: độ phủ mực 0,120 so với 0,122 của bản đối chiếu, không viền màu |
| Chữ giao diện | ClearType hệ thống | ClearType hệ thống, chế độ GDI classic (`BLUEOFFICE_UI_TEXT=natural\|system` để so) |

`BLUEOFFICE_TEXT=light` giữ cách vẽ chữ trang cũ. Phép đo: tỉ lệ pixel tối/mờ và sắc độ
trên vùng thân văn bản (bỏ gạch đỏ chính tả của bản đối chiếu).

Vòng 2 (cùng ngày): thân ribbon nền xám trung tính `#f3f3f3` (ô nhập và ô kiểu trắng),
icon có màu nhấn theo bảng màu riêng (không mô phỏng icon của hãng khác), thêm Aa (đổi chữ
hoa/thường, menu), Tô nền đoạn (menu màu, §17.3.1.31 shd), Màu chữ, Tô sáng và ¶.
Đối chiếu thêm ở zoom 150%: độ phủ mực thân văn bản 0,1109 so với 0,1102 của bản đối
chiếu, tỉ lệ pixel đậm cao hơn (nét sắc hơn); ribbon ở DPI 100% và 125% đều khớp lưới pixel.
Vòng 3: thêm vào engine và ribbon viền đoạn văn (§17.3.1.24 pBdr, menu cạnh/hộp/lưới/bỏ)
và sắp xếp đoạn văn (thứ tự từ điển tiếng Việt, A→Z / Z→A, một bước hoàn tác); nhóm
Clipboard / Font / Paragraph của ribbon có đủ bộ điều khiển như bản đối chiếu. Icon vẫn là
thiết kế riêng (quy tắc clean-room: không chép icon của hãng khác).

Vòng 4: thêm danh sách đa cấp (4 mẫu, `defineList`) và hiệu ứng chữ (viền chữ, bóng, phát
sáng, phản chiếu); đã render bốn hiệu ứng trên trang qua `BO_WINDOW_COMMANDS`. So thêm trang 2
(`BO_WINDOW_WHEEL=1500`, cùng nội dung, zoom 100%): độ phủ mực 0,1051 so với 0,1073 của bản
đối chiếu, sắc độ 0 ở cả hai, tỉ lệ pixel đậm 0,649 so với 0,604. Tám tab ribbon render ở 125%
và tab Home ở 100% đều khớp lưới pixel.

Vòng 5: so từng tab ribbon với bản đối chiếu (8 tab chụp bằng KeyTips, cùng máy, 125%). Tỉ lệ
pixel đậm trong các pixel có mực (càng cao càng sắc; chỉ số thiên về icon nét đậm, icon
nhiều màu của bản đối chiếu cho giá trị thấp hơn):

| Tab | Đối chiếu | BlueDoc |
| --- | --- | --- |
| Home | 0,214 | 0,376 |
| Insert | 0,244 | 0,538 |
| Design | 0,238 | 0,546 |
| Layout | 0,231 | 0,622 |
| References | 0,347 | 0,505 |
| Mailings | 0,123 | 0,497 |
| Review | 0,325 | 0,480 |
| View | 0,185 | 0,468 |

Hiệu ứng chữ so ở 200% cùng chữ và tham số: bóng và viền chữ khớp; phát sáng chỉnh lại (nở nửa
bán kính, làm mờ nửa còn lại; màu halo 194,209,234 so với 194,208,233); phản chiếu lật quanh
đường cơ sở như bản đối chiếu.

Vòng 6: so cả 5 trang của `phase1-sample.docx` ở 100% (tỉ lệ pixel đậm trong pixel có mực,
trên khung chữ; sắc độ 0 ở cả hai bên mọi trang):

| Trang | Đối chiếu | BlueDoc |
| --- | --- | --- |
| 1 | 0,388 | 0,530 |
| 2 | 0,386 | 0,597 |
| 3 | 0,384 | 0,596 |
| 4 | 0,630 | 0,617 |
| 5 | 0,578 | 0,621 |

Trang 4–5 đo trên khung chữ tự dò (cùng kích thước ở hai bên: 786×121 và 983×64 px).
Icon chưa có màu chọn tay được tô nền nhạt cho khung chính (vẽ nền trước, nét sau).


Vòng 7 (2026-11-15): máy đối chiếu đặt cỡ chữ Windows 110% (Settings › Accessibility › Text size,
`HKCU\Software\Microsoft\Accessibility\TextScaleFactor`). Bản đối chiếu phóng chữ giao diện theo hệ số
này, BlueDoc thì chưa → chữ ribbon nhỏ hơn ~10%. `bluedoc-native.exe` giờ đọc hệ số (cập nhật khi đổi
cài đặt, `BLUEOFFICE_TEXT_SCALE=1.1` để thử) và nhân vào mọi cỡ chữ giao diện, nửa pixel làm tròn xuống.
Đo lại ở 125%: độ rộng 7 nhãn tab trùng từng pixel (42/52/51/81/63/52/37), nhãn nhóm "Clipboard"
66×16 px ở cả hai bên (trước: 64×14). Ghi chú: bản sao `out/desktop/bluedoc-native.exe` từ 14/11 sáng
chưa có các vòng chỉnh nét trước — đã thay bằng bản mới.
Vòng 8: thân ribbon theo hình học bản đối chiếu — dải lệnh cao 80 px logic (ba hàng nút nhỏ; nhóm
hai hàng như Font căn giữa dải, khoảng hàng 8 px), hàng nhãn nhóm theo chiều cao chữ đo được (giãn theo
cỡ chữ hệ thống). Ở 125%/110%: thân ribbon 133 px so với 135 px của bản đối chiếu (trước 115 px). Ô
kiểu trong gallery: chữ mẫu căn giữa phần trên, tên kiểu cỡ nhãn nhóm ở dòng dưới.
Vòng 9: đo theo cột trên bản cuối — thân ribbon 135 px (gồm viền) so với 136 px của bản đối chiếu.
Chụp lại 8 tab trên cả hai app: chữ và icon nét như nhau; khác biệt còn lại là số lệnh (bản đối chiếu
có nhiều lệnh hơn ở Insert/Layout, bố cục ba hàng nút nhỏ có nhãn) và hình icon (thiết kế riêng,
clean-room) — thuộc việc parity tính năng, không phải độ nét.

Vòng 10 (độ mịn chữ trang): ở zoom ≥ 140% chữ BlueDoc chỉ có 4 mức xám (0/59/119/182) — khi bảng
`gasp` của font tắt hinting, chế độ NATURAL_SYMMETRIC qua API cũ chỉ lấy mẫu 3× theo chiều ngang nên mép
cong thành bậc thang ("chưa mềm"). Bản đối chiếu có 16 mức (lấy mẫu 4×4). Chuyển sang
`DWRITE_RENDERING_MODE1_NATURAL_SYMMETRIC` (IDWriteFactory3): 17 mức ở mọi zoom. Đo trên thân văn bản
(cùng file, 125% DPI; mức xám / tỉ lệ pixel đậm / mép cứng dọc / mép cứng ngang):

| Zoom | Đối chiếu | BlueDoc |
| --- | --- | --- |
| 100% | 18 / 0,557 / 0,226 / 0,126 | 19 / 0,563 / 0,227 / 0,115 |
| 120% | 17 / 0,621 / 0,230 / 0,125 | 17 / 0,615 / 0,238 / 0,122 |
| 140% | 16 / 0,651 / 0,234 / 0,125 | 18 / 0,653 / 0,243 / 0,119 (trước: 4 / 0,708) |
| 160% | 16 / 0,686 / 0,222 / 0,113 | 29 / 0,697 / 0,223 / 0,110 |
| 200% | 31 / 0,756 / 0,231 / 0,118 | 29 / 0,766 / 0,231 / 0,110 |

`BO_GRAY_MODE=legacy` giữ cách cũ; `BLUEOFFICE_ZOOM=140` mở sẵn ở zoom đó để chụp so sánh.

Ribbon: thêm Hình (6 hình dạng), Hộp văn bản, Số trang (trường PAGE/NUMPAGES), Chữ hoa đầu đoạn,
Ngày & giờ (trường DATE), Dòng chữ ký (Insert); Số dòng, Gạch nối (Layout); Chèn chú thích (References).
Nhóm ba hàng nút nhỏ xếp kín dải lệnh như bản đối chiếu; tab Insert vừa cửa sổ 1500 px không cần cuộn.

Vòng 11: đo trên toàn bộ trang nhìn thấy (100/140/200%): số mức xám, tỉ lệ pixel đậm và mép cứng chênh bản đối chiếu ≤ 0,01. Chụp màn hình thật cả 6 menu mới: phát hiện và sửa lỗi menu mở ở góc trái trên cửa sổ (`static_id` thiếu id mới; thêm test mọi nút menu trên ribbon đều neo được menu). Đã áp dụng thử từ menu: chữ hoa đầu đoạn, hình oval.
Vòng 12: bấm thử trên giao diện cả 6 lệnh còn lại (Số trang, Ngày & giờ, Số dòng, Gạch nối, Chú thích, Dòng chữ ký) — chạy đúng. Phát hiện trường DATE hiện ngày UTC (14/11 lúc 5 giờ sáng 15/11 giờ Việt Nam); engine nhận độ lệch múi giờ từ host (`set_utc_offset_minutes`), DATE/TIME hiện giờ địa phương như bản đối chiếu, ngày của revision vẫn UTC.
Vòng 13: đo thêm trên tài liệu chữ không chân (Calibri 11, Arial 10, Calibri 14, tạo bằng bản đối chiếu). Phát hiện đoạn Arial bị vẽ bằng **Arial Narrow**: chỉ mục font hệ thống gom theo tên typographic (name id 16) nên Arial Narrow / Arial Black cũng là họ `Arial`, và việc chọn mặt chữ chỉ xét đậm/nghiêng. Sửa: mỗi mặt chữ đăng ký cả tên id 16 và id 1 (`Arial Narrow` tìm được bằng tên riêng), chọn mặt chữ ưu tiên độ rộng chuẩn (OS/2 usWidthClass 5) rồi độ đậm gần 400/700; bộ nhớ đệm chỉ mục lên phiên bản 2. Sau sửa: ba đoạn ngắt dòng trùng bản đối chiếu từng chữ; độ mịn 16 mức xám / pixel đậm 0,552 / mép cứng dọc 0,212 (đối chiếu 20 / 0,564 / 0,259).
Vòng 14: dò lưới gamma/contrast (7 bộ) và chế độ khử răng cưa (5 chế độ) trên cả tài liệu Times và tài liệu không chân, so cùng lúc với bản đối chiếu. Bộ mặc định (NATURAL_SYMMETRIC qua RenderingParams3, gamma 1,5, contrast 1,0) có tổng sai số nhỏ nhất (0,147; bộ tốt nhất trong lưới 0,138 — khác biệt nằm trong độ nhiễu đo); các chế độ khác lệch 0,23–0,55. Phần chênh còn lại ở chữ không chân (mép cứng dọc 0,21 so với 0,26) không đổi được bằng tham số DirectWrite công khai.
Thêm `BO_GRAY_MODE=gdinat|gdiclassic` (căn nét kiểu GDI): sai số 0,413 / 0,426, chỉ 9–13 mức xám — xa bản đối chiếu hơn chế độ mặc định (0,147).
Vòng 16: icon nhóm Paragraph của ribbon native vẽ lại theo thiết kế riêng (bảng `OVERRIDES` trong `icons.rs`, bộ JSON dùng chung với React không đổi): căn lề 4 dòng thay 3, chấm đầu dòng tròn đặc, mũi tên thụt lề tam giác đặc — đọc rõ ở 16–20 px như bản đối chiếu, không dùng hình của hãng khác.
Vòng 17: Dán và Sao chép vẽ lại có mảng màu đặc (bảng `SOLID` trong `icons.rs`, thiết kế riêng): bảng kẹp vàng ấm giữ trang trắng có dòng chữ; trang xanh nhạt chồng trang trắng. Khi nút bị vô hiệu chỉ vẽ nét.
Vòng 18: thêm hình vẽ có mảng màu (thiết kế riêng) cho Tìm, Bảng, Đầu trang, Chân trang, Ngắt trang, Lề, Hướng giấy, Cột; đã chụp tab Home / Insert / Layout trên bản build.
Vòng 19: bảng màu icon riêng chỉnh theo độ đậm/độ bão hoà đo trên ribbon bản đối chiếu (màu có sắc độ phổ biến nhất của nó: xanh 72,120,168 → 144,168,192; vàng 216,192,120). Mới: xanh nhấn #2b6ab8, xanh nhạt #b9d2ee (trước #d6e6fb, quá nhạt), vàng ấm #ecc67e. Sau đổi, các màu phổ biến nhất trên ribbon BlueDoc: 168,192,216 / 216,192,120 / 24,96,168. Thêm hình có mảng màu cho Hộp văn bản và Hình; chụp lại Home / Insert / Review / View.
Vòng 20: thử làm tròn cỡ chữ về pixel nguyên khi vẽ (giả thuyết cho chênh lệch mép chữ không chân) — không đổi số đo, đã gỡ. Thêm hình có mảng màu cho Mục lục, Chú thích cuối trang, Chú thích cuối tài liệu (tab References).
Vòng 21: hình có mảng màu cho Chọn người nhận, Hoàn tất trộn (Mailings), Đếm từ, Theo dõi thay đổi (Review), Chế độ xem (View). Tám tab ribbon đều đã chụp lại trên bản build: mọi nút lớn dùng kiểu mảng màu.
Vòng 22: so thêm 3 tài liệu corpus (cite-03-vn-thesis, fields-03-toc, lists-02-bullets) với bản đối chiếu ở 100%: bố cục, ngắt dòng, ký hiệu danh sách, thụt lề khớp. Khác biệt: chấm dẫn mục lục dừng sớm (khoảng trống tới 1,5 ô chấm trước số trang). Sửa: chấm tính ngược từ vị trí tab, chấm cuối kết thúc đúng chỗ số trang bắt đầu; đã chụp lại trên app — khớp.
Vòng 23: tham số vẽ chữ riêng cho font không chân (nhận biết qua `OS/2` PANOSE bSerifStyle 11–15, cờ `FaceInfo::sans`), đặt lại theo từng đoạn chữ khi vẽ: gamma 1,8 / contrast 3,0 (dò 12 bộ trên tài liệu không chân). Ở 100%: không chân — pixel đậm 0,588 / mép cứng dọc 0,251 / ngang 0,216 (đối chiếu 0,564 / 0,259 / 0,182; trước 0,552 / 0,212 / 0,140), tổng sai số 0,066 (trước ≈ 0,10); Times không đổi (sai số 0,019).
Vòng 24: tham số riêng chỉ áp cho chữ không chân nhỏ hơn 20 px (ở 120–140% bản đối chiếu vẽ mềm như chữ có chân; áp cho mọi cỡ làm chữ 140% quá cứng: mép dọc 0,269 so với 0,201). Sai số tổng (pixel đậm + mép cứng dọc + ngang) so với bản đối chiếu: Times 0,019 / 0,016 / 0,023, không chân 0,038 / 0,022 / 0,023 ở 100 / 120 / 140%.
Vòng 25: so thêm images-02-anchored-wrap (khớp), tables-03-nested-borders, layout-01-drop-caps-columns. Sửa: viền đôi (§17.18.2 `double`) vẽ hai nét dày bằng `w:sz`, cách một nét — trước chia 3 nên trên màn hình dính thành một nét đơn. Còn khác (chưa sửa): dòng trống bắt buộc sau bảng lồng gần như không cao trong bản đối chiếu; vị trí chữ hoa đầu đoạn và cách chia cột ở layout-01.
Vòng 26: chữ hoa đầu đoạn do bản đối chiếu tự tạo (thả 3 dòng và trong lề, Times 13) mở trong BlueDoc khớp: cùng vị trí chữ hoa, cùng bao chữ, ngắt dòng trùng từng chữ. Khác biệt ở layout-01 do file corpus tự sinh thiếu `w:spacing w:line/lineRule=exact` mà bản đối chiếu luôn ghi cho đoạn chữ hoa — không đổi engine. Bản web đã build lại (viền đôi), 185 test đối chiếu web/app đạt.
Vòng 27: hai mục còn treo kiểm tra lại bằng file do bản đối chiếu tự tạo — văn bản hai cột có đường kẻ giữa (8 đoạn Times 13) và bảng lồng trong ô: khớp (ngắt dòng, ngắt cột, đường kẻ, vị trí bảng con, chiều cao hàng). Khác biệt ở tables-03 / layout-01 chỉ xuất hiện với file corpus tự sinh. Tổng: 11 tài liệu đã so.
Vòng 28 (chủ dự án quyết định 2026-11-15: ribbon native làm giống bản đối chiếu về bảng màu, kiểu vẽ, số đo; hình icon vẫn tự vẽ, không sao chép): nét viền icon đổi từ màu chữ (#1b2430) sang xám #66696e — trung vị độ xám nét icon 106 so với 105 của bản đối chiếu (trước 30).
Vòng 29: thanh trạng thái theo bản đối chiếu — nền xám trung tính như thân ribbon (trước ánh xanh), chữ và nút zoom màu chữ chính (trước màu phụ), thêm ba nút chế độ xem (bố cục in / web / nháp, icon riêng) trước thanh zoom, nút đang dùng được làm nổi; đã bấm thử trên app (bố cục web: chế độ đổi, số trang 5 → 7).
Vòng 30: thước kẻ và nền quanh trang theo bản đối chiếu — nền thước và nền quanh trang 230,230,230 (trước 238,241,245 / 227,231,238 ánh xanh), vùng lề trên thước 198,198,198 (trước 211,217,226), vạch ¼ cm là chấm, ½ cm là vạch ngắn. Đo lại trên app: trùng từng giá trị.
Vòng 31: viền trang 198,198,198 (trước 195,202,214 ánh xanh) và vùng chọn chữ xám — 198 trên nền trắng như bản đối chiếu (trước xanh trong suốt ≈ 205,223,250); đo lại trên app sau khi nhấp đúp chọn từ: trùng. Không đổi: thanh tiêu đề giữ màu riêng của BlueDoc (màu xanh tiêu đề của bản đối chiếu là màu nhận diện thương hiệu, CLAUDE.md).
Vòng 32: nút đang bật trên ribbon (B, căn giữa, thước…) nền 198 + viền 1 px 128, góc vuông như bản đối chiếu (trước nền 216 không viền); đo lại trên app: trùng.
Vòng 33: gallery kiểu chữ thành một khung trắng chung viền 210 (trước mỗi ô một thẻ riêng), ô đang chọn viền ngoài 136 + dải trong 210 (trước viền màu nhấn), nút mở rộng cùng khung sau vạch ngăn — như bản đối chiếu.
Vòng 34: viền ô phông / cỡ chữ 148 (trước 211,217,226 gần như không thấy) và vạch ngăn nhóm ribbon 128 (trước 211,217,226) như bản đối chiếu; đo lại trên app: vạch ngăn 128.
Vòng 35: menu — mục đang chọn nền 198 + viền 128 + dấu tích (trước thanh màu nhấn), menu giãn dòng đủ 1.0 / 1.15 / 1.5 / 2.0 / 2.5 / 3.0 và thêm/bỏ khoảng trước/sau đoạn (12 pt) như bản đối chiếu; menu rộng theo nhãn dài nhất.
Vòng 36: thanh cuộn dọc như bản đối chiếu (rãnh 243, con trượt và nút mũi tên trắng viền 148, mũi tên 38; bấm rãnh lật một màn hình, kéo con trượt). Độ trễ gõ phím (`BLUEOFFICE_NATIVE_PERF` thêm prepare/paint/submit): xử lý 0,6 ms, vẽ lại trang 0,3 ms, vẽ giao diện 0,9 ms, chờ GPU + present ≈ 5 ms. Đo từ lúc gửi phím tới lúc vùng chữ đổi trên màn hình (chụp màn hình liên tục, cùng vùng 900×500, 30 lần): BlueDoc trung vị 38 ms, bản đối chiếu 63 ms. Bộ nhớ đệm layout chữ giao diện và hình icon (không đổi đáng kể thời gian khung hình).
Vòng 37: thước dọc bên trái (bật cùng thước ngang) như bản đối chiếu: dải 16 px, lề trên/dưới của trang hiện tại tô 198, vùng chữ trắng, số cm từ lề trên, chấm ¼ cm, vạch ½ cm. Chưa thêm nút mở hộp thoại ở góc nhóm (chưa có hộp thoại Phông chữ / Đoạn văn trong bản native).
Vòng 38: nút thiết lập ở góc hàng nhãn nhóm Font và Paragraph như bản đối chiếu (icon riêng), mở hộp thoại Phông chữ (phông, cỡ, màu) và Đoạn văn (thụt lề trái/phải/dòng đầu, khoảng trước/sau theo pt, giãn dòng theo dòng; nhận dấu phẩy thập phân) — dùng lại khoá chuỗi docStyles.dialog; test mở → gõ → Enter áp dụng.
Vòng 39: hộp thoại theo điều khiển chuẩn Windows như hộp thoại của bản đối chiếu — nền 240, ô nhập viền 122 (xanh 0,120,215 khi đang nhập), nút mặt 225 viền 173, nút mặc định viền xanh, rê chuột nền 229,241,251; nhãn màu chữ chính (trước: nền trắng, nút OK màu nhấn).
Vòng 40: hộp thoại Phông chữ thêm ô đánh dấu Đậm / Nghiêng / Gạch chân (kiểu điều khiển Windows, Space hoặc nhấp để bật) và khung xem trước cập nhật theo phông, cỡ, màu, kiểu đang nhập; test tích Đậm bằng Space rồi Enter.
Vòng 41: menu chuột phải như bản đối chiếu — cột icon bên trái (icon riêng), vạch ngăn giữa nhóm clipboard và nhóm chèn, Cắt / Sao chép mờ khi chưa chọn; chụp lại trên app (nhấp phải gửi bằng thông điệp, PrintWindow).
Vòng 42: màn hình File như bản đối chiếu — icon riêng cho từng mục, mục Info ở đầu cột được làm nổi, trang Info có cột Properties (số trang, số từ, tiêu đề, tác giả, người lưu cuối, ngày tạo, ngày sửa từ lệnh DocProperties; khoá backstage.props.*). Màu cột giữ màu nhấn BlueDoc (không dùng màu thương hiệu của bản đối chiếu). Hàm vẽ icon tách riêng để cửa sổ BlueSheet / BlueSlide không phải đổi.
Vòng 43 (2026-11-15, tính năng): tab ngữ cảnh như bản đối chiếu — con trỏ trong bảng hiện **Table Design** / **Table Layout** sau các tab thường, trên dải nền nhấn nhạt, nhãn màu nhấn (bản đối chiếu làm tối dải tab ~20 % sau tab ngữ cảnh: 43,87,154 → 34,70,123). Chèn bảng thì Table Design được chọn; nhấp vào bảng có sẵn chỉ hiện tab. Table Layout: Delete ▾ (ô / cột / hàng / bảng), Insert Row Above / Below, Insert Column Left / Right, Merge Cells (mờ khi chưa chọn nhiều ô) / Split Cells, AutoFit ▾, chia đều hàng / cột, Text Direction (xoay vòng như bản đối chiếu), lặp hàng tiêu đề, bảng → văn bản. Table Design: Shading ▾, Borders ▾. So hai tab cạnh bản đối chiếu: cùng nhóm, cùng thứ tự; chưa có gallery kiểu bảng, Select, View Gridlines, 9 nút căn ô (engine chưa có lệnh).
Vòng 44: đầu / chân trang — tab **Header & Footer** tự chọn khi mở (Page Number, Date & Time, Go to Header / Footer, Link to Previous, Different First Page, Different Odd & Even Pages, Close với icon riêng ô đỏ 216,99,68 dấu ✕ trắng như bản đối chiếu). Nhấp đúp vào lề trên / dưới mở đầu / chân trang của trang đó, Esc đóng. Thân văn bản mờ, đường gạch và nhãn "Header"/"Footer" đo trên bản đối chiếu: chữ thân 0 → 128 (đối chiếu 128), đường gạch 119 nét 3 px cách 3 px (trùng), nhãn nền 225 chữ 68 viền 119, 60×21 px ở 125 % (BlueDoc đo chữ thật). Chèn ảnh từ tệp (Insert › Pictures, hộp thoại của host; `BLUEOFFICE_PICTURE` cho chụp tự động) → tab **Picture Format** (Reset, Crop ▾: 1:1 / 4:3 / 3:2 / 16:9, oval / bo góc, Fill / Fit).
Vòng 45: **Navigation pane** (View › Navigation Pane, Ctrl+F như bản đối chiếu). Bản đối chiếu ở 125 %: rộng 437 px nền 230 viền phải 191, ô tìm trắng viền 171 cao 36 px, tab đang chọn đậm màu nhấn gạch 4 px, dòng hiện tại 194,213,242 viền 163,189,227. BlueDoc: 438 px, cùng màu nền / viền / ô tìm, tab Headings / Pages / Results, đề mục thụt theo cấp, nhấp đề mục / trang / kết quả để nhảy tới; Enter trong ô tìm liệt kê kết quả kèm ngữ cảnh, tô vàng trên trang, chọn kết quả đầu; vùng tài liệu và thước dọc lùi sang phải. Ctrl+H vẫn mở hộp thoại Thay thế.
Vòng 46: chính tả khi gõ — gạch sóng đỏ dưới từ sai, xanh dưới lỗi ngữ pháp, kiểm lại khi ngừng gõ 400 ms (engine giữ bộ nhớ đệm từng đoạn); so ảnh phóng 2× với bản đối chiếu: cùng vị trí, chiều cao, chu kỳ sóng. Nhấp phải vào từ sai: gợi ý ở đầu menu, Ignore All, Add to Dictionary, vạch ngăn, rồi Cut / Copy / Paste… như bản đối chiếu. Thanh trạng thái: icon sách xám 116 (đo trên bản đối chiếu) có ✕ khi còn lỗi, ✓ khi hết; các mục xếp theo chữ đo thật — số từ / sách / ngôn ngữ ở 127 / 262 / 309 px (đối chiếu 127 / 261 / 307; trước 167 / 261 / 314).
Vòng 47: **Proofing pane** (Review › Spelling & Grammar, F7, nhấp icon sách) bên phải như bản đối chiếu (438 px, nền 230): loại lỗi, câu chứa từ (đo và ngắt dòng thật, từ sai in đậm gạch màu), Suggestions (nhấp để thay), Ignore Once / Ignore All / Add to Dictionary; mỗi thao tác kiểm lại và chọn lỗi kế tiếp, hết lỗi báo "Nothing to correct was found". Thanh cuộn tài liệu nằm bên trái pane như bản đối chiếu.
Vòng 48: tab Review theo nhóm của bản đối chiếu — Spelling & Grammar + Word Count; New / Delete / Previous / Next comment; Track Changes với menu cách hiện thay đổi (Simple / All / No Markup / Original, có dấu tích) và menu dấu hiện (chú thích, chèn/xoá, định dạng, bong bóng); Accept ▾ / Reject ▾ (thay đổi này hoặc tất cả), Previous / Next. Còn thiếu so với bản đối chiếu: Thesaurus, Read Aloud, Accessibility, Language, Show Comments, Reviewing Pane, Compare, Protect.
Vòng 49: Insert › Table mở lưới 10 × 8 như bản đối chiếu — rê chuột tô ô (viền màu nhấn, nền cam nhạt), tiêu đề đổi thành "3x4 Table", nhấp là chèn bảng đúng cỡ và chuyển sang Table Design; dưới lưới: Convert Text to Table. Nhóm Pages của Insert thành hai hàng nút nhỏ có nhãn như bản đối chiếu nên tab Insert lại vừa cửa sổ 1500 px khi thêm Pictures (trước: phải cuộn, mất nhóm Symbols).
Vòng 50: tab View — Views có nút lớn cho từng bố cục (Print Layout / Web Layout / Draft, nút đang dùng được làm nổi), Zoom thêm One Page và Page Width (vừa trang theo chiều ngang hoặc cả trang trong vùng xem). Layout › Page Setup (nút góc nhóm, mục cuối menu Margins / Size như Custom Margins / More Paper Sizes): hộp thoại lề trên/dưới/trái/phải, khổ giấy, khoảng cách đầu/chân trang theo cm. Format Painter nhấp đúp giữ bật tới khi Esc như bản đối chiếu. Ctrl+G: Go To trang (số trang hoặc +n / −n).
Công cụ so sánh không gửi phím/chuột thật: `BLUEOFFICE_ACTIONS="insert.table.3x3;tab:tableLayout"` chạy lệnh giao diện lúc mở; bản đối chiếu đổi tab bằng UI Automation (`SelectionItemPattern.Select`), mở pane bằng `CommandBars.ExecuteMso`, luôn trên bản sao tài liệu.
Vòng 51 (2026-11-16, tốc độ gõ): đo lại bản `work/desktop-performance` trên máy này (phase1-sample, 100 %, gõ chữ thường + chuỗi VNI như Unikey gửi: xoá lùi + ký tự dựng sẵn, `BLUEOFFICE_NATIVE_PERF`): xử lý 0,69–0,89 ms, vẽ lại trang 0,44–0,58 ms, vẽ giao diện 1,32–1,55 ms mỗi phím (vòng 36: 0,6 / 0,3 / 0,9). Nguyên nhân tìm bằng đo: (1) cả cửa sổ vẽ lại mỗi phím — riêng thanh tiêu đề + ribbon ≈ 90 chữ, 165 path, 185 hình chữ nhật, mỗi lệnh vẽ tạo brush mới, mỗi path tạo stroke style mới; (2) thanh trạng thái đo lại hai chuỗi hai lần mỗi phím; (3) trong engine, mọi truy vấn theo đoạn chứa con trỏ (định dạng, ảnh, control, trường, form, section, cả lệnh gõ) lập danh sách đường dẫn của mọi đoạn (`body_paragraphs`) — tài liệu 300 trang: 4,4 ms chỉ để dựng kết quả một phím, lệnh gõ 5,8 ms; (4) chính tả khi ngừng gõ kiểm cả tài liệu (300 trang: 552 ms lần đầu, 16 ms mỗi lần sau). Sửa: thanh tiêu đề + ribbon và thanh trạng thái là hai lớp Direct2D lưu sẵn, chỉ vẽ lại khi băm nội dung vẽ đổi (`Painter::layer_begin/layer_end`); một brush đổi màu và một stroke style dùng chung; chuỗi thanh trạng thái chỉ đo khi đổi; tra đoạn theo id trực tiếp (`bo_model::index::para_path`), danh sách control khối lưu theo phiên bản và bỏ qua khi tài liệu không có; chính tả chỉ kiểm các trang đang xem ± 1, phần còn lại quét nền từng trang (ngân sách 3 ms mỗi nhịp, chỉ khi ngừng gõ); số kiểu bỏ dấu thanh (cũ / mới) đếm theo khối, khối đổi mới đếm lại, tối đa 8 khối mỗi lần kiểm. Kết quả (cùng máy, xen kẽ hai bản, mỗi lượt 146 phím):

| Mỗi phím (trung vị) | Trước | Sau | Vòng 36 |
| --- | --- | --- | --- |
| Xử lý | 0,69–0,89 ms | 0,61–0,65 ms | 0,6 |
| Vẽ lại trang | 0,44–0,58 ms | 0,44–0,49 ms | 0,3 |
| Vẽ giao diện | 1,32–1,55 ms | 0,37–0,39 ms | 0,9 |

Tài liệu 300 trang (`perf-big-300.docx`, đo không GPU): lệnh gõ trong engine 5,8 → 0,72 ms, xử lý một phím 4,0 → 0,9 ms; kiểm chính tả khi ngừng gõ 16,3 → 1,1 ms; quét nền cả tài liệu ~180 bước, bước dài nhất 6–8 ms (một trang dài), quét lại sau khi gõ 0,12 s. Lỗi gõ ở trang 250 khi đang xem trang 1: quét nền tìm thấy, biểu tượng sách hiện ✕ (test `sweep_finds_a_mistake_on_page_250`). Vẽ lại trang còn 0,44 ms (vòng 36: 0,3), chưa giảm thêm.
Thanh trạng thái: tài liệu không gắn ngôn ngữ (phase1-sample không có `w:lang`) hiện ngôn ngữ soạn thảo như bản đối chiếu — đọc qua COM trên bản sao: LanguageID 1033, "English (United States)"; BlueDoc hiện cùng chữ ở x 325 (đối chiếu 322).
Vòng 52: Table Design / Table Layout theo bản đối chiếu: Table Style Options sáu ô đánh dấu ba hàng hai cột; gallery kiểu bảng nhanh (6 kiểu riêng của Bluestar, ô xem trước vẽ bảng 5 × 5 theo tuỳ chọn đang bật, ô đang dùng viền 136 nền 210); Table Layout: nhóm Table với Select ▾ (ô / cột / hàng / bảng), nhóm Alignment chín nút căn ô (vAlign §17.4.84 + jc của đoạn trong ô) rồi Text Direction như bản đối chiếu. Engine: `tableEdit` thêm `look`, `cellAlign`, `select` (kiểu TS `TableEdit`). Còn thiếu: View Gridlines, Properties, Draw/Eraser, ô nhập cao/rộng ô, Cell Margins, Split Table, Border Styles / Pen / Border Painter.
Vòng 53: Header & Footer › Options là ô đánh dấu thật; chú thích nút ribbon có dòng tiêu đề đậm kèm phím tắt rồi một câu mô tả (lời riêng của Bluestar, khoá `docTips.*`, 49 lệnh). Ảnh so sánh: `scratchpad/show/doc-01…04-*.png`.
Vòng 54: Table Layout so cạnh bản đối chiếu lần hai — nhãn viết hoa đầu từ (Insert Row Below…), nút lớn ngắt nhãn hai dòng (Insert Row / Above, Text / Direction, Cell / Margins); nhóm Table: Select ▾, Properties (hộp thoại chiều rộng mong muốn, chiều cao hàng, chiều rộng cột); Merge thêm Split Table; Cell Size: ô số chiều cao / chiều rộng có mũi tên (bước 0,1 đơn vị, gõ thay giá trị đang chọn) cạnh hai nút chia đều, AutoFit ▾ bên dưới; Alignment: lưới 3 × 3 rồi Text Direction và Cell Margins (hộp thoại lề trái / phải ô); Data ▾ một nút lớn (lặp hàng tiêu đề, chuyển thành văn bản, sắp xếp A→Z / Z→A theo cột con trỏ). Đơn vị theo vùng như bản đối chiếu: đọc qua COM `Options.MeasurementUnit` = 0 (inch) trên máy có `iMeasure` = 1, `sDecimal` = "." → hiện 0.35" / 1.62" (đối chiếu 0.35" / 1.63"); máy hệ mét hiện cm với dấu thập phân của vùng; hàng tự động hiện chiều cao dàn trang đo khi ngừng gõ. Engine: `tableEdit` `rowHeight`, `columnWidth`, `splitTable`, `cellMargins`. Còn thiếu: View Gridlines, Draw Table / Eraser, Formula.
Vòng 55: Read Mode (nút đầu của ba nút chế độ xem trên thanh trạng thái, thứ tự Read Mode / Print Layout / Web Layout như bản đối chiếu; View › Read Mode; Esc thoát): bỏ ribbon và thước, chữ dàn lại theo bề ngang cửa sổ ở 140 % (zoom đọc của bản đối chiếu) với lề hai bên; đã chụp cạnh bản đối chiếu cùng tài liệu — dòng ngắt tương tự, cùng cỡ chữ.
Vòng 56: Navigation › Pages hiện ảnh thu nhỏ của trang hai cột như bản đối chiếu (ảnh do host vẽ ở tỉ lệ nhỏ, 4 ảnh mới mỗi khung hình, trang vừa sửa vẽ lại khi ngừng gõ), số trang dưới ảnh, trang đang xem viền màu nhấn; rộng ≈ 150 px ở 125 % như bản đối chiếu, trang lẻ cuối căn giữa. Ảnh so sánh: `scratchpad/show/doc-02-table-layout.png`, `doc-05-read-mode.png`, `doc-06-nav-pages.png`.
Vòng 57: Read Mode — trang màn hình nền trắng không viền, không gạch sóng chính tả (như bản đối chiếu), hai nút tròn lật màn hình ở giữa hai mép (Trái / Phải / PageUp / PageDown cũng lật), thanh trạng thái đếm "Screen n of m".
Vòng 58: **Comments pane** (Review › Show Comments; dùng chung bên phải với Proofing pane, mỗi lúc một pane) bố cục theo vùng markup của bản đối chiếu, đo ở 125 % trên cùng tài liệu có hai luồng (một trả lời): huy hiệu chữ tắt tròn 30 px màu 0,120,212, tên tác giả đậm cách mép huy hiệu 44 px (đối chiếu 44), chữ chú thích bằng phông của tài liệu rộng 309 px (đối chiếu 309), trả lời sau vạch xám 198 cách huy hiệu 72 px và tên cách vạch 14 px (trùng); khoảng dọc tên → chữ 18 px như đối chiếu. Luồng đang chọn (con trỏ trong vùng neo hoặc nhấp) có Reply (hộp thoại) / Resolve ↔ Reopen / Delete qua lệnh engine `replyComment` / `resolveComment` / `deleteComment`; luồng đã giải quyết xám kèm nhãn Resolved. Bản đối chiếu cài trên máy là kiểu chú thích cổ điển (không có ô trả lời trong thẻ) nên chưa đặt ô nhập tại chỗ.
Vòng 59: Insert › Symbol mở lưới 5 × 4 ký hiệu dùng gần đây (mới nhất trước, nhớ trong phiên) + More Symbols… (lưới 16 cột: Latin-1, chữ Việt Ă Đ Ơ Ư ₫, dấu câu, tiền tệ, mũi tên, toán, Hy Lạp, hình); ký hiệu khối U+2600–U+27BF vẽ bằng phông ký hiệu đơn sắc để cùng nét với ô khác. Gallery của bản đối chiếu không mở được bằng COM/UIA nên chỉ có ảnh BlueDoc.
Vòng 60: Design › Document Formatting: Themes (ảnh thu nhỏ "Aa" bằng phông tiêu đề trên sáu màu nhấn, chủ đề đang dùng viền màu nhấn), Colors (hàng tám ô màu + tên), Fonts (cặp phông tiêu đề / nội dung viết bằng chính phông đó), Paragraph Spacing (Compact / Balanced / Open / Double) — chủ đề, bảng màu, cặp phông là của BlueOffice (`applyTheme`, `applyStyleSet`). Find / Replace / Go To là ba tab của một hộp thoại "Find and Replace" như bản đối chiếu (Ctrl+PageUp/PageDown hoặc nhấp tab; chữ Find what giữ khi chuyển tab). Ảnh so sánh: `scratchpad/show/doc-07…12-*.png`.
Vòng 61: hộp thoại **Find and Replace** kiểu cổ điển đo trên bản đối chiếu ở 125 % (811 × 297 px; BlueDoc 811 × 298): thanh tiêu đề có ? và ✕, tab Find / Replace / Go To kiểu property sheet trên trang viền 229 nền 249, nhãn bên trái ô ("Find what:" 56 px, BlueDoc 57 px sau khi hạ cỡ chữ về Segoe UI 9 pt như bản đối chiếu), ô nhập là combo có ▾ giữ 20 lần tìm gần nhất, hàng nút More >> / Replace / Replace All / Find Next (mặc định, viền 0,120,212) / Cancel 107 × 29 px đúng vị trí; phím tắt chữ gạch dưới (Alt+chữ). More >> mở Search Options: Match case, Find whole words only, Use wildcards chạy thật qua `FindOptions` của engine; Special ▾ chèn mã tìm của engine (^p ^t ^? ^# ^$ ^+ ^= ^l ^m); các tuỳ chọn engine chưa có (Sounds like, word forms, prefix/suffix, bỏ dấu câu/khoảng trắng, Format, No Formatting) để mờ. Tab Go To: danh sách Go to what + Enter page number (+n / −n), Previous / Next ↔ Go To / Close.
Vòng 62: Design › Document Formatting như bản đối chiếu: Themes, gallery **bộ kiểu tài liệu** ngay trên ribbon (7 ô 100 px ở 125 %, mỗi ô vẽ Title / Heading 1 / ba dòng thân bằng phông và màu của chủ đề; cột ▾ mở danh sách), Colors, Fonts, rồi Paragraph Spacing / Effects / Set as Default xếp chồng (Effects, Set as Default mờ — chưa làm). Bảy bộ kiểu của BlueOffice (Standard, Capital, Lotus, River, Harbor, Quiet, Bold) đổi cỡ / đậm / chữ hoa / giãn chữ của Title, Heading 1, Heading 2 (tạo kiểu nếu thiếu) — lệnh engine mới `applyDocumentStyleSet` (kiểu TS `EditCommand`, test bo-edit). Page Background thêm **Page Borders** (hộp thoại Borders and Shading: None / Box / Shadow, nét, màu, độ dày, xem trước, áp dụng cả tài liệu / phần này → `setPageBorders`, §17.6.10). Tên nhóm và nút theo cách viết hoa của bản đối chiếu: Document Formatting, Page Background, Page Color, Page Borders.
Ghi chú đo đạc: nhấp chuột gửi bằng PostMessage vào cửa sổ BlueDoc mở với `BLUEOFFICE_SHOW_NOACTIVATE=1` không tới được pane / tab ribbon (kể cả nhấp tab View) dù log `BLUEOFFICE_NATIVE_PERF` có ghi sự kiện press; các ảnh vòng 57–62 vì vậy dựng trạng thái bằng `BLUEOFFICE_ACTIONS`, hành vi nhấp được kiểm bằng test headless.
Vòng 63: Go To có đủ 13 mục của bản đối chiếu trong ô danh sách cắt theo khung, cuộn bằng thanh cuộn / con lăn (chỉ Page chạy được, còn lại mờ). Nhãn nhóm ribbon thấp xuống 4 px logic: đo ở 125 % cả tab Home lẫn Design của bản đối chiếu, chữ nhãn cách mép trên thân ribbon 118 px (BlueDoc 113 → 118). Icon Design tô đặc theo kiểu BlueDoc (hình riêng): Themes ô "Aa" trên bốn vạch màu nhấn, Colors bốn ô màu chủ đề Ocean, Fonts chữ A đặc, Watermark trang có dải chéo nhạt, Page Color trang tô màu kèm giọt. Borders and Shading có dải tab Borders / Page Border / Shading (mở ở Page Border; hai tab kia mờ), Setting đủ None / Box / Shadow / 3-D / Custom (hai mục cuối mờ), Art ▾ và Options… mờ.
Vòng 64: độ hạ nhãn nhóm ribbon thành tham số theo ứng dụng (`Ribbon::with_label_drop`): BlueDoc +4 px logic, BlueSheet / BlueSlide / BlueReader / BlueEditor giữ vị trí cũ đã đo với bản đối chiếu của từng ứng dụng. Go To chạy được Section, Line (đếm dòng qua bố cục, từ đầu tài liệu hoặc từ con trỏ), Bookmark (ô có ▾ danh sách tên, gõ tên hoặc số), Comment, Heading như Page, kèm +n / −n; các mục khác vẫn mờ; mỗi mục một test.
Vòng 65 (2026-11-16, vòng 3 của BlueDoc): nút **Paste** thành nút tách như bản đối chiếu — nửa trên dán ngay, nửa dưới (nhãn + ▾) mở Paste Options đo trên bản đối chiếu ở 125 % (229 × 155 px: dải tiêu đề "Paste Options:" nền 235 cao 35 px, hàng ba biểu tượng 44 px Keep Source Formatting / Merge Formatting / Keep Text Only — hình riêng của Bluestar, vạch ngăn 230, Paste Special… / Set Default Paste… hàng 36 px, khung 148). Paste Special (760 × 462: Paste / Paste link, danh sách As, Result) và Set Default Paste (ba ô Keep / Merge / Keep Text Only cho dán trong tài liệu, giữa tài liệu, từ chương trình khác) đi qua `Command::Paste { mode }`. Nhấp chuột gửi bằng PostMessage: `Input::Leave` chỉ xoá hover, không xoá nút đang nhấn (WM_MOUSELEAVE tới ngay khi con trỏ thật ở ngoài cửa sổ); cửa sổ mở bằng `BLUEOFFICE_SHOW_NOACTIVATE` lại khởi động ở trạng thái thu nhỏ nên script phải `ShowWindow(SW_SHOWNOACTIVATE)` — thêm `BLUEOFFICE_WINDOW=1500x1102` để cửa sổ mở đúng cỡ chụp và `BLUEOFFICE_ACTIONS` chạy ở cỡ đó (menu mở bằng action không bị đóng bởi lần đổi cỡ).
Vòng 66: **Styles pane** (Alt+Ctrl+Shift+S, View › Styles): danh sách kiểu khuyến nghị với dấu loại ¶ / a / ¶a, Clear All, hàng 32 px như bản đối chiếu (pane nổi 250 × 625 px; BlueDoc gắn bên phải như các pane khác), kiểu hiện hành viền xanh đậm, Show Preview vẽ tên bằng phông / cỡ / màu của kiểu, Disable Linked Styles, nút New Style (hộp thoại Create New Style from Formatting → `styleNew`), Style Inspector / Manage Styles / Options… mờ.
Vòng 67: **Picture Format › Arrange**: Position (gallery In Line with Text + 3 × 3 vị trí With Text Wrapping, ô hiện hành viền đậm), Wrap Text (In Line / Square / Tight / Through / Top and Bottom / Behind / In Front, biểu tượng riêng), Bring Forward / Send Backward (In Front of / Behind Text chạy; Forward / Front / Backward / Back mờ — mô hình chưa có thứ tự chồng relativeHeight), Align (trái / giữa / phải / trên / giữa / dưới, Align to Page / Margin), Group (mờ như bản đối chiếu với một ảnh), Rotate (phải / trái 90°; lật mờ). Engine: `pictureWrap`, `picturePosition`, `pictureAlign`, `pictureRotate` (§20.4.2.3 anchor, §20.4.2.1/§20.4.2.2 align, §20.1.7.6 rot) và `Wrap::Through` (§20.4.2.18 wrapThrough đọc / ghi riêng thay vì gộp vào Tight); kiểu TS `PictureCommand`, test bo-engine.
Vòng 68: **References** theo bản đối chiếu: Table of Contents (gallery Built-In ba mẫu riêng: Automatic Table 1 / 2, Manual Table, rồi Custom Table of Contents… — hộp thoại tab Index / Table of Contents / Table of Figures / Table of Authorities 766 × 598 với Print / Web Preview, Show levels — và Remove Table of Contents: lệnh engine mới `removeToc`), Footnotes (Footnote and Endnote 387 × 520 → `setNoteOptions` + `insertNote`), Citations & Bibliography (Insert Citation › Add New Source → Create Source 939 × 380, Manage Sources → Source Manager, Style ▾ tám kiểu trích dẫn của engine, Bibliography gallery Bibliography / References / Works Cited / Insert Bibliography), Captions (Insert Caption 447 × 307, Insert Table of Figures, Cross-reference 572 × 439 liệt kê dấu trang và chú thích), Index (Mark Entry 395 × 462 giữ mở để đánh dấu nhiều mục, Insert Index). Hộp thoại dùng lại form tự vẽ của BlueSheet (`sheet_form.rs`), nút chọn tròn vẽ riêng.
Vòng 69: **View › Outline** (nhóm Views: Read Mode / Print Layout / Web Layout + Outline / Draft như bản đối chiếu) với tab Outlining (Promote to Heading 1, Promote, Demote, Demote to Body Text, Move Up / Down, Show Level, Close Outline View): mỗi đoạn một dòng, thụt theo cấp, đề mục có nội dung con ⊕, không có ⊖, văn bản thân vòng tròn rỗng, chữ theo phông / cỡ / màu của kiểu Heading n như bản đối chiếu (Show Text Formatting); Tab / Shift+Tab, Alt+Shift+mũi tên; nhấp đúp hoặc Enter về Print Layout tại đoạn đó. **Review**: Language ▾ › Set Proofing Language (hộp thoại 387 × 432 → `formatText language / noProof`), Compare ▾ › Compare… / Combine… (Compare Documents 672 × 213, chọn tệp qua host → `compareWith`), Protect ▾ › Restrict Editing (pane đo trên bản đối chiếu: 1. Formatting restrictions, 2. Editing restrictions với Tracked changes / Comments / Filling in forms / No changes (Read only), 3. Start enforcement → Start Enforcing Protection có mật khẩu → `protectDocument`; Stop Protection).
Vòng 70: **Mailings › Create**: Envelopes and Labels (715 × 619, tab Envelopes / Labels; Add to Document / New Document tạo tài liệu mới bằng `mergeEnvelope` / `mergeLabels` trên một engine riêng rồi mở ở cửa sổ mới — tài liệu đang mở không đổi). **Design**: Effects là gallery tám bộ hiệu ứng riêng của BlueOffice (Flat, Soft Shadow, Lifted, Glow Edge, Inset, Gloss, Outline, Deep Shadow) ghi vào fmtScheme của chủ đề (lệnh engine `applyThemeEffects`, giữ màu và phông, một bước hoàn tác); Set as Default lưu chủ đề / bộ kiểu / hiệu ứng vào `%APPDATA%\BlueOffice\bluedoc-defaults.json`, tài liệu mới áp dụng khi mở. Ảnh so sánh: `scratchpad/show/doc-17…`. Còn thiếu: thứ tự chồng ảnh (Bring Forward / Send Backward), lật ảnh, View Gridlines của bảng, sửa chữ trực tiếp trong Outline view, Style Inspector / Manage Styles.
Vòng 71 (rà soát của điều phối): nhãn ribbon References / Mailings / Review / View / Picture Format viết hoa đầu từ như bản đối chiếu en-US (Update Table, Insert Footnote, Footnotes, Preview Results, Finish & Merge… — khoá `docR3.tc.*`, giao diện React giữ chữ của mình). Styles pane: đủ danh sách kiểu khuyến nghị của bản đối chiếu (Normal, No Spacing, Heading 1–3, Title, Subtitle, Subtle Emphasis … List Paragraph; kiểu tiềm ẩn chưa có trong tài liệu được tạo bằng `styleNew` khi dùng lần đầu), tên đen, dấu ¶ vẽ bằng hình xám, ¶a / a xám, kiểu hiện hành (cả khi đoạn không có kiểu: kiểu đoạn mặc định) viền xanh 1 px, thanh cuộn, tiêu đề 24 px, nút New Style / Style Inspector / Manage Styles có hình (hai nút sau mờ). Outline view: số danh sách ("1.", "1.1.") lấy từ bộ đếm danh sách của bố cục (`Engine::list_labels`, có test), chữ đứng ở điểm tab của mức danh sách (thụt treo của mức) như Print Layout, không dải nền, mở / thu đề mục; tab Outlining như bản đối chiếu (« ← [Level ▾] → », ▲ ▼ + −, Show Level ▾, Show Text Formatting, Show First Line Only, Master Document mờ, Close Outline View chữ X đỏ hình riêng). References: Add Text ▾, Next Footnote ▾, Show Notes, nút mở hộp thoại ở góc nhóm Footnotes, ô Style [APA ▾], Update Table; dấu dẫn xem trước mục lục chạy từ cuối chữ (đo chữ), TOC Options (kiểu → cấp, sinh `\o` / `\t`). Compare: hai ô thả xuống có nút thư mục và nút đổi chỗ ⇄, Revised mặc định là tài liệu này; hai tệp khác nhau → kết quả mở ở cửa sổ mới. Mailings: Start Mail Merge ▾, Edit Recipient List, Highlight Merge Fields, Address Block / Greeting Line (khối MERGEFIELD riêng của BlueOffice), Insert Merge Field ▾ (trường của nguồn dữ liệu), Rules ▾ (Merge Record #, Merge Sequence #, Next Record, Fill-in chạy; Ask / If / Skip If mờ), |◀ ◀ [số bản ghi] ▶ ▶|, Find Recipient / Match Fields / Update Labels / Check for Errors mờ. Paste Options mở với ô mặc định (Keep Source Formatting) có khung, chữ phím tắt gạch dưới (Paste S̲pecial…, Set Defa̲ult Paste…), `paste.menu` mở menu cho script. Script so sánh: `BLUEOFFICE_WINDOW` + `Start-Process -WindowStyle Normal` (cửa sổ yên lặng không còn khởi động thu nhỏ) nên menu mở bằng `BLUEOFFICE_ACTIONS` chụp được; nhấp chuột gửi bằng PostMessage vẫn không tới ribbon (không ghi nhận press) — chưa tìm ra. Ảnh: `scratchpad/show/doc-37…51-*.png`.

Vòng 72 (2026-11-16, vòng 4 của BlueDoc): **Outline view** — đo lại tài liệu đề mục có số (lists-04) ở 125 %: bản đối chiếu bỏ thụt lề của đoạn trong Outline, chữ sau số đi tới điểm tab mặc định 0,5" kế tiếp tính từ mép trái vùng outline ("1." → chữ ở 102 px, "1.1." qua điểm 162 → chữ ở 222 px), mỗi cấp lùi 0,5" (60 px), ký hiệu ⊕/⊖ 18 px, số cách mép ký hiệu 32 px, dòng cao đúng một dòng phông của kiểu (27 px giữa đề mục 16 pt và 14 pt). BlueDoc trước: chữ cấp 2 cách số 59 px (đối chiếu 89), cấp lùi 30 px; sau: số 1.1. ở 133 → chữ 220 (đối chiếu 133 → 222), cấp 1 chữ 100 (102), thân văn bản 159 (161), bước dòng 24–28 px (24–27).
Vòng 73: nhấp chuột gửi bằng PostMessage "không tới ribbon" — nguyên nhân tìm bằng `BLUEOFFICE_INPUT_LOG=1` (in mỗi input con trỏ ra stderr): PowerShell (không nhận biết DPI) gửi (209, 70) thì cửa sổ BlueDoc (per-monitor) nhận (261, 88) — Windows đổi toạ độ thông điệp chuột theo DPI của tiến trình gửi, nên nhấp tab Insert chọn Design, nhấp View rơi ra ngoài. Không phải lỗi kích hoạt / focus của app; script gửi phải gọi `SetProcessDpiAwarenessContext(-4)` như cap2.ps1 (sửa drive.ps1, type2.ps1, ghi chú README). Sau sửa: nhấp tab Insert chọn Insert; test headless `a_posted_click_on_a_tab_selects_that_tab`.
Vòng 74: tab **Insert** theo bản đối chiếu ở bề rộng đầy đủ: Pages (Cover Page ▾ — gallery 3 cột sáu bìa riêng của BlueOffice Horizon / Ledger / Margin / Block / Ribbon / Plain, chèn đầu tài liệu + ngắt trang; Blank Page; Page Break), Tables, Illustrations (Pictures; Shapes ▾ gallery theo nhóm Lines / Rectangles / Basic Shapes / Block Arrows / Stars, hình vẽ riêng, chèn bằng `insertShape`; SmartArt ▾ tám bố cục của engine sơ đồ dùng chung; Chart ▾ sáu loại của engine biểu đồ dùng chung; Icons / 3D Models / Screenshot mờ), Links, Comments, Header & Footer (Header ▾ / Footer ▾ gallery thẻ rộng Blank, Blank (Three Columns) và ba mẫu riêng + Edit / Remove; Page Number ▾ Top / Bottom of Page, Current Position, Remove), Text (Text Box ▾ gallery sáu mẫu riêng + Draw Text Box; Quick Parts ▾ thuộc tính tài liệu; WordArt ▾ mười kiểu tô/viền riêng; Drop Cap; Signature Line; Date & Time; Object mờ), Symbols (Equation ▾ gallery công thức Area of Circle, Pythagorean, Quadratic, Binomial, Trig + Insert New Equation; Ink Equation mờ). Hộp thoại **Date and Time** đo 673 × 475 (danh sách 17 định dạng theo giờ địa phương, Update automatically → trường DATE `\@`, bỏ chọn → chữ).
Vòng 75: tab **Layout**: Margins / Orientation / Size / Columns là gallery có hình trang (lề, hướng, khổ, cột — vẽ riêng), ô hiện hành được đánh dấu theo section tại con trỏ, Columns thêm Left / Right (cột không đều); nhóm Paragraph với bốn ô số Indent Left / Right (đơn vị giao diện) và Spacing Before / After (pt, bước 6 pt) — mũi tên đổi giá trị, gõ số; nhóm Arrange (Position, Wrap Text, Bring Forward, Send Backward, Selection Pane, Align, Group, Rotate) dùng lệnh ảnh của vòng 3.
Vòng 76: tab **View**: Views, Immersive (Focus — ẩn ribbon và thước, Esc thoát; Immersive Reader mờ), Page Movement (Vertical; Side to Side mờ), Show là ô đánh dấu như bản đối chiếu (Ruler, Gridlines — lưới 0,5 cm trên vùng chữ, Navigation Pane), Zoom (hộp thoại **Zoom** 381 × 258: 200 / 100 / 75 %, Page width, Text width, Whole page, Percent; 100 %, One Page, Multiple Pages — hai trang cạnh nhau vừa cửa sổ, Page Width), Window (New Window / Arrange All / View Side by Side / Split mờ), Macros mờ.
Vòng 77 (2026-11-17): **thứ tự chồng và lật ảnh** — mô hình giữ `relativeHeight` của đối tượng nổi (§20.4.2.3), đọc / ghi lại; trang vẽ ảnh và hình nổi theo thứ tự đó (cùng giá trị: theo thứ tự tài liệu). Lệnh `pictureOrder` (forward / front / backward / back) đánh số lại các đối tượng nổi của thân văn bản từ 251 658 240 bước 1 024 (dải bản đối chiếu ghi), một bước hoàn tác; `pictureFlip` (horizontal / vertical, §20.1.7.6 `flipH` / `flipV`) nằm trong định dạng ảnh, vẽ qua id ảnh dẫn xuất (`flip=h|v|hv`), cắt xén đổi bên theo ảnh lật. Menu Bring Forward / Send Backward / Rotate › Flip chạy thật (hết mờ).
Vòng 78: **Restrict Editing** bắt đầu từ pane (`documentProtection` readOnly / comments, enforced) chặn sửa như vùng được sửa của CORE-SEC-001 (áp dụng rồi hoàn lại); chế độ comments cho thêm chú thích. **Go To**: Footnote, Endnote, Field (số hoặc tên trường, vd PAGE), Table, Graphic, Equation, Object tìm trong mô hình (`doc_goto`), nhãn ô nhập theo bản đối chiếu (Enter footnote number: …).
Vòng 79 (rà soát của điều phối, ảnh doc-56…59/67; ảnh vòng 72–79: `scratchpad/show/doc-55…78-*.png`): **ribbon co giãn như bản đối chiếu** — Insert / Layout / View không còn mũi tên cuộn ở 1500 px: mỗi tab có thứ tự co (`doc_r4_fit::scaling`), từng nhóm co một bậc (nút lớn → dòng có nhãn → chỉ biểu tượng → một nút thả xuống của cả nhóm: Pages ▾, Links ▾, Symbols ▾, Header & Footer ▾, Arrange ▾, Window ▾) tới khi vừa; menu / gallery của lệnh nằm trong nhóm đã gộp mở dưới nút nhóm. Insert: nút Comment (một từ như bản này), Pictures ▾ (This Device… / Stock Images… / Online Pictures… mờ). Layout: tiêu đề cột Indent / Spacing, Arrange mờ khi không chọn ảnh (Selection Pane vẫn sáng), Bring Forward ▾ / Send Backward ▾. View: nhóm Window (New Window, Arrange All, Split, cột View Side by Side / Synchronous Scrolling / Reset Window Position, Switch Windows ▾), Macros ▾ (mục mờ), Vertical hiện trạng thái nhấn. **Cover Page**: 16 bìa riêng (thêm Slate, Frame, Split, Dots, Stripes, Corner, Centre Line, Column, Picture, Duo), ô 133 × 188 (bản đối chiếu 166 × 235 px ở 125 %), hai hàng một lúc với thanh cuộn (bánh xe / mũi tên), "Built-in", dòng menu có biểu tượng riêng (More Cover Pages ▸ mờ, Remove Current Cover Page, Save Selection to Cover Page Gallery… mờ). **Date and Time › Set As Default** lưu định dạng (cùng tệp `bluedoc-defaults.json`, ghép khoá cũ), hộp thoại mở với định dạng đó.
Vòng 80 (2026-11-17, vòng 5 của BlueDoc): **nút ribbon mờ giữ hình xám** như bản đối chiếu (Icons, 3D Models, Screenshot, View Side by Side…): trước đây phần tô màu cố định của icon (`SOLID` / `add_solid`) bị bỏ khi mờ nên icon biến mất. Đo trên ribbon đối chiếu: nét icon mờ 164–183, mảng tô gần nền (239–244) → màu cố định đổi sang xám trung tính theo độ sáng, `255 − (255 − L) × 0,47` (`icons::disabled_grey`). Chỉ BlueDoc bật (`Icons::set_grey_disabled`); BlueSheet / BlueSlide giữ cách cũ. **Trạng thái nút Mailings** đo trên bản đối chiếu qua COM (bản sao; `MainDocumentType`, `OpenDataSource`, `MailMerge.Fields.Add`, `ViewMailMergeFieldCodes`): chưa có nguồn dữ liệu chỉ Envelopes / Labels / Start Mail Merge / Select Recipients sáng; có dữ liệu, chưa có trường trộn: Highlight Merge Fields, Preview Results, Find Recipient, Update Labels mờ, bộ điều hướng bản ghi sáng với ô số "1"; có trường trộn: Highlight / Preview / Find Recipient sáng; Update Labels chỉ sáng với kiểu nhãn. BlueDoc theo đúng các trạng thái đó (`Ribbon::set_extra_dim`, `doc_r5::mailings_dimmed`, test từng trạng thái). Ảnh `doc-79-greyed-icons.png`.
Vòng 81: **Remove Current Cover Page** — trang bìa chèn vào nay nằm trong content control khối có `w:docPartObj` / `w:docPartGallery w:val="Cover Pages"` / `w:docPartUnique` (§17.5.2.11–13) như bản đối chiếu lưu; lệnh engine `insertCoverPage` (thay bìa cũ, một bước hoàn tác) và `removeCoverPage` (xoá các đoạn của control, gồm đoạn ngắt trang); `Session::cover_page` nhận cả bìa của tệp đối chiếu theo gallery. Mục menu sáng khi tài liệu có bìa. Menu **Bring Forward ▾ / Send Backward ▾** của tab Layout ghi "Bring in Front of Text" / "Send Behind Text" như bản đối chiếu (trước: trùng khoá nhãn với menu Wrap Text nên hiện "In Front of Text").
Vòng 82: **View › Split** — hai khung trên cùng tài liệu: khung chính (con trỏ, nhập) và khung kia vẽ từ cùng ảnh trang (`DocView::set_secondary`, giữ ảnh trang của cả hai khung), thanh chia kéo được, nhấp đúp thanh chia hoặc Remove Split bỏ chia, nhấp vào khung kia thì khung đó thành khung chính (mỗi khung giữ vị trí cuộn), bánh xe trên khung kia cuộn khung đó; nhãn nút đổi Split ↔ Remove Split. **Arrange All** xếp chồng mọi cửa sổ BlueDoc (mỗi tài liệu một tiến trình) kín vùng làm việc như bản đối chiếu (`win32::stack_windows`). **New Window** chưa làm: mỗi cửa sổ là một tiến trình riêng, cần mô hình tài liệu dùng chung.
Vòng 83: **gõ trong Outline view** — mục đang chọn có con trỏ chữ (đo theo phông của mục), gõ chèn chữ, Backspace / Delete, ← → Home End; Enter tạo mục mới cùng cấp (đề mục mới giữ cấp), Tab / Shift+Tab hạ / nâng cấp, Alt+Shift+↑/↓ di chuyển như trước; nhấp đúp vẫn về Print Layout.
Vòng 84: **công cụ ngăn Styles** — Style Inspector (Paragraph formatting / Plus / Text level formatting / Plus, mỗi mức có nút xoá mức đó qua `styleClear`) và **Reveal Formatting (Shift+F1)** (nhóm Font / Paragraph / Section từ `revealFormatting`, ghi nguồn Default) là ngăn bên phải (`doc_reveal.rs`), cập nhật theo con trỏ (cửa sổ nổi của bản đối chiếu không chụp được bằng PrintWindow; bố cục theo danh sách điều khiển UI Automation). **Manage Styles** 629 × 661 (đo trên bản đối chiếu): tab Edit (Sort order As Recommended / Alphabetical / By type, Show recommended styles only, danh sách ¶ / a, Preview of …: tên phông viết bằng chính phông đó + cỡ trên thẻ xám, mô tả, Delete — mờ với Normal / Heading, New Style… mở Create New Style; Modify… còn mờ), Recommend / Restrict (chú thích), Set Defaults (phông, cỡ của Normal qua `styleDetails` + `styleModify`, một bước hoàn tác), Only in this document; Import/Export… mờ.
Vòng 85: **Mailings › Rules** đủ chín mục theo thứ tự bản đối chiếu (thêm Next Record If…, Set Bookmark…); hộp thoại đo trên bản đối chiếu ở 125 %: Ask 742 × 314 (Bookmark + danh sách, Prompt, Default bookmark text, Ask once; OK mờ tới khi có tên dấu trang), Fill-in 414 × 334, IF 814 × 377 (Field name / Comparison / Compare to, Insert this text, Otherwise insert this text), Next Record If và Skip Record If 440 × 263, Set 756 × 297; tám phép so sánh (Equal to … Is blank / Is not blank) thành trường ASK / FILLIN / IF / NEXTIF / SET / SKIPIF qua `mergeInsertRule` (engine đã đánh giá khi trộn, §17.16.5). **Match Fields** 384 × 601: 13 phần địa chỉ, cột tự khớp theo chữ (First Name ↔ FirstName), lựa chọn dùng cho Address Block. **Find Recipient** (Find in Field 414 × 210): tìm bản ghi kế tiếp có trường chứa chữ (không phân biệt hoa thường), xem trước bản ghi đó, hộp thoại giữ mở.
Vòng 86 (rà soát của điều phối): Split mới giữ chữ của khung dưới tại chỗ như bản đối chiếu (khung dưới cuộn thêm chiều cao khung trên + thanh chia). Manage Styles: danh sách có các kiểu dựng sẵn tiềm ẩn ("(Hide Until Used)" khi tài liệu chưa có: No Spacing, Heading 2–9, Subtitle, Emphasis…, Default Paragraph Font), tên giao diện ("heading 1" → "Heading 1", §17.7.4.9), dấu loại ¶ / a / ¶a / bảng, dòng mô tả từ thuộc tính kiểu (`styleDetails`: phông, cỡ, căn lề; giãn dòng, khoảng cách, Show in the Styles gallery, Based on), Modify… mở hộp thoại Create New Style ở chế độ **Modify Style** (`styleModify`), Delete sáng với kiểu không dựng sẵn; tab Recommend / Restrict liệt kê kiểu theo thứ tự ưu tiên. Outline view có vạch cuối tài liệu dưới mục cuối. Ảnh `doc-94…100`. Còn khác: hai ô chữ của IF là ô nhiều dòng có thanh cuộn ở bản đối chiếu (form dùng chung chưa có ô nhiều dòng); mũi tên điều hướng bản ghi của BlueDoc màu xám (bản đối chiếu xanh); Insert Merge Field chưa là nút tách.
Vòng 87 (tốc độ, tệp 300 trang `bo-cli sample-big`, 15,2 MB; máy KHÔNG rảnh — các agent khác đang biên dịch): BlueDoc bản release, trang 150, 62 phím gửi bằng thông điệp: xử lý → present trung vị 9,1 ms, p95 11,7 ms (lớn nhất 35,7 ms ở phím đầu: dựng ảnh trang); 30 nấc bánh xe: xử lý trung vị 1,0 ms; bộ nhớ working set 169 MB (private 187 MB). Bản đối chiếu cùng tệp (COM, phân trang thành 225 trang với phông của nó): mở 3,65 s, `Selection.TypeText` + `ScreenRefresh` mỗi ký tự trung vị 63 ms, p95 79 ms, working set 310 MB. Không thấy điểm nghẽn mới cần sửa trong vòng này.

Vòng 88 (2026-11-17, vòng 6 của BlueDoc): **màn hình File** đo trên bản đối chiếu ở 125 % (cột điều hướng 224 px, hàng 55 px, nền nội dung #F3F3F3, tiêu đề trang Segoe UI Light): cột trái Home / New / Open | Info / Save / Save As / History (mờ như bản đối chiếu với tệp cục bộ) / Print / Share / Export / Close | Options, màu cột là sắc độ của màu nhấn BlueDoc ở độ sáng và độ bão hoà của cột đối chiếu (L 39 %, S 56 %; không dùng màu thương hiệu của bản đối chiếu). **Info**: tên + đường dẫn (cắt trước cột thuộc tính), Copy path / Open file location, khối Compatibility Mode vàng với Convert khi tệp là .doc hoặc `compatibilityMode` < 15 / thiếu ([MS-DOCX] 2.6.1), ô Protect Document ▾ (Restrict Editing chạy; các mục khác mờ), Check for Issues ▾, Manage Document ▾; cột Properties (Size, Pages, Words, Total Editing Time từ `docProps/app.xml`, Title / Tags / Comments với chữ gợi ý xám, Related Dates — ngày của hệ thống tệp khi core.xml không có, Related People, Related Documents, Show All Properties). **New**: Blank document và năm mẫu riêng của BlueOffice (Công văn theo Nghị định 30, Report, Meeting minutes, Resume, Memo — ảnh thu nhỏ vẽ riêng, nội dung dán qua bo-html, mở cửa sổ mới `--template`). **Open / Home**: danh sách gần đây của chính BlueDoc (`doc-recent.txt`; không bao giờ chụp danh sách của bản đối chiếu). **Print**: Print + Copies, Printer (tên, trạng thái spooler đọc chỉ-đọc bằng `GetPrinter` mức 2: "Error: 1 document waiting" như bản đối chiếu, dấu trạng thái trên biểu tượng), Printer Properties (hộp thoại driver), Settings (phạm vi, Pages + ⓘ, một / hai mặt, collated, hướng, khổ, lề, số trang mỗi tờ — hướng / khổ / lề sửa tài liệu), Page Setup, ảnh xem trước trang thật (ảnh thu nhỏ của DocView ở bề rộng khung), thanh dưới ◀ n of N ▶, phần trăm, thanh zoom, vừa trang. Nút Print in qua đường GDI dùng chung với BlueReader (chỉ thử với "Microsoft Print to PDF" ra tệp trong scratch). **Export**: Create PDF/XPS, Change File Type (docx, dotx, pdf, html, mht, xml phẳng, epub). **Share**: Email (thư mới qua `mailto:`). Ảnh: `scratchpad/show/doc-101…104`.
Vòng 89: **File › Options** 1050 × 856 như bản đối chiếu (cùng khung với Options của BlueSheet): General (ScreenTip style chạy, User name / Initials — tác giả của chú thích và thay đổi theo dõi qua `setAuthor`), Display (Show all formatting marks chạy; từng loại dấu mờ — engine chỉ có bật/tắt tất cả), Proofing (Check spelling as you type chạy), Save (định dạng Save As mặc định, thư mục mặc định), Language (ngôn ngữ giao diện, lần mở sau), Advanced (đơn vị đo inch / cm, số tài liệu gần đây), Quick Access Toolbar (Add >> / << Remove / Reset — nút trên thanh tiêu đề đổi ngay); Customize Ribbon / Add-ins / Trust Center ghi "chưa có". Lưu ở `%LOCALAPPDATA%\BlueOffice\doc-prefs.txt` (`BLUEOFFICE_PREFS` để chụp).
Vòng 90: **Review › Tracking** như bản đối chiếu: Track Changes là nút tách (nửa dưới mở For Everyone / Lock Tracking — khoá bằng `documentProtection w:edit="trackedChanges"` §17.15.1.29, khi khoá không tắt được theo dõi), Reviewing Pane ▾ (Vertical bên trái tài liệu, Horizontal dưới tài liệu): tiêu đề "Revisions" Light, "∧ n revisions" (đếm cả chú thích như bản đối chiếu), hộp danh sách trắng viền xám, mỗi mục "Tác giả Added / Deleted / Formatted / Commented" chữ nhỏ xám rồi nội dung bằng phông tài liệu; nhấp mục chọn thay đổi đó. Accept ▾ / Reject ▾ đủ năm mục (… and Move to Next, This Change, All Changes Shown, All Changes, All Changes and Stop Tracking). So cùng bản sao có sửa bằng COM (thay chữ, xoá, in đậm, chú thích): `scratchpad/doc6/w-track-*.png`.
Vòng 91: **All Markup / Simple Markup** trong giao diện tự vẽ: vùng đánh dấu bên phải trang (tiếp nối tờ giấy, trang dời sang trái như bản đối chiếu), bóng chú thích có vòng tròn chữ tắt + tên đậm + nội dung, bóng định dạng / xoá, đường nối nét đứt từ điểm neo, vạch thay đổi lề trái (xám ở All Markup, đỏ ở Simple Markup kèm biểu tượng chú thích) — vẽ từ `PageMarkup` của engine (`doc_markup6.rs`). Gõ đè vùng chọn khi theo dõi thay đổi: chữ mới đứng **trước** chữ bị xoá như bản đối chiếu ("BlueDocBlueWrite"; trước đây xoá rồi mới chèn), test bo-edit + test cầu nối engine. Màu người sửa theo thứ tự xuất hiện, người đầu tiên đỏ #D13438 (đo trên bản đối chiếu). WASM build lại, test platform (185) + editor (496) xanh. Còn khác: hộp thoại khoá theo dõi chưa hỏi mật khẩu; chưa so tab ngữ cảnh (Table / Picture / Shape / Header & Footer / Equation) trong vòng này.
Vòng 92 (rà soát của điều phối): đo lại vùng đánh dấu trên bản đối chiếu ở 125 %: trang 64–1056 px, vùng đánh dấu 1056–1450 px (394 px = 236 pt; `AREA_WIDTH` 180 → 236 pt), vạch xám #C6C6C6 ở mép trái vùng. Thay đổi định dạng có bóng "Formatted: Font: Bold" trong All Markup như bản đối chiếu (engine `markup.rs`, test cầu nối). Simple Markup giữ bóng chú thích (vòng tròn chữ tắt + tên + nội dung) thay cho biểu tượng nhỏ. Vùng neo chú thích tô nhạt màu người viết, viền màu đó (#F8DCDD trong viền #D13438 cho người đầu tiên, đo trên bản đối chiếu; `Engine::range_rects`). WASM build lại; test platform / editor xanh.

Vòng 93 (2026-11-17, vòng 7 của BlueDoc): **tab ngữ cảnh** so trên cùng bản sao tệp mẫu vòng 7 (đoạn có tab, chữ ẩn, gạch nối tuỳ chọn, bảng 4 × 3, ảnh, hình, phương trình, đầu / chân trang, chú thích), chọn đối tượng bằng COM trong bản đối chiếu và lệnh / nhấp gửi bằng thông điệp trong BlueDoc, chụp 1500 × 1102 ở 125 % (`doc_tabs7.rs`, `doc_r7.rs`). **Table Design**: nhóm Borders như bản đối chiếu — Border Styles ▾ (sáu kiểu bút), ô kiểu đường và ô độ dày (vẽ mẫu đường, "½ pt"; 106 px logic), Pen Color ▾ (vạch màu dưới bút theo màu bút), Borders ▾ đủ mười mục (Bottom / Top / Left / Right / No / All / Outside / Inside / Inside Horizontal / Inside Vertical) + View Gridlines, Border Painter (nút bật, nhả chuột trong bảng tô viền bằng bút, Esc tắt). Engine: `tableEdit borders` nhận `pen` (kiểu §17.18.2, độ dày §17.4.38 sz, màu) và các viền đơn; viền đã cùng bút thì bỏ, khác bút thì thay (bo-edit `BorderPen`, test). **Table Layout**: Table (Select ▾, View Gridlines, Properties), Draw (Draw Table / Eraser — mờ, chưa có chế độ vẽ), Rows & Columns, Merge, Cell Size, Alignment, Data ▾ (Sort, Repeat Header Rows, Convert to Text, Formula = trường `=SUM(ABOVE)` §17.16.5). **Picture Format**: Adjust (Remove Background — xoá nền bằng engine CORE-PIC-002 một bước, Corrections ▾ / Color ▾ là bộ ảnh xem trước dùng chung với BlueSlide, Change Picture ▾ From a File, Reset Picture ▾ hai mục, Compress), Picture Styles (Quick Styles / Border / Effects / Layout — mờ: engine chưa có viền / hiệu ứng ảnh cho BlueDoc), Accessibility (Alt Text — hộp thoại, ghi `docPr/@descr` qua `inspectFix`), Arrange, Size (Crop ▾, ô cao / rộng giữ tỉ lệ, mũi tên bước 0,1 đơn vị qua `setDrawingFrame`). **Shape Format** (hình được chọn): Insert Shapes, Shape Styles (ba ô kiểu — mờ, chưa có lệnh tô / viền hình), WordArt Styles, Accessibility, Arrange, Size. **Header & Footer** đủ nhóm: Header ▾ / Footer ▾ / Page Number ▾, Insert (Date & Time, Document Info ▾ AUTHOR / FILENAME / FILENAME \p / TITLE, Quick Parts ▾, Pictures, Online Pictures mờ), Navigation (Go to Header / Footer, Previous / Next sang phần trước / sau, Link to Previous), Options (ba ô kiểm; Show Document Text tắt thì che thân văn bản), Position (Header from Top / Footer from Bottom bằng `setPageSetup`, Insert Alignment Tab mờ), Close; tên tab "Header & Footer" viết hoa như bản đối chiếu. **Equation** (phương trình được chọn hoặc con trỏ trong phương trình — `Engine::equation_selected`): Tools (Equation ▾, Ink Equation mờ), Conversions (Unicode / LaTeX bật một trong hai, Text, Convert ▾ Professional / Linear), Symbols (16 ký hiệu Basic Math trong khung ô trắng viền 198), Structures (Fraction, Script, Radical, Integral, Large Operator + Bracket / Function / Accent / Limit and Log / Operator / Matrix, mỗi menu 3–4 cấu trúc; ngoài phương trình thì chèn phương trình mới, trong phương trình thì gõ dạng tuyến tính qua `mathInsert`). Biểu tượng mới là hình riêng.
Vòng 94: **chú thích viết trong thẻ** — New Comment mở ngăn Comments (nếu chưa mở) với thẻ mới đầu danh sách: huy hiệu chữ tắt, tên tác giả (File › Options › User name), ô soạn "Start a conversation" viền màu nhấn, nút **Post** (nền màu nhấn đậm, chữ trắng) và **Cancel**; Ctrl+Enter đăng, Enter xuống dòng, Esc huỷ, chú thích rỗng không đăng. Thẻ đang chọn có ô **Reply** dưới các trả lời; nhấp vào để gõ trả lời, Post / Cancel như trên (`replyComment`). Resolve / Reopen, Delete, Previous / Next giữ như trước. Bản đối chiếu cài trên máy dùng chú thích kiểu cổ điển (thẻ ở vùng đánh dấu, "A few seconds ago", Reply / Resolve); thẻ soạn của BlueDoc theo yêu cầu Post / Cancel. Thêm nhóm **Accessibility › Check Accessibility** vào tab Review.
Vòng 95: **dấu định dạng theo loại**. Giao diện tự vẽ trước đây không vẽ dấu nào (bật ¶ chỉ hiện chữ ẩn); nay DocView vẽ dấu của engine (`Engine::formatting_marks`) lên ảnh trang bằng màu chữ như bản đối chiếu: · khoảng trắng, ° khoảng trắng không ngắt, → tab giữa khoảng tab, ¶ cuối đoạn, ¤ cuối ô / hàng, ↵ ngắt dòng, ¬ gạch nối tuỳ chọn (U+00AD, §17.3.3.29 softHyphen — loại dấu mới), neo đối tượng (chỉ khi đối tượng được chọn hoặc bật ¶). Engine: `showFormattingMarks` nhận `kinds` (`MarkKinds`: tabs, spaces, paragraphs, hidden, optionalHyphens, anchors); chỉ đổi dấu thì không dàn trang lại, đổi chữ ẩn thì dàn lại; in không in chữ ẩn hiện theo loại. File › Options › Display: sáu ô kiểm chạy riêng từng loại, lưu `markKinds=` trong `doc-prefs.txt` (mặc định: chỉ Object anchors). Bản đối chiếu cho ¬ chiếm chỗ (dàn lại dòng); BlueDoc vẽ ¬ chồng tại chỗ (không đụng dàn dòng — việc của agent bố cục).
Vòng 96: **File › Info › Protect Document ▾** chạy đủ trừ chữ ký số: Always Open Read-Only (`setReadOnlyRecommended`, §17.15.1.93 writeProtection@recommended — có dấu khi bật), Encrypt with Password (hộp thoại 340 × 254, ô mật khẩu che chữ; lần lưu sau mã hoá agile [MS-OFFCRYPTO] của engine, mật khẩu rỗng bỏ mã hoá), Restrict Editing, Mark as Final (`_MarkAsFinal`). Lệnh bảo mật tệp nay đi qua `DocView::run_json`. **Check for Issues ▾**: Inspect Document (Document Inspector: sáu nhóm ô kiểm — Comments/Revisions, Properties, Custom XML, Headers/Footers/Watermarks, Hidden Text, Macros — Inspect → kết quả từng nhóm, Remove All theo nhóm qua `inspectRemove` / `acceptAllRevisions`, Reinspect), Check Accessibility (ngăn bên phải theo nhóm như ngăn đối chiếu: Color and Contrast, Media and Illustrations, Tables, Document Structure; mỗi quy tắc số lỗi hoặc ✓), Check Compatibility (danh sách tính năng engine báo mất khi lưu định dạng cũ). Các lệnh menu tệp của bản đối chiếu không gọi được bằng `ExecuteMso` (chỉ AccessibilityChecker), nên hộp thoại Encrypt / Inspector chưa đo được trên bản đối chiếu.
Vòng 97 (rà soát của điều phối): **thẻ chú thích trong vùng đánh dấu** (chế độ Contextual như bản đối chiếu, `doc_card7.rs`): New Comment khi ngăn Comments đóng mở thẻ nổi cạnh vùng chọn ở vùng đánh dấu — vòng tròn chữ tắt theo màu tác giả (cùng màu bóng chú thích, người đầu #D13438), tên đậm + "A few seconds ago" (thời gian tương đối từ `w:date`: phút / giờ trước, quá một ngày ghi ngày), ô soạn, Post / Cancel; nhấp ra ngoài thì đăng nội dung đã gõ (thẻ rỗng tự bỏ). Chú thích đang chứa con trỏ hiện thành thẻ đè lên bóng của nó (viền màu tác giả, bóng đổ nhẹ) với các trả lời và nút **Reply** (mũi tên móc) / **Resolve** (dấu tích trong khung lời) chữ #2B579A; Reply mở ô trả lời trong thẻ. Ngăn Comments là chế độ List (Review › Show Comments); huy hiệu trong ngăn cũng theo màu tác giả. **Dấu định dạng**: ¬ vẽ bằng nét (thanh ngang + móc xuống) ngay chỗ ngắt thay cho ký tự chồng lên chữ; khi đang sửa thân văn bản, lề trên / dưới của trang (đầu trang, chân trang) phủ trắng nửa trong suốt như bản đối chiếu vẽ đầu / chân trang nhạt. Tab ngữ cảnh: các nút lớn mờ được (Quick Styles…), Go to Header mờ khi đang ở đầu trang, Link to Previous mờ ở phần đầu. Còn khác: ¶ của đầu / chân trang và của đoạn trống ngay sau bảng chưa vẽ (dấu engine chỉ lấy dòng thân văn bản); hàng bảng cao hơn bản đối chiếu là khoảng cách đoạn kiểu bảng — đã sửa ở nhánh bố cục, sẽ về qua `work/desktop-performance`.
Vòng 98 (2026-11-22, vòng 8 của BlueDoc — bàn phím, chuột, AutoCorrect, hoàn tác, đường lưới bảng): so trên cùng bản sao `k-src.docx` (đoạn tiếng Việt, đoạn tiếng Anh, đoạn dài, danh sách, bảng 2 × 2 không viền, đoạn cuối; tệp chế độ tương thích 14). Phía đối chiếu chạy trong **phiên riêng** mở bằng COM (không đụng cửa sổ của chủ dự án), phím / chuột gửi bằng thông điệp (`kp.cs`, `wmouse.ps1` — không gửi phím / chuột thật), vùng chọn đọc bằng COM; phía BlueDoc là bảng phím headless (`key_table`, `doc_r8_tests.rs`) và bản release chụp cùng cỡ 1500 × 1102 ở 125 %. **Bàn phím** (154 dòng phím): sau khi quy đổi cách COM đếm vị trí cuối đoạn, các dòng còn lệch là do đo (phông `Fixed` headless, PgUp / PgDn theo cỡ cửa sổ) hoặc bản đối chiếu không nhận phím gửi (Ctrl+=, Ctrl+Shift+-, F4); còn lại chọn khối Ctrl+Shift+F8. Có: F8 mở rộng (lần 2–5: từ, câu, đoạn, tài liệu; Esc thoát), F4 lặp định dạng, Shift+F3 đổi hoa / thường, Tab / Shift+Tab trong danh sách (đổi cấp) và bảng (sang ô kế, chọn chữ ô), Shift+Enter ngắt dòng, **Ctrl+Enter** đặt ngắt trang trong đoạn riêng (`center`), **Enter trên mục danh sách rỗng** bỏ danh sách thay vì thêm đoạn (`enter_list_empty`), **"---" + Enter** thành viền dưới của đoạn phía trên (sau bảng: của chính đoạn đó — `ac_border`), câu mở bằng dấu nháy không bị viết hoa (`“hi” it’s`), Ctrl+[ ] = 1 2 5 0 Q, Ctrl+Shift+A K D L N > <, Ctrl+Alt+1–3, Alt+Shift+mũi tên, Ctrl+Backspace / Delete bỏ cả khoảng trắng thừa. **Chuột** (đo bằng nhấp gửi trên bản đối chiếu): nhấp đúp = từ kèm khoảng trắng sau, nhấp ba = đoạn **kèm ¶** (gõ đè giữ ¶), Ctrl+nhấp = câu kèm khoảng trắng sau, Shift+nhấp mở rộng; **thanh chọn bên trái**: nhấp = dòng (kèm khoảng trắng cuối, dòng cuối đoạn kèm ¶), nhấp đúp = đoạn, nhấp ba / Ctrl+nhấp = cả tài liệu; kéo bắt theo từ (đã có). **Tô vùng chọn**: dòng cuối của đoạn tô xuống hết khoảng cách sau đoạn tới dòng kế (đo: dòng 24 px + 17 px space after ở 125 %). **Hoàn tác**: gõ liên tục là một bước tới khi có việc khác — đo: gõ " one two three" sau "Last paragraph." thì Ctrl+Z bỏ "two three", lần nữa bỏ chữ hoa của AutoCorrect (`Session::set_typing_runs`; bản web vẫn một bước mỗi từ). Mũi tên cạnh Undo trên thanh tiêu đề mở **danh sách hoàn tác** đặt tên như bản đối chiếu (Bold, Typing "two three", AutoCorrect, Typing "one ", Typing; dòng Cancel dưới vạch); chọn một dòng hoàn tác nó và các bước mới hơn (`Engine::undo_list`). **AutoCorrect** (File › Options › Proofing › AutoCorrect Options…): hộp thoại 618 × 533 như bản đối chiếu (+ hàng tab): trang AutoCorrect (TWo INitial CApitals, viết hoa đầu câu / đầu ô, Replace text as you type, ô Replace / With, danh sách hai cột dòng 19 px, Add / Delete, gõ vào Replace nhảy tới mục khớp) và AutoFormat As You Type (dấu nháy cong, số thứ tự, phân số, gạch dài, siêu liên kết, danh sách tự động, công tắc chung); mục BlueDoc chưa có để mờ; danh sách là danh sách riêng của BlueDoc; OK gửi `autoCorrect` cho engine. **View Gridlines**: bật sẵn như bản đối chiếu, cạnh ô không viền nét đứt 1 px #939393, 3 px liền / 1 px hở ở 125 % (đo); bố cục đánh dấu cạnh bằng quy tắc chỉ-để-xem `viewGrid` (`bo_layout::GRID_STYLE`, bật theo luồng; `bo-render` không vẽ / in / xuất), cửa sổ vẽ chồng (`Engine::table_gridlines`, bỏ đoạn trùng viền thật). **Bố cục bảng** ở chế độ tương thích < 15: mép bảng lùi trái một lề ô (§17.4.50 tblInd + §17.4.43 tblCellMar) để chữ trong ô thẳng chữ thân văn bản như bản đối chiếu (trước: mép bảng ở lề, chữ ô lệch 5,4 pt). **Ngữ pháp**: từ có chữ số (c00, x2) không bị báo viết hoa đầu câu (gạch xanh dưới "c00" trước đây).
Ảnh (đối chiếu trên, BlueDoc dưới): `scratchpad/show/doc-08-01-f8-extend-sentence.png`, `doc-08-02-selection-bar-line.png`, `doc-08-03-ctrl-click-sentence.png`, `doc-08-04-triple-click-paragraph.png`, `doc-08-05-hyphens-enter-border.png`, `doc-08-06-table-gridlines-2x.png`, `doc-08-07-autocorrect-dialog.png`, `doc-08-08-undo-list.png`, `doc-08-09-table-indent-highlight.png`, `doc-08-10-autocorrect-dialog-v2.png`, `doc-08-11-autocorrect-exceptions.png`.
Bổ sung sau rà soát của điều phối: **mọi tuỳ chọn AutoCorrect đều chạy** như bản đối chiếu — viết hoa tên ngày tiếng Anh, sửa chữ gõ nhầm khi bật Caps Lock ("tHE" → "The"), dùng gợi ý duy nhất của trình kiểm tra chính tả khi kết thúc từ (engine chạy bộ kiểm tra, quy tắc `spelling`), dấu **AutoCorrect Options** (vạch xanh ngắn dưới chữ đầu của từ vừa sửa; nhấp mở Change Back / Control AutoCorrect Options…); tiêu đề "AutoCorrect: <ngôn ngữ soát lỗi tại con trỏ>", nút chọn Plain / Formatted text (mờ khi không có vùng chọn định dạng, như bản đối chiếu), thanh cuộn 17 px cho danh sách, ô đánh dấu màu nhấn của BlueDoc; **AutoCorrect Exceptions** 505 × 371 như bản đo (First Letter / INitial CAps: ô, danh sách, Add chỉ sáng khi có từ mới, Delete khi có dòng được chọn, mở ra không chọn dòng nào). Danh sách hoàn tác: các dòng màu xám 128 tới khi rê chuột, dòng được trỏ và các dòng mới hơn được tô, chân danh sách đổi Cancel thành "Undo N Actions" (`Menu::with_range_footer`).
Còn khác: chọn khối (Alt+kéo, Ctrl+Shift+F8 — engine chưa có vùng chọn cột); kéo trong thanh chọn chưa mở rộng theo dòng; ¶ của đầu / chân trang khi bật dấu định dạng chưa vẽ (dấu engine chỉ lấy dòng thân văn bản, dòng đầu / chân trang chưa có id đoạn); trang AutoFormat As You Type của bản đối chiếu không chụp được bằng PrintWindow; tab Other Corrections và ô "Automatically add words to list" của hộp Exceptions (engine chưa ghi nhận từ người dùng sửa ngược sau AutoCorrect); kiểm tra parity web/desktop với WASM debug quá thời gian 120 s (bản release chưa chạy lại); gõ chưa ngắt bước hoàn tác theo thời gian dừng (bản đối chiếu cũng không ngắt trong phép đo).

Vòng 99 (2026-11-22, **Vòng 9** của BlueDoc — chọn khối, kéo trong thanh chọn, kéo-thả chữ, ¶ đầu / chân trang, AutoCorrect học từ): so trên bản sao `b9-src.docx` (đầu và chân trang hai đoạn, năm dòng kiểu cột "North  0101  apples  1200  ready", một đoạn dài, một câu để kéo, đoạn cuối), phía đối chiếu chạy phiên riêng mở bằng COM, phím gửi bằng thông điệp (`kp.cs`), không phím / chuột thật. **Chọn khối** (engine `block_sel.rs`; lệnh `blockSelect` / `blockMove` / `blockClear`): Alt+kéo, hoặc Ctrl+Shift+F8 rồi mũi tên, Esc thoát. Đo trên bản đối chiếu (Ctrl+Shift+F8, ↓×4, →×4 từ "0101"): khối là **một hình chữ nhật** từ x của góc đầu tới x của góc cuối, từ đỉnh dòng đầu tới đáy dòng cuối, phủ cả khoảng cách giữa các đoạn (446→486 px, 414→622 px); ↑ / ↓ giữ cột và đặt góc ở điểm dừng đầu tiên từ cột sang phải — BlueDoc vẽ và đi như vậy (một hình chữ nhật mỗi trang). Phần của khối trên từng dòng (ký tự có tâm trong [x0, x1]) dùng cho Copy (mỗi dòng một đoạn: chữ, HTML, dạng nội bộ), Delete / Backspace / gõ đè (xoá mọi phần, con trỏ về phần đầu), Bold / Italic / … và đổi hoa thường (bật cho mọi phần trừ khi tất cả đã bật, như một vùng chọn) — mỗi thao tác **một bước hoàn tác**; lệnh truy vấn giữ khối, lệnh di chuyển / sửa khác bỏ khối. Host đọc Alt cùng thông điệp chuột (`GetKeyState`); Alt dùng với chuột không bật key tip khi nhả. **Thanh chọn**: kéo sau khi nhấn ở lề trái mở rộng theo **dòng** (xuống: tới cuối dòng dưới con trỏ, kèm ¶ ở dòng cuối đoạn; lên: từ cuối dòng đầu tới đầu dòng trên), sau nhấp đúp theo **đoạn**; kéo quá đỉnh / đáy vùng tài liệu thì cuộn, cả khi chuột đứng yên ngoài (nhịp 100 ms). **Kéo-thả chữ** (`moveText`, engine `text_drag.rs`): nhấn trong vùng chọn không đổi vùng chọn; kéo quá 4 px hiện con trỏ thả chấm xám; thả = chuyển, giữ Ctrl khi thả = chép; chữ thả được chọn; một bước hoàn tác; nhấn rồi nhả không kéo thì đặt con trỏ tại đó. Bản đối chiếu không nhận kéo bằng thông điệp gửi (nó theo dõi chuột thật; nhấp đúp gửi thì nhận) nên kéo thanh chọn và kéo-thả chỉ có ảnh BlueDoc. **¶ đầu / chân trang**: dòng đầu / chân trang (`LineSource::Other`, không có id đoạn) nhận theo vùng (bắt đầu trên lề trên hoặc nối tiếp các dòng đó phía trên dòng thân đầu tiên; chân trang từ dưới lên; hàng tiêu đề bảng lặp lại bị loại); dòng có `start == 0` mở đoạn mới nên dòng trước nó kết thúc đoạn → ¶ ở cuối, · cho khoảng trắng; lớp mờ của lề làm dấu xám như chữ (đối chiếu: chữ và ¶ đầu trang cùng xám 128). **Ba lỗi thân văn bản điều phối chỉ ra trên ảnh**: (1) ¶ vẽ bằng chữ giao diện (ClearType) nên viền đỏ / xanh — nay vẽ bằng hình (thân 13 px, bụng 5 px, hai nét 1 px cách 3 px ở 11 pt, 125 %) màu chữ; (2) chữ Calibri 11 pt đậm hơn đối chiếu: tham số grayscale cho chữ sans nhỏ (gamma 1,8, contrast 3,0) cho độ mực 6330 so với 5249 của đối chiếu trên cùng đoạn (+21 %) — contrast 1,0 cho 5527 (+5 %; số điểm ảnh có mực vẫn nhiều hơn 10 %, do khử răng cưa đối xứng); (3) gạch xanh dưới hai dấu cách — đối chiếu (bật hiện lỗi chính tả / ngữ pháp) không đánh dấu, nay quy tắc `extraSpace` không hiện. **AutoCorrect**: hộp Exceptions có thẻ thứ ba **Other Corrections** và ô **Automatically add words to list** ở mỗi thẻ (bật sẵn; COM: `FirstLetterAutoAdd` / `TwoInitialCapsAutoAdd` / `OtherCorrectionsAutoAdd` = True). Engine (`ac_learn.rs`) nhớ lần sửa vừa làm; Ctrl+Z hoặc Change Back ngay sau đó thêm từ: viết hoa đầu câu → chữ viết tắt trước nó vào First Letter, hai chữ hoa đầu → INitial CAps, thay từ / gợi ý chính tả / Caps Lock → Other Corrections (từ đó không bị thay nữa). Trang **AutoFormat As You Type** đủ các mục của đối chiếu (mặc định đọc qua COM): Replace as you type (nháy cong, số thứ tự, phân số, gạch, ***Bold* và _italic_** — tắt sẵn, engine làm được, siêu liên kết), Apply as you type (danh sách dấu đầu dòng / đánh số **tách riêng**, **Border lines**, **Tables** — "+---+---+" Enter thành bảng một hàng mỗi đoạn `-` một cột; Built-in Heading styles mờ), Automatically as you type (Format beginning of list item mờ — bật sẵn ở đối chiếu, BlueDoc chưa làm; **Set left- and first-indent with tabs and backspaces** — tắt thì Tab đầu đoạn chèn ký tự tab; Define styles mờ). Trang này của đối chiếu vẫn không chụp được (cửa sổ tự vẽ không có điều khiển tab Win32, `DefaultTab` không đổi trang, Ctrl+Tab gửi không tới; chụp màn hình thì cửa sổ khác che) — bố cục hai cột / ba nhóm, hàng 25 px như trang AutoCorrect đã đo. **Gõ phím trên tài liệu 300 trang** (`perf-big-300.docx`, 98 ký tự gửi cách 60 ms, `BLUEOFFICE_NATIVE_PERF`): xử lý + chuẩn bị + vẽ p50 2,9 ms, p95 3,8 ms (handle p50 1,4 / p95 2,0 ms); tổng tới present p50 7,0 ms, p95 25 ms — phần lớn là chờ vsync khi submit (p95 10,5 ms) và tuổi thông điệp 16 ms khi phím tới lúc đang chờ khung; một lần 43,6 ms ở dấu cách đầu tiên (khởi tạo lười khi kết thúc từ đầu tiên, chưa xác định).
**Kiểm tra phạm vi của thay đổi độ đậm** (yêu cầu điều phối; chủ dự án đã chấp nhận chữ tài liệu "nét như Office"): tệp `fonts-src.docx` một dòng mỗi trường hợp, đo độ mực từng dòng (tổng độ tối / 255) và tỉ lệ điểm ảnh đậm (< 90) trên cùng ảnh chụp 1500 × 1102 ở 125 % DPI. Hằng `SANS_GRAY_PARAMS` chỉ dùng cho chữ sans có em < 20 px thiết bị, nên chỉ Calibri 8 / 11 và Arial 10 ở zoom 100 % đổi; mọi trường hợp khác giữ nguyên từng điểm ảnh (cột "trước" = "sau").

| Trường hợp | Đối chiếu | Sau (contrast 1,0) | Trước (contrast 3,0) | Đậm: đối chiếu / sau / trước |
|---|---|---|---|---|
| Times New Roman 13 @100 % | 2096 | 2176 (+4 %) | 2176 (+4 %) | 0,55 / 0,58 / 0,58 |
| Times New Roman 14 @100 % | 2168 | 2266 (+5 %) | 2266 (+5 %) | 0,57 / 0,61 / 0,61 |
| Cambria 11 @100 % | 1478 | 1555 (+5 %) | 1555 (+5 %) | 0,55 / 0,58 / 0,58 |
| Calibri 8 @100 % | 697 | 698 (+0 %) | 817 (+17 %) | 0,45 / 0,48 / 0,55 |
| Calibri 11 @100 % | 1245 | 1297 (+4 %) | 1486 (+19 %) | 0,53 / 0,52 / 0,58 |
| Calibri 16 @100 % | 3041 | 3157 (+4 %) | 3157 (+4 %) | 0,66 / 0,69 / 0,69 |
| Arial 10 @100 % | 1432 | 1409 (−2 %) | 1597 (+11 %) | 0,57 / 0,56 / 0,62 |
| Arial 12 @100 % | 2127 | 2229 (+5 %) | 2229 (+5 %) | 0,58 / 0,62 / 0,62 |
| Times New Roman 13 @150 % | 4235 | 4344 (+3 %) | 4344 (+3 %) | 0,64 / 0,67 / 0,67 |
| Times New Roman 14 @150 % | 4761 | 4918 (+3 %) | 4918 (+3 %) | 0,65 / 0,68 / 0,68 |
| Cambria 11 @150 % | 3322 | 3442 (+4 %) | 3442 (+4 %) | 0,66 / 0,69 / 0,69 |
| Calibri 8 @150 % | 1537 | 1674 (+9 %) | 1674 (+9 %) | 0,54 / 0,57 / 0,57 |
| Calibri 11 @150 % | 3235 | 3348 (+4 %) | 3348 (+4 %) | 0,68 / 0,71 / 0,71 |
| Calibri 16 @150 % | 6685 | 6848 (+2 %) | 6848 (+2 %) | 0,74 / 0,76 / 0,76 |
| Arial 10 @150 % | 3128 | 3245 (+4 %) | 3245 (+4 %) | 0,66 / 0,69 / 0,69 |
| Arial 12 @150 % | 4658 | 4814 (+3 %) | 4814 (+3 %) | 0,65 / 0,67 / 0,67 |

Kết luận: chữ serif và chữ lớn vẫn như đã được chấp nhận (+2…5 % mực); ba trường hợp sans nhỏ từ +11…19 % về −2…+4 %, cạnh đậm (0,48–0,56) vẫn sát đối chiếu (0,45–0,57). Ảnh Times 13: `doc-09-06-times13-weight.png`.
**Chính tả**: đo trên đối chiếu bằng COM `SpellingErrors` một đoạn thử 49 từ — nó nhận Ctrl / Alt / Esc / Ins / Shift / Win, chữ viết hoa toàn bộ (PDF, QWZX — "bỏ qua từ viết hoa", BlueDoc cũng có), ctrl / alt / esc / pdf / xlsx chữ thường, iPhone, eBay, Wi-Fi, OK; báo lỗi PgUp, PgDn, Fn, Cmd, ok, Ctrls, BlueDoc và các từ bịa. BlueDoc thêm danh sách từ riêng (`bo-spell/src/extra_words.rs`, chỉ khi soát tiếng Anh) để báo lỗi đúng tập đó (test `probe_words_flagged_as_on_the_reference`).
Ảnh (đối chiếu trên, BlueDoc dưới): `scratchpad/show/doc-09-01-block-selection.png`, `doc-09-02-header-marks.png`, `doc-09-03-mouse-gestures.png` (chỉ BlueDoc), `doc-09-04-body-marks-weight.png`, `doc-09-05-autoformat-page.png` (chỉ BlueDoc).
Còn khác: kéo-thả chưa thêm / bỏ dấu cách thông minh (smart cut and paste) và chưa đổi con trỏ chuột thành hình kéo; bảng "+---+" chia cột đều thay vì theo độ dài từng đoạn `-`; Format beginning of list item, Built-in Heading styles, Define styles chưa làm; chọn khối chưa có cột trong ô bảng và chưa giữ khối khi Shift+mũi tên sau Alt+kéo; trang AutoFormat As You Type của đối chiếu chưa chụp được; lần chạy chậm 43 ms ở từ đầu tiên chưa tìm nguyên nhân.

Vòng 100 (2026-11-22, **Vòng 10** của BlueDoc — cắt / dán thông minh, kéo-thả giữa ứng dụng, chọn khối trong ô, AutoFormat, menu chuột phải, tìm nâng cao, độ trễ gõ phím): đo trên phiên đối chiếu riêng mở bằng COM (tài liệu mới hoặc bản sao trong scratch), phím / chuột gửi bằng thông điệp, hàng menu đọc bằng UI Automation, không phím / chuột thật. **Cắt / dán thông minh** (engine `smart_cut.rs`, bật sẵn như đối chiếu `SmartCutPaste = True`): đo bằng COM `Selection.Cut` / `Paste` — cắt "brown", "brown " hay " brown" khỏi "The quick brown fox jumps." đều cho "The quick fox jumps."; "fox" trước dấu chấm kéo theo dấu cách trước nó ("The quick brown."); từ đầu đoạn kéo theo dấu cách sau; "two" trước dấu phẩy ("one, three"); "one  two three" − "two" chỉ bỏ một dấu cách. Dán "brown" vào "quick|" hay "|fox" → "The quick brown fox"; "brown " trước dấu chấm → "The fox brown."; giữa từ "qu|ick" → "qu brown ick"; sau "(" không thêm ("a (x b) c"); trước dấu phẩy không thêm ("one x, two"). BlueDoc khớp cả 24 trường hợp (`smart_cut_tests.rs`), mỗi thao tác một bước hoàn tác; kéo-thả dùng cùng quy tắc ("two" kéo ra sau "three" → "one three two four"). **Kéo-thả OLE** (`apps/native-win/src/ole_drag.rs`): kéo vùng chọn quá 4 px thành kéo hệ thống (DoDragDrop) mang CF_UNICODETEXT, "Rich Text Format", "HTML Format" và dạng nội bộ; con trỏ di chuyển / chép / cấm thả do hệ thống vẽ (như đối chiếu); thả sang ứng dụng khác thì chữ rời tài liệu (cắt thông minh) hoặc được chép khi giữ Ctrl; chữ kéo từ ứng dụng khác thả vào tài liệu tại điểm thả (dán thông minh, dấu thả chấm như vòng 9). Con trỏ chuột: mũi tên trên giao diện, thanh cuộn và vùng chọn (kéo được), chữ I trên trang (trước: chữ I khắp cửa sổ). **Chọn khối trong ô bảng** (COM `ColumnSelectMode` trên đối chiếu: khối bắt đầu trong ô chỉ phủ các dòng của ô đó; đi quá dòng cuối ô thì thành vùng chọn ô thường): BlueDoc giới hạn khối trong ô, ra khỏi ô thì thành vùng chọn thường từ góc neo; Shift+mũi tên mở rộng khối tạo bằng Alt+kéo. **AutoFormat As You Type** (gõ bằng thông điệp, đọc kết quả bằng COM): "+-----+----------+" Enter → ô 24 / 42 pt (Calibri 12) = khoảng giữa hai dấu "+" như đã dàn — BlueDoc đặt độ rộng cột theo vị trí "+" trên dòng (trước: chia đều). Format beginning of list item like the one before (bật sẵn): "• **Term**: rest" Enter, gõ "Next: more" → "**Next**: more"; mục sau đó gõ "Plain" thì đậm cả từ — engine `autoformat10.rs` làm đúng như vậy. Built-in Heading styles (tắt sẵn): dòng ≤ 5 từ, không dấu câu cuối + Enter Enter → Heading 1, Enter thứ hai không thêm đoạn; dòng sau đoạn rỗng, một chữ cái, dòng bắt đầu bằng Tab giữ Normal. Define styles based on your formatting: bật lên, đối chiếu không tạo kiểu nào cho đoạn căn giữa đậm / nghiêng — BlueDoc có tuỳ chọn, không tạo kiểu. **Menu chuột phải**: chữ — Cut / Copy (mờ khi không chọn), Paste Options: (dải xám chữ đậm) + hàng biểu tượng dán (giữ định dạng / trộn / chỉ chữ, hình riêng), Font…, Paragraph…, Link, New Comment, phím truy cập như đối chiếu (Cu&t, &Copy, &Font…, &Paragraph…, L&ink, New Co&mment); bảng — Insert ▸ (hàng trên / dưới, cột trái / phải), Delete Cells…, Split Cells…, Border Styles, Text Direction…, Table Properties…; ảnh — Change Picture, Link, Insert Caption…, Wrap Text ▸, View Alt Text…, Size and Position…, Format Picture…; siêu liên kết — Edit / Open / Copy / Remove Hyperlink; từ sai — gợi ý trên cùng, Ignore All, Add to Dictionary. Thanh công cụ mini 456 × 94 px, cách menu 19 px phía trên (phía dưới khi không đủ chỗ): phông, cỡ, tăng / giảm cỡ, chổi định dạng / B I U, tô sáng, màu chữ, dấu đầu dòng, đánh số / Styles, New Comment; ảnh: Style, Crop (114 × 94). Hàng đối chiếu có mà BlueDoc chưa làm (Copy as Markdown, Copy Link to Location, Synonyms, Read Aloud, Translate, ô Search the menus) được bỏ ra thay vì hiện mà không chạy. **Tìm và thay thế** (Ctrl+H, More >>): Sounds like (Soundex), Find all word forms (số nhiều, -ed / -ing, động từ bất quy tắc), Match prefix / suffix, Ignore punctuation / white-space characters nay chạy (`bo-edit` `find.rs`, `find/forms.rs`), bật / mờ theo nhau (ký tự đại diện chỉ để Match case; Sounds like và word forms loại trừ nhau). **Ngữ pháp trong ô bảng**: đối chiếu không gạch xanh "cell one" trong ô; BlueDoc thôi đánh dấu chữ thường đầu câu trong ô (thân văn bản vẫn đánh dấu). **Gõ phím** (`perf-big-300.docx`): engine đo riêng mỗi ký tự 0,6–1,6 ms kể cả dấu cách đầu tiên (gợi ý chính tả ≤ 0,6 ms) — lần 43,6 ms của vòng 9 không nằm trong engine; nguyên nhân là tìm gợi ý chính tả kiểu "giống nhau" (n-gram trên mọi gốc từ cùng độ dài) của AutoCorrect "Automatically use suggestions from the spelling checker": gõ nối sau chữ có sẵn tạo một từ dài không có biến đổi nào là từ đúng, nên mỗi lần kết thúc từ duyệt cả từ điển (30 ms, tái hiện headless sau một cú nhấp ở trang 1 — para 1 offset 142). AutoCorrect nay chỉ dùng gợi ý gần (`Checker::suggest_close`, biến đổi một bước); menu chuột phải vẫn đủ gợi ý. Vòng lặp thông điệp chờ swap chain **cùng lúc** với hàng đợi thông điệp (`MsgWaitForMultipleObjectsEx`), phím tới trong lúc chờ khung được xử lý ngay và vào khung đó. Số đo (98 ký tự gửi cách 60 ms, `BLUEOFFICE_NATIVE_PERF`): handle tối đa 1,98 ms (vòng 9: 43,6), phần của BlueDoc (handle + chuẩn bị + vẽ) p50 2,6 / p95 3,3 ms, tuổi thông điệp 0 ms (vòng 9: 16), tới present p50 7,2 / p95 8,1 / tối đa 15,4 ms (vòng 9: p95 25). Nhật ký hiệu năng thêm dòng `slow` (view / requests / refresh và các lần đo chữ ≥ 5 ms) cho input ≥ 10 ms.
Sau góp ý của điều phối: menu chuột phải có ô **Search the menus** (gõ là lọc lệnh BlueDoc theo tên, Backspace về menu), **Synonyms ▸** từ từ điển đồng nghĩa đóng gói (CORE-THES-001, dữ liệu Open English WordNet; chọn một từ thay từ dưới chuột), Paste Options chỉ hiện cách dán hợp với clipboard (chữ thuần → Keep Text Only), hàng mờ xám nhạt 160, biểu tượng riêng cho Font… / Paragraph… / Split Cells… / Text Direction… / Table Properties…, Border Styles ▸ (tất cả / ngoài / trong / không viền, chổi viền); thanh mini hiện phông thân "Calibri (Body)", B / I / U đậm tối, thanh màu vàng / đỏ, A lớn / nhỏ cho tăng / giảm cỡ; trong bảng thanh mini 545 px có Insert / Delete (như đối chiếu), đặt phía cú nhấp đối diện menu (menu mở lên thì thanh ở dưới). Nhấp phải ngoài vùng chọn đặt con trỏ / chọn ảnh tại đó trước (menu siêu liên kết / bảng / ảnh theo thứ dưới chuột). Tìm và thay thế: hộp More >> cao 489 (đo 611 px), cột phải ở 342, hàng cách 19,2, ô Search bật; Find Next / Replace / Replace All chỉ bật khi có chữ hoặc định dạng cần tìm (đối chiếu mờ khi ô trống); **Format ▾** (đậm, nghiêng, gạch chân, tô sáng, kiểu đoạn và phông của vùng chọn) với dòng "Format:" dưới ô tìm, No Formatting chỉ hiện khi đã đặt định dạng.
Ảnh (đối chiếu trái / trên, BlueDoc phải / dưới): `scratchpad/show/doc-10-01-context-menu-text.png` (trước), `doc-10-02-find-replace-more.png` (trước), `doc-10-03-context-menu-text-after.png`, `doc-10-04-context-menu-table.png`, `doc-10-05-context-menu-picture.png`, `doc-10-06-autoformat-plus-table.png` (cột 40 / 71 / 151 px so với 40 / 70 / 148), `doc-10-07-find-replace-more-after.png`.
Còn khác: kéo-thả OLE không chụp so sánh được (DoDragDrop đọc chuột thật, thông điệp gửi không kéo được); hàng đối chiếu chưa làm (Copy as Markdown, Copy Link to Location, Read Aloud, Translate; Save as Picture / Edit Picture / Group / thứ tự lớp trên ảnh); gợi ý chính tả chưa in đậm như đối chiếu; menu chính tả của đối chiếu không mở được bằng nhấp phải gửi (không có ảnh đối chiếu); Format ▾ chưa có Paragraph… / Tabs… / Language… / Frame… và chưa thay định dạng ở ô Replace with; bảng "+---+" của BlueDoc cao hơn (dòng giữ space after của Normal, đối chiếu dùng kiểu bảng không khoảng); ngăn Navigation chưa so (ô tìm của đối chiếu không nhận chữ đặt bằng UI Automation).

Vòng 101 (2026-11-22, **Vòng 11** của BlueDoc — Find and Replace › Format ▾ / Special ▾, ngăn Navigation, Table Properties, bảng phím, chính tả tiếng Việt, độ trễ gõ phím): phía đối chiếu chạy **phiên riêng** mở bằng COM (tài liệu mới hoặc bản sao trong scratch), phím gửi bằng thông điệp (`kp.cs`), menu / hộp thoại đọc bằng UI Automation, chụp bằng PrintWindow; không phím / chuột thật, không in, không đụng tài liệu của chủ dự án. **Find and Replace › Format ▾**: menu đúng bảy mục của đối chiếu (Font…, Paragraph…, Tabs…, Language…, Frame…, Style…, Highlight), 174 × 213 px ở 125 %, hàng 30 px, viền #C6C6C6, hàng nóng khung #A3BDE3 nền #D5E1F2 (đo), phím F P T L M S H, mũi tên + Enter. Sáu hộp thoại **Find Font / Find Paragraph / Find Tabs / Find Language / Find Frame / Find Style** dựng theo ảnh chụp của đối chiếu (cửa sổ 600 × 665, 600 × 713, 417 × 461, 403 × 440, 404 × 561, 350 × 352; toạ độ trừ viền ẩn 8 px): mọi ô để trống, hộp kiểm **ba trạng thái** (vuông xanh #005FB8 có gạch = "không xét"; bấm: có → không → không xét), ô số trống có mũi tên, Preview vẽ chữ mẫu riêng (đoạn trước / sau xám, đoạn tìm đen); Find Font liệt kê +Body / +Headings (phông chủ đề minor / major) rồi các họ phông, bỏ họ bắt đầu bằng "." (đối chiếu: "+Headings" rồi "AcadEref"). OK đưa phần định dạng vào ô đang có con trỏ: dưới **Find what** thì lọc kết quả tìm, dưới **Replace with** thì định dạng phần thay (ô thay trống = giữ chữ tìm được, chỉ đổi định dạng — như đối chiếu); dòng "Format:" hiện dưới ô tương ứng ("Centered", "Font: Bold, Strikethrough", "Style: Normal", "(no language)", "Highlight" / "Not Highlight"); No Formatting xoá định dạng của ô đang chọn. Engine: `FindFormat` thêm căn lề, mức dàn ý, thụt lề, khoảng cách, giãn dòng, điểm dừng tab, ngôn ngữ / noProof, khung, contextualSpacing, keep / widow / pageBreakBefore / suppress…, cỡ chữ, gạch ngang (đôi), chữ hoa (nhỏ), ẩn, chỉ số trên / dưới; `replace` / `replaceAll` nhận `replaceFormat` (một bước hoàn tác). **Special ▾**: 22 mục khi ở Find what, 15 mục khi ở Replace with, đúng thứ tự đối chiếu, rộng 247 px; engine thêm `^%` (§) và `^v` (¶). Ảnh: `scratchpad/show/doc-11-01-format-special-menus.png`, `doc-11-02-find-paragraph.png`, `doc-11-03-find-font.png`.

**Ngăn Navigation**: tab Headings có tam giác ◢ / ▷ thu gọn – mở đề mục có đề mục con, hàng 33 px, chữ đề mục cách mép ngăn 45 px + 24 px mỗi cấp, cỡ chữ lớn hơn ô tìm ("Introduction" rộng 98 px như đối chiếu), dải chọn #C2D5F2 (đo); **menu chuột phải** 13 mục như đối chiếu (Promote, Demote, Move Up / Down, New Heading Before / After, New Subheading, Delete, Select Heading and Content, Print Heading and Content — mờ, Expand All, Collapse All, Show Heading Levels ▸), hàng 36 px, cùng vạch ngăn; **kéo đề mục** (kèm nội dung) sang chỗ khác với vạch thả đậm (`moveOutlineTo`); ô tìm **tìm ngay khi gõ** (tô sáng mọi kết quả, nhảy tới kết quả đầu, Backspace tìm lại); nút ▾ ở ô tìm mở Advanced Find… / Replace… / Go To… / tìm tiếp Graphics, Tables, Equations, Footnotes/Endnotes, Comments. Ảnh: `doc-11-04-nav-headings.png`, `doc-11-05-nav-heading-menu.png` (ô tìm của đối chiếu không nhận chữ gửi nên không có ảnh tìm). **Số trên thước** vẽ grayscale như đối chiếu (thước đối chiếu 0 điểm ảnh có màu; BlueDoc trước đó có viền màu ClearType; `Painter::gray_text`).

**Table Properties**: hộp thoại năm thẻ như đối chiếu (580 × 581): Table (Preferred width / Measure in, ba hình căn trái / giữa / phải và Indent from left, Text wrapping None / Around — hình vẽ riêng), Row (Specify height, Row height is At least / Exactly, Allow row to break across pages, Repeat as header row, Previous / Next Row), Column (Preferred width, Previous / Next Column), Cell (căn dọc trên / giữa / dưới), Alt Text; Previous / Next áp dụng chỉnh của hàng / cột đang xem rồi chuyển con trỏ, thẻ hiện "Row 2:"…; Options… mở **Table Options** (lề ô mặc định trên / dưới / trái / phải) rồi quay lại. Engine thêm lệnh bảng `indent` (§17.4.50), `allowRowBreak` (§17.4.6), `rowHeightRule`, `cellMarginsVertical` (§17.4.43), `select` prevRow / nextRow / prevColumn / nextColumn. Ảnh: `doc-11-06-table-properties.png`, `doc-11-07-table-properties-row-column.png`. **Insert › Table** theo ảnh đối chiếu trên máy này: khung 283 × 457 px, dải xám "Insert Table" / "c x r Table", lưới **7 × 6** ô 37 px cách 39 px (đối chiếu ở 125 % + chữ 110 % hiện 7 × 6, không phải 10 × 8), ô được chọn khung cam, các hàng 36 px có icon riêng: Insert Table… (hộp thoại mới: số cột / hàng, AutoFit behavior), Draw Table, Convert Text to Table… (mờ khi không có vùng chọn, như đối chiếu), bảng tính nhúng và Quick Tables ▸ (mờ). Ảnh: `doc-11-08-insert-table-grid.png`.

**Bảng phím vòng 8 chạy lại** (`key_table`, cùng dữ liệu đối chiếu `wref2.tsv`): 20 → 18 dòng lệch; sửa bốn chỗ lệch thật — `"hi" it's` không còn viết hoa "Hi" (từ có ngoặc kép đóng ngay sau), AutoCorrect theo gợi ý chính tả không đổi "www.example.com" thành "wow.example.com" (lỗi từ vòng 10), Ctrl+Backspace khi có vùng chọn xoá từ đứng trước vùng chọn (như đối chiếu), Enter trên mục rỗng của danh sách theo kiểu (List Bullet) tắt đánh số tại chỗ (numId 0, giữ kiểu và thụt lề như đối chiếu) thay vì thêm đoạn. 18 dòng còn lại là do đo: COM đếm vị trí cuối đoạn khác (enter, tab_*, asup / asdown, ac_border, ac_link — vị trí sau trường siêu liên kết), ký tự ngắt dòng hiển thị khác (senter), phím gửi mà đối chiếu không nhận (Ctrl+=, F4, Ctrl+Shift+-).

**Chính tả tiếng Việt** (theo điều phối): đối chiếu không đánh dấu chữ nào trong đoạn vi-VN (COM `SpellingErrors` = 0 trên `office-01-cong-van.docx` và cả "V/v trien khai xyzqw"); BlueDoc giữ bộ kiểm âm tiết tiếng Việt nhưng không còn gạch "V/v": chữ cái đơn, phần ngắn của token có "/" (V/v, K/g, Đ/c) và từ ngắn viết hoa có dấu chấm (Tp., Th.) được chấp nhận; chữ in hoa (UBND, CV, QĐ) vốn đã bỏ qua.

**Độ trễ gõ phím** (bản release, tài liệu 300 trang 15,2 MB như vòng 10, 98 ký tự gửi cách 60 ms, `BLUEOFFICE_NATIVE_PERF`; đo xen kẽ với bản cuối vòng 10 `bluedoc-r10e.exe` cùng lúc, máy đang có agent khác biên dịch — 2–3 rustc): xử lý + chuẩn bị + vẽ gộp 8 lần chạy p50 2,62 ms, p95 3,38 ms (vòng 10 cùng điều kiện, 5 lần: 2,71 / 3,72 ms); tổng tới present p50 7,25 ms ở cả hai bản, p95 từng lần 8,3–14,3 ms (vòng 10: 8,4–15,2 ms) — phím chậm đều là present lỡ một vblank (present_ms > 9 ms), không phải việc của phím; lần đo lúc máy rảnh nhất: 8,33 ms (r11) / 8,42 ms (r10e). Vòng 11 không thêm việc vào đường gõ khi ngăn Navigation / hộp tìm đóng. Bản release: `out/desktop/bluedoc-native.next.exe`.

Còn khác: Set As Default của Find Paragraph / Font để mờ (đối chiếu bật; không bấm thử vì sẽ ghi vào mẫu Normal của chủ dự án); Collapsed by default / Mirror indents bật nhưng engine chưa có thuộc tính nên không lọc; Find Frame chỉ xét "có khung", Find Tabs chỉ xét vị trí tab; ^e ^d ^f ^b (chú thích, trường, ngắt phần) và ^c (bảng tạm) có trong Special ▾ nhưng engine chưa tìm / thay được; Table Properties: Alt Text cần tblCaption / tblDescription trong mô hình và bộ đọc / ghi .docx, Borders and Shading… (hộp thoại viền của BlueDoc chỉ có viền trang), Positioning (tblpPr) chưa làm; Insert › Table: hàng bảng tính nhúng và Quick Tables ▸ để mờ (BlueDoc chưa có); ngăn Styles (Show Preview, Manage Styles, Modify Style, menu chuột phải trên bộ sưu tập kiểu) chưa làm vòng này.

Vòng 102 (2026-11-22, **Vòng 12** của BlueDoc — Alt Text của bảng, Borders and Shading, Table Positioning, Quick Tables, menu bộ sưu tập kiểu, độ trễ gõ phím): đối chiếu chạy phiên riêng mở bằng COM trên bản sao trong scratch, phím / chuột gửi bằng thông điệp, hộp thoại chụp bằng PrintWindow, phần tử đọc bằng UI Automation; không phím / chuột thật, không in, không đụng tài liệu của chủ dự án. **Alt Text của bảng** (ECMA-376 §17.4.63 tblCaption, §17.4.58 tblDescription): mô hình (`TableProps.caption / description`) + đọc / ghi .docx đúng thứ tự CT_TblPr (sau tblLook), lệnh `tableEdit altText` (chuỗi rỗng bỏ phần tử); thẻ Alt Text của Table Properties theo ảnh đối chiếu (nhóm Title / Description ở 88 / 150, ô 502 × 26 và 502 × 108, chữ giải thích tự viết); ô cao viết từ dòng đầu. Ảnh thay thế của hình (wp:docPr descr) đã sửa được từ vòng 7. **tblOverlap** (§17.4.56) vào mô hình; bật bao quanh (Around) ghi `tblOverlap never` và vị trí "Left" như đối chiếu. **Table Positioning** (§17.4.58 tblpPr): hộp thoại 340 × 449 đo theo đối chiếu — Horizontal / Vertical Position là ô sửa có nút ▾ (Left / Center / Right / Inside / Outside hoặc độ dài gõ tay), Relative to (Margin / Page / Column, Margin / Page / Paragraph), Distance from surrounding text (ô 93 × 26 ở x 83 / 237), Move with text (= dọc theo đoạn), Allow overlap; độ dài làm tròn nửa lên như đối chiếu (180 twip = 0.13"); lệnh `tableEdit position`. bo-layout đã đặt bảng nổi theo tblpPr (neo, căn, độ lệch, khoảng cách chữ) từ trước. **Borders and Shading** (hộp thoại mới 755 × 536, ba thẻ Borders / Page Border / Shading, thay hộp thoại viền trang cũ; mở từ Home › Borders ▾, Table Design › Borders ▾, Design › Page Borders, Table Properties): Setting theo phạm vi như đối chiếu — đoạn / chữ / một ô: None, Box, Shadow, 3-D, Custom; bảng / nhiều ô: None, Box, All, Grid, Custom; danh sách Style 22 kiểu nét (§17.18.2) vẽ riêng có thanh cuộn, Color hiện "Automatic", Width có đường mẫu, Preview có dấu góc khi chưa có viền, nút cạnh (trên / giữa / dưới bên trái; trái / giữa / phải bên dưới; hai đường chéo cho ô) và bấm vào hình để bật / tắt một cạnh (Setting thành Custom); Apply to: Text / Paragraph / Cell / Table; thẻ Shading: Fill, Patterns Clear / Solid (100%), Apply to; thẻ Page Border dùng `setPageBorders` (cạnh, bóng). Engine: `formatParagraph setBorders` (cạnh, đường giữa các đoạn, khoảng cách tới chữ), `tableEdit setBorders` (bảng: tblBorders, xoá viền ô; ô: tcBorders theo vùng chọn, đường trong nằm giữa các ô chọn), `tableEdit shading whole`; chữ: `formatText advanced border / shading`. **Đường chéo ô** (§17.4.80 tl2br, §17.4.79 tr2bl): trước đây mất khi đọc .docx; nay ở `CellProps.diagonals`, ghi cuối tcBorders (vẽ lên trang thuộc bo-layout / bo-render — đã báo điều phối). **Quick Tables**: Insert › Table › Quick Tables bật, mở bộ sưu tập 621 × 676 như đối chiếu (dải "Built-In", tên mỗi mẫu, hình vẽ chính bảng đó: ô, nền, đường kẻ, chữ đầu mỗi ô; thanh cuộn; dòng chân). Thư viện khối dựng sẵn thêm bốn mẫu riêng bằng tiếng Việt (Lịch tháng 7/2026 tuần từ thứ Hai, Ma trận phân công, Bảng có tiêu đề phụ, Số liệu theo quý) → 6 mẫu `tbls`; `blueoffice-blocks.dotx` sinh lại. **Save Selection to Quick Tables Gallery…** (bật khi có vùng chọn) mở **Create New Building Block** 409 × 317 đo theo đối chiếu (Name, Gallery, Category General, Description, Save in, Options; OK mờ tới khi có tên); khối lưu vào tệp khối của người dùng `%APPDATA%\BlueOffice\bluedoc-blocks.dotx` (host ghi, nạp lại khi mở; `BLUEOFFICE_BLOCKS` đổi đường dẫn), hiện dưới dải "General" của bộ sưu tập (test khứ hồi). **Menu chuột phải trên bộ sưu tập kiểu** (Home › Styles): Update {kiểu} to Match Selection, Modify…, Select All N Instance(s) (mờ khi không có), Rename…, Remove from Style Gallery — dùng lệnh `styleUpdateToMatch / styleSelectAll / styleModify` sẵn có. Ảnh: `scratchpad/show/doc-12-01-borders-shading-table.png`, `doc-12-02-table-positioning-alttext.png`, `doc-12-03-borders-shading-v2.png`, `doc-12-04-quick-tables.png`, `doc-12-05-new-building-block.png`, `doc-12-06-borders-single-cell.png`.

**Độ trễ gõ phím** (bản release, tài liệu 300 trang như vòng 10–11, 98 ký tự gửi cách 60 ms, `BLUEOFFICE_NATIVE_PERF`, chạy xen kẽ ba lần với bản vòng 11 `bluedoc-r11.exe`, máy còn agent khác biên dịch): phần của BlueDoc (handle + chuẩn bị + vẽ) p50 2,66–2,70 ms, p95 3,19–3,43 ms (vòng 11 cùng lúc: 2,64–2,72 / 3,37–3,90 ms) — dưới mức 4 ms; handle p95 1,57–1,66 ms; tới present p50 4,7–6,2 ms, p95 7,4–7,9 ms (vòng 11: 8,7–22,4 ms, các lần chậm là present lỡ vblank). Vòng 12 không thêm việc vào đường gõ (hộp thoại / bộ sưu tập chỉ chạy khi mở). Trạng thái cửa sổ giữ nhỏ: viền / vị trí bảng trong `TableState` / `FormatState` để trong `Box` (lúc đầu `FormContext` tăng 424 → 1184 byte làm tràn ngăn xếp một test debug; nay 536). Bản release: `out/desktop/bluedoc-native.next.exe`.

Còn khác (vòng 12, phần lớn đã làm ở vòng 103 bên dưới): Options… của thẻ Borders (khoảng cách viền đoạn tới chữ) và Art của Page Border để mờ; Shadow / 3-D của đoạn ghi như Box (mô hình chưa có `w:shadow` của cạnh đoạn); mẫu nền chỉ Clear / Solid; đường chéo cho Apply to: Table chưa có; đường chéo ô chưa vẽ lên trang (bo-layout / bo-render); tblOverlap chưa được bố cục dùng; ngăn Styles đã có Show Preview / Disable Linked Styles / New Style / Style Inspector / Manage Styles từ vòng 3, nhưng Format ▾ (Font… / Paragraph… / Tabs… / Border… / Language… / Frame… / Numbering…) trong New / Modify Style và "New documents based on this template" chưa làm vòng này; Quick Tables chưa mở khi rê chuột (bấm mới mở), khối người dùng hiện chữ tóm tắt thay cho hình bảng.
Vòng 103 (2026-11-22, **Vòng 13** của BlueDoc — Kiểu, Page Setup, Paragraph / Tabs, Borders and Shading, Quick Tables, độ trễ gõ phím): ảnh đối chiếu chụp từ phiên riêng mở bằng COM trên bản sao trong scratch (PrintWindow, thông điệp gửi tới cửa sổ, hộp thoại mở từ runspace thứ hai vì `ExecuteMso` chặn tới khi đóng); không phím / chuột thật, không in, không đụng tài liệu hay mẫu Normal của chủ dự án; phía BlueDoc chạy bằng `BLUEOFFICE_ACTIONS` + thông điệp chuột gửi tới cửa sổ. **Ngăn Styles** (đo trên ngăn neo của đối chiếu ở 125 %): rộng 266 px, nền #E6E6E6, tiêu đề "Styles" và hộp danh sách hạ đúng vị trí (danh sách bắt đầu 69 px dưới mép ngăn, hộp kiểm Show Preview cách đáy danh sách như đối chiếu), khung dòng đang chọn 2 px #2B579A, dấu kiểu liên kết vẽ lại gọn (¶ và "a" cùng cao 7 px, gạch chân 2 px dưới, hình tự vẽ), **Options…** bật và mở hộp **Style Pane Options** (Select styles to show: Recommended / In use / In current document / All styles; Select how list is sorted: As Recommended / Alphabetical / Based on / By type — chạy thật; các ô định dạng như kiểu để mờ; "New documents based on this template" lưu vào tệp mặc định của BlueDoc). **New / Modify Style**: tên chọn sẵn khi mở, Style based on / Style for following paragraph có dấu loại (¶a liên kết, ¶ đoạn) trước tên, phông chủ đề đọc "Calibri Light (Headings)" / "(Body)", nút căn lề hiện đang nhấn, mô tả chỉ liệt kê thuộc tính khác kiểu gốc ("Style: Show in the Styles gallery / Based on: Heading 1" như đối chiếu); **Format ▾** đúng kích thước menu hộp thoại của đối chiếu (189 × 273 px, hàng 30 px, chữ 14,5 px) — Font… / Paragraph… / Tabs… / Border… / Language… mở hộp thoại của BlueDoc ở chế độ kiểu, kết quả vào kiểu (`StyleSpec.format` = trường `FindFormat`, `StyleSpec.tabs`, viền / nền đoạn); sửa lỗi: căn lề gửi chữ thường "left" làm `styleNew` thất bại khi nhấn nút căn lề, nay gửi tên `bo_model::Alignment`. "New documents based on this template" ghi kiểu vào tệp mặc định của BlueDoc trong hồ sơ người dùng (không bao giờ là mẫu Normal của đối chiếu), tài liệu mới nhận lại. **Manage Styles**: mở trên kiểu đang có con trỏ; thẻ **Set Defaults** dựng theo ảnh đối chiếu (danh sách Font / Size có ô gõ, Font color, Paragraph Position: Left / Right / Special / By / Alignment, Paragraph Spacing: Before / After / Line spacing / At) đặt **mặc định tài liệu** (ECMA-376 §17.7.5.1 docDefaults: lệnh mới `setDocDefaults`, op `Defaults`, một bước hoàn tác); "New documents based on this template" bật. **Page Setup** (523 × 709 như đối chiếu, ba thẻ): mọi ô sửa mô hình — gutter (§17.6.11 pgMar @w:gutter), Gutter position Top (§17.15.1.49 gutterAtTop), Multiple pages: Mirror margins / 2 pages per sheet / Book fold (§17.15.1.57 / .65 / .13), Section start (§17.6.22), Different odd and even / first page, Header / Footer from edge, Vertical alignment (§17.6.23 vAlign); Apply to: Whole document / This section / **This point forward** (ngắt phần trang mới trước đoạn có con trỏ rồi áp cho phần đó trở đi, một bước hoàn tác); Set As Default lưu cho tài liệu mới. Mô hình mới `Section.layout` (gutter, vAlign) và `Document.pages` (op `Pages`, chia sẻ khi cộng tác bằng khoá `pg`), .docx đọc / ghi / vá settings đúng thứ tự CT_Settings. Line Numbers… mở hộp **Line Numbers** mới (§17.6.8: Add line numbering, Start at, From text, Count by, Restart each page / section / Continuous), Borders… mở Borders and Shading thẻ Page Border, Print Options… mở Options. Ô số có nút xoay đóng khung với tam giác đặc như đối chiếu; ô Top chọn sẵn; hình xem trước có bóng và dòng chữ theo đoạn. **Paragraph** (hộp Find Paragraph điền giá trị đoạn): mọi ô ghi mô hình qua một lệnh `formatParagraph props`; **Mirror indents** vào mô hình và .docx (§17.3.1.18 mirrorIndents, sau contextualSpacing); Widow/Orphan hiện bật khi tệp không ghi (như đối chiếu, [MS-OI29500]); khoảng cách nhóm Textbox options, chữ xem trước thường 9 px. **Tabs**: Set mờ khi ô vị trí trống, Clear All luôn bật. **Borders and Shading**: Shadow / 3-D ghi `w:shadow` / `w:frame` lên các cạnh đoạn (§17.18.2, trường mô hình của agent bố cục), thẻ Shading có đủ 37 mẫu §17.18.78 (Clear, Solid, 5 %…95 %, sọc / lưới đậm và nhạt) với màu mẫu (đoạn: shd w:val / w:color; ô: tcPr shd), xem trước trộn màu theo tỉ lệ mẫu và để trống khi không có nền như đối chiếu; hình Setting vẽ đen trên nền trắng, mục chọn có khung xanh #0078D4 2 px và đường chấm như đối chiếu; **Options…** mở hộp **Border and Shading Options** (khoảng cách tới chữ trên / trái / dưới / phải, 0–31 pt, có xem trước). **Quick Tables**: mở khi rê chuột lên dòng Quick Tables của menu bảng (không cần bấm), rời về lưới thì đóng, bấm mẫu thì chèn và đóng cả hai menu; bảng người dùng lưu hiện hình chính bảng đó; hình mẫu thu nhỏ ~0,72 trên thẻ trắng lề 8 px như đối chiếu. Ảnh: `scratchpad/show/doc-13-01-styles-pane.png` … `doc-13-06-quick-tables-hover.png` (xem danh sách cuối vòng).

**Độ trễ gõ phím** (bản release, tài liệu 300 trang như vòng 10–12, 98 ký tự gửi cách 60 ms, `BLUEOFFICE_NATIVE_PERF`, chạy xen kẽ ba lần với bản main sau vòng 12 + dàn trang 5 `out/desktop/bluedoc-native.exe`): phần của BlueDoc (handle + chuẩn bị + vẽ) p50 2,64–2,69 ms, p95 3,20–3,38 ms (main cùng lúc: 2,57–2,63 / 3,33–3,34 ms) — dưới mức 4 ms; handle p95 1,47–1,53 ms; tới present p50 7,3–7,4 ms, p95 8,4–10,5 ms (main: 8,4–14,5 ms). Vòng 13 không thêm việc vào đường gõ (hộp thoại, ngăn, bộ sưu tập chỉ chạy khi mở). Kiểm thử: bo-model / bo-docx (khứ hồi gutter, vAlign, mirrorMargins / gutterAtTop / printTwoOnOne / bookFoldPrinting theo thứ tự CT_Settings, mirrorIndents) / bo-edit (This point forward, gutter, vAlign, một bước hoàn tác) / bo-engine (lib, incremental, collab) / bo-ui 733 test xanh, clippy pedantic sạch; tệp .docx ghi gutter / vAlign / mirrorMargins / gutterAtTop / printTwoOnOne (test `page_layout`, `BO_PAGE_SETUP_OUT`) qua OpenXmlValidator 0 lỗi. Bản release: `out/desktop/bluedoc-native.next.exe`.

Còn lại: Collapsed by default (w15:collapsed, cần khai báo không gian tên w15) và Default tab stops (cần op cho §17.15.1.25 defaultTabStop) chưa sửa được; Frame… / Numbering… / Shortcut key… / Text Effects… trong Format ▾ còn mờ; ô mẫu nền chưa có ô màu nhỏ trước tên như đối chiếu; Restrict / Recommend của Manage Styles chỉ hiển thị; bố cục chưa dùng gutter / vAlign / mirror margins / mirror indents / 2 pages per sheet (đã báo agent bố cục, mô hình ở commit 58e85734); bộ sưu tập Quick Tables nằm trong cửa sổ nên mở lệch lên khi dòng ở thấp (đối chiếu tràn ra màn hình).

Ảnh vòng 103 (đối chiếu trái / BlueDoc phải): `scratchpad/show/doc-13-01-styles-pane.png`, `doc-13-02-new-style-format.png`, `doc-13-03-page-setup.png`, `doc-13-04-paragraph-tabs.png`, `doc-13-05-borders-shadow-patterns.png`, `doc-13-06-quick-tables-hover.png`, `doc-13-07-borders-paragraph-v2.png`, `doc-13-08-border-options.png`, `doc-13-09-manage-styles.png`; ảnh sau sửa `doc-13-10-…` trở đi.

Vòng 104 (2026-11-23, **Vòng 14** của BlueDoc — References, Design, việc còn lại của vòng 13, độ trễ gõ phím): đối chiếu chạy phiên riêng mở bằng COM trên bản sao trong scratch (tab chọn bằng UI Automation, menu thả xuống mở bằng ExpandCollapse, hộp thoại mở bằng `Dialogs(id).Display` và được một tiến trình phụ chụp rồi đóng bằng WM_CLOSE); không phím / chuột thật, không in, không đụng tài liệu hay mẫu Normal của chủ dự án; phía BlueDoc chạy bằng `BLUEOFFICE_ACTIONS` (`select:<chữ>` để có vùng chọn). **References**: nhóm **Table of Authorities** mới (Mark Citation lớn; Insert Table of Authorities, Update Table) và **Update Index** trong nhóm Index — hai nhóm này chỉ còn biểu tượng như đối chiếu ở bề rộng 1500 px nên cả dải lệnh vừa khít, không còn nút cuộn; **Show Notes** mờ khi tài liệu không có chú thích, **Captions › Update Table** mờ khi chưa có bảng hình (quét trường khối một lần cho mỗi phiên bản tài liệu, `bo_edit::fields::block_field_instrs`); biểu tượng mới tự vẽ. **Index and Tables**: bốn thẻ là bốn hộp thoại cùng cỡ 766 × 598, chọn thẻ mở hộp thoại của thẻ đó tại chỗ, tiêu đề "Index and Tables" như đối chiếu; thẻ **Table of Figures** (trước để trống) đo theo đối chiếu: Print / Web Preview, Show page numbers, Right align, Tab leader, Formats, Caption label (Equation / Figure / Table / (none)), Include label and number → `TOC \h \z \c "Figure"` (`\a` khi bỏ nhãn, `\n` khi không số trang); **Options…** mở hộp **Table of Figures Options** mới (Style → `\t "kiểu,1"`, Table entry fields + Table identifier → `\f X`), **Modify…** mở Modify Style của kiểu Table of Figures; thẻ **Table of Authorities** (trước để trống): xem trước (tiêu đề nhóm đậm, mục, trích dẫn có dấu chấm dẫn tới số trang — mẫu chữ riêng), Use passim, Keep original formatting, Tab leader, Formats, danh sách Category (All + 16 nhóm, tên riêng của BlueDoc), Mark Citation…, Modify… → `TOA \h \c "n" \p` (`\f` khi bỏ giữ định dạng). Xem trước của các thẻ dùng phông thân (Calibri), mỗi mục cách 2,2 dòng, dấu chấm dẫn sát chữ và số trang trên đường cơ sở, có thanh cuộn bên cạnh như đối chiếu. **Mark Citation** (552 × 374 đo theo đối chiếu): Selected text, Category, Short citation + danh sách, Long citation (trống tới khi đánh dấu, như đối chiếu), Next Citation (chọn lần xuất hiện kế tiếp), Mark / Mark All (giữ hộp thoại mở, Cancel thành Close), **Category…** mở hộp **Edit Category** mới (đổi tên nhóm cho cửa sổ này; danh sách của Mark Citation và Table of Authorities cập nhật ngay) → trường TA §17.16.5.62 qua lệnh `markCitation` có sẵn. Ô kiểm và nút chọn của mọi hộp thoại BlueDoc nay tô xanh #005FB8 đo trên đối chiếu (trước là xanh lá của BlueSheet).

**Design**: **Watermark** mở bộ sưu tập (rộng 643 px, dải tên nhóm, ba hình trang mỗi hàng, tên dưới hình, thanh cuộn) với mẫu riêng: CONFIDENTIAL, DO NOT COPY, DRAFT, SAMPLE, URGENT, ASAP và nhóm văn bản hành chính Việt Nam MẬT / TỐI MẬT / KHẨN / HỎA TỐC, mỗi mẫu chéo (1) và ngang (2); chữ trên hình trang là một hình liền dựng từ đường viền glyph của phông thân (Carlito), cỡ tự co theo trang (Auto), bản chéo xoay theo đường chéo trang, màu xám nhạt #D6D6D6; mẫu đang có trong tài liệu được đóng khung; dòng chân Custom Watermark…, Remove Watermark (mờ khi không có), Save Selection to Watermark Gallery… (mờ). Vẽ hình mờ trên trang / PDF thuộc agent bố cục vòng 7. **Custom Watermark…** mở **Printed Watermark** (472 × 410 đo theo đối chiếu): No / Picture / Text watermark, Language, Text, Font, Size (Auto…144), Color, Semitransparent, Layout Diagonal / Horizontal, Apply / OK / Cancel → `setWatermark` (đọc lại hình mờ đang có khi mở). **Page Color** mở bảng màu như đối chiếu (High-contrast only mờ, Theme Colors 10 màu gốc + 5 hàng sáng / tối, Standard Colors, No Color) → `setPageColor`; màu chủ đề lấy từ chủ đề đọc từ tệp — trước đây bảng màu viền / nền của vòng 12 lấy màu dự phòng khi chủ đề không do BlueOffice tạo; đã sửa cho cả hai, màu dự phòng nay là màu gốc của chủ đề mặc định (FFFFFF 000000 E7E6E6 44546A 4472C4 ED7D31 A5A5A5 FFC000 5B9BD5 70AD47).

**Việc còn lại của vòng 13**: **Collapsed by default** vào mô hình (`ParaProps.collapsed`, [MS-DOCX] 2.6.1.1 `w15:collapsed`, đọc / ghi sau outlineLvl như tệp của đối chiếu, khai báo không gian tên w15 ngay trên phần tử), hộp Paragraph bật ô này khi có Outline level (Body Text: mờ), kiểu nhận qua Format ▾ › Paragraph; **Default tab stops** sửa được trong hộp Tabs: op mới `Op::DefaultTabStop` + lệnh `setDefaultTabStop` (§17.15.1.25, 720 = mặc định ghi vắng mặt, một bước hoàn tác, chia sẻ khi cộng tác bằng khoá `dt`), .docx vá settings đúng thứ tự CT_Settings (trước các thiết lập gạch nối).

**Độ trễ gõ phím** (bản release, tài liệu 300 trang như vòng 10–13, 98 ký tự gửi cách 60 ms, `BLUEOFFICE_NATIVE_PERF`, chạy xen kẽ ba lần với bản main `out/desktop/bluedoc-native.exe`): phần của BlueDoc (handle + chuẩn bị + vẽ) p50 2,46–2,57 ms, p95 3,15–3,30 ms (main cùng lúc: 2,62–2,72 / 3,24–3,45 ms) — dưới mức 4 ms; handle p95 1,44–1,52 ms; tới present p50 7,2 ms, p95 8,0–8,3 ms (main 8,3–8,9 ms). Vòng 14 không thêm việc vào đường gõ (bộ sưu tập, bảng màu, hộp thoại chỉ chạy khi mở; dò bảng hình cho References chỉ khi tab References đang mở và một lần cho mỗi phiên bản tài liệu).

Kiểm thử: bo-model / bo-docx (test `round14`: đọc / ghi w15:collapsed, gốc tài liệu khai báo `mc:Ignorable="w15"` như tệp của đối chiếu, vá defaultTabStop) / bo-edit (defaultTabStop một bước hoàn tác, collapsed qua `formatParagraph props`) / bo-engine (lib, incremental, collab, command_names, page_layout, page_design) / bo-ui 746 test (15 test vòng 14) xanh, clippy pedantic sạch; tệp .docx có collapsed (`BO_ROUND14_OUT`) qua OpenXmlValidator 0 lỗi (lần đầu báo 1 lỗi vì w15:collapsed chưa được khai báo bỏ qua ở gốc — nay ghi `xmlns:w15` + `mc:Ignorable` vào gốc document / styles khi có phần tử w15); `pnpm build:wasm` (release) + `@blueoffice/platform` 185 + `@blueoffice/editor` 496 test xanh. Đã gộp work/desktop-performance (dàn trang vòng 6) trước bản cuối. Màu sáng / tối của bảng màu tính trên độ sáng HSL như lumMod / lumOff (§20.1.2.3.20 / .21): ED7D31 tối 25 % = C55A11, 4472C4 tối 50 % = 203864, như đối chiếu. Bản release: `out/desktop/bluedoc-native.next.exe`.

Còn lại: chế độ xem chưa gập / mở đề mục (Collapsed by default chỉ được lưu); Picture watermark (Select Picture…) và Save Selection to Watermark Gallery… còn mờ; More Colors… / Fill Effects… của Page Color còn mờ (BlueDoc chưa có hộp màu tuỳ chọn); tên nhóm đổi bằng Edit Category chỉ sống trong cửa sổ, tiêu đề nhóm trong bảng TOA vẫn theo tên của engine; Format ▾ Frame… / Numbering… / Shortcut key… / Text Effects… trong New / Modify Style vẫn mờ; ô màu nhỏ trước tên mẫu nền; Recommend / Restrict của Manage Styles vẫn chỉ hiển thị (cần `w:locked` và lệnh sửa uiPriority / semiHidden); bộ sưu tập Quick Tables vẫn nằm trong cửa sổ; Paragraph Spacing chỉ có 4 mẫu (đối chiếu: Default + 6 mẫu + Custom Paragraph Spacing…); Themes / Colors / Fonts chưa có dòng chân (Reset / Browse / Save Current Theme, Customize Colors… / Fonts…); Printed Watermark với "No watermark" vẫn điền Font / Size (đối chiếu để trống); biểu tượng lớn của References vẽ nhẹ hơn của đối chiếu.

Ảnh vòng 104 (đối chiếu trái hoặc trên / BlueDoc phải hoặc dưới): `scratchpad/show/doc-14-01-references-ribbon.png`, `doc-14-02-table-of-figures.png`, `doc-14-03-table-of-authorities.png`, `doc-14-04-mark-citation.png`, `doc-14-05-references-ribbon-v2.png`, `doc-14-06-table-of-figures-v2.png`, `doc-14-07-watermark-gallery.png`, `doc-14-08-printed-watermark.png`, `doc-14-09-page-color.png`, `doc-14-10-watermark-gallery-v2.png`, `doc-14-11-page-color-v2.png`.

Vòng 105 (2026-11-23, **Vòng 15** của BlueDoc — hộp Colors, gập đề mục trong trình soạn thảo, Paragraph Spacing, dòng chân Themes / Colors / Fonts, độ trễ gõ phím): đối chiếu chạy phiên riêng mở bằng COM trên bản sao trong scratch (tab chọn bằng UI Automation, menu thả xuống mở bằng ExpandCollapse, mục menu bằng Invoke, thẻ của hộp thoại chọn bằng thông điệp chuột gửi tới cửa sổ hộp thoại; hộp thoại đóng bằng WM_CLOSE = Cancel); không phím / chuột thật, không in, không đụng tài liệu hay mẫu Normal của chủ dự án; phía BlueDoc chạy bằng `BLUEOFFICE_ACTIONS` (`r15.formTab:N` chọn thẻ của hộp thoại đang mở) và thông điệp chuột gửi tới cửa sổ của chính BlueDoc. **Colors (More Colors…)** — hộp thoại mới đo trên đối chiếu (394 × 423 ở 125 %, thẻ Standard / Custom trên trang hẹp 244 px, OK / Cancel bên phải, ô New / Current 65 × 65 px giữa chữ "New" và "Current"): thẻ **Standard** là tổ ong 127 ô (13 hàng 7…13…7, ô lục giác đầu nhọn rộng 14 px, hàng cách 12 px) cộng ô trắng lớn, hai hàng xám so le (8 + 7 ô) và ô đen lớn — giá trị màu lấy mẫu từ tâm từng ô của ảnh đối chiếu (dữ liệu màu, hình ô tự vẽ); ô đang chọn có viền đen ngoài + trắng trong. Thẻ **Custom**: trường sắc độ × độ bão hòa (180 × 140, khối 3 px ở độ sáng 50 %) có dấu chữ thập, thanh độ sáng với mũi tên bên phải, Color model RGB / HSL (nhãn Red / Green / Blue ↔ Hue / Sat / Lum, giá trị 0–255 như đối chiếu), ô Hex; OK mờ tới khi chọn màu như đối chiếu. Mở từ **Page Color › More Colors…** (OK → `setPageColor`) và từ **mọi ô màu thả xuống trong hộp thoại BlueDoc** (Borders and Shading, Shading, Font, Set Defaults, Create New Theme Colors…: More Colors… mở Colors chồng lên, OK trả màu về đúng ô đó; hộp thoại nằm dưới nữa — vd Table Properties dưới Borders and Shading — được giữ và trả lại khi đóng). Màu chọn bằng More Colors… vào hàng **Recent Colors** (tối đa 10, mới nhất trước) của bảng Page Color, sau Standard Colors như đối chiếu.

**Gập / mở đề mục trong trình soạn thảo**: rê chuột lên đề mục (có outline level) hiện tam giác bên trái chữ (◢ xám khi đang mở, ▷ viền khi đã gập — hình tự vẽ; đối chiếu chỉ hiện khi rê chuột: đã kiểm bằng `Paragraph.CollapsedState = True` với chuột ở xa thì không có tam giác), bấm tam giác gập / mở nội dung dưới đề mục tới đoạn kế tiếp có cùng hoặc cao hơn cấp đề cương, như Collapse của đối chiếu. Chỉ là trạng thái hiển thị: tài liệu không đổi, không lưu, không vào hoàn tác. Cài đặt: `bo_layout::set_hidden_blocks` (mô-đun mới `hidden15`, gắn với địa chỉ tài liệu và luồng — tài liệu tạm dàn trang cùng luồng không bị ảnh hưởng) cho bố cục bỏ qua các khối cấp đỉnh bị ẩn mà vẫn giữ id đoạn thân (`LineSource::Body`); `Engine::set_hidden_blocks` dàn lại toàn bộ khi danh sách đổi, gõ phím vẫn dàn tăng dần. **Collapsed by default** ([MS-DOCX] 2.6.1.1 `w15:collapsed`, của đoạn hoặc qua kiểu) được áp khi mở tài liệu. Id đề mục gập đi theo khi chèn / xoá đoạn phía trên; con trỏ đi vào nội dung đang gập thì đề mục tự mở; gập khi con trỏ ở trong nội dung thì con trỏ về đầu đề mục. In / xuất PDF luôn đủ nội dung (`update_print_fields` mở hết trước khi in / xuất, lượt bố cục sau gập lại).

**Paragraph Spacing**: menu riêng đo theo đối chiếu (311 × 552: dải "Style Set" với Default, dải "Built-In" với 6 mẫu hàng 63 px, dòng chân Custom Paragraph Spacing…; dải #EBEBEB, mục đang dùng nền #C5C5C5 khung đen 2 px). Giá trị 6 mẫu đọc lại từ đối chiếu sau khi áp từng mẫu (kiểu Normal): No Paragraph Space 0 / 0 pt đơn, Compact 0 / 4 pt đơn, Tight 0 / 6 pt 1,15, Open 0 / 10 pt 1,15, Relaxed 0 / 6 pt 1,5 dòng, Double 0 / 8 pt kép → `setDocDefaults` (một bước hoàn tác); **Default** trả lại khoảng cách tài liệu có khi mở (đối chiếu: Default = của bộ kiểu tài liệu); **Custom Paragraph Spacing…** mở Manage Styles ở thẻ Set Defaults như đối chiếu; mục đang dùng được đánh dấu. Biểu tượng tự vẽ (trang có dòng xám giãn theo mẫu, thước xanh hai đầu).

**Dòng chân Themes / Colors / Fonts** (như đối chiếu): Themes › **Reset to Theme from Template** (chủ đề của tài liệu mới / Set as Default), **Browse for Themes…** (chọn .thmx hoặc .docx / .xlsx / .pptx → `applyThemeFile`), **Save Current Theme…** (lưu .thmx của tài liệu); Colors › **Customize Colors…** mở **Create New Theme Colors** (612 × 657 đo theo đối chiếu: 12 ô màu Text/Background - Dark 1 … Followed Hyperlink, mẫu tối / sáng tự vẽ, Name "Custom N", Reset / Save / Cancel); Fonts › **Customize Fonts…** mở **Create New Theme Fonts** (671 × 283: Heading font, Body font, Sample, Name). Save chạy lệnh engine mới `applyThemeParts` (§20.1.6.2 clrScheme, §20.1.4.1.24 / .25 majorFont / minorFont: dựng lại phần chủ đề của tài liệu rồi áp như tệp chủ đề, một bước hoàn tác; type `EditCommand` thêm ở `packages/platform`).

**Độ trễ gõ phím** (bản release, tài liệu 300 trang như vòng 10–14, 98 ký tự gửi cách 60 ms, `BLUEOFFICE_NATIVE_PERF`, chạy xen kẽ ba lần với bản main `out/desktop/bluedoc-native.exe`): phần của BlueDoc (handle + chuẩn bị + vẽ) p50 2,41–2,53 ms, p95 3,12–3,16 ms (main cùng lúc: 2,46–2,58 / 3,12–3,21 ms) — dưới mức 4 ms; handle p95 1,38–1,50 ms; tới present p95 8,05–8,19 ms (main 8,14–8,38 ms). Vòng 15 không thêm việc vào đường gõ khi không có đề mục gập (lượt bố cục của vòng 15 chỉ đọc phiên bản tài liệu); khi có đề mục gập, danh sách khối ẩn chỉ tính lại khi phiên bản tài liệu hoặc đoạn có con trỏ đổi, và chỉ dàn lại toàn bộ khi danh sách đổi.

Kiểm thử: bo-layout (mô-đun `hidden15`: khối ẩn gắn với một tài liệu và một luồng) / bo-engine lib (`collapse15`: khối ẩn không chiếm chỗ, giữ id đoạn thân, gõ phím sau đó vẫn ẩn; `theme_parts15`: màu / phông tùy chỉnh thành chủ đề, một bước hoàn tác) + `command_names` / `page_design` / `incremental` / bo-ui 760 test (10 test vòng 15: Colors từ Page Color và từ ô màu của hộp thoại có hộp thoại sâu hơn được giữ, HSL, gập đề mục / Collapsed by default / tam giác khi rê chuột, Paragraph Spacing, Create New Theme Colors / Fonts, dòng chân) xanh; clippy pedantic sạch (bo-layout, bo-engine, bo-ui, bo-native-win); `pnpm build:wasm` (release) + `@blueoffice/platform` 185 + `@blueoffice/editor` 496 test xanh (bo-cli dựng lại trước). Không có thay đổi đọc / ghi .docx vòng này (gập đề mục chỉ là trạng thái hiển thị; `applyThemeParts` ghi phần chủ đề bằng `write_theme` có sẵn). Bản release: `out/desktop/bluedoc-native.next.exe`.

Còn lại: Fill Effects… (Gradient / Texture / Pattern / Picture) của Page Color vẫn mờ — cần trường nền mới trong mô hình (§17.2.1 background + VML v:background v:fill), đọc / ghi .docx và vẽ nền trang (bo-layout / bo-render, phần của agent bố cục); nút màu chữ của ribbon Home vẫn là nút một màu (chưa có bảng màu thả xuống, nên Recent Colors chỉ hiện ở Page Color); kéo chuột trên trường màu của thẻ Custom chưa chọn liên tục (chỉ bấm); Picture watermark (Select Picture…) và Save Selection to Watermark Gallery… còn mờ; các việc còn lại của vòng 13 / 14 (Format ▾ Frame… / Numbering… / Shortcut key… / Text Effects…; ô màu trước tên mẫu nền; Recommend / Restrict của Manage Styles; Quick Tables trong cửa sổ riêng; tên nhóm TOA cho tiêu đề bảng; độ đậm biểu tượng lớn của References) chưa làm vòng này.

Ảnh vòng 105 (đối chiếu trái / BlueDoc phải): `scratchpad/show/doc-15-01-colors-standard.png`, `doc-15-02-colors-custom.png`, `doc-15-03-paragraph-spacing.png`, `doc-15-04-theme-colors.png`, `doc-15-05-theme-fonts.png`, `doc-15-06-design-footers.png`, `doc-15-07-heading-collapse.png`, `doc-15-08-colors-picked.png`; sau góp ý của chủ dự án: `doc-15-09-paragraph-spacing-v2.png` (biểu tượng mỗi mẫu một khoảng cách, khe tô xanh nhạt), `doc-15-10-theme-colors-v2.png` (vòng tròn + hình chữ nhật chuyển màu trong mẫu), `doc-15-11-theme-fonts-v2.png` (nút lên / xuống cuộn mẫu), `doc-15-12-themes-footer-v2.png` (biểu tượng Browse / Save tự vẽ, góc kéo cỡ), `doc-15-13-colors-custom-v2.png` (New hiện màu của các ô số; xám mặc định sắc độ 2/3 nên dấu chữ thập ở giữa đáy như đối chiếu; khung tiêu đề có nút thu nhỏ mờ / phóng to và góc kéo cỡ như cửa sổ đổi cỡ được của đối chiếu).

Vòng 106 (2026-11-23, **Vòng 16** của BlueDoc — thẻ Review, thẻ Mailings, nút màu chữ): đối chiếu chạy phiên riêng mở bằng COM trên bản sao trong scratch (tài liệu thử dựng bằng COM: hai chú thích, một chèn, một xoá, một định dạng có theo dõi; thư trộn với nguồn CSV trong scratch); tab chọn bằng UI Automation, menu thả xuống mở bằng ExpandCollapse, mục bấm bằng Invoke, hộp thoại chụp rồi đóng bằng WM_CLOSE; không phím / chuột thật, không in (Print Documents của đối chiếu không bao giờ bấm), không chạy Read Aloud của đối chiếu (sẽ phát tiếng), không đụng tài liệu hay mẫu Normal của chủ dự án. Phía BlueDoc chạy bằng `BLUEOFFICE_ACTIONS` (`engine:{…}` dựng nguồn trộn) và `BLUEOFFICE_SPEECH=0` (Read Aloud im lặng khi chụp).

**Thẻ Review** dựng lại theo nhóm của đối chiếu: Proofing (Spelling & Grammar, **Thesaurus** mới, Word Count), **Speech › Read Aloud** (mới), Accessibility, Language, Comments (New Comment, **Delete ▾**, Previous, Next, Show Comments), **Markup** (hộp hiển thị "All Markup" vẽ như đối chiếu: viền #646464 1 px trên nền ribbon, vạch #949494 trước mũi tên; Show Markup ▾, Reviewing Pane ▾, nút góc **Change Tracking Options**), Tracking (Track Changes ▾, Accept ▾, Reject ▾, Previous, Next), Compare ▾, Protect. Ở 1500 px (≤ 1240 px logic) Comments, Tracking rồi Protect thu thành **một nút thả xuống** theo thứ tự của đối chiếu (`Ribbon::with_forced_steps`, kể cả khi tab còn vừa); bấm nút mở **bảng thả xuống chứa nguyên nhóm** (nút lớn, nút nhỏ, nhãn nhóm) — chính ribbon vẽ một nhóm qua bộ vẽ dời toạ độ (`doc_grouppop16`), lệnh trong bảng chạy như trên ribbon, Delete ▾ mở menu dưới nút của nó, Track Changes giữ nút tách đôi (nửa dưới mở menu For Everyone / Lock Tracking). **Delete ▾**: Delete / Delete All Comments Shown (bỏ qua người duyệt đang ẩn) / Delete All Comments in Document — lệnh engine mới `deleteComments` (một bước hoàn tác). **Show Markup ▾**: Comments / Insertions and Deletions / Formatting có dấu tích, **Balloons ▸** (Show Revisions in Balloons / Show All Revisions Inline / Show Only Comments and Formatting in Balloons — tuỳ chọn engine mới `inline`: không bong bóng, không vùng đánh dấu) và **Specific People ▸** (All Reviewers + từng người, qua `hiddenReviewers`); menu con mở cạnh dòng, lật sang trái khi không đủ chỗ. **Neo chú thích** đo lại: nền #F8DCDD chỉ cao bằng dòng (24 px cho dòng 11 pt ở 125 %, không lấn khoảng cách sau đoạn — `Engine::range_text_rects`), vạch #D13438 1 px chỉ ở đầu và cuối vùng (trước là khung bốn cạnh cao gấp đôi). **Track Changes Options** (mới, 494 × 386 đo theo đối chiếu): Comments, Insertions and Deletions, Formatting, Pictures By Comments, Balloons in All Markup view show (Revisions / Nothing / Comments and formatting), Reviewing Pane (Off / Vertical / Horizontal), Advanced Options…, Change User Name… (mở Options); **Advanced Track Changes Options**: Insertions ((none) / Color only / Underline / Double underline / Strikethrough) và Deletions (Color only / Strikethrough / Double strikethrough / Hidden / Underline / Double underline) kèm màu (By author hoặc 17 màu), Changed lines ((none) / Left / Right / Outside border), màu Comments, Use Balloons (Always / Never / Only for comments/formatting), Preferred width + Measure in (inch / cm / pt; vùng bong bóng co giãn theo), Show lines connecting to text — mọi ô đổi cách hiển thị qua `setMarkup` (trường mới của `MarkupOptions`; kiểu dấu chèn / xoá trong `bo_layout::MarkFilter` + `revision_style`), tài liệu không đổi. **Thesaurus** (Shift+F7, ngăn mới 250 px trên #E6E6E6 đo theo đối chiếu): tiêu đề có chevron tuỳ chọn (Size — mép trái theo chuột tới khi bấm; Close) và nút đóng, Back + ô tìm (gõ được, Enter tra), danh sách nghĩa "từ đầu (loại từ)" gập / mở, từ đồng nghĩa và từ trái nghĩa "(Antonym)" trong nghĩa của nó, hàng 27 px, thanh cuộn; bấm một từ để tra nó, mũi tên của từ có Insert (thay từ ở con trỏ) / Copy; ô ngôn ngữ ở chân. Dữ liệu: Open English WordNet sẵn có (`thesaurus10::senses`). **Read Aloud**: đọc từ con trỏ, từng đoạn, qua giọng đọc của hệ điều hành — giao diện chỉ gửi `Request::Speak` / `SpeechControl` (nền tảng nào cũng cài được); máy chủ Windows dùng lại mô-đun SAPI `ISpVoice` của BlueReader; từ đang đọc được chọn (vị trí UTF-16 của giọng đọc đổi ra byte), hết đoạn sang đoạn kế; thanh nổi góc trên phải tài liệu: Previous / Play-Pause / Next đoạn, Settings (tốc độ Slowest…Fastest), Close; nút Read Aloud sáng khi đang đọc.

**Thẻ Mailings**: **Highlight Merge Fields** tô xám trường MERGEFIELD (§17.16.5.35) như đối chiếu, nút ở trạng thái bật. **Select Recipients ▾** có biểu tượng như đối chiếu: **Type a New List…** mở **New Address List** — lưới sửa được như đối chiếu (13 cột mặc định, tiêu đề cột có ▾: Sort Ascending / Descending, (All) + từng giá trị để lọc; cột chọn hàng; gõ thẳng vào ô, Tab / mũi tên / Enter đi ô; cuộn ngang; New Entry, Delete Entry, **Find…** (Find Entry: All fields / This field, Find Next), **Customize Columns…** (Customize Address List: Add / Delete / Rename / Move Up / Move Down); khung 808 × 465 kéo cỡ từ góc); OK đặt danh sách làm nguồn dữ liệu trộn (`mergeTable`). **Start Mail Merge ▾** thêm E-mail Messages, Envelopes… và **Step-by-Step Mail Merge Wizard…** — ngăn Mail Merge 6 bước (loại tài liệu, tài liệu bắt đầu, người nhận Browse… / Create… / Edit recipient list…, Address block… / Greeting line… / More items…, xem trước << / >> / Find a recipient…, Print… / Edit individual letters…; Next / Previous ở chân), mỗi liên kết chạy lệnh Mailings của BlueDoc. **Ô số bản ghi** của Preview Results gõ được (Enter tới bản ghi đó). **Update Labels**: trong tờ nhãn (bảng đầu tiên) mọi nhãn sau nhãn đầu nhận nội dung nhãn đầu kèm trường NEXT (§17.16.5.36; lệnh engine `mergeUpdateLabels`, một bước hoàn tác; Start Mail Merge › Labels bật nút như đối chiếu). **Check for Errors** (Checking and Reporting Errors 358 × 221, mặc định "pausing" như đối chiếu): mô phỏng / trộn và dừng ở lỗi / trộn rồi báo — liệt kê trường trộn không có trong nguồn hoặc "No mail merge errors have been found.". **Finish & Merge ▾** có biểu tượng như đối chiếu: **Merge to New Document** / **Merge to Printer** (333 × 210: All / Current record / From–To) trộn thành tài liệu mới **mở trong cửa sổ mới** (`Engine::merged_docx`, tài liệu chính giữ trường trộn — trước kia Finish thay luôn tài liệu đang mở), Print Documents mở cửa sổ mới ở trang Print (không in); **Send Email Messages** (Merge to E-mail: To = một trường, Subject line, Mail format HTML / Plain text / Attachment, Send records) giao từng thư cho chương trình thư mặc định qua `Request::SendMails` — máy chủ Windows ghi bản nháp `.eml` (MIME, `X-Unsent: 1`) và mở chúng.

**Nút màu chữ (Home)** thành nút tách đôi như đối chiếu: nửa trái tô màu chọn gần nhất, mũi tên mở bảng màu đo theo đối chiếu (404 px: **High-contrast only** bật mặc định — bỏ các màu tương phản dưới 4:1 với nền trang và thêm **Additional Colors** 2 hàng màu đậm lấy mẫu từ đối chiếu; **Automatic** ở trên cùng; Theme Colors 10 + 5 sắc; Standard; Recent; More Colors… mở hộp Colors với đích là màu chữ; **Gradient ▸**: No Gradient, Light / Dark Variations theo bốn hướng → `w14:gradFill` của chữ).

**Độ trễ gõ phím** (bản release sau khi gộp `work/desktop-performance`, tài liệu 300 trang, 98 ký tự cách 60 ms, `BLUEOFFICE_NATIVE_PERF`, chạy xen kẽ ba lần với bản main `out/desktop/bluedoc-native.exe` chép sang scratch): máy đang bận (main chạy `cargo test --release -p bo-engine` cùng lúc) nên số dao động cho cả hai bản. Lần đo đầu cho thấy lượt bố cục của wizard hỏi engine nguồn dữ liệu trộn ở mỗi input — đã sửa (chỉ hỏi khi ngăn wizard mở). Sau sửa: phần của BlueDoc (handle + chuẩn bị + vẽ) p95 4,04 / 4,99 / 5,26 ms, main cùng lúc 3,61 / 3,78 / 5,99 ms; p50 2,99–3,93 ms (main 2,85–3,80); handle p95 1,83–2,51 ms (main 1,80–2,39). Cả hai bản đều quanh ngưỡng 4 ms khi máy bị chia CPU; lần đo đầu (trước sửa, máy bớt bận hơn) p95 3,83–4,09 ms so với main 3,50–3,95 ms. Các việc mới khác nằm ngoài đường gõ khi không bật (tô trường trộn chỉ tính khi Highlight Merge Fields bật; Read Aloud chỉ hỏi giọng đọc mỗi tick khi đang đọc). Cần đo lại khi máy rảnh.

Kiểm thử: bo-ui 790 test (`shell::r16` 16 test: ribbon 1500 px với nhóm thu gọn, bảng nhóm chạy lệnh và mở Delete ▾, xoá chú thích đang hiện / tất cả, Balloons / Specific People, Track Changes Options + Advanced, Thesaurus chèn từ, Finish & Merge ra tài liệu riêng, Read Aloud theo giọng đọc, Check for Errors, New Address List (gõ, sắp xếp, cột, Find) + ô số bản ghi, màu chữ + Gradient, wizard, Send Email; `doc_thes16`, `doc_speech16`, `doc_fontpal16`, `doc_addrgrid16`, `doc_review16`; test Restrict/Envelopes của vòng 3 nay chạy trên luồng 8 MB vì khung debug sâu, test Track Changes của vòng 6 mở nhóm Tracking thu gọn trước), bo-engine lib 433 + `command_names` / `incremental` / `page_design`, bo-edit 257 (`labels16`), bo-layout; clippy pedantic sạch (bo-layout, bo-edit, bo-engine, bo-ui, bo-native-win). Chưa chạy vòng này: `pnpm build:wasm` + `@blueoffice/platform` / `@blueoffice/editor` (worktree chưa có node_modules; type `EditCommand` / `MarkupOptions` chỉ thêm trường tuỳ chọn) và OpenXmlValidator (không có ghi .docx mới ngoài trường NEXT của Update Labels).

Còn lại: **Hide Ink** (nhóm Ink) — mô hình chưa đọc nét mực (InkML qua `w14:contentPart`), chưa có gì để ẩn; **Choose from Outlook Contacts** — không có sổ địa chỉ trên máy chủ native (mờ); New Address List chưa lưu danh sách ra tệp (đối chiếu hỏi tên tệp .mdb) — danh sách là nguồn dữ liệu của tài liệu; Advanced Track Changes Options chưa có Bold / Italic cho chèn / xoá, dòng Formatting (dấu định dạng trong dòng), Moves, Table cell highlighting, Paper orientation in printing (cần bo-layout); Thesaurus chưa có Move (ngăn nổi), chỉ tiếng Anh, thứ tự nghĩa theo WordNet (đối chiếu đặt "rapid" trước); Read Aloud chưa chọn giọng đọc; biểu tượng lớn Spelling & Grammar còn mảnh hơn đối chiếu; nút nhóm thu gọn chưa vẽ biểu tượng trong ô có viền như đối chiếu; việc còn lại của vòng 15 (kéo liên tục trên trường màu Custom, Picture watermark, Save Selection to Watermark Gallery…, Format ▾ Frame… / Numbering… / Shortcut key… / Text Effects…) chưa làm vòng này; đo độ trễ gõ phím và bản `bluedoc-native.next.exe` chờ dựng lại bản release.

Ảnh vòng 106 (đối chiếu trên hoặc trái / BlueDoc dưới hoặc phải): `scratchpad/show/doc-16-01-review-ribbon.png`, `doc-16-02-comment-anchors.png`, `doc-16-03-comments-dropdown.png`, `doc-16-04-track-changes-options.png`, `doc-16-05-thesaurus-pane.png`, `doc-16-06-mailings-highlight-finish.png`, `doc-16-07-finish-menu-merge-new.png`, `doc-16-08-read-aloud.png`, `doc-16-09-new-address-list.png`, `doc-16-10-check-errors.png`, `doc-16-11-font-color.png`.

Vòng 107 (2026-11-23, **Vòng 17** của BlueDoc — thẻ Insert, thẻ View, việc còn lại của vòng 15–16; quy tắc của chủ dự án: mọi chức năng của đối chiếu phải chạy, không để nút mờ giữ chỗ): đối chiếu chạy phiên riêng mở bằng COM trên bản sao trong scratch (`AddToRecentFiles:=False`); tab chọn bằng UI Automation, menu mở bằng ExpandCollapse, nút bấm bằng Invoke, hộp thoại mở bằng `Dialogs(id).Display` và được tiến trình phụ chụp rồi đóng bằng WM_CLOSE (nay tìm hộp thoại theo PID của phiên riêng — một lần hộp Summary Info không được tìm thấy theo tiêu đề nên ở lại mở và làm treo COM của agent bố cục; đã đóng ngay và sửa script); không phím / chuột thật, không in, không đụng tài liệu hay mẫu Normal của chủ dự án. Phía BlueDoc chạy bằng `BLUEOFFICE_ACTIONS`.

**Kiểm kê thẻ Insert** (đối chiếu ở 1500 px: Pages ▾, Tables, Illustrations, **Media**, Links ▾, Comments, Header & Footer, Text chỉ biểu tượng, Symbols ▾; nhóm eSignature là add-in bên thứ ba, không làm). Thêm nhóm **Media › Online Videos**: hộp **Insert a video** (địa chỉ http(s) hoặc mã nhúng `<iframe src>`), Insert chèn khung video 16:9 tự vẽ có nút phát, liên kết tới địa chỉ. Ở ≤ 1240 px logic Pages, Links, Text (chỉ biểu tượng) và Symbols thu gọn ngay như đối chiếu (`forced_steps`); nút nhóm thu gọn vẽ biểu tượng trong ô trắng viền #808080 49 × 47 px đo trên đối chiếu (cả các nhóm thu gọn của Review). Các mục trước để mờ nay chạy: **Links › Bookmark** — hộp **Bookmark** 567 × 451 đo theo đối chiếu (ô tên trên danh sách, Add / Delete / Go To, Sort by Name / Location, Hidden bookmarks, Cancel thành Close sau Go To, mở trên dấu trang ở vùng chọn) với lệnh engine mới `bookmarkAdd` / `bookmarkDelete` / `bookmarkGoTo` (`bo_edit::bookmarks17`, §17.13.6.2 bookmarkStart / §17.13.6.1 bookmarkEnd, một bước hoàn tác; tên: chữ cái đầu, chữ / số / `_`, ≤ 40 ký tự; Add trùng tên thì dời dấu trang như đối chiếu). **Illustrations › Icons** — hộp **Insert Icons** dùng thư viện biểu tượng riêng của BlueOffice (210 hình, tìm theo từ khoá Anh / Việt, lọc theo nhóm, chọn nhiều, Insert chèn mỗi hình là ảnh SVG). **3D Models** — chọn tệp glTF 2.0 (.glb, hoặc .gltf có bộ đệm `data:`), bộ dựng phần mềm riêng của BlueOffice vẽ tam giác tô phẳng có bộ đệm độ sâu (biến đổi nút, màu vật liệu, góc nhìn mặc định xoay 30° nghiêng 20°) rồi chèn là ảnh PNG; **Screenshot ▾** — máy chủ liệt kê cửa sổ của chương trình khác (Available Windows), chọn một cửa sổ thì chụp bằng PrintWindow và chèn ảnh PNG. **Pictures ▾** bỏ "Stock Images..." (đối chiếu chỉ có This Device / Online Pictures); **Online Pictures…** (trước mờ) nhận địa chỉ ảnh trên web (http/https), tải về (HTTPS qua transport ureq của bo-sign, ≤ 16 MB, 30 s) rồi chèn. **Table › Draw Table** (và Eraser của thẻ Table Layout, trước mờ): bút vẽ trên trang — kéo hình chữ nhật ngoài bảng tạo bảng một ô rộng bằng nét kéo, nét dọc trong bảng tách ô thành hai cột, nét ngang thêm hàng, Eraser (hoặc giữ Shift) kéo từ ô này sang ô kia thì gộp ô; mỗi nét một bước hoàn tác, Esc thôi vẽ; **Table › Excel Spreadsheet** chèn sổ làm việc nhúng (`oleInsert` sẵn có của engine, nay đi qua `DocView::run_json`). **Text › Object ▾ › Object…** — hộp **Object** 768 × 464 (Create New: Trang tính BlueSheet; Create from File: File name, Browse…, Link to file → nhúng hoặc liên kết sổ làm việc); **Text from File…** — chọn tệp (.docx/.doc/.odt/.rtf/.txt/.html), nội dung vào vị trí con trỏ giữ định dạng (mở bằng engine riêng, chép cả tài liệu, dán dạng nội bộ).

**Kiểm kê thẻ View** (đối chiếu: Views, Immersive chỉ có Immersive Reader, Page Movement, Show, Zoom, Window, Macros, nhóm cuối Properties): bỏ Focus khỏi nhóm Immersive như đối chiếu, thêm nhóm **Properties** (mở trang Info của màn hình File; tên nhóm của đối chiếu là tên sản phẩm của Microsoft nên dùng "Properties"). **Immersive Reader** (trước để mờ) — thẻ ngữ cảnh "Immersive Reader" như đối chiếu: thước ẩn như đối chiếu, Column Width ▾ (Very Narrow / Narrow / Moderate / Wide = 204 / 306 / 408 pt / cả cửa sổ), Page Color ▾ (None / Sepia / Inverse), Line Focus ▾ (một / ba / năm dòng quanh con trỏ, phần còn lại phủ tối), Text Spacing (bật sẵn như đối chiếu: giãn chữ 4 pt, dòng 2,125 — đo trên ảnh đối chiếu), **Syllables** (dấu chấm giữa các âm tiết của từ tiếng Anh theo quy tắc gạch nối riêng ADR-0011, vẽ đè lên chữ, tài liệu không đổi), Read Aloud, Close Immersive Reader. Engine có chế độ xem mới `ViewMode::Immersive` (bản sao để bố cục như Web Layout: cột giữa cửa sổ, `w:spacing` của run và §17.3.1.33 của đoạn, nền §17.2.1 chỉ trên bản sao) — tài liệu không đổi; lệnh `setViewLayout` có thêm trường tuỳ chọn `immersive` (cả type TS). **Side to Side** (trước để mờ): hai trang một như trang sách, vừa chiều cao cửa sổ; Vertical trở về một cột với mức thu phóng cũ. **Switch Windows ▾**: máy chủ liệt kê các cửa sổ BlueDoc (cửa sổ đang dùng có dấu tích), chọn thì đưa lên trước. **View Side by Side / Reset Window Position**: cửa sổ này bên trái, cửa sổ BlueDoc kế tiếp bên phải; mờ khi chỉ có một cửa sổ như đối chiếu (máy chủ đếm cửa sổ khi chọn thẻ View). **Macros ▾ › View Macros** — hộp **Macros** 684 × 479 đo theo đối chiếu: liệt kê `Sub` công khai không tham số của các module chuẩn trong dự án VBA của tệp ([MS-OVBA], đọc qua `vbaProject` sẵn có), Edit mở mã nguồn module để xem; Run / Step Into / Create / Delete / Organizer… luôn mờ vì BlueOffice không bao giờ chạy hay ghi VBA (CORE-VBA-002).

**Việc còn lại của vòng 15–16**: **Picture watermark** — Printed Watermark › Select Picture… mở hộp chọn ảnh của máy chủ, đường dẫn hiện cạnh nút, Scale (Auto / 500 / 200 / 150 / 100 / 50 %) và Washout chạy (`setWatermark` với ảnh, VML imagedata §19.1.2.11); **Save Selection to Watermark Gallery…** bật khi có vùng chọn: chữ được chọn thành mẫu trong nhóm **General** ở đầu thư viện Watermark, lưu ở tệp riêng `%APPDATA%\BlueOffice\bluedoc-watermarks.json`; **Colors › Custom**: kéo liên tục trên trường màu và thanh độ sáng (trước chỉ nhận cú bấm); **Thesaurus › Move**: ngăn nổi trên tài liệu, theo chuột tới khi bấm, tài liệu lấy lại bề rộng; **Read Aloud › Settings**: sau các tốc độ là danh sách giọng đọc của hệ điều hành (SAPI `SpObjectTokenCategory`, giọng đang dùng có dấu tích, chọn thì đổi giọng); nút nhóm thu gọn có ô viền như trên; New / Modify Style › Format ▾ › **Numbering…** (trước mờ) mở hộp Numbering and Bullets (None, 1. / 1) / I. / A. / a) / a. / i., bốn kiểu dấu đầu dòng): OK tạo định nghĩa danh sách mới (`defineList` không áp vào văn bản, §17.9.1) và kiểu trỏ tới nó (§17.3.1.19 numPr), None bỏ đánh số; **Shortcut key…** (trước mờ) mở **Customize Keyboard**: tên kiểu, phím hiện có, ô nhận tổ hợp Ctrl / Alt (+ Shift) kế tiếp, Assign / Remove; phím lưu theo người dùng ở `%APPDATA%\BlueOffice\bluedoc-keys.json` và nhấn trong tài liệu thì áp kiểu đó; **Text Effects…** (trước mờ) mở Format Text Effects (Text Outline, Shadow, Glow, Reflection như Home › Text Effects) — trường mới `StyleSpec.advanced` (`CharAdvancedPatch`, w14 [MS-DOCX] 2.6) vào run properties của kiểu; **Frame…** (trước mờ) mở hộp **Frame** (Text wrapping None / Around, Width Auto / Exactly, Height Auto / At least / Exactly, Horizontal Position / Relative to (Column / Margin / Page) / Distance from text, Vertical Position / Relative to (Paragraph / Margin / Page), Move with text, Lock anchor, Remove Frame) → `w:framePr` §17.3.1.11 của kiểu (`StyleSpec.frame_xml`). Như vậy cả chín mục của Format ▾ đều chạy.

**Độ trễ gõ phím** (bản release của vòng này, máy rảnh — không có bản release nào khác đang dựng; tài liệu 300 trang, 98 ký tự cách 60 ms, `BLUEOFFICE_NATIVE_PERF`, chạy xen kẽ ba lần với bản main `out/desktop/bluedoc-native.exe` chép sang scratch): phần của BlueDoc (handle + chuẩn bị + vẽ) p95 3,39 / 3,41 / 3,32 ms (main cùng lúc 3,29 / 3,02 / 3,51 ms), p50 2,39–2,54 ms (main 2,38–2,64); handle p95 1,47–1,56 ms (main 1,26–1,62) — dưới ngưỡng 4 ms. Các việc mới nằm ngoài đường gõ khi không bật (dấu âm tiết chỉ tính khi Syllables bật, mỗi phiên bản tài liệu một lần; Line Focus và nét Draw Table chỉ vẽ khi bật; phím tắt kiểu chỉ tra khi có phím được gán).

Kiểm thử: bo-ui 796 test (`shell::r17` 17 test: Bookmark thêm / đi tới / xoá, Excel Spreadsheet + hộp Object, Text from File, Online Videos, Macros, Switch Windows, watermark ảnh, lưu vùng chọn vào thư viện watermark, kéo trên trường màu Custom, Immersive Reader cột / màu / giãn chữ / Syllables / đóng, Format ▾ Numbering / Shortcut key (gán rồi nhấn phím áp kiểu) / Text Effects / Frame, Draw Table vẽ bảng rồi tách ô; `doc_forms17` 2 test, `doc_model3d17` 1 test (glTF và .glb dựng ra PNG, tệp hỏng không làm gì); test ribbon và nút ngữ cảnh cũ bao cả thẻ Immersive Reader), bo-edit 258 (`bookmarks17`), bo-engine lib 434 (`doc_bookmarks17`: ghi .docx rồi mở lại), bo-native-win; clippy pedantic sạch (bo-edit, bo-engine, bo-layout, bo-ui, bo-native-win); OpenXmlValidator 0 lỗi trên tài liệu lưu có dấu trang và kiểu có khung + hiệu ứng chữ. Chưa chạy vòng này: `pnpm build:wasm` + `@blueoffice/platform` / `@blueoffice/editor` (worktree chưa có node_modules; type TS chỉ thêm trường tuỳ chọn `immersive` của `setViewLayout`).

Còn lại: **New Window** (mờ; việc đầu tiên của vòng 18 theo chủ dự án) — mỗi cửa sổ BlueDoc là một tiến trình và `DocView` giữ `Engine` của nó; cửa sổ thứ hai của cùng tài liệu (":1" / ":2", sửa hiện ở cả hai) cần máy chủ nhiều cửa sổ dùng chung một Engine; **Synchronous Scrolling** (mờ) — cuộn đồng bộ giữa hai tiến trình chưa có kênh; 3D Models chỉ là ảnh dựng sẵn (chưa ghi phần am3d để xoay lại sau, chưa có tay xoay, Stock 3D Models, bộ đệm .bin bên ngoài); **Ink Equation** (mờ) — cần nhận dạng chữ viết tay; Draw Table chưa có con trỏ bút chì, chiều cao bảng mới chưa theo nét kéo; Online Pictures chưa có tìm kiếm ảnh (đối chiếu tìm qua dịch vụ trực tuyến), chỉ nhận địa chỉ và tải đồng bộ (giao diện chờ tới khi tải xong); **Screenshot › Screen Clipping** chưa làm — giao diện tự vẽ chưa có lệnh vẽ ảnh bất kỳ (Painter chỉ vẽ trang) nên chưa hiện được ảnh chụp đứng yên để kéo vùng, cần cửa sổ phủ màn hình của máy chủ (danh sách Available Windows hiện tên, đối chiếu hiện hình thu nhỏ — cùng lý do); Object › Display as icon chưa có; Macros › Record Macro / Pause Recording vẫn mờ (BlueOffice không ghi VBA); trong New / Modify Style, khung của kiểu (Frame…) được ghi vào tệp nhưng bố cục chưa vẽ khung văn bản chung (mô hình chỉ dựng khung drop cap — việc của bo-layout); Text Effects… của kiểu chỉ có bốn hiệu ứng có sẵn, chưa có ngăn Format Text Effects đầy đủ (tô / viền chữ, chọn màu, độ mờ); phím tắt của kiểu chưa ghi vào tài liệu / mẫu (đối chiếu lưu ở mẫu) — làm đầu vòng sau; biểu tượng Spelling & Grammar còn mảnh hơn đối chiếu; Thesaurus vẫn chỉ tiếng Anh; Advanced Track Changes Options chưa thêm các giá trị mới của `setMarkup` (Bold / Italic cho chèn / xoá, Moves, Formatting…) — chờ nhánh bố cục vòng 8 được gộp; ngoài phạm vi vòng này nhưng còn mờ trong các thẻ ngữ cảnh (`doc_tabs7::GREYED`): Picture Format › Artistic Effects / Quick Styles / Picture Border / Effects / Layout, Shape Format › Edit Shape / WordArt / Shape Styles / Fill / Outline / Effects — kiểm kê ở vòng sau.

Ảnh vòng 107 (đối chiếu trên hoặc trái / BlueDoc dưới hoặc phải): `scratchpad/show/doc-17-01-insert-ribbon.png`, `doc-17-02-view-ribbon.png`, `doc-17-03-bookmark.png`, `doc-17-04-macros.png`, `doc-17-05-object.png`, `doc-17-06-immersive-reader.png`; chỉ BlueDoc (đối chiếu không có bản tương ứng ngoại tuyến hoặc không mở được trên bản sao): `doc-17-07-insert-icons-ours.png`, `doc-17-08-style-frame-ours.png`, `doc-17-09-customize-keyboard-ours.png`, `doc-17-10-immersive-syllables-ours.png`.

Vòng 108 (2026-11-23, **Vòng 18** của BlueDoc — máy chủ nhiều cửa sổ, co giãn dải lệnh theo đối chiếu, Screenshot, việc còn lại của vòng 17, thẻ Shape Format): đối chiếu chạy phiên riêng mở bằng COM trên bản sao trong scratch (`AddToRecentFiles:=False`), cửa sổ mới bằng `Window.NewWindow`, nút bấm bằng UI Automation (Toggle / Invoke / ExpandCollapse), cỡ cửa sổ bằng SetWindowPos trên chính phiên riêng; không phím / chuột thật, không in, không chạy Screen Clipping của đối chiếu (đóng băng màn hình của chủ dự án), không đụng tài liệu hay mẫu Normal của chủ dự án. Phía BlueDoc chạy bằng `BLUEOFFICE_ACTIONS` và thông điệp gửi tới cửa sổ của chính BlueDoc.

**Máy chủ nhiều cửa sổ (việc chính).** `win32.rs` nay giữ nhiều cửa sổ cùng lớp trong một tiến trình (bổ sung: thủ tục cửa sổ ghi nhớ cửa sổ của thông điệp đang xử lý — `current_window()`; WM_DESTROY chỉ kết thúc vòng thông điệp khi cửa sổ cuối đóng; `Handler::destroyed` / `Handler::sync_scroll` mặc định không làm gì nên BlueSheet / BlueSlide / BlueReader / BlueEditor không đổi; module con mới `win32_multi18.rs`). `doc_host18.rs` là `Handler` bao các `Shell` của **một** tài liệu: một `Engine` duy nhất chuyển sang cửa sổ đang dùng (`DocView::swap_engine`, cửa sổ kia giữ engine rỗng), mỗi `DocView` giữ vùng chọn, cuộn, thu phóng và ảnh trang riêng; khi engine quay lại, vùng chọn của cửa sổ được đặt lại (`SetSelection`, kẹp vào tài liệu nếu cửa sổ kia đã sửa) và chỉ khi tài liệu đã đổi mới chạy `State` + so display list từng trang (vẽ lại đúng dải đã đổi). Cửa sổ không dùng bắt kịp sau khi ngừng gõ 300 ms (con trỏ không nhấp nháy ở cửa sổ không dùng), nên gõ ở một cửa sổ không bị cửa sổ kia làm chậm. **View › New Window** (trước mờ) mở cửa sổ thứ hai lệch 32 px như đối chiếu; tiêu đề "name:1" / "name:2" (thanh tiêu đề tự vẽ và tiêu đề hệ thống), sửa ở cửa sổ này hiện ở cửa sổ kia, đóng một cửa sổ không hỏi lưu và giữ cửa sổ còn lại (tiêu đề trở về "name"). **View Side by Side** (nút bật / tắt như đối chiếu) đặt cửa sổ này bên trái, cửa sổ kia bên phải, bật **Synchronous Scrolling** (trước mờ): cuộn một cửa sổ thì cửa sổ kia cuộn cùng khoảng (thông điệp đăng ký `BlueOfficeDocSyncScroll`, nên cũng chạy với cửa sổ BlueDoc của tiến trình khác); Synchronous Scrolling / Reset Window Position chỉ sáng khi Side by Side đang bật như đối chiếu. Cửa sổ bị đổi cỡ trong lúc máy chủ đang bận (Side by Side, Arrange All) được cập nhật cỡ ngay sau lệnh (trước đây WM_SIZE lúc đó bị bỏ qua). **Insert › Screenshot**: thư viện **Available Windows** đo theo đối chiếu (653 × 246 ở 125 %, dải tiêu đề #EBEBEB cao 35 px, ô vuông 157 px bốn ô một hàng, ô đang trỏ nền #E1DFDD viền đen 2 px, dòng Screen Clipping với biểu tượng riêng, góc kéo cỡ), hình thu nhỏ là ảnh PrintWindow thu nhỏ của từng cửa sổ (bỏ cửa sổ hệ thống vẽ đen — bị che / ở màn hình ảo khác); `Painter` có lệnh mới `image(id, rect)` (mặc định không vẽ), bo-gpu-win có `Device::create_image` (RGBA → bitmap GPU). **Screen Clipping**: máy chủ thu nhỏ các cửa sổ BlueDoc, chụp cả màn hình ảo (mọi màn hình), phủ một cửa sổ trên cùng hiện ảnh đứng yên rửa trắng 60 %, kéo chuột vẽ vùng hiện đúng màu (vẽ qua bộ đệm, không nháy), thả chuột thì vùng đó chèn vào vị trí con trỏ thành ảnh PNG, Esc hoặc chuột phải huỷ; các cửa sổ trở lại như cũ.

**Co giãn dải lệnh theo đối chiếu (yêu cầu của main).** Đo đối chiếu bằng UI Automation ở 1500 → 600 px (bước 50 px) cho cả tám thẻ (`scale.tsv`): mỗi nhóm thu từng bậc (nhãn → biểu tượng, nút lớn → hàng nhỏ) rồi thành **một nút thả xuống**; bấm nút mở bảng nhóm đầy đủ (`GroupPopup` của vòng 16). Thứ tự đo được: Home — Editing, Styles, Paragraph, Font, Clipboard; Insert — Pages, Links, Text, Symbols, Illustrations (biểu tượng), Text, Header & Footer, Illustrations; Design — Document Formatting bớt bộ kiểu rồi thành nút Style Set, Page Background thành hàng nhãn, Document Formatting thành nút; Layout — Arrange, Page Setup, Arrange, Arrange, Paragraph, Page Setup; References — Captions / Footnotes / TOC thành biểu tượng, rồi Authorities, Index, Captions, Citations, Footnotes, TOC thành nút; Mailings — Write & Insert Fields (biểu tượng), Start Mail Merge (hàng), Create, Preview Results, Write & Insert Fields, Start Mail Merge; Review — Comments, Tracking, Protect, Markup, Proofing; View — Zoom, Window, Show, Zoom, Window, Views, Views, Page Movement (`doc_scale18.rs`). Nhóm đã thu không còn tên nhóm bên dưới (nút mang tên, như đối chiếu); thư viện Styles không bao giờ còn "mảnh" chỉ có ▾ — hết ô nguyên thì thành nút Styles; **nhãn thẻ co lại** (cắt cùng một bề rộng, lề 5 px) để mọi thẻ luôn hiện như đối chiếu ở 800 px, dải thẻ không còn mũi tên < >. Các phần cửa sổ tự vẽ đè lên dải lệnh (ô số, dấu tích View › Show, hộp Markup, ô bản ghi, mũi tên Font Color) chỉ vẽ khi lệnh của chúng đang hiện (`Ribbon::shown_rect`), không vẽ đè lên nút nhóm. Đối chiếu vẫn cuộn Insert và Review ở 800 px sau khi mọi nhóm đã là nút (nó có thêm nhóm add-in); BlueDoc cũng chỉ cuộn khi đó (test).

**Việc còn lại của vòng 17**: **Advanced Track Changes Options** — Insertions thêm Bold / Italic, Deletions thêm Bold / Italic / ^ / # (các dấu bố cục vẽ từ vòng 8), nhóm **Moves** (Track moves, Moved from / Moved to + màu) và **Formatting** (dấu + màu) ghi `setMarkup` (trackMoves, moveFromMark, moveToMark, moveFromColor, moveToColor, fmtMark, fmtColor); hộp cao 732 px (đối chiếu chưa chụp lại được bản có hai nhóm này, kích thước theo lưới của các nhóm sẵn có). **Draw Table**: con trỏ bút chì (IDC_PEN) trên trang khi Draw Table / Eraser bật; hình chữ nhật vẽ ngoài bảng tạo bảng cao bằng nét kéo (§17.4.81 trHeight). **Online Pictures**: tải trên luồng riêng, bảng tiến trình (thanh chạy, địa chỉ) có Cancel / Esc, báo lỗi khi tải hỏng; gõ phím chờ trong lúc tải. **Spelling & Grammar**: biểu tượng riêng đậm hơn (chữ A đặc + dấu tích xanh).

**Thẻ ngữ cảnh Shape Format** (`doc_tabs7::GREYED` còn 10 mục): **Shape Fill ▾** (No Fill + 10 màu chuẩn), **Shape Outline ▾** (No Outline, màu, độ dày ¼–6 pt, nét Solid / Round Dot / Square Dot / Dash / Dash Dot / Long Dash), **Shape Styles** (ba mẫu tô + viền), **Edit Shape ▾ › Change Shape** (8 hình) chạy trên mô hình qua lệnh engine mới `pictureShapeFill` / `pictureShapeOutline` / `pictureShapePreset` (§20.1.8.54 solidFill, §20.1.8.44 noFill, §20.1.2.2.24 ln, §20.1.10.48 prstDash, §20.1.9.18 prstGeom; bo-edit `Session::tools_shape` / `update_shape`, một bước hoàn tác), lưu .docx rồi mở lại giữ nguyên (test engine).

**Độ trễ gõ phím**: chưa đo vòng này — bản release cuối bị dừng vì máy thiếu bộ nhớ (Claude Code dừng tiến trình nền), nên chưa so được với `out/desktop/bluedoc-native.exe`; đường gõ chỉ thêm một phép so sánh chỉ số cửa sổ khi chỉ có một cửa sổ (engine không đổi chỗ), không thêm GetClientRect sau phím gõ. Cần đo lại khi dựng bản release.

Kiểm thử: bo-ui (toàn bộ 806 test xanh trước khi thêm các test cuối; sau đó các test mới chạy riêng đều xanh: `doc_view::multi18` hai cửa sổ chung engine, `shell::r18` New Window / Side by Side / thư viện Screenshot / mọi thẻ không cuộn ở 1500–600 px trừ khi mọi nhóm đã thu / nhóm thu mở bảng / Online Pictures tải nền và huỷ / Shape Format, `doc_scale18` mọi nút nhóm, Advanced Track Changes Options mở rộng, Draw Table chiều cao + con trỏ bút), bo-engine `doc_picture::shape_format18_tests` (lưu .docx rồi mở lại), bo-native-win (`win32_multi18` vùng cắt, `doc_host18` thu nhỏ hình); clippy pedantic sạch (bo-edit, bo-engine, bo-ui, bo-gpu-win, bo-native-win). Chưa chạy vòng này: `pnpm build:wasm` + `@blueoffice/platform` / `@blueoffice/editor` (lệnh engine mới chỉ là biến thể thêm của `PictureCommand`), OpenXmlValidator trên hình có viền nét.

Còn lại: Picture Format › Artistic Effects / Quick Styles / Picture Border / Effects / Picture Layout và Shape Format › WordArt Styles / Shape Effects vẫn mờ — cần trường mô hình mới cho ảnh (`a:ln`, `a:effectLst` của `pic:spPr`, hiệu ứng nghệ thuật [MS-ODRAWXML] a14:imgEffect) và cách vẽ trong bo-layout / bo-render (việc của engine, vòng sau); Shape Fill / Outline chưa có More Colors…, Gradient, Texture, Picture (chỉ màu chuẩn); Format Text Effects pane đầy đủ (tô / viền chữ, chọn màu, độ mờ) chưa làm; phím tắt của kiểu vẫn chỉ lưu theo người dùng (`%APPDATA%\BlueOffice\bluedoc-keys.json`), chưa ghi vào tài liệu (customizations.xml / wne:keymaps của [MS-DOCX]); khung (framePr) của kiểu chưa được bố cục vẽ thành khung văn bản (việc của bo-layout); Object › Display as icon chưa có; Online Pictures chưa tìm kiếm (đối chiếu dùng dịch vụ trực tuyến); hai cửa sổ của cùng tài liệu dùng chung chế độ xem (Print / Web / Draft) và lịch sử hoàn tác (đối chiếu: chế độ xem riêng mỗi cửa sổ); Synchronous Scrolling giữa hai tiến trình chỉ một chiều (từ cửa sổ bật Side by Side); thứ tự co giãn đo khi đối chiếu có nhóm add-in (eSignature, Claude, Foxit PDF) nên bề rộng chuyển bậc lệch đối chiếu vài chục px; thẻ ngữ cảnh (Table Design / Layout, Picture / Shape Format, Header & Footer) vẫn cuộn khi hẹp, chưa đo thứ tự co giãn.

Ảnh vòng 108 (đối chiếu trái hoặc trên / BlueDoc phải hoặc dưới): `scratchpad/show/doc-18-01-new-window.png`, `doc-18-02-side-by-side-sync.png`, `doc-18-03-ribbon-scaling-home.png` … `doc-18-10-ribbon-scaling-view.png`, sau sửa `doc-18-12-ribbon-scaling-home.png` … `doc-18-19-ribbon-scaling-view.png`; chỉ BlueDoc: `doc-18-11-screen-clipping-ours.png` (màn hình làm mờ vì là màn hình của chủ dự án).

Vòng 109 (2026-11-23, **Vòng 19** của BlueDoc — kiểm tra gõ phím của vòng 18 và sửa, Picture Format › Picture Styles, co giãn thẻ ngữ cảnh): đối chiếu chạy phiên riêng mở bằng COM trên bản sao trong scratch (`Documents.Open(…, ReadOnly, AddToRecentFiles:=False)`, không lưu), chụp bằng PrintWindow, đo dải lệnh bằng UI Automation và SetWindowPos trên chính phiên riêng; không phím / chuột thật, không in, không xuất (đối chiếu treo khi SaveAs / xuất PDF từ 14:00), không đụng tài liệu, mẫu Normal hay danh sách gần đây của chủ dự án. Tệp thử tự sinh (python-docx + XML `pic:spPr` chèn tay).

**Kiểm tra gõ phím (việc 0).** `out/desktop/bluedoc-native.exe` (vòng 18) so với `bluedoc-native.old.exe` (vòng 17), big300.docx, 3 lần xen kẽ, 98 ký tự WM_CHAR cách 60 ms, máy rảnh: vòng 17 phần việc của BlueDoc (handle + prepare + paint) p50 2,41–2,52 / p95 3,03–3,16 ms; vòng 18 p50 5,50–5,78 / p95 7,61–7,77 ms (vượt ngưỡng 4 ms), total_ms p95 22,9–23,8 ms (lỡ nhịp vsync). handle_ms không đổi (~1,1 ms); paint_ms tăng từ ~0,7 lên 3,5–5,7 ms. Nguyên nhân: `Ribbon::rect_of` (gọi khi vẽ cho mọi ô dải lệnh mà cửa sổ vẽ đè: ô số, dấu tích, hộp Markup…) với lệnh không có trên thẻ đang mở thì hỏi `doc_scale18::group_of`, hàm này dựng lại cả tám thẻ (`ribbon::doc_group`) cho từng nút nhóm ở **mỗi** lần hỏi. Sửa: bảng lệnh → nút nhóm dựng một lần (`OnceLock`), cùng kết quả như cách dò cũ (test `holder_lookup_is_built_once`); commit riêng `f05f2f3c` để main cherry-pick. Đã xem các đường mỗi khung hình khác của vòng 18: `multi18::dispatch` (hai thao tác Cell), `Host::input/paint/frame` (một phép so chỉ số, không đổi engine khi chỉ một cửa sổ), `sync_after` (chỉ khi Side by Side), `r18_layout/on_ids/paint` (rỗng khi không mở bảng), co nhãn thẻ (chỉ khi bố cục) — không còn việc nào khác mỗi phím. Sau sửa (bản main 075f7f3a, đo lại 3 lần xen kẽ với bản vòng 17): vòng 17 p50 2,46–2,80 / p95 2,97–3,82 ms; vòng 18 đã sửa p50 2,44–2,70 / p95 2,94–3,19 ms (dưới 4 ms, ngang vòng 17); total_ms p95 7,8–10,2 ms.

**Picture Format › Picture Styles (việc 1, trước mờ).** Mô hình mới `bo_model::picture_style` (thêm vào `PictureFormat`, dùng chung cho mọi app): **Picture Border** (§20.1.2.2.24 `ln`: màu, độ dày, nét §20.1.10.48), **Picture Effects** (§20.1.8.26 `effectLst`: §20.1.8.49 outerShdw / §20.1.8.40 innerShdw, §20.1.8.32 glow, §20.1.8.50 reflection, §20.1.8.53 softEdge; §20.1.5.9 `scene3d` camera = 3-D Rotation; §20.1.5.12 `sp3d/bevelT` = Bevel), **Artistic Effects** ([MS-ODRAWXML] 2.3.1, 22 hiệu ứng `a14:artistic*`). Đọc / ghi .docx (`bo-docx/picstyle.rs`): ghi đè đúng phần tử có giá trị đổi, theo thứ tự CT_ShapeProperties, phần không mô hình hoá giữ nguyên; ảnh mới viết `ln/effectLst/scene3d/sp3d` sau `prstGeom`. Vẽ: không thêm lệnh display list — `bo-layout/picstyle.rs` sinh các mục ảnh **phụ** (bóng, phát sáng, phản chiếu) với *id dẫn xuất* (token `shadow=`, `glow=`, `refl=`, kèm `crop=`), ảnh chính mang token tại chỗ (`art=`, `ish=`, `bevel=`, `soft=`, `cam=`), viền là bốn nét `Rule` (xoay theo ảnh, góc vuông); `bo-raster/picstyle.rs` làm các phép điểm ảnh (làm mờ hộp ba lượt ≈ Gauss, lọc max cho phát sáng, Sobel cho bút chì / phấn / viền sáng, posterize, hạt lặp lại được, phép chiếu phối cảnh cho 3-D, chiếu sáng theo gradient alpha cho vát cạnh) — mọi backend đã giải id dẫn xuất (Direct2D, canvas web, PNG, PDF) đều vẽ được mà không đổi gì (**bo-render không đổi**, BlueSlide không bị ảnh hưởng). Bấm vào ảnh có kiểu vẫn chọn đúng ảnh (`picture_style::strip_style`), bấm vào bóng / phản chiếu không chọn (như đối chiếu). Lệnh engine mới (`bo_engine::doc_picstyle`, qua `command_json`): `pictureBorder`, `pictureEffect` (kind shadow / reflection / glow / softEdge / bevel / rotation / preset, `none` để bỏ), `pictureArtistic`, `pictureQuickStyle`; mỗi lệnh một bước hoàn tác. Giao diện (`doc_r19.rs`): Picture Border ▾ (No Outline, 12 màu, 9 độ dày, 6 nét, có dấu chọn theo ảnh), Picture Effects ▾ (Preset / Shadow / Reflection / Glow / Soft Edges / Bevel / 3-D Rotation, mỗi mục mở menu thứ hai ở cùng nút; 18 bóng ngoài/trong, 9 phản chiếu, 4 cỡ × 6 màu phát sáng, 6 bán kính mềm cạnh, 12 kiểu vát, 22 góc xoay 3-D, 12 kiểu đặt sẵn), Artistic Effects ▾ (None + 22), Quick Styles (16 khung riêng của BlueOffice: viền trắng + bóng, mềm cạnh hình bầu dục, phản chiếu bo góc, phối cảnh…). Số liệu kiểu đặt sẵn là lựa chọn riêng; tên hiển thị là mô tả riêng, không chép chuỗi của đối chiếu.

**Co giãn thẻ ngữ cảnh (việc 2).** Đo đối chiếu (UI Automation 1500 → 600 px, bước 50 px, `ctx.tsv`): Picture Format — Arrange thành nút ở 1350, Size 1000, Adjust 900 (Picture Styles, Accessibility không thu); Table Design — thư viện kiểu bảng bớt ô (12 → 10 → 8), Borders 1150, Table Style Options 900, Table Styles 650; Shape Format — Size (đã là nút ở 1500 vì đối chiếu có thêm nhóm Text), Arrange 1400, Text 1100, WordArt Styles 1000, Insert Shapes 950, Shape Styles 900; Equation — thư viện Symbols bớt cột, Conversions thành biểu tượng 1350, Structures 1300 → nút 1250, Tools + Conversions 750; Header & Footer — Navigation thành biểu tượng 1400, Options 1300, Position 1100, Navigation 1000, Insert 950. BlueDoc (`doc_scale19.rs`, nối vào máy co giãn của vòng 18): cùng thứ tự thành nút thả xuống, bấm mở bảng nhóm đầy đủ; `ribbon::doc_group` biết thêm các thẻ ngữ cảnh.

**Sửa sau khi main xem ảnh.** (1) Khoảng cách dòng: tệp thử không có `wp:effectExtent` nên hai bên xếp dòng như nhau (ảnh 1 → 2 cách 191 px ở đối chiếu, 192 px ở BlueDoc); độ lệch 30 px là do cắt ảnh — ảnh mới căn theo mép trang. Dù vậy BlueDoc nay mô hình hoá **§20.4.2.6 effectExtent** (`PictureFormat.effect_extent`: đọc từ `wp:inline` / `wp:anchor`, ghi thay cho số 0 cố định, tính lại từ bóng / phát sáng / phản chiếu khi đổi hiệu ứng) và dòng chứa ảnh nội dòng chừa chỗ cho nó như đối chiếu (bo-layout: bề rộng / chiều cao đối tượng + vẽ ảnh lùi vào; chỉ khi có effectExtent). (2) **Soft Edges** của ảnh chữ nhật: mỗi cạnh mờ dần theo bán kính, góc là tích hai cạnh (gần vuông như đối chiếu). (3) **Bevel**: dùng `bevelT@w` cho cả hai chiều, dải hẹp và cứng (dạng cung tròn), sáng ở cạnh trên, tối ở cạnh dưới / phải, hơi tối cạnh trái (đèn `lightRig dir="t"`). (4) **Artistic Effects** ghi như đối chiếu: engine giữ một bản vẽ sẵn hiệu ứng (`PicArtistic.rendered`, thêm cùng bước hoàn tác), bộ ghi đặt bản đó làm `a:blip` và ảnh gốc vào `a14:imgLayer@r:embed`; bộ đọc nhận lại ảnh gốc làm ảnh, bản vẽ sẵn giữ riêng — tệp BlueDoc lưu mở trong đối chiếu thấy hiệu ứng (đối chiếu không tự vẽ hiệu ứng từ thẻ `a14` trần, ảnh `doc-19-03`).

**Chế độ xem riêng mỗi cửa sổ (View › New Window).** Mỗi cửa sổ giữ Print Layout / Web Layout / Draft của mình: khi engine dùng chung chuyển sang cửa sổ nào, cửa sổ đó đặt lại chế độ xem của nó (`DocWindow::restore_view_mode`, `doc_host18::acquire`); cửa sổ mới mở theo chế độ của cửa sổ gốc; lịch sử hoàn tác vẫn chung như đối chiếu.

**File (backstage, việc 3) — kiểm kê.** Thanh trái của đối chiếu (UI Automation, bản sao, không ghi danh sách gần đây vào báo cáo): Home, New, Open, Info, Save, Save As, History, Print, Share, Export, Close, Account, Options (bản đối chiếu cài trên máy không có Transform). BlueDoc có đủ trừ **Account**; hộp Options có đủ 11 mục nhưng **Customize Ribbon**, **Add-ins** và **Trust Center** vẫn chỉ ghi "chưa có" — chưa làm vòng này.

Kiểm thử: bo-model (`picture_style`), bo-raster (`picstyle` 6), bo-docx (`picstyle` + `picture`), bo-engine (`doc_picstyle` 2 + `shape_format18`), bo-layout toàn bộ (insta không đổi), bo-ui (`r19` 3, `doc_scale18` 2, `doc_scale19` 1, `r18`); clippy pedantic `-D warnings` sạch cho bo-model, bo-raster, bo-docx, bo-layout, bo-edit, bo-engine, bo-ui, bo-native-win. Bộ 96 tệp (công cụ l8, SCORER=3) so với r8e: giống hệt (96/96 trang, ngắt dòng 98,3 %, dòng khớp 99,6 %, điểm ảnh 0,0148), không tệp nào kém đi. Chưa chạy: `pnpm build:wasm` + test `@blueoffice/platform` / `@blueoffice/editor` (lệnh mới chỉ đi qua `command_json`, kiểu TS chưa thêm), OpenXmlValidator trên tệp có hiệu ứng.

Còn lại: Picture Format › Picture Layout (chuyển ảnh thành SmartArt) vẫn mờ; Shape Format › WordArt Styles, Text Fill / Outline / Effects, Shape Effects chưa làm (hình vẽ vector cần hiệu ứng riêng trong `drawing.rs`); ngăn Format Picture / Format Shape / Format Text Effects; Shape Fill / Outline › More Colors…, Gradient, Texture, Picture; phím tắt kiểu lưu vào tài liệu / mẫu (customizations.xml); Object › Display as icon; khung (framePr) của kiểu vẽ trên trang; Quick Styles / Picture Effects đang là menu chữ (đối chiếu là thư viện hình thu nhỏ); viền ảnh khi ảnh cắt theo hình (bầu dục…) vẫn là khung chữ nhật; Table Layout chưa đo được thứ tự co giãn (UI Automation chọn nhầm thẻ Layout chính); thẻ Shape Format dùng chung nút nhóm Size / Arrange với Picture Format; backstage Account và ba trang Options còn trống; bản vẽ sẵn của hiệu ứng nghệ thuật không tự làm lại khi đổi ảnh (Change Picture).

Ảnh vòng 109 (đối chiếu trái / BlueDoc phải): `scratchpad/show/doc-19-01-picture-border-shadow-reflection-glow.png`, `doc-19-02-picture-soft-edges-bevel.png`, `doc-19-03-picture-3d-artistic.png`, sau sửa `doc-19-04-picture-styles-page-aligned.png`, `doc-19-05-soft-edges-bevel-after.png`, cửa sổ BlueDoc thật (bản release vòng 19) cạnh đối chiếu `doc-19-06-native-window-picture-styles.png`. Gõ phím bản release vòng 19 so với vòng 18 đã sửa (3 lần xen kẽ, big300.docx): phần việc BlueDoc p50 2,52–3,19 / p95 3,26–3,99 ms (vòng 18 đã sửa p50 2,50–2,78 / p95 3,38–3,73 ms; máy có tải nền nên dao động), dưới 4 ms. Bản release: `E:/bo-targets/doc8/release/bluedoc-native.exe`.

Vòng 110 (2026-11-24, **Vòng 20** của BlueDoc — kiểm tra gõ phím của vòng 19, Shape Format, các trang File còn thiếu): đối chiếu chạy phiên riêng mở bằng COM trên bản sao trong scratch (`Documents.Open(…, ReadOnly, AddToRecentFiles:=False)`, không lưu), chụp bằng PrintWindow, chọn thẻ bằng UI Automation; không phím / chuột thật, không in, không đụng tài liệu, mẫu Normal hay danh sách gần đây của chủ dự án. Tệp thử tự sinh (`mkshapes.py`: 8 hình `wps:wsp` — gradFill tuyến tính và tròn, outerShdw, glow, reflection, sp3d bevelT, softEdge với nền mờ 50 %, chữ có w14:glow + w14:textOutline; bản 2 có styles.xml như đối chiếu viết: Calibri 11, cách sau 8 pt).

**Kiểm tra gõ phím (việc 0).** Bản release vòng 19 của main so với vòng 17, big300.docx, 3 lần xen kẽ, 98 ký tự WM_CHAR cách 60 ms, máy rảnh (đợi main build xong): vòng 19 phần việc BlueDoc (handle + prepare + paint) p50 2,60 / 2,75 / 2,92 ms, p95 3,50 / 3,42 / 3,93 ms; vòng 17 p50 2,83 / 2,71 / 2,91, p95 3,83 / 3,44 / 3,46 ms; total_ms p95 7,9–8,2 ms cả hai; dưới 4 ms, không cần sửa (lần r19-1 có một khung 29,6 ms đơn lẻ lúc đầu, không lặp lại).

**Shape Format (việc 1).** Mô hình mới `bo_model::shape_style` (trường `Shape.style`): tô **chuyển màu** (§20.1.8.33 gradFill, điểm dừng có độ mờ, §20.1.8.41 lin hoặc §20.1.8.46 path circle / rect / shape với fillToRect), tô **ảnh / vân liệu** (§20.1.8.14 blipFill, §20.1.8.56 stretch / §20.1.8.58 tile, §20.1.8.4 alphaModFix), **độ trong suốt** nền và viền (§20.1.2.3.1 alpha, đọc đúng giá trị trong XML), **Shape Effects** dùng lại mô hình Picture Effects của vòng 19. Đọc / ghi .docx (`bo-docx/shapestyle.rs`; hình có blipFill nay đọc là hình chứ không phải ảnh). Vẽ: `bo-layout/shapestyle.rs` biến kiểu thành các đường có `PathStyle` — bóng và phát sáng là bóng mờ của đường viền, phản chiếu là hình **và chữ** lật bên dưới (đường nét glyph) với sơn mờ dần, mềm cạnh là các bản cắt theo viền co dần như BlueSlide (nền trong suốt cộng dồn đúng tới độ mờ của nền), vát cạnh là dải sáng hẹp trong mép trên / trái và dải tối trong mép dưới / phải (đèn từ trên trái), bóng trong là lớp phủ chuyển màu, xoay 3-D chiếu đường viền theo camera. `bo-render` vẽ `PathStyle` bằng các lệnh display list sẵn có (Path với Paint Linear / Radial, BlurPath, PushClipPath, PushOpacity, Image) — **không thêm lệnh mới**, mọi backend vẽ được; hình không có kiểu không đổi (BlueSlide không bị ảnh hưởng). Lệnh engine mới (`bo_engine::doc_shapestyle`): `shapeGradient`, `shapePictureFill`, `shapeTransparency`, `shapeEffect`, `shapeTextFill`, `shapeTextOutline`, `shapeTextEffect`, `shapeTextAnchor`, `wordArtStyle`; mỗi lệnh một bước hoàn tác; kiểu TS trong `packages/platform/src/picture.ts`. Giao diện (`doc_r20.rs`): Shape Fill ▾ thêm More Fill Colors… (hộp Colors), Picture… (chọn tệp), Gradient ▸ (No Gradient, 9 biến thể sáng, 9 tối, More Gradients…), Texture ▸ (25 vân liệu riêng của BlueOffice, More Textures…) — More Gradients / More Textures mở hộp **Fill Effects** cho hình (chuyển màu, vân liệu, mẫu hoa văn giữ màu, ảnh); Shape Outline ▾ thêm More Outline Colors…; **Shape Effects ▾** (trước mờ) 7 nhóm; nhóm **WordArt Styles** (trước mờ) có Quick Styles (12 kiểu riêng), Text Fill ▾ / Text Outline ▾ / Text Effects ▾ (nút chỉ biểu tượng như đối chiếu) áp hiệu ứng w14 của [MS-DOCX] lên mọi đoạn chữ trong hình; nhóm mới **Text** với Align Text (Top / Middle / Bottom).

**File (việc 4).** Trang **Account** (thông tin người dùng: tên và chữ viết tắt từ Options › General trong vòng tròn màu nhấn; thông tin sản phẩm BlueDoc, phiên bản, dấu riêng BlueOffice). Options › **Customize Ribbon** (ẩn / hiện từng thẻ chính, Reset; lưu cùng tuỳ chọn ứng dụng, áp ngay vào dải lệnh — `Ribbon::set_fixed_tabs`), **Add-ins** (các phần BlueDoc nạp; không nạp add-in COM), **Trust Center** (macro không bao giờ chạy, nội dung ngoài không bao giờ tải, tuỳ chọn báo khi tài liệu có macro, Protected View cho tệp từ Internet / tệp đính kèm) thay ba trang "chưa có".

Kiểm thử: bo-model (`shape_style`), bo-layout (`shapestyle` 3: chuyển màu + độ mờ, hiệu ứng thêm đường, camera), bo-render, bo-docx, bo-engine (`doc_shapestyle` 3: chuyển màu / độ mờ / hiệu ứng qua .docx và hoàn tác, ảnh / vân liệu thêm media, biến thể), bo-ui toàn bộ 820 test xanh (`r20` 5, `options20` 2, `r18` cập nhật số mục Shape Fill), bo-docx và bo-layout toàn bộ (insta không đổi); clippy pedantic `-D warnings` sạch cho bo-model, bo-layout, bo-render, bo-docx, bo-edit, bo-engine, bo-ui. Trang Add-ins là bảng Name / Location / Type nhóm Active / Inactive với Manage ▾ + Go… như đối chiếu.

Còn lại (việc của brief **chưa làm** vòng này): (a) **Customize Ribbon đầy đủ** — hai danh sách "Choose commands from" và cây thẻ → nhóm → lệnh có ô chọn, Add >> / << Remove, New Tab / New Group / Rename…, ↑↓, Reset ▾, Import/Export ▾, thẻ / nhóm tự tạo hiện trên dải lệnh, lưu trong `%APPDATA%\BlueOffice` — và trang **Quick Access Toolbar** đầy đủ: việc đầu tiên của vòng 21 (main đã đồng ý); vòng này chỉ có ẩn / hiện thẻ chính + Reset; (b) việc 2: ngăn **Format Shape / Format Picture / Format Text Effects** (Fill & Line, Effects, Layout & Properties, Picture) chưa làm — More Gradients / More Textures dùng hộp Fill Effects; **Picture Layout** (SmartArt từ ảnh) vẫn mờ; (c) việc 3: **phím tắt của kiểu lưu vào tài liệu / mẫu** (`w:keyMapCustomizations`), **Object › Display as icon** (+ Change Icon), **khung framePr của kiểu vẽ trên trang**, **thư viện hình thu nhỏ** cho Quick Styles / Picture Effects, **viền ảnh cắt theo hình** đi theo hình, **thứ tự co giãn của Table Layout** — đều chưa làm; (d) trong phần đã làm: Text Direction và Create Link của nhóm Text, Text Effects › Transform (prstTxWarp) và 3-D của chữ chưa có; phản chiếu chưa làm mờ (blurRad); Pattern ghi thành ảnh lát gạch (chưa pattFill gốc); Protected View mới lưu tuỳ chọn (máy chủ chưa đọc Zone.Identifier để mở chỉ đọc), chưa có thanh thông báo macro; Manage ▾ / Go… của trang Add-ins chưa mở gì; (e) kiểm tra chưa chạy: `pnpm build:wasm` + test `@blueoffice/platform` / `@blueoffice/editor`, OpenXmlValidator trên tệp có kiểu hình mới.

Ảnh vòng 110 (đối chiếu trái / BlueDoc phải): `scratchpad/show/doc-20-01-shape-gradient-shadow-glow-reflection-bevel.png`, sau sửa (tệp có styles như đối chiếu, chữ Calibri) `doc-20-02-shape-effects-calibri-after-fix.png`, `doc-20-03-reflection-text-bevel-softedge-wordart.png`, `doc-20-05-soft-edges-blurred-bevel-after.png`; chỉ BlueDoc: `doc-20-04-options-ribbon-addins-trust-ours.png`, `doc-20-06-account-addins-ours.png`. Bản release: `E:/bo-targets/doc8/release/bluedoc-native.exe` (commit b3c8991b; lần sửa cuối chỉ đổi chuỗi tên add-in web).

Vòng 111 (2026-11-24, **Vòng 21** của BlueDoc — kiểm tra gõ phím của vòng 20, File › Options › Customize Ribbon / Quick Access Toolbar đầy đủ, Protected View, ngăn Format Shape / Format Picture / Format Text Effects): đối chiếu chạy phiên riêng mở bằng COM trên bản sao trong scratch (`Documents.Open(…, ReadOnly, AddToRecentFiles:=False)`, không lưu); hộp Options mở bằng `ExecuteMso("ApplicationOptionsDialog")` ở runspace thứ hai, trang chọn bằng UI Automation, rồi đóng (không đổi tùy chỉnh dải lệnh của đối chiếu); ngăn Format Shape mở bằng `ExecuteMso("ObjectFormatDialog")`, các mục trong ngăn mở bằng nhấp *gửi qua PostMessage* tới cửa sổ NetUI; chụp bằng PrintWindow; không phím / chuột thật, không in, không đụng tài liệu, mẫu Normal hay danh sách gần đây của chủ dự án. BlueDoc chụp với tệp tùy chọn trong scratch (`BLUEOFFICE_PREFS`), không bao giờ là tùy chọn của chủ dự án.

**Kiểm tra gõ phím (việc 0).** Bản release vòng 20 của main so với vòng 19, big300.docx, 3 lần xen kẽ, 98 ký tự WM_CHAR cách 60 ms, máy rảnh: vòng 20 phần việc BlueDoc (handle + prepare + paint) p50 2,46 / 2,90 / 2,76 ms, p95 3,11 / 3,70 / 3,61 ms; vòng 19 p50 2,74 / 2,74 / 3,35, p95 3,41 / 3,42 / 4,81 ms; total_ms p95 7,9–8,1 ms (vòng 20) và 8,0–8,7 ms (vòng 19). Dưới 4 ms, không cần sửa.

**Options › Customize Ribbon (việc 1).** Bố cục như đối chiếu (UIA: "Choose commands from" ▾ và danh sách bên trái, Add >> / << Remove ở giữa, "Customize the Ribbon" ▾ và cây bên phải, New Tab / New Group / Rename… dưới cây, Customizations: Reset ▾ / Import/Export ▾, ↑ ↓ bên phải cây; đối chiếu rộng 1050 px có thanh cuộn ngang — BlueDoc thu hai cột còn 300 px để vừa trang, không cuộn ngang). Mô hình `doc_ribbon21`: thứ tự thẻ chính và thẻ công cụ, ẩn / hiện (ô chọn trong cây), đổi tên thẻ / nhóm, bỏ / chuyển nhóm có sẵn (kể cả sang thẻ khác), thẻ và nhóm tự tạo chứa bất kỳ lệnh nào. "Choose commands from": Popular Commands (các lệnh BlueDoc có, tương ứng nghĩa danh sách của đối chiếu), Commands Not in the Ribbon, All Commands (mọi lệnh của thẻ chính, thẻ công cụ và File), Macros (rỗng: BlueOffice không chạy macro), File Tab, All / Main / Tool Tabs (cây thẻ → nhóm → lệnh), Custom Tabs and Groups. Add >> thêm lệnh vào nhóm tùy chỉnh (nhóm có sẵn: báo "Commands must be added to custom groups…" như đối chiếu) hoặc thêm nhóm có sẵn vào thẻ đang chọn; << Remove bỏ lệnh / nhóm / thẻ tùy chỉnh (thẻ có sẵn chỉ ẩn được); New Tab ("New Tab (Custom)" + "New Group (Custom)"), New Group, Rename… (bảng tên hiển thị), ↑ ↓; Reset ▾ (chỉ thẻ đang chọn / mọi tùy chỉnh); Import/Export ▾ dùng tệp riêng của BlueOffice `.bocustom` (JSON `BlueOffice.UICustomization`: dải lệnh, thanh truy cập nhanh, vị trí của nó). Keyboard shortcuts: Customize… mở Customize Keyboard. Lưu cùng tùy chọn ứng dụng (`%LOCALAPPDATA%\BlueOffice\doc-prefs.txt`, khóa `ribbon21` — cùng chỗ mọi tùy chọn BlueDoc đang lưu). Trên dải lệnh: thẻ / nhóm tùy chỉnh hiện thật (id riêng `c21t.N` / `c21g.N`), lệnh trong nhóm tùy chỉnh là nút nhỏ có nhãn, ba hàng một cột; **co giãn**: nhóm tùy chỉnh mất nhãn trước, rồi các nhóm có sẵn theo thứ tự đo ở vòng 18–19, cuối cùng nhóm tùy chỉnh thành một nút thả xuống mở cả nhóm (`doc_grouppop16`). Thẻ công cụ (Table, Picture, Shape…) theo tùy chỉnh khi hiện.

**Quick Access Toolbar.** Cùng hai danh sách (trái có <Separator> đầu; phải "For all documents (default)"), Add >> / << Remove, ↑ ↓, Reset ▾, Import/Export ▾, "Show Quick Access Toolbar below the Ribbon" (dải 34 px dưới dải lệnh, nút từ trái, dấu phân cách vẽ thật). Mọi lệnh của danh mục đều đặt lên thanh được (trước chỉ 12 lệnh).

**Trust Center › Protected View.** Máy chủ đọc Mark of the Web (luồng `Zone.Identifier`, `ZoneId` ≥ 3) khi mở tệp; khi tùy chọn bật, tài liệu mở chỉ đọc với thanh vàng "PROTECTED VIEW … Enable Editing" dưới dải lệnh: gõ, phím sửa, menu chuột phải và các lệnh sửa bị chặn; cuộn, chọn, chép, tìm, xem vẫn dùng được; Enable Editing bỏ chế độ này. `BLUEOFFICE_ZONE` thay vùng cho kịch bản thử.

**Ngăn Format Shape / Format Picture / Format Text Effects (việc 2).** Ngăn mới bên phải (`doc_fmtpane21`, rộng 357 px ở 125 % như đối chiếu; hàng nút chọn cách 36 px, hàng ô 43 px như đo): tiêu đề, Shape Options / Text Options, các trang biểu tượng (Fill & Line, Effects, Layout & Properties; ảnh có thêm Picture), mục gập / mở chữ đậm, nhãn trái, ô phải. Fill: No / Solid / Gradient / Picture or texture fill, Color, Transparency, Type (Linear / Radial / Rectangular / Path), Angle, dải điểm dừng (chọn, thêm, bớt, Color, Position, Transparency), Insert… (ảnh), Texture ▾. Line: No / Solid, Color, Transparency, Width, Dash type. Effects: Shadow (Presets ▾, Color, Transparency, Size, Blur, Angle, Distance), Reflection (Presets ▾, Transparency, Size, Blur, Distance), Glow (Presets ▾, Color, Size, Transparency), Soft Edges (Presets ▾, Size), 3-D Format (Top bevel, Width, Height), 3-D Rotation (Presets ▾). Layout & Properties: Vertical alignment, lề trái / phải / trên / dưới. Picture: Sharpness, Brightness, Contrast (+ Reset), Saturation, Transparency, Crop trái / trên / phải / dưới. Text Options: Text Fill, Text Outline (No / Solid, Color, Width), Text Effects (Shadow / Reflection / Glow ▾). Lượt sửa sau khi main xem ảnh: thêm **Pattern fill** (48 mẫu §20.1.10.51 + Foreground / Background, lưu thành ảnh lát gạch hai màu), **Preset gradients ▾** (9 biến thể sáng, 9 tối), **Direction ▾** (góc với chuyển màu tuyến tính, góc / tâm `fillToRect` với chuyển màu theo đường), Angle mờ khi kiểu không phải Linear như đối chiếu, **Brightness** của điểm dừng, điểm dừng là hình ngũ giác (điểm đang chọn có viền), nút thêm / bớt điểm dừng có hình riêng, nút ▾ ở tiêu đề (Size: ngăn rộng hơn, Close), thanh cuộn khi các mục tràn, thanh trượt cạnh các ô Transparency / Size / Blur / Angle / Distance / Brightness / Contrast… (bấm trên thanh đặt giá trị). Mỗi thay đổi là **một lệnh engine = một bước hoàn tác**; ngăn đọc lại vùng chọn sau mỗi thao tác, tự đóng khi không còn hình / ảnh. Mở bằng nút launcher của các nhóm Shape Styles, WordArt Styles, Picture Styles, và Shape Fill › More Gradients… / More Textures… (như đối chiếu: mở ngăn, chọn sẵn kiểu tô). Engine: preset hiệu ứng nhận `custom:khóa=giá trị;…` (bóng: inner, color, transparency, size, blur, angle, distance; phản chiếu: transparency, size, blur, distance; phát sáng: size, color, transparency; vát: type, width, height) cho cả `pictureEffect` / `shapeEffect`; lệnh mới `shapeTextInsets` (§21.1.2.1.1 bodyPr lIns / tIns / rIns / bIns); kiểu TS trong `packages/platform/src/picture.ts` (thêm cả `shapeTextAnchor` còn thiếu từ vòng 20).

**Ngăn xếp của test (yêu cầu của main).** Sau phần thêm của vòng 21 các test cửa sổ BlueDoc tràn ngăn xếp 2 MiB của libtest ngẫu nhiên (bản gốc vừa sát mép). Nguyên nhân: `DocView` giữ `Engine` (85 832 byte) trực tiếp và cửa sổ được chuyển theo giá trị. Nay `DocView.engine: Box<Engine>`: `DocWindow` 101 720 → 15 896 byte, `DocView` 87 880 → 2 056 byte; cả 830 test bo-ui xanh ở 2 MiB (`RUST_MIN_STACK=2097152`). `.cargo/config.toml` (`[env] RUST_MIN_STACK` 8 MiB) giữ làm lưới an toàn cho test (không vào exe; app chạy UI trên luồng 64 MiB).

Kiểm thử: bo-ui toàn bộ 830 test xanh ở ngăn xếp 2 MiB (mới: `doc_ribbon21` 2, `options21` 3, `r21` 3 — thẻ tùy chỉnh hiện / co giãn / đổi tên / về mặc định; Protected View; More Gradients mở ngăn, thiết lập bóng và lề áp vào hình —, `doc_fmtpane21` 2; `options6` và `r20` sửa theo hành vi mới); bo-engine `doc_picstyle` + `doc_shapestyle` (mới `custom_effect_settings`); clippy pedantic `-D warnings` sạch cho bo-engine, bo-ui, bo-native-win; `pnpm build:wasm` (release) rồi `@blueoffice/platform` 185/185 (parity WASM ↔ native xanh với bo-cli mới; lần đầu đỏ vì bo-cli cũ trong `./target`), `@blueoffice/editor` 496/496, `@blueoffice/i18n` 5/5.

**Kiểm tra gõ phím (việc 4).** Bản release cuối của vòng 21 (`a8f488cd`) so với bản release vòng 20 của main, big300.docx, 3 lần xen kẽ: vòng 21 p50 2,47 / 2,43 / 2,44 ms, p95 3,10 / 3,04 / 3,02 ms; vòng 20 p50 2,43 / 2,45 / 2,43, p95 3,19 / 3,11 / 3,06 ms — không chậm đi. OpenXmlValidator trên tệp BlueDoc lưu sau khi đặt bóng / phát sáng / vát bằng `custom:` (glow `rad` 10 pt, outerShdw `blurRad` 7 pt, bevelT 6 pt): phần mới hợp lệ; lỗi duy nhất (`w:b` sai thứ tự trong rPr của chữ WordArt) có sẵn trong tệp thử tự viết của vòng 20, không do BlueDoc sinh. Không dùng phím / chuột thật vòng này: mọi ảnh đối chiếu lấy được bằng thông điệp gửi và UI Automation.

Ảnh vòng 111 (đối chiếu trái / BlueDoc phải): `scratchpad/show/doc-21-01-options-customize-ribbon.png`, `doc-21-02-options-quick-access-toolbar.png`, `doc-21-04-format-shape-fill-gradient.png`, `doc-21-05-format-shape-effects-shadow.png`, `doc-21-06-format-shape-layout-textbox.png`, có thanh trượt (bản release cuối) `doc-21-08-format-shape-shadow-sliders.png`; chỉ BlueDoc: `doc-21-03-custom-tab-group-qat-below-ours.png`, `doc-21-07-format-shape-text-options-ours.png`. Bản release: `E:/bo-targets/doc8/release/bluedoc-native.exe` (commit cuối của vòng; ảnh 04–07 chụp ở a8f488cd, trước thanh trượt). Ô Presets / Color của đối chiếu là nút có hình mẫu — BlueDoc còn là hộp chữ / ô màu (Còn lại).

Còn lại: Add-ins › Manage ▾ / Go… vẫn chưa mở gì; Quick Access Toolbar › Modify… (biểu tượng / tên) chưa có; ngăn Format: chữ trong ngăn nhỏ hơn đối chiếu ~1 px, đầu mục chưa có khung khi chọn, Rotate with shape (chưa mô hình hóa `rotWithShape`), menu ▾ chưa có Move (ngăn nổi), trang Picture chưa chụp so sánh (kịch bản chưa chọn được ảnh nội dòng), Gradient line, mũi tên / cap / join của đường, 3-D Format Depth / Contour / Material / Lighting, góc X / Y / Z của 3-D Rotation, Text direction / Resize shape to fit text / Wrap text in shape, Alt Text, Picture Color tone / Recolor chưa có (giá trị chưa mô hình hóa); ô số chỉ đổi bằng mũi tên / con lăn (chưa gõ số); nhấp chuột vào viền hình chưa chọn hình (vào chữ trong hình) — cần chọn bằng bàn phím / Selection Pane; Text Effects › Transform (prstTxWarp), phản chiếu mờ (blurRad khi vẽ), Text Direction / Create Link của nhóm Text, Picture Layout; cả việc 3 (phím tắt kiểu trong `w:keyMapCustomizations`, Object › Display as icon, khung framePr, thư viện hình thu nhỏ cho Quick Styles / Picture Effects / Shape Styles, viền ảnh cắt theo hình, thứ tự co giãn Table Layout) — chưa làm vòng này.

Vòng 112 (2026-11-24, **Vòng 22** của BlueDoc — việc tồn của vòng 20–21 làm trước theo quy tắc "mọi chức năng như đối chiếu"): đối chiếu chạy phiên riêng mở bằng COM trên bản sao trong scratch (`Documents.Open(…, ReadOnly, AddToRecentFiles:=False)`, không lưu, không in). Lần đầu dùng **nhập liệu thật** (quyết định chủ dự án 2026-11-24, khoá `%TEMP%\bo-real-input.lock`): bật Display as icon / Change Icon… của hộp Object (hộp thoại cũ, UI Automation không thấy nút), chọn thẻ Table Layout, mở Text Effects › Transform, WordArt Quick Styles, Picture Effects › Shadow. Sự cố: ở lần chạy đầu cửa sổ Word của mình không lên trước, một cú nhấp (≈ 658, 126) và ba phím ESC rơi vào cửa sổ khác (đã báo main; ảnh chụp nhầm đã xoá). Từ đó `ri.ps1` từ chối cú nhấp khi cửa sổ phía trước hoặc cửa sổ dưới điểm nhấp không thuộc tiến trình của mình (kiểm hai lần), ESC chỉ gửi khi cửa sổ mình ở trước, chụp màn hình chỉ khi cả vùng là của mình và dừng trên thanh tác vụ.

**Nhấp viền hình (việc đầu tiên).** Đo trên đối chiếu: nhấp viền trên hộp văn bản → `Selection.Type = 8` (chọn hình, có tay nắm); nhấp bên trong → con trỏ trong chữ. BlueDoc: `nav::shape_at` — dải viền từ 2 pt ngoài đến 3 pt trong khung chọn cả hình (vùng chọn phủ đúng neo, `Session::drawing_selection`); hình không có chữ: nhấp bên trong cũng chọn hình; hộp đang mở: nhấp viền đóng hộp rồi chọn hình. Hình / ảnh được chọn có khung xám, 8 tay nắm tròn trắng viền xám đậm (≈ 9 px ở 125 %), tay xoay phía trên (`Engine::selected_frame`, vẽ trong `DocView`), không còn con trỏ thân văn bản; hộp đang sửa có khung nét đứt. Sửa kèm: đoạn chứa hình nổi làm thẻ Picture Format hiện ngay khi mở tệp — nay Shape Format chỉ hiện khi hình được chọn hoặc đang sửa chữ trong hình. Chuột phải lên hình: Link, Insert Caption, Wrap Text ▸, Edit Alt Text, More Layout Options…, Format Shape…; trên ảnh: Format Picture… mở ngăn ở trang Picture (trước gọi nhầm lệnh Picture Layout đang mờ).

**Thư viện hình thu nhỏ** (`doc_thumbs22`): WordArt Quick Styles (5 cột ô 66 px như đo), Text Effects › Transform (No Transform / Follow Path 4 / Warp 36, hình dẫn của từng mẫu `prstTxWarp`), Picture Styles, các nhóm Picture Effects / Shape Effects (No …, Outer / Inner…, 3 cột ô 66 px, hàng "… Options…" mở ngăn Format ở đúng mục, ô đang dùng được tô), Picture Layout. Hình mẫu là của BlueOffice (ảnh phong cảnh nhỏ, ô màu nhấn, chữ A, khối chữ uốn), không chép hình của đối chiếu.

**Engine / mô hình / .docx / bố cục (cộng thêm; báo main phần bo-layout):** `ShapeStyle.rot_with_shape` (§20.1.8.33 / §20.1.8.14 `rotWithShape`; chuyển màu thẳng xoay theo hình khi bật), `vert` / `auto_fit` / `no_wrap` (§21.1.2.1.1 bodyPr `vert`, `wrap="none"`, §21.1.2.1.4 `spAutoFit`; bố cục xoay chữ 90° / 270° bằng `rotate_content`, không ngắt dòng, hình cao thêm cho vừa chữ), `warp` (§20.1.9.19 `prstTxWarp`: chữ vẽ thành đường bao uốn qua `TextWarp` như BlueSlide, dòng vẫn giữ con trỏ); phản chiếu mờ (`blurRad`) vẽ thành 6 dải bóng mờ; viền ảnh cắt theo hình đi theo hình (`picstyle::shape_outline`). Lệnh mới `shapeRotateWithShape`, `shapeTextLayout`, `shapeTextWarp`, `setStyleKey`; `oleInsert` có `icon` / `caption` / `iconStyle` / `iconFile`; kiểu TS trong `packages/platform`.

**Insert › Object › Display as icon + Change Icon….** Ô chọn bên phải danh sách (cả hai thẻ), biểu tượng và chú thích dưới nó, Change Icon…, chữ Result đổi thành "… as an icon." như đối chiếu; hộp Change Icon (490 × 318 px: File name + Browse…, Icon, Caption, OK / Cancel). Browse… nhận `.ico`, `.png` hoặc `.exe` / `.dll`: tài nguyên `RT_ICON` lớn nhất được đọc thẳng từ bảng tài nguyên PE (không nạp, không chạy gì). Đối tượng chèn là ảnh biểu tượng + chú thích (`ole_icon.rs`, vẽ bằng bo-raster) và ghi `DrawAspect="Icon"`.

**Phím tắt kiểu lưu trong tài liệu.** Customize Keyboard › Save changes in: "BlueDoc (this computer)" hoặc tên tài liệu; chọn tài liệu thì phím vào phần [MS-DOCX] keymap customizations (`/word/customizations.xml`, `wne:keymaps` / `wne:acd`; mã phím: byte thấp mã phím ảo, 0x0100 Shift / 0x0200 Ctrl / 0x0400 Alt; `argValue` = 0x0002 + tên kiểu UTF-16LE, `fciIndexBasedOn="0065"`), đọc lại khi mở, một bước hoàn tác; phần đọc từ tệp giữ nguyên khi phím không đổi. Phím của tài liệu được ưu tiên trước phím của máy.

**Options.** Add-ins › Manage ▾ (Web Add-ins, BlueScript scripts, BlueDoc Add-ins, Disabled Items) › Go… đóng Options và mở danh sách tương ứng; Quick Access Toolbar › Modify… (lưới 30 biểu tượng + Display name; mục lưu `lệnh|tên|biểu tượng`, nút trên thanh mang biểu tượng và tên mới, vẫn chạy lệnh gốc).

**Ngăn Format.** Nền #E6E6E6 như đo, chữ lớn hơn 1 px, đầu mục đậm (700) có khung khi chọn, Presets / Color là nút mẫu 60 × 34 px (mẫu / thùng sơn + vạch màu, ▾), gõ số vào ô số (Enter / Tab áp dụng, Esc huỷ, nhấp chỗ khác áp dụng), Rotate with shape (Gradient / Picture fill), Text Box: Text direction, Do not Autofit / Resize shape to fit text, Wrap text in shape; Picture Color › Recolor (10 mẫu); menu tiêu đề có Move (ngăn nổi, kéo bằng tiêu đề, nhấp đúp để gắn lại).

**Shape Format › Text Direction ▾** (Horizontal / Rotate all text 90° / 270°) trên Align Text như đối chiếu. **Picture Layout** hết mờ: ảnh thành SmartArt picture / pictureStrip với ảnh làm ảnh nút. **Table Layout** thu gọn theo đo (thẻ chọn bằng một cú nhấp thật, UI Automation 1500…600 px): Alignment (1400), Merge (1250), Draw (1200), Cell Size (1100), Table (1000), Rows & Columns (900); Data luôn là một nút.

**Ổ C: đầy giữa vòng.** Trình liên kết hết chỗ (thư mục tạm trên C:); main dọn chỗ, các lần dựng sau đặt `TEMP` / `TMP` sang `E:\bo-targets\tmp22`.

**Home › Add-ins.** Nhóm Add-ins (nút lớn, biểu tượng riêng) sau Editing như đối chiếu; mở File › Options ở trang Add-ins. Kiểm kê thẻ Home bằng UI Automation trên đối chiếu: mọi nút của Clipboard / Font / Paragraph / Styles / Editing đều có ở BlueDoc; nhóm Claude của đối chiếu là phần bổ trợ bên thứ ba, không làm.

**Kiểm tra gõ phím (việc 3).** Bản release cuối của vòng (commit 20626345) so với `out\desktop\bluedoc-native.exe`, big300.docx, 3 lần xen kẽ, 98 ký tự WM_CHAR cách 60 ms: vòng 22 phần việc BlueDoc (handle + prepare + paint) p50 2,64 / 2,63 / 2,67 ms, p95 3,38 / 3,32 / 3,34 ms; bản cũ p50 2,59 / 2,44 / 2,43, p95 3,74 / 3,21 / 2,97 ms. Dưới 4 ms; p50 nhích ≈ 0,15 ms (kiểm tra khung đối tượng được chọn mỗi lần vẽ), chưa cần sửa.

Kiểm thử: bo-ui 840 test xanh (mới: `doc_r22_tests` 5 — nhấp viền chọn hình và Shape Format, Text Direction, Transform, WordArt / Effects dạng thư viện + Esc / nhấp ngoài, lệnh hộp văn bản; `doc_thumbs22` 2; `doc_forms22` 1 mã phím; `options21` Modify…; `r19` / `r20` sửa theo thư viện; ribbon: cho phép cuộn 60 bước vì Home dài thêm nhóm Add-ins); bo-engine: `shapes_styles` 7 (mới: nhấp viền, phím tắt kiểu lưu trong tài liệu), `ole_objects` (mới: Display as icon), `doc_shapestyle` (mới: rotWithShape / vert / autofit / wrap / warp qua .docx), `ole_icon` (ảnh biểu tượng, Browse… với PNG, tệp hỏng); bo-docx `keymap` (đọc / ghi); clippy pedantic `-D warnings` sạch cho bo-engine, bo-ui, bo-native-win, bo-docx, bo-layout, bo-edit, bo-model, bo-raster. `pnpm build:wasm` (release) rồi `@blueoffice/platform` 185/185 (lần chạy đầu trượt vì máy bận, chạy lại xanh), `@blueoffice/editor` 496/496, `@blueoffice/i18n` 5/5; OpenXmlValidator: tệp có hình chuyển màu `rotWithShape="0"`, `vert="vert270"`, `wrap="none"`, `spAutoFit`, `prstTxWarp` và tệp có đối tượng `DrawAspect="Icon"` — 0 lỗi.

Ảnh vòng 112 (đối chiếu trái / BlueDoc phải): `scratchpad/show/doc-22-01-click-shape-border-selects.png`, `doc-22-02-wordart-quick-styles-gallery.png`, `doc-22-03-text-effects-transform-gallery.png` (bản giữa vòng, thư viện mở lệch lên — đã sửa), `doc-22-04-object-display-as-icon.png`, `doc-22-05-change-icon.png`, bản cuối `doc-22-07-shape-selected-handles-final.png`, `doc-22-08-transform-gallery-final.png`; chỉ BlueDoc: `doc-22-06-object-inserted-as-icon-ours.png`, `doc-22-09-text-warp-applied-ours.png`. Bản release: `E:/bo-targets/doc8/release/bluedoc-native.exe` (commit 20626345).

Còn lại: **kiểm kê từng menu thả của Home và từng menu chuột phải** (Paste Options / Paste Special / Set Default Paste, Font › Advanced với OpenType, Paragraph ▾, tuỳ chọn ngăn Styles, Select ▾ / Go To; menu chữ, bảng, ảnh, hình, đầu trang, trường, liên kết, lỗi chính tả, mục danh sách) — việc đầu tiên của vòng 23 theo main; chữ uốn Follow Path (Arch Down…) tràn hai đầu ra ngoài khung chữ, đối chiếu thu vòng cung vào trong vùng chữ — cần đối chiếu cùng hộp và co khối chữ theo `follow_height`; khung framePr của kiểu vẽ trên trang (bo-layout); Create Link (hộp văn bản liên kết, `wps:linkedTxbx`) chưa có; Text Effects › Bevel / 3-D Rotation cho chữ; Shape Styles chưa có ô "More" dạng thư viện; thư viện Transform vẽ khối chữ uốn (của BlueOffice), đối chiếu vẽ chữ "abcde"; Change Icon chưa xem trước điểm ảnh của biểu tượng lấy từ tệp (chỉ hình đại diện) — đối tượng chèn vẫn dùng đúng biểu tượng của tệp; ngăn Format: Gradient line, mũi tên / cap / join, 3-D Format Depth / Contour / Material / Lighting, góc X / Y / Z, Alt Text, Color tone / Temperature.

Vòng 113 (2026-11-24, **Vòng 23** của BlueDoc — kiểm kê từng mục của mọi menu thả và menu chuột phải theo quy tắc "mọi chức năng như đối chiếu"): đối chiếu chạy phiên riêng mở bằng COM trên bản sao trong scratch (`Documents.Open(…, ReadOnly, AddToRecentFiles:=False)`, không lưu, không in). **Nhập liệu thật** (khoá `%TEMP%\bo-real-input.lock`, kiểm cửa sổ phía trước và cửa sổ dưới điểm nhấp là của mình trước mỗi cú nhấp): mở phần ▾ của Bullets / Numbering / Text Highlight Color / Borders / Shading (bước mới `uiarrow:` — tìm SplitButton theo tên rồi nhấp mục con "More Options"), nhóm Editing thu gọn, thẻ Advanced của hộp Font; hộp Font mở bằng `ExecuteMso("FontDialog")`. Chụp màn hình chỉ khi cả vùng là cửa sổ của mình. BlueDoc chụp với tùy chọn trong scratch, mở menu bằng lệnh khởi động `BLUEOFFICE_ACTIONS` (lệnh mới `r23.open:<id>` mở phần ▾ của nút tách đôi).

**Kiểm kê tự động (việc 1).** `doc_r23_inv_tests`: với mỗi nút của mọi thẻ (chính và ngữ cảnh), nhấp phần chính và phần ▾ trên cửa sổ không đầu 2600 px; mỗi mục của menu / thư viện mở ra (và menu con) được chạy trong một cửa sổ mới; ghi hiệu quả: tài liệu đổi, giao diện có chữ mới (hộp thoại / ngăn / menu con), yêu cầu tới host, hoặc không gì. Menu chuột phải: chữ, ô bảng, ảnh, hình, đầu trang. Lần đo đầu: 1223 dòng, **99 mục không làm gì** (phần lớn do mẫu: hình không có chữ, không có chú thích cuối trang / phương trình; mục thật sự chết: Font… của menu chuột phải, Field…, Alt Text / Size and Position của hình, Selection Pane ở cả ba thẻ). Nay là test thường `no_dead_menu_entries`: hỏng khi có mục không làm gì ngoài danh sách cho phép 7 tiền tố có lý do (`references.note.*` không có chú thích, `r20.*` hình mẫu không có chữ, `eq.*` không có phương trình, `r23.hl:stop` bút tô sáng chưa bật, `ctx.none` hàng tiêu đề, `r23.bullet:none` / `r23.number:none` đoạn mẫu không ở danh sách). **Còn 0 mục chết** ngoài danh sách (lần chạy cuối: 1292 dòng; 91 dòng không đổi gì đều thuộc danh sách cho phép, phần lớn là `r20.*` của hình mẫu không có chữ). OpenXmlValidator: không chạy lại — vòng này không thêm phần tử XML mới (`w:u` / `w:dstrike` đã được ghi từ trước, chỉ thêm đường sửa). Bảng kiểm kê: `scratchpad/doc23/inventory.md` (mục → có / chạy / mờ, kèm danh sách mục của đối chiếu cho các menu Home).

**Home.** Bullets ▾ / Numbering ▾ thành nút tách đôi (phần trái bật / tắt như cũ, phần ▾ mở thư viện): Bullet Library (None + 6, ô 57 px, 6 cột, khung mảnh), Numbering Library (None + 7, 3 cột), Multilevel List thành thư viện List Library; chân thư viện Change List Level ▸ (9 cấp), Define New Bullet… / Define New Number Format… / Define New Multilevel List… (hộp thoại riêng, §17.9.6 lvl qua `defineList`), Set Numbering Value… (§17.9.26 startOverride); Change List Level và Set Numbering Value mờ khi đoạn không ở danh sách như đối chiếu. Text Highlight Color ▾: 15 màu `ST_HighlightColor` 5 × 3, No Color, Stop Highlighting; nút áp màu chọn gần nhất. Underline ▾: 8 kiểu gạch, More Underlines… Text Effects ▾: 15 mẫu hiệu ứng (của BlueOffice) + Outline ▸ / Shadow ▸ / Reflection ▸ / Glow ▸ / Number Styles ▸ / Ligatures ▸ / Stylistic Sets ▸. Shading ▾: bảng màu như Page Color (Theme / Standard Colors, No Color, More Colors…; trong bảng tô ô). Borders ▾: đủ 16 dòng như đối chiếu (trong bảng là viền ô; Inside Vertical chỉ trong bảng; hai đường chéo mờ — chưa vẽ được), Horizontal Line, Draw Table, View Gridlines. Line Spacing ▾ thêm Line Spacing Options… Sort… mở hộp Sort Text. Editing: Find ▾ (Find, Advanced Find…, Go To…), Select ▾ (Select All, Select Objects, Select All Text With Similar Formatting, Selection Pane…). **Styles ở 1500 px:** Editing thu thành một nút trước, thư viện kiểu giữ 3 ô (hẹp lại 64 px trước khi bỏ ô thứ ba) như đối chiếu.

**Hộp Font** (thay hộp ba ô cũ): thẻ Font (danh sách phông có +Body / +Headings của chủ đề, kiểu chữ, cỡ, màu chữ, kiểu gạch chân, màu gạch chân mờ, Effects 7 ô, xem trước bằng chữ đang chọn, ghi chú về phông chủ đề) và thẻ Advanced (Scale, Spacing + By, Position + By, Kerning for fonts; OpenType: Ligatures, Number spacing, Number forms, Stylistic sets, Use Contextual Alternates), Set As Default (cập nhật kiểu Normal theo vùng chọn), Text Effects…; OK chỉ gửi những gì đổi. Engine (cộng thêm): `CharAdvanced` / `CharAdvancedPatch` có `underline` (§17.18.99) và `doubleStrike` (§17.3.2.9), trạng thái `smallCaps` / `allCaps`; kiểu TS trong `packages/platform/src/charfx.ts`.

**Menu chuột phải.** Font… nay mở hộp Font; dòng mới cho trường (Update Field, Toggle Field Codes), đoạn danh sách (Adjust List Indents…, Restart at 1, Continue Numbering, Set Numbering Value…), thay đổi được theo dõi (Accept / Reject Change), chú thích (Delete Comment); hình: Alt Text… và Size and Position… (ngăn Format, trang Layout & Properties). Chuột phải trên dải lệnh: Add to Quick Access Toolbar, Customize Quick Access Toolbar…, Show Quick Access Toolbar Below / Above the Ribbon, Customize the Ribbon…. Thẻ khác: Insert › Quick Parts › Field… (hộp Field: tên trường, mã trường, giữ định dạng), Layout › Line Numbers thêm Suppress for Current Paragraph và Line Numbering Options…, Selection Pane (trước không làm gì) mở danh sách đối tượng vẽ và chọn đối tượng.

**Kiểm tra gõ phím (việc 3).** Bản release của vòng so với `out\desktop\bluedoc-native.exe`, big300.docx, 3 lần xen kẽ, WM_CHAR cách 60 ms: vòng 23 p50 2,60 / 2,57 / 2,60 ms, p95 3,10 / 3,48 / 3,27 ms; bản cũ p50 2,63 / 2,60 / 2,59, p95 3,59 / 3,16 / 3,18 ms. Dưới 4 ms, p50 không tăng.

Kiểm thử: bo-ui 870 test (mới: `doc_r23_tests` 16 — thư viện danh sách, Highlight, Underline, Borders / Shading / Line Spacing, Find / Select, 3 ô Styles, hộp Font hai thẻ, hộp danh sách và Sort Text, dòng chuột phải, Field, Line Numbers, Alt Text hình, menu dải lệnh, Text Effects, Selection Pane; `no_dead_menu_entries` ≈ 7 phút); bo-edit 258; clippy pedantic `-D warnings` sạch cho bo-ui, bo-edit; `pnpm build:wasm` rồi `@blueoffice/platform` / `@blueoffice/editor` / `@blueoffice/i18n` 185/185, 496/496, 5/5.

Ảnh vòng 113 (đối chiếu trái / trên, BlueDoc phải / dưới): `scratchpad/show/doc-23-01-bullets-library.png`, `doc-23-02-numbering-library.png`, `doc-23-03-highlight-palette.png`, `doc-23-04-borders-menu.png`, `doc-23-05-shading-palette.png`, `doc-23-06-font-dialog.png`, `doc-23-07-home-1500.png`. Bản release: `E:/bo-targets/doc8/release/bluedoc-native.exe`.

Còn lại: **cho kiểm kê một mẫu thứ hai** có chú thích cuối trang, phương trình, đoạn danh sách và hình có chữ để thu hẹp danh sách cho phép (theo main); màu gạch chân (mô hình chưa có), viền chéo ô bảng (§17.4.80), Collapse the Ribbon, bút tô sáng (Stop Highlighting), Drop Cap Options…, Hyphenation › Manual / Hyphenation Options…, Quick Parts › AutoText / Building Blocks Organizer, Insert Citation › Add New Placeholder…, Language Preferences / Translate, Read Aloud / Translate / Search trên menu chuột phải, Sort Text theo Số / Ngày, căn lề trong Define New Bullet / Number; thẻ Advanced của hộp Font chụp bên đối chiếu chưa trọn (hộp vẽ dở khi máy bận — chụp lại); các việc tồn của việc 2 (Follow Path trong khung chữ, framePr, Create Link, Bevel / 3-D cho chữ, Shape Styles "More", xem trước Change Icon, các mục ngăn Format).

Vòng 114 (2026-11-24, **Vòng 24** của BlueDoc — mẫu kiểm kê thứ hai và các chức năng mà kiểm kê vòng 23 thấy thiếu, theo quy tắc "mọi chức năng như đối chiếu"): đối chiếu chạy phiên riêng mở bằng COM trên bản sao trong scratch (chỉ đọc, không thêm vào tệp gần đây, không lưu, không in). Hộp thoại đối chiếu mở bằng `ExecuteMso` (DropCapOptionsDialog, HyphenationOptions, FontDialog); thẻ Advanced của hộp Font chọn bằng **nhấp gửi qua PostMessage** tới chính hộp thoại của phiên mình (ảnh Font › Advanced chụp lại trọn vẹn); dải lệnh thu gọn bằng `ActiveWindow.ToggleRibbon()` rồi trả lại như cũ trước khi đóng (cài đặt của chủ máy không đổi). **Vòng này không dùng nhập liệu thật.** BlueDoc chụp bằng PrintWindow với tùy chọn trong scratch, lệnh khởi động `BLUEOFFICE_ACTIONS`.

**Việc 1 — mẫu kiểm kê thứ hai.** `doc_r23_inv_tests` có thêm mẫu "giàu" (`RICH`): đoạn đầu là mục danh sách có siêu liên kết, chú thích cuối trang và chú thích cuối tài liệu; sau đoạn hai là trường DATE, phương trình, chữ có chú thích (comment), chữ chèn khi theo dõi thay đổi và biểu đồ cột; ở ngữ cảnh Shape là hộp văn bản có chữ (đang chọn hình). Thêm ngữ cảnh `Equation` (chọn phương trình — thẻ Equation hiện) cho cả hai mẫu; lệnh chỉ dời vùng chọn (Next Footnote…) nay được tính là có tác dụng (`sel`). Test mới `no_dead_menu_entries_rich`: danh sách cho phép chỉ còn **`ctx.none`** (hàng tiêu đề). Lần chạy đầu tìm ra 6 mục chết, đều đã sửa: Equation › Equation mở một hàng giữ chỗ thay vì thư viện phương trình (nay mở thư viện của Insert › Equation dưới nút của nó); View Alt Text… của hộp văn bản không làm gì khi cú nhấp chuột phải dời con trỏ ra khỏi hình (nay tìm hình của đoạn, và thoát phần chữ của hộp văn bản trước); Next / Previous Footnote / Endnote chỉ nhảy theo đoạn nên bỏ qua chú thích nằm sau con trỏ trong cùng đoạn (nay theo vị trí — `NoteInfo.offset` mới trong bo-edit và TS). Mẫu giàu có chú thích cả trước và sau vùng chọn. Mẫu cũ: Stop Highlighting nay mờ khi bút tô sáng tắt (như đối chiếu) nên không còn trong danh sách cho phép.

**Việc 2 — chức năng còn thiếu.**
- **Màu gạch chân** (§17.3.2.40 `w:u @w:color`): mô hình `RunProps::underline_color`, đọc / ghi .docx, layout (`TextFx::underline_color`), render vẽ đường gạch bằng màu riêng; hộp Font › Underline color có Automatic + 10 màu, mờ khi kiểu gạch là (none) như đối chiếu; `CharAdvanced.underlineColor` (TS `charfx.ts`).
- **Viền chéo ô** (§17.4.80 tl2br, §17.4.79 tr2bl): Borders ▾ › Diagonal Down / Up Border bật / tắt đường chéo các ô chọn (lệnh mới `TableEdit::CellDiagonal`, các cạnh khác giữ nguyên); mờ ngoài bảng.
- **Thu gọn dải lệnh**: Ctrl+F1, nhấp đúp một thẻ, nút ^ ở góc phải dưới dải lệnh (như đối chiếu), dòng Collapse the Ribbon trong menu chuột phải của dải lệnh, nút Ribbon Display Options trên thanh tiêu đề bên trái nút thu nhỏ (Show Tabs / Show Tabs and Commands). Thu gọn: chỉ còn hàng thẻ, không thẻ nào được tô là đang chọn (như đối chiếu), tài liệu dời lên; nhấp một thẻ thì nhóm lệnh hiện **đè lên** tài liệu (tài liệu không dời), ẩn lại khi chạy xong lệnh, nhấp ra ngoài hoặc Esc; khi đang hiện, nút góc phải là cái ghim (hiện lại cố định).
- **Bút tô sáng**: Text Highlight Color khi không có vùng chọn (hoặc chọn màu khi không có vùng chọn) bật bút — con trỏ bút, kéo qua chữ thì tô màu đang chọn; Esc hoặc Stop Highlighting tắt.
- **Drop Cap Options…**: hộp Drop Cap theo kích thước đối chiếu (321 × 390 px ở 125 %): ba ô hình Position để bấm chọn (ô chọn có khung màu nhấn, tên dưới ô, không có nút radio — như đối chiếu; chữ "W" chân phương vẽ bằng nét riêng), Font, Lines to drop, Distance from text theo đơn vị cửa sổ; mở lại thì đọc chữ thụt cấp của đoạn.
- **Hyphenation › Manual / Hyphenation Options…**: hộp Hyphenation (403 × 227 px): Automatically hyphenate document, Hyphenate words in CAPS, Hyphenation zone, Limit consecutive hyphens to, Manual…; Manual Hyphenation đi qua từng từ đầu dòng gạch nối được (quy tắc tiếng Anh của BlueOffice, ADR-0011), Yes đặt gạch nối tuỳ chọn (§17.3.3.29) ở điểm chọn, No bỏ qua, hết từ thì báo.
- **Quick Parts**: AutoText ▸ (các khối AutoText + Save Selection to AutoText Gallery), Building Blocks Organizer… (Name / Gallery / Category / Template; Insert, Delete, Edit Properties…), Save Selection to Quick Part Gallery….
- **Menu chuột phải trên chữ**: Search "…" (mở trình duyệt tìm từ / vùng chọn), Read Aloud (đọc từ vùng chọn), Translate (mở trang dịch với chữ chọn), sau Synonyms như đối chiếu.
- **Sort Text › Type**: Text / Number / Date (`Command::SortParagraphsBy`, `bo_edit::sort_by`: số đầu tiên trong đoạn, ngày đầu tiên ISO / d/m/y ở giao diện tiếng Việt, m/d/y ở tiếng Anh, tên tháng tiếng Anh; đoạn không có số / ngày xếp trước).
- **Việc 3 (một phần)**: Shape Styles có nút More mở thư viện Theme Styles 7 màu × 6 mức (Colored Outline … Intense Effect, hình vẽ riêng); hộp Font › Advanced: nhóm OpenType Features mờ khi tài liệu ở chế độ tương thích cũ (compatibilityMode < 14), như ảnh đối chiếu chụp lại.

**Kiểm tra gõ phím (việc 4).** Bản release của vòng so với `out\desktop\bluedoc-native.exe`, big300.docx, 3 lần xen kẽ, WM_CHAR cách 60 ms (đo khi máy đang chạy test cargo song song): vòng 24 (handle + prepare + paint) p50 2,93 / 2,84 / 2,81 ms, p95 3,67 / 3,50 / 3,62 ms; bản cũ p50 3,02 / 3,06 / 2,87, p95 3,57 / 3,74 / 3,56 ms. Dưới 4 ms, p50 không tăng.

Kiểm thử: bo-ui 871 test (mới: `doc_r24_tests` 13 — thu gọn dải lệnh / hiện đè / nút tiêu đề / ^, bút tô sáng, viền chéo, Search / Read Aloud / Translate, Sort theo số, màu gạch chân trong hộp Font, Drop Cap, Hyphenation, Manual Hyphenation, AutoText / Organizer, Shape Styles More, OpenType mờ ở chế độ tương thích, mẫu giàu; `no_dead_menu_entries` và `no_dead_menu_entries_rich` mỗi cái ≈ 8 phút), bo-edit 261 (mới `sort_by` 3), bo-docx `underline_color_round_trip`, bo-layout `underline_color_only_with_an_underline`; clippy pedantic `-D warnings` sạch cho bo-model, bo-docx, bo-edit, bo-layout, bo-render, bo-engine, bo-ui; `pnpm build:wasm` rồi `@blueoffice/platform` / `@blueoffice/editor` / `@blueoffice/i18n` 185/185, 496/496, 5/5; OpenXmlValidator: tệp có `w:u w:val="…" w:color="FF0000"` hợp lệ (0 lỗi). Không có phần tử XML mới khác (viền chéo `tl2br` / `tr2bl` đã ghi từ trước).

Ảnh vòng 114 (đối chiếu trái / trên, BlueDoc phải / dưới): `scratchpad/show/doc-24-01-collapsed-ribbon.png`, `doc-24-02-drop-cap.png`, `doc-24-03-hyphenation.png`, `doc-24-04-drop-cap-tiles.png`, `doc-24-05-collapsed-no-tab.png`; ảnh đối chiếu Font › Advanced chụp lại: `scratchpad/doc24/ref-w24b-fontadv.png`. Bản release: `E:/bo-targets/doc8/release/bluedoc-native.exe`.

Còn lại: Ink Equation (cần nhận dạng chữ viết tay) và View › Macros › Record / Pause vẫn mờ; Ribbon Display Options thiếu Auto-hide Ribbon; Insert Citation › Add New Placeholder…, Language Preferences, căn lề trong Define New Bullet / Number; hộp Building Blocks Organizer chưa có ảnh xem trước khối (bản đối chiếu không chụp vì danh sách có thể chứa khối riêng của chủ máy); Follow Path trong khung chữ, framePr của kiểu vẽ trên trang (bo-layout), Create Link giữa hộp văn bản, Bevel / 3-D Rotation cho chữ, xem trước Change Icon của tệp chọn, các mục ngăn Format (gradient line, mũi tên / cap / join, 3-D depth / material / lighting, góc X/Y/Z, Alt Text, nhiệt độ màu).



## Fidelity round 1 — bố cục trang BlueDoc so với trình soạn thảo đối chiếu (2026-11-17)

Cách đo: 56 tệp .docx — 36 tệp của `tests/corpus/doc` (para, layout, lists, notes, images, sections, tables,
styles, text, fields-03, page-01, phase1-sample) và 20 tệp OOXML viết tay (`gen-01…20`: tiếng Việt căn đều
Times 13 pt giãn 1,5, giãn dòng single / 1,15 / exact / at least, khoảng cách đoạn + contextual, keep / widow,
ngắt section đổi hướng và lề, cột, bảng dài lặp tiêu đề / tách hàng, ô gộp / autofit, danh sách nhiều cấp,
header / footer / số trang, chú thích, tab có dẫn, phông lẫn cỡ, drop cap, text box, ảnh nổi square / tight /
top-and-bottom, mục lục). Bản sao trong scratch được xuất PDF bằng COM trong instance riêng (ẩn, chỉ đọc,
`ExportAsFixedFormat`, không in); BlueDoc xuất PDF bằng `bo-cli convert`. Hai PDF cùng được raster hoá 96 dpi và
trích ký tự bằng `bo-pdfread` (ví dụ mới `cargo run -p bo-pdfread --example pdf_pages -- in.pdf out/ 1.3333`);
ảnh BlueDoc lấy từ `bo-cli render`. Điểm: số trang; tỉ lệ đầu dòng khớp (chuỗi ký tự không khoảng trắng của
hai bên được gióng bằng SequenceMatcher, đầu dòng của bản đối chiếu phải rơi đúng đầu dòng của BlueDoc); tỉ lệ
điểm ảnh lệch (> 64 mức xám) trên trang. Mỗi quy tắc dưới đây được đo trước bằng tài liệu hiệu chuẩn riêng.

| | Số trang khớp | Đầu dòng khớp (TB tệp) | Đầu dòng khớp (theo dòng) | Điểm ảnh lệch TB |
|---|---|---|---|---|
| Trước | 52 / 56 | 89,9 % | 88,6 % | 0,0428 |
| Sau | 56 / 56 | 96,1 % | 96,9 % | 0,0150 |

Sửa (mỗi mục có test trong `crates/bo-layout/tests/word_fidelity.rs` hoặc test đơn vị):
1. **Khoảng cách giữa hai đoạn = max(after, before)**, không cộng (12/6, 6/12, 12/12 pt đều cho 12 pt; như nhau ở
   compat 12 / 14 / 15 / không khai báo). Cả trong ô bảng.
2. **Space before ở đầu trang**: giữ ở đầu tài liệu và trang đầu của section bắt đầu trang mới; bỏ sau ngắt
   trang tự nhiên, ngắt trang cứng và pageBreakBefore.
3. **Hộp dòng** theo `TEXTMETRIC` của GDI: usWinAscent / usWinDescent + external leading
   (`max(0, hhea.lineGap − ((winA + winD) − (hhea.asc − hhea.desc)))`) đặt **trên** ascent; bội số giãn dòng
   thêm khoảng trống **dưới** chữ (trước: trên); Exactly đặt đường cơ sở ở 80 % chiều cao dòng với mọi phông;
   At least thêm khoảng trống phía trên. Caladea (thay Cambria) nhận chiều cao dòng của Cambria 1,1724 em.
   (`FaceInfo::line_metrics`, bo-text.)
4. **Căn đều ở compat 15 được nén khoảng trắng** để giữ chữ cuối trên dòng: nén tối đa min(25 % độ rộng các
   khoảng trắng, (chữ cuối + khoảng trắng trước nó) / 2,85) — đo với từ 1–8 ký tự, 8–24 pt. Tệp compat < 15
   hoặc không khai báo thì không nén; mô hình đọc `compatibilityMode` (`Document::compat_mode`, ghi lại khi lưu).
   gen-01 (tiếng Việt căn đều) 42,9 → 100 %, gen-17 70,6 → 100 %.
5. **pPr của kiểu bảng** (§17.7.6; Table Grid: after 0, single) áp cho đoạn trong ô, dưới kiểu đoạn và định dạng
   trực tiếp.
6. **Hàng bảng chứa viền**: nội dung bắt đầu dưới viền trên, hàng cuối chứa viền dưới (+0,5 pt với sz 4).
7. **Tab phải vượt lề phải** canh tại lề phải (header mẫu tab 6,5" trên dòng 6,27" không còn xuống dòng).
8. **Header trang đầu cao hơn (titlePg)** chỉ đẩy thân trang đầu; mỗi trang dùng header/footer của biến thể của nó.
9. **Bao trên–dưới (top-and-bottom)**: dòng giãn bội số được để phần giãn chạm vào đối tượng, chỉ phần chữ phải
   ở trên (dòng 1,5 Calibri 11 pt nằm trên hộp cách 14 pt); dòng Exactly cần đủ chiều cao.

Ảnh (đối chiếu trái): `scratchpad/show/docfid-01-worst6-before.png`, `docfid-02-spacing-justify-before-after.png`,
`docfid-03-tables-header-before-after.png`, `docfid-04-floats-textbox-dropcap-before-after.png`,
`docfid-05-worst6-after.png`.

10. **Cân bằng cột** trước ngắt section liên tục: các dòng của section trên trang đó được rót lại vào các cột
    cao bằng nhau (trừ khi có ngắt cột đặt chúng); cột không đều rộng hơn vùng chữ giữ nguyên độ rộng (bản đối
    chiếu không co, cột cuối chạy ra lề phải — test cũ của page_layout.rs sửa theo phép đo). gen-06: 3 → 2 trang.
11. **Dấu dẫn tab** chỉ vẽ cho tab tới điểm dừng có dẫn (trước: tab tới điểm giữa vẽ dấu chấm của điểm sau).
    para-03 75 → 100 %.
12. **Bảng AutoFit theo nội dung** (§17.4.53; ô không có độ rộng): cột lấy chiều rộng từ chữ dài nhất và dòng
    không ngắt dài nhất (+ lề ô), chia phần còn lại theo tỉ lệ. gen-08 87 → 100 %.
13. **Chiều cao dòng theo phông của run**, không theo phông dự phòng chỉ cấp glyph thiếu (Caladea thiếu vài glyph
    tiếng Việt khiến dòng Cambria cao thêm 0,5 pt). gen-13: 3 → 2 trang.
14. **Chú thích dài giữ trọn trang có tham chiếu**: dòng thân văn bản sau tham chiếu chuyển sang trang sau khi chú
    thích vừa một trang (chỉ chú thích quá dài mới nối sang trang sau). notes-05 88 → 99 %.
15. **Gạch nối tuỳ ý (§17.3.3.29)** khi hiện dấu định dạng: hiện "¬" và chiếm chỗ như bản đối chiếu; ẩn dấu thì
    không chiếm chỗ, ngắt dòng tại đó vẫn vẽ "-".

Còn lệch (vòng sau): độ rộng glyph Cambria / Calibri Light / Caladea Italic khác (gen-13 76 % đầu dòng);
ký hiệu đầu dòng phông Symbol / Wingdings / Courier New được thay bằng phông có dòng cao hơn (+0,4 pt mỗi dòng ở
gen-09); lề ô trên/dưới (`tblCellMar` top/bottom) chưa có trong mô hình; độ rộng glyph của bản đối chiếu làm tròn
theo lưới 600 dpi (Times 13 pt "n" 6,48 so với 6,50 pt) — chưa mô phỏng; gen-07 tách hàng bảng cuối trang khác một
hàng.

## Dàn trang vòng 2 — BlueDoc so với trình soạn thảo đối chiếu (2026-11-22)

Cùng 56 tệp và cách chấm của vòng 1 (PDF xuất bằng COM trong instance riêng trên bản sao scratch, không in;
BlueDoc `bo-cli convert`; raster 96 dpi + `bo-pdfread`). Mỗi quy tắc được đo trước bằng tài liệu hiệu chuẩn riêng
xuất từ bản đối chiếu (`cal-20-labels`: phông nhãn danh sách; `cal-21-inline`: run phông khác trong dòng;
`cal-22-cellmar`: lề ô trên / dưới).

| | Số trang khớp | Đầu dòng khớp (TB tệp) | Đầu dòng khớp (theo dòng) | Điểm ảnh lệch TB |
|---|---|---|---|---|
| Trước (cuối vòng 1) | 56 / 56 | 96,1 % | 96,9 % | 0,0150 |
| Sau | 56 / 56 | 96,9 % | 98,4 % | 0,0122 |

| Tệp | Đầu dòng trước → sau | Điểm ảnh lệch trước → sau |
|---|---|---|
| gen-06-columns (3 cột không đều) | 84,9 → 100 % | 0,0508 → 0,0152 |
| gen-07-table-split | 90,2 → 92,4 % (mọi dòng cùng trang, lệch ≤ 0,1 pt; phần còn lại là bộ chấm tách cột số) | 0,0689 → 0,0500 |
| gen-09-lists | 92,3 % (bản đối chiếu xuất ký hiệu Symbol thành ô vuông) | 0,0263 → 0,0107 |
| gen-13-mixed-fonts | 76,2 → 98,8 % | 0,0884 → 0,0337 |
| images-04-wrap-square-sides | 91,7 → 100 % | 0,0109 → 0,0062 |
| notes-03 / gen-08 | 100 % | 0,0263 → 0,0109 / 0,0262 → 0,0175 |

Sửa (test trong `crates/bo-layout/tests/word_fidelity.rs`, `crates/bo-text/tests/fonts.rs`,
`crates/bo-docx/tests/page_layout.rs`):
1. **Caladea metric-compatible**: Caladea 1.001 (google/fonts) đóng gói trước đây là thiết kế khác, độ rộng lệch
   Cambria tới 19 % ("1" 0,362 so với 0,554 em; "w" 0,720 so với 0,774). Thay bằng Caladea 1.002 của ChromeOS
   `crosextrafonts-20130214` (Apache-2.0, `assets/fonts/LICENSE-Caladea.txt`): lệch Cambria ≤ 0,0005 em, chiều cao
   dòng của Cambria (win 0,950 / 0,222). Cùng tên tệp, cùng thứ tự FaceId. Carlito vốn khớp Calibri tuyệt đối
   (0 / 162 glyph lệch) — gen-13 76 % là do Caladea.
2. **Đỉnh dòng theo từng run**: max(ascent + external leading) của **một** run (trước: max ascent cộng max leading
   riêng, một run Times 11 pt trong dòng Calibri thêm 0,47 pt). Đo: Times / Arial 11 pt trong dòng Calibri 11 pt
   không đổi dòng; Times 20 pt nâng đỉnh 8,16 pt (= 20 × (0,891 + 0,0425) − Calibri 10,47).
3. **Nhãn danh sách** (§17.9.6 lvlText): phông nhãn nâng đỉnh dòng nhưng descent của nó không hạ đáy dòng (nhãn
   Courier New 20 pt nâng 6,27 pt, đáy giữ nguyên; cùng run đó trong dòng thì đáy hạ 3,0 pt). Symbol / Wingdings /
   Courier New khi không cài (bo-cli, web) giữ chiều cao dòng của chính phông đó (Symbol 1,0054 / 0,2197 em; Wingdings
   0,8989 / 0,2109; Courier New 0,8325 / 0,3003 — đo: Symbol nâng dòng Calibri 11 pt 0,59 pt, Courier New hạ 0,35 pt).
   gen-09: mọi đường cơ sở lệch ≤ 0,2 pt (trước tích luỹ tới +3,1 pt).
4. **Chữ Việt Caladea thiếu** (88 chữ ả ạ ắ … ơ ư): phông dự phòng vẽ glyph nhưng bề rộng theo Cambria — bằng chữ gốc;
   ơ / ư / Ơ / Ư cộng phần móc 0,068 / 0,071 / 0,072 / 0,106 em (nghiêng 0,075 / 0,081 / 0,085 / 0,116 em). Dòng Cambria
   nghiêng tiếng Việt trước trôi 2–5 pt, nay ±0,3 pt suốt dòng (`FontManager::stand_in_advance`).
5. **Tách hàng bảng cuối trang giữ widow / orphan** của đoạn trong ô (§17.3.1.44): dòng đầu đoạn không đứng một mình
   trước chỗ ngắt (cả hàng sang trang), dòng cuối không đứng một mình sau chỗ ngắt. Phần hàng trên trang trước kết thúc
   ngay dưới dòng cuối (viền dưới 761,3 pt như đối chiếu 761,4 pt; trước: tại đáy trang 769,9 pt).
6. **Cột không đều trước ngắt section liên tục**: không dời được dòng sang cột rộng khác — section được dàn lại với đáy
   cột tìm bằng chia đôi (thấp nhất vẫn vừa trang); đoạn chảy sang cột có độ rộng khác được ngắt dòng lại theo cột đó;
   đoạn rỗng mang dấu ngắt section không hạ đáy cột; section sau bắt đầu dưới cột thấp nhất + space after (612,62 pt,
   đối chiếu 612,70 pt).
7. **`tblCellMar` top / bottom** (§17.4.42) có trong mô hình (`TableProps::cell_margin_vertical`), đọc / ghi
   round-trip, cộng vào viền hàng (đo: lề 7,2 / 3,6 pt làm hàng Table Grid cao hơn dòng 0,48 + 10,8 pt; không viền
   10,8 pt).
8. **Bao một phía** (§20.4.3.7 `left` / `right`): không đặt chữ ở phía bị cấm của ảnh kể cả khi dòng đã bị ảnh khác cắt.

Ảnh (đối chiếu trái, BlueDoc trước / sau; bên BlueDoc: đỏ = mực của bản đối chiếu bị thiếu, xanh = mực chỉ BlueDoc có):
`scratchpad/show/docfid-06-baseline-worst6.png`, `docfid-07-caladea-gen13-before-after.png`,
`docfid-08-bullet-lines-gen09-before-after.png`, `docfid-09-unequal-columns-gen06-before-after.png`,
`docfid-10-table-row-widow-gen07-before-after.png`, `docfid-11-gen06-after-columns-paragraph.png`,
`docfid-11b-gen07-split-row-border.png`, `docfid-12-caladea-vn-widths-gen13-before-after.png`,
`docfid-13-one-sided-wrap-images04-before-after.png`, `docfid-14-worst6-after.png`.

Còn lệch (vòng sau): độ rộng làm tròn lưới 600 dpi của bản đối chiếu (mục 4 của brief) chưa mô phỏng — các dòng
Times / Arial / Calibri giờ lệch ≤ 0,3 pt suốt dòng, chưa thấy ngắt dòng nào do làm tròn; cỡ chữ chỉ số trên / dưới
của bản đối chiếu là 0,65 × cỡ làm tròn tới nửa point (8 → 5, 11 → 7, 12 → 8 pt), BlueDoc chưa làm tròn;
layout-01 trang 2: bản đối chiếu cho phần giãn của dòng bội số (dưới chữ) vượt lề dưới, cột trái giữ thêm 2 dòng — thử
áp dụng ở đáy trang thì layout-01 96,0 → 96,5 % nhưng gen-11 (chú thích) 100 → 98,4 %, nên chưa nhận (cần đo riêng
khi trang có chú thích); gen-14 drop cap,
sections-04, images-03 là giới hạn của bộ chấm (chữ hoa thả và chân trang tách đoạn, ảnh không chữ).

## Dàn trang vòng 3 — BlueDoc so với trình soạn thảo đối chiếu (2026-11-22)

Cách chấm như vòng 2 (PDF xuất bằng COM trong instance riêng trên bản sao scratch, không in; BlueDoc
`bo-cli convert`/`render`; raster 96 dpi + `bo-pdfread`). Corpus mở rộng thêm **20 tài liệu văn phòng Việt Nam tự
sinh** (`tests/corpus/doc/office-01..20`, `crates/bo-cli/src/corpus/office.rs`, cả 20 qua OpenXmlValidator): công
văn / quyết định với bảng 2 cột đầu văn bản, "Điều 1." có khoản, tờ trình đánh số I./1./a), báo cáo có mục lục TOC
dẫn chấm, "Trang X/Y", section ngang, hộp văn bản, ảnh trong ô bảng, bảng dài lặp tiêu đề, chú thích cuối trang +
cuối văn bản, Times New Roman / Arial 10–16 pt, bảng lương khổ ngang, bản tin 2 cột, hợp đồng, biên bản, phiếu
đăng ký có dòng dẫn chấm. Bộ chấm thêm chế độ `SCORER=2`: dấu cách / dấu ô ở cuối dòng không kéo dài đoạn chữ (bản
đối chiếu ghi một dấu cách sau dòng cuối mỗi ô, làm hai ô kề nhau dính thành một đoạn chỉ ở phía đối chiếu).

| | Tệp | Số trang khớp | Đầu dòng khớp (TB tệp) | Đầu dòng khớp (theo dòng, SCORER=2) | Điểm ảnh lệch TB |
|---|---|---|---|---|---|
| 56 tệp cũ, trước | 56 | 56 / 56 | 96,9 % | 99,2 % | 0,0122 |
| 56 tệp cũ, sau | 56 | 56 / 56 | 96,9 % | 99,2 % | 0,0118 |
| 20 tệp office, trước | 20 | 20 / 20 | 99,0 % | 99,0 % | 0,0357 |
| 20 tệp office, sau | 20 | 20 / 20 | 99,2 % | 99,1 % | 0,0239 |
| Tất cả, trước → sau | 76 | 76 / 76 | 97,6 % | 99,1 → 99,2 % | 0,0184 → 0,0150 |

Không tệp nào lùi về đầu dòng. Thay đổi theo tệp (đầu dòng, điểm ảnh): layout-01 96,0 → 96,5 %, 0,0280 → 0,0156;
office-10 97,7 → 100 %, 0,0415 → 0,0283; office-17 98,5 → 99,3 %; office-18 0,0926 → 0,0225; office-16 0,0698 →
0,0116; office-19 0,0513 → 0,0209; office-06 0,0439 → 0,0178; office-04 0,0393 → 0,0219; office-20 0,0326 → 0,0171;
notes-03 0,0109 → 0,0069; gen-11 vẫn 100 % (0,0257 → 0,0237); gen-13 0,0337 → 0,0360 (chỉ số trên vẽ khác, vị trí
dòng không đổi).

Sửa (test trong `crates/bo-layout/tests/word_fidelity.rs`; tài liệu hiệu chuẩn `cal-30..36` xuất từ bản đối chiếu):
1. **Dòng giãn bội số ở đáy trang** (§17.3.1.33): phần giãn dưới chữ được vượt lề dưới — chỉ phần chữ phải vừa —
   **trừ khi trang có chú thích**: khi đó cả dòng phải nằm trên vùng chú thích. Đo cal-31 (60 trường hợp, Calibri
   11 pt giãn 1,15 / 1,5; không chú thích, chú thích ở dòng 3, chú thích ở chính dòng cuối): dòng 26 vừa khi chữ còn
   cách lề 1 pt, không vừa khi thiếu 1 pt; có chú thích thì dòng cách 8 pt vẫn sang trang. Giữ được cả layout-01
   (96,0 → 96,5 %) lẫn gen-11 (100 %) — quy tắc vòng 2 bị huỷ vì không phân biệt hai trường hợp này.
2. **Chỉ số trên / dưới** (§17.3.2.42): cỡ = 0,65 × cỡ làm tròn tới nửa point (8 → 5, 9 → 6, 11 → 7, 12 → 8,
   13 → 8,5, 14 → 9, 24 → 15,5 pt — cal-30, 42 dòng Times / Calibri / Arial 8–24 pt); nâng 0,34 em, hạ 0,085 em (trước
   0,33 / 0,14 em); **không làm dòng cao thêm** (phạm vi dòng tính theo cỡ gốc không dịch): trước đây mỗi dòng có chỉ
   số cao thêm 0,1–0,6 pt, 42 dòng trôi 10 pt; nay lệch ≤ 0,15 pt.
3. **Giãn dòng bội số không nhân chiều cao ảnh nội dòng**: dòng = ảnh + (bội số − 1) × dòng đơn của phông (cal-33:
   ảnh 54 pt trong dòng Calibri 11 pt giãn 1,15 / 1,5 / 2 cộng 2,0 / 6,6 / 13,4 pt, trong thân văn bản và trong ô
   bảng; dòng chỉ có ảnh dùng phông dấu đoạn). office-18 (ảnh 3×4 trong bảng) 0,093 → 0,023.
4. **Đoạn rỗng chỉ mang dấu ngắt section trước section liên tục** không chiếm chỗ, khoảng cách hai đoạn quanh nó gộp
   như không có nó (cal-32: 1 → 1, 1 → 2, 2 → 1 cột, có / không space after); dòng của nó không tham gia cân cột.
5. **Cân cột trước ngắt liên tục giữ widow / orphan**: dòng đầu / cuối đoạn không đứng một mình ở chân cột 1 /
   đầu cột 2 (office-16: hai cột khớp từng dòng).
6. **vAlign center / bottom của ô gộp dọc** (§17.4.84, §17.4.85) căn trong cả ô gộp (tiêu đề 2 tầng office-17).
7. **Đoạn phân cách chú thích** (§17.11.23) là đoạn kiểu Normal: space before + một dòng đơn của phông Normal (Times
   New Roman 14 pt, trước 6 pt → 22,1 pt; Calibri 11 pt → 13,4 pt; trước: hằng 12 pt); đường kẻ ở 0,74 × độ cao
   phần trên dòng. office-10: hai dòng cuối đoạn sang trang 3 như bản đối chiếu.
8. **Đoạn kết thúc bằng ngắt trang bỏ space after** của nó: trang sau bắt đầu ngay ở lề (office-04, đề mục lệch
   3 pt trước đây).
9. **Space before của đoạn đầu section trang mới** = before − space after của đoạn cuối section trước, không âm
   (cal-35 / 36: sau 6 / trước 12 pt → 6 pt; 12 / 12 → 0; 0 / 12 → 12). office-06, office-20 (phụ lục ngang).
10. Kiểm tra theo yêu cầu (vòng 9): thân văn bản dưới đầu trang = max(lề trên, khoảng đầu trang + chiều cao đầu
    trang kể cả space after) — cal-34, 8 trường hợp, BlueDoc đã khớp ≤ 0,08 pt; thêm test.

Độ rộng lưới 600 dpi (mục 4 của brief): đo lại trên corpus mới bằng `squeeze.py` (1 475 dòng đều hai bên một
phông: 401 dòng giữ từ cuối bằng cách nén dấu cách, 1 074 dòng đẩy từ xuống). Làm tròn bề rộng từng glyph về 1/600",
1/1440" hay 0,05–0,5 pt đều **tăng** số dòng phân loại sai (5 → 9–79), nên không mô phỏng. Ranh giới "giữ / đẩy"
của dòng đều hai bên nằm trong vùng tỉ lệ (từ cuối) / (phần tràn) 2,86–2,98: TNR 14 pt giữ ở 2,86, TNR 13 pt đẩy ở
2,92–2,97 — chưa tìm ra quy tắc tách được cả hai (còn 3 dòng ở office-04 / 08 / 13, cùng một câu "… định kỳ báo").

Còn lệch: số trang ở chân trang (office-04 / 05 / 20) là giới hạn bộ chấm (khớp vị trí và chữ, khác thứ tự luồng
nội dung PDF); điểm ảnh của bảng dày chữ số (office-09, office-17, gen-07) là khác biệt vẽ chữ, vị trí dòng lệch
≤ 0,1 pt; ranh giới nén dấu cách ở trên.

Ảnh (đối chiếu trái / trên, BlueDoc trước, BlueDoc sau): `scratchpad/show/docfid-15-bottom-margin-layout01-before-after.png`,
`docfid-16-picture-line-spacing-office18-before-after.png`, `docfid-17-section-mark-office16-before-after.png`,
`docfid-18-merged-cell-centre-office17-before-after.png`, `docfid-19-footnote-separator-office10-before-after.png`,
`docfid-20-page-break-space-after-office04-before-after.png`, `docfid-21-section-space-before-office06-before-after.png`,
`docfid-22-two-columns-office16-before-after.png`, `docfid-23-worst6-after.png`.

## Dàn trang vòng 4 — BlueDoc so với trình soạn thảo đối chiếu (2026-11-22)

Cách chấm như vòng 3 (PDF xuất bằng COM trong instance riêng trên bản sao scratch, không in). Corpus thêm **20 tài
liệu văn phòng Việt Nam** (`tests/corpus/doc/office-21..40`, `crates/bo-cli/src/corpus/office2.rs`, cả 20 qua
OpenXmlValidator): hợp đồng "Điều N." đánh số tự động + bảng chữ ký có viền, báo cáo có biểu đồ cột / đường / tròn
và chú thích SEQ, giấy mời viền trang, biên bản họp, CV hai cột có ảnh, đề cương 1. / 1.1. / 1.1.1. gắn Heading,
mục lục có PAGEREF, tham chiếu chéo REF / PAGEREF cache cũ, phương trình, sơ đồ nhóm hình có ảnh dự phòng, hộp văn
bản neo đoạn, bảng dài gộp ô qua trang, trang ngang giữa văn bản, trang đầu khác + chẵn / lẻ, SECTIONPAGES, bảng số
dày Arial 9, tab thập phân, Gantt chữ dọc, tờ khai hàng cao cố định. Bộ chấm `SCORER=3`: đoạn chữ trong vùng đầu /
chân trang (50 pt từ mép trang) xếp sau thân trang ở cả hai phía — số trang ở chân trang không còn bị tính sai do thứ
tự luồng nội dung PDF (office-04 / 05 / 20 / 27 / 35, sections-02 / 04, gen-10 nay 100 %).

| | Tệp | Số trang khớp | Đầu dòng khớp (TB tệp) | Đầu dòng khớp (theo dòng) | Điểm ảnh lệch TB |
|---|---|---|---|---|---|
| 76 tệp cũ, trước → sau | 76 | 76 / 76 | 98,2 → 98,3 % | 99,5 → 99,6 % | 0,0150 → 0,0140 |
| 20 tệp mới, trước → sau | 20 | 20 / 20 | 94,9 → 96,5 % | 96,7 → 98,0 % | 0,0375 → 0,0261 |
| Tất cả | 96 | 96 / 96 | 97,5 → 97,9 % | 98,8 → 99,2 % | 0,0197 → 0,0165 |

Không tệp nào lùi. Theo tệp: office-39 (Gantt) điểm ảnh 0,167 → 0,030; office-31 80,8 → 100 %; office-29 72,9 →
77,8 %, 0,083 → 0,066; office-36 0,076 → 0,047; office-17 0,072 → 0,052; gen-07 0,050 → 0,022; office-04 / 08 / 13 /
27 / 33 / 34 / 37 → 100 %.

Sửa (test trong `crates/bo-layout/tests/word_fidelity.rs`, `features.rs`, `src/math.rs`; hiệu chuẩn `cal-40`, `cal-41`):
1. **Dòng không có chữ lấy cỡ của dấu đoạn** (§17.3.1.29 `w:pPr/w:rPr`, nay đọc vào `ParaProps::mark_run`, XML vẫn
   giữ nguyên): run rỗng 10 pt trong đoạn 13 pt vẫn cao 15 pt, dấu đoạn 20 pt → 23 pt, 8 pt → 9,2 pt; dấu đoạn không
   đổi dòng có chữ (cal-40, 12 trường hợp lệch ≤ 0,17 pt). Ô trống của bảng Gantt.
2. **Giới hạn nén dấu cách của dòng đều hai bên** (§17.18.44 `both`, mục 2 của brief): cal-41 — 1 176 dòng Times New
   Roman 10–16 pt, từ cuối 1–12 chữ, lượng tràn quét quanh ranh giới — một quy tắc phân loại đúng tất cả: giữ từ cuối
   khi (a) tràn ≤ 25 % bề rộng các dấu cách và (b) mỗi dấu cách trong n dấu co ≤ c × mức mỗi dấu cách trong n − 1 dấu
   phải giãn nếu đẩy từ xuống, c ∈ [0,4972; 0,5006) (biên trên từ một dòng TNR 13 pt của office-13), dùng 0,499. Quy
   tắc cũ "tràn ≤ từ cuối / 2,85" là xấp xỉ của (b) với n lớn; ranh giới 2,86–2,98 vòng 3 là do n. Câu "… định kỳ báo"
   lệch ở 9 tệp nay khớp.
3. **Dòng đầu bị hộp / ảnh bao đẩy sang phải vẫn giữ thụt dòng đầu** tính từ mép vùng bao (office-31).
4. **Bảng chế độ 15 bắt đầu ở mép ngoài viền trái** (§17.4.50 tblInd): lưới, viền và chữ trong ô dịch sang phải nửa
   bề rộng viền trái (PDF đối chiếu: viền 0,5 pt phủ 85,1–85,58 pt từ lề 85,05 pt; chữ ô cách lưới + lề ô 0,24 pt).
   Mục 3 của brief: phần lớn điểm ảnh lệch của bảng số dày là độ dịch này (cả cột). Phần còn lại là vẽ chữ: bản đối
   chiếu làm tròn vị trí từng glyph về lưới 1/600" (bước 5,03 / 4,94 pt xen kẽ cho chữ số 5,00 pt của Arial 9) và
   đường cơ sở về bội 0,12 pt; BlueDoc không mô phỏng (không đổi ngắt dòng, lệch ≤ 0,06 pt).
5. **Phương trình** (OMML §22.1): trong dòng (không phải `m:oMathPara`) giới hạn của ∑ đặt bên cạnh như chỉ số
   (0,398 / 0,24 em) bất kể limLoc; vạch phân số ở 0,292 em, tử / mẫu 0,593 / 0,509 em (trong dòng), 0,759 / 0,676 em
   (`oMathPara`); giới hạn ∑ hiển thị cách ≥ 1,50 / 1,27 em; không chèn khoảng quanh toán tử trong chỉ số, phân số
   kiểu chữ nhỏ ("−b±√…" trên tử số); chỉ số cấp hai 84 % (13 → 9 → 7,56 pt); cơ sở là chữ thường không đẩy
   chỉ số (gₜ như aᵢ). Lệch tích luỹ 30 pt → ≤ 1,4 pt. Còn: độ cao phần trên của dòng có phân số trong dòng thấp hơn
   bản đối chiếu ~1 pt (phông Cambria Math khác STIX Two Math).
6. **Trường khi in / xuất PDF** (mục 4 của brief): bản đối chiếu cập nhật SEQ, REF, PAGEREF, DATE khi xuất PDF
   ("Bảng 3 (trang 5)" cache cũ → "Bảng 1 (trang 1)"; SEQ đánh lại; fields-04/05/06, office-28) nhưng **giữ nguyên
   mục lục** cũ. Lệnh `updateFields` có `print: true` (`Session::update_print_fields`, `fields::update_for_print` bỏ
   qua TOC / INDEX / TOA / BIBLIOGRAPHY); `bo-cli convert --to pdf` chạy nó trước khi xuất. PAGE / NUMPAGES /
   SECTIONPAGES đã khớp (office-35 "Phụ lục – trang 1/2").
7. **Khoảng cách cột biểu đồ** (§21.2.2.75 gapWidth) tính theo bề rộng một cột, không theo cụm (office-22: 2 dãy
   219 % / −27 % trong ô 242 px → cột 54 px, cách 16 px, giữa cụm 118 px) — dùng chung cho BlueSheet.

Hiệu năng (mục 5): `cargo bench -p bo-layout` 300 trang 718 ms (trước) → 732 ms (sau, khoảng tin cậy chồng nhau),
sửa một đoạn 26,5 → 26,3 ms; `bo-cli bench` 1 000 trang (bản debug, 2 lần mỗi bản) mở + dàn trang 8 784 / 8 936 ms →
8 939 / 8 177 ms — không lùi.

Còn lệch: chữ trong biểu đồ (phông `a:latin` của txPr chưa dùng, tiêu đề đậm, viền / lưới mặc định khi không có
spPr), sơ đồ nhóm hình office-30 (bộ chấm ghép chữ trong hình khác thứ tự), phương trình (phông toán), gen-14 drop cap
và images-03 (giới hạn bộ chấm). `fuzz_smoke` của bo-engine chạy > 40 phút ở bản debug nên không chạy hết vòng này.

Ảnh (đối chiếu trái, BlueDoc trước, BlueDoc sau): `scratchpad/show/docfid-24-new20-baseline-worst6.png`,
`docfid-25-empty-line-mark-office39-before-after.png`, `docfid-26-equations-office29-before-after.png`,
`docfid-27-wrap-first-indent-office31-before-after.png`, `docfid-28-squeeze-limit-office34-before-after.png`,
`docfid-29-table-border-edge-office36-before-after.png`, `docfid-30-new20-after-worst6.png`.

## Dàn trang vòng 5 — BlueDoc so với trình soạn thảo đối chiếu (2026-11-22)

Cách chấm như vòng 4 (`SCORER=3`, PDF xuất bằng COM trong instance riêng trên bản sao scratch, không in). Hiệu chuẩn
biểu đồ: 13 biến thể của biểu đồ office-22 (chữ 8 / 10 / 14 pt, không tiêu đề, chú giải phải / trên, khung
300 × 200 và 432 × 324 pt, Arial, cột ngang, nhãn số liệu, tiêu đề 18 pt) xuất PDF bằng trình soạn thảo đối chiếu,
toạ độ đọc thẳng từ luồng nội dung PDF (`m` / `l` / `re` / `Tm`); kiểm lại cùng phần XML biểu đồ trong một sổ tính
bằng trình bảng tính đối chiếu (vẽ giống hệt).

| | Tệp | Số trang khớp | Đầu dòng khớp (TB tệp) | Đầu dòng khớp (theo dòng) | Điểm ảnh lệch TB |
|---|---|---|---|---|---|
| Trước → sau | 96 | 96 / 96 | 97,9 → 98,0 % | 99,2 → 99,4 % | 0,0165 → 0,0159 |

Theo tệp: office-22 (biểu đồ) đầu dòng 79,2 → 93,1 %, điểm ảnh 0,0435 → 0,0130; office-29 (phương trình) điểm ảnh
0,0655 → 0,0428. Không tệp nào lùi.

Sửa (test: `crates/bo-sheet/src/chart/elements_tests.rs`, `crates/bo-xlsx/src/chart_format.rs`,
`crates/bo-layout/tests/features.rs`, `crates/bo-ui/src/doc_view.rs`):
1. **Chữ trong biểu đồ** (§21.2.2.216 txPr → §21.1.2.3.7 `a:latin`, §21.2.2.210 title): phông của biểu đồ (Times New
   Roman thay phông thân của chủ đề), tiêu đề đậm và đúng cỡ run tiêu đề — ở cả BlueDoc, BlueSlide và BlueSheet
   (`ChartFormat::font_face`, `title_size`, ghi lại khi lưu).
2. **Định dạng tự động của phần biểu đồ không định dạng** (không `c:spPr` ở vùng biểu đồ, vùng vẽ, trục, đường lưới —
   `ChartFormat::classic`; theo XML nên một tệp hiện giống nhau ở cả ba ứng dụng): chữ đen 10 pt, đường lưới và trục
   đen 0,5 pt (`0 G` / `0.5 w` trong PDF đối chiếu), viền xám `0.537 G` 0,5 pt; nhãn giá trị từ 6,5 pt, cách vùng vẽ
   0,85 em; vùng vẽ cách mép phải 11 pt; nhãn hạng mục có đường cơ sở 1,486 em dưới vùng vẽ, thêm 8,66 pt tới đáy;
   tiêu đề từ 8 pt, dòng 1,15 em, rồi 12 pt (hoặc nửa dòng nhãn + 5,7 pt) tới vùng vẽ; chú giải gọn (ô màu 0,5 em,
   chữ cách 0,72 em, 0,85 em giữa các mục, dải 1,314 em + 9,84 pt; bên phải: cột cách 1,7 em, cách mép 10 pt, cách
   vùng vẽ 15,74 pt; dãy đường có khoá là đoạn 1,93 em); thang giá trị bỏ số 0 khi độ trải < 1/6 giá trị lớn nhất,
   đệm như bảng tính, bước 1 / 2 / 5 × 10ⁿ nhỏ nhất còn chừa một dòng nhãn (1,15 em) giữa hai đường lưới
   (88..96,8 → 82..98 bước 2; chữ 14 pt trên vùng 123 pt → bước 5); đường 2,25 pt; hình tròn bán kính 0,4555 × chiều
   cao vùng, không viền lát; nhãn số liệu đen cỡ chữ biểu đồ (trên cột: đường cơ sở 0,66 em trên đỉnh; trong lát: 0,7
   bán kính, bán kính bớt 0,84 em). Biểu đồ BlueOffice tự tạo ghi vùng vẽ `a:noFill` nên mở lại vẫn giữ giao diện
   BlueOffice.
3. **Dòng có phân số trong dòng thấp ~1 pt** (mục 2 của brief): bản đối chiếu giữ phía trên mực của mỗi run chữ toán
   khoảng MathLeading của phông toán (Cambria Math 0,146 em, ISO/IEC 14496-22 §6.3.6.3): đỉnh dòng 0,80 em trên chỉ số
   "2" (mực 0,674 em), 0,59 em trên tử số "a" (mực 0,47 em); toán tử lớn, căn và ngoặc giãn giữ mực. Đường cơ sở
   office-29 khớp ≤ 0,3 pt tới phương trình (3). Còn: V = V₀(1 + r/100)ᵗ — bản đối chiếu đặt tử số thấp hơn (0,37 em
   thay vì 0,59 em) khi phân số nằm trong cơ sở của chỉ số trên; dòng của BlueDoc cao hơn 2,4 pt.
4. **Trường khi in / xuất PDF trong ứng dụng** (mục 3): BlueDoc native (In, Tệp › In, Xuất PDF, Lưu dạng PDF, công
   cụ `--print`), chuyển Office → PDF của BlueEditor và web (xuất PDF, in, bảng in) chạy `updateFields { print: true }`
   trước — SEQ / REF / PAGEREF / DATE cập nhật, mục lục giữ nguyên — như `bo-cli convert` (`DocView::update_print_fields`
   giữ vị trí cuộn; office-28 "Bảng 3 (trang 5)" → "Bảng 1 (trang 1)").
5. **Hiển thị trên màn hình** (mục 4): cửa sổ BlueDoc native và cửa sổ trình soạn thảo đối chiếu (instance riêng, bản
   sao scratch, PrintWindow) ở 100 % và 150 %, office-01 / 05 / 22, căn theo tương quan mực rồi so từng dòng chữ: vị
   trí dòng và glyph lệch ≤ 1 px (đa số 0) ở cả hai mức; trang rộng hơn 2–3 px ở 100 % (990 px của bản đối chiếu so
   với 993 px = 595,3 pt × 1,667 làm tròn); bảng không viền ở office-01 thấp ~2 px so với màn hình bản đối chiếu (PDF
   hai bên khớp ≤ 0,1 pt — bản đối chiếu làm tròn hàng bảng riêng trên màn hình). Không đổi code.

Kiểm tra (mục 5): bo-sheet, bo-xlsx, bo-pptx, bo-model, bo-layout, test `print_fields` của bo-ui xanh; clippy sạch
(cả bo-ui, bo-native-win); `pnpm build:wasm` (release) + `pnpm --filter @blueoffice/platform test` 185 / 185 (parity
với bo-cli mới). `cargo test --release -p bo-engine` (106 tệp test, -j 2): đang chạy khi ghi mục này.

Ảnh (đối chiếu trái / trên): `scratchpad/show/docfid-31-charts-office22-before-after.png`,
`docfid-32-sheet-chart-classic-before-after.png`, `docfid-33-inline-fraction-lines-office29-before-after.png`,
`docfid-34-screen-office01-100pct.png`, `docfid-35-screen-office05-150pct.png`, `docfid-36-screen-office01-150pct.png`,
`docfid-37-chart-data-labels.png`, `docfid-38-screen-office22-100pct-charts.png`.

## Dàn trang vòng 6 — BlueDoc so với trình soạn thảo đối chiếu (2026-11-22)

Cách chấm như vòng 5 (`SCORER=3`, PDF xuất bằng COM trong instance riêng trên bản sao scratch, không in). Hiệu chuẩn
mới (tài liệu tự sinh, xuất PDF bằng trình soạn thảo đối chiếu, toạ độ đọc thẳng từ luồng nội dung PDF): đường chéo ô
(8 kiểu × 3 ô, ô gộp dọc, ô có tô nền), bảng nổi chồng nhau (14 biến thể vị trí / bề rộng / `tblOverlap`), khung đoạn
(8 khung sz 4–24, space 0–8, có / không bóng; khung `w:frame`), mẫu tô nền (pct5…pct95, sọc, lưới; đoạn / ô / run),
Thiết lập trang (lề gáy, lề đối xứng, lề gáy ở trên, căn dọc trên / giữa / dưới / đều, gấp sách, hai trang một tờ).

| | Tệp | Số trang khớp | Đầu dòng khớp (TB tệp) | Đầu dòng khớp (theo dòng) | Điểm ảnh lệch TB |
|---|---|---|---|---|---|
| Trước → sau | 96 | 96 / 96 | 98,0 → 98,1 % | 99,4 → 99,4 % | 0,0159 → 0,0149 |

Theo tệp (chỉ các tệp đổi; không tệp nào lùi): office-25 (CV) điểm ảnh 0,0423 → 0,0060; gen-16 0,0498 → 0,0101;
office-29 0,0428 → 0,0270 (đầu dòng 77,8 → 79,3 %); para-03 0,0069 → 0,0012; gen-10 0,0260 → 0,0256; office-05
0,0216 → 0,0206.

Sửa (test: `crates/bo-layout/tests/borders_shading.rs`, `page_setup.rs`, `table_tools.rs`, `src/math.rs`,
`crates/bo-docx/tests/reader.rs`, `crates/bo-pdfread/src/render13_tests.rs`):
1. **Đường chéo ô** (§17.4.80 tl2br, §17.4.79 tr2bl): nối hai góc trong của viền ô (đầu đường ở nơi nét viền trên và
   trái kết thúc), qua cả ô gộp dọc; `double` vẽ một nét rộng 3 × bề rộng viền, `thick` 2 ×, nét kép mỏng / dày một
   nét, `dotted` / `dashed` thành nét mảnh 0,14 pt chấm 0,14 / gạch 0,42 pt — như PDF đối chiếu. Màn hình và PDF.
2. **`tblOverlap="never"`** (§17.4.56): bảng nổi chạm bảng nổi đặt trước (một trong hai có `never`) dời sang cạnh
   bảng đó — phía gần hơn còn nằm trong trang, cách `rightFromText` + `leftFromText`, không quay lại hướng đã đi —
   không có chỗ thì xuống dưới bảng đó (`bottomFromText` + `topFromText`), giữ x. Khớp cả 14 biến thể, kể cả chữ chảy
   quanh.
3. **Phân số trong cơ sở chỉ số trên** (office-29, V = V₀(1 + r/100)ᵗ): đo lại thấy tử số vẫn ở 0,59 em; cái lệch là
   chỉ số t — bản đối chiếu đặt t 0,37 em như x², không đẩy lên theo chiều cao phân số. Trong dòng, cơ sở chỉ cao vì
   phân số kiểu chữ không nâng chỉ số trên.
4. **Khung đoạn** (§17.3.1.24 pBdr) làm lại theo số đo: khung chiếm chỗ — viền + `w:space` trên dòng đầu và dưới dòng
   cuối (khung có bóng thêm một bề rộng viền); mép ngoài viền trên ở đỉnh đoạn; mép trong viền trái cách chữ `space`
   + 1,4 pt, viền phải `space` + 1,5 pt; viền trên / dưới chạy giữa hai mép ngoài viền bên nên góc khép kín (trước đây
   các cạnh rời và viền nằm trong lề). 8 khung lệch ≤ 0,1 pt. **Bóng** (§17.18.2 `w:shadow`): dải đen rộng bằng viền
   ngay ngoài viền phải / dưới — dải phải từ mép trong viền trên xuống quá dải dưới; viền đỏ có bóng vẫn bóng đen.
   `w:frame` xuất PDF như viền thường. Model + docx: `Border { shadow, frame }`, `ParaProps::shading_pattern`,
   `CellProps::shading_pattern` (đọc / ghi, kế thừa như run).
5. **Mẫu tô nền** (§17.18.78) trên đoạn, ô, run: bản đối chiếu xuất mỗi mẫu thành ô lặp 8 × 8 điểm 1/600" (0,96 pt) —
   ở mọi mức thu phóng thường đọc thành màu trộn: pct12 / 37 / 62 / 87 là 12,5 / 37,5 / 62,5 / 87,5 %; sọc ngang /
   dọc / chéo và lưới ngang 50 %, lưới chéo 75 %, sọc mảnh 25 %, lưới mảnh 43,75 % (đếm điểm trong ô mẫu).
6. **Thiết lập trang** (mô hình của BlueDoc vòng 13): lề gáy (§17.6.11 `w:gutter`) cộng vào lề trái, hay lề trên với
   §17.15.1.49 gutterAtTop (đầu trang giữ chỗ); lề đối xứng (§17.15.1.57): trang chẵn bắt đầu ở lề phải (lề ngoài),
   đầu / chân trang đi theo; gấp sách (§17.15.1.13) ngược lại (trang lẻ bắt đầu ở lề phải + gáy, trang chẵn ở lề trái);
   căn dọc (§17.6.23): giữa / dưới dời cả thân trang nửa / toàn bộ khoảng trống dưới dòng cuối, đều chia khoảng trống
   cho các khe giữa đoạn. Hai trang một tờ (§17.15.1.65) không đổi bố cục khi xuất.
7. **Mục 5 của brief** (3 tệp tệ nhất tiếp theo): office-25 — khung đoạn (mục 4); gen-16 — hình bao vuông neo theo
   đoạn mà đáy vượt lề dưới (1 pt) kéo đoạn neo sang trang sau như bản đối chiếu; office-17 / 36 / 09 (bảng số dày) —
   phần lệch còn lại là khử răng cưa khác nhau giữa hai bộ dựng ảnh (vị trí glyph lệch ≤ 0,13 pt), không sửa.
8. **BlueReader** (`bo-pdfread`, cũng là bộ dựng ảnh đối chiếu của bộ chấm): mẫu lát quá nhiều ô (> 4 000) trước đây
   thành xám phẳng — đoạn "đỏ trên vàng" hiện xám; nay ô mẫu là một ảnh thì tô màu trung bình của ảnh, và ô mẫu nhỏ
   hơn hai điểm ảnh thiết bị (`min_line`) cũng tô màu trung bình thay vì lát từng ô (hết vân moiré).

Còn: mẫu sọc / lưới trên màn hình (bản đối chiếu dùng ô 8 × 8 điểm ảnh thiết bị khi hiển thị) cần lệnh tô mẫu trong
bo-render + Direct2D / PDF / canvas — vòng sau; các đoạn liền nhau cùng khung chưa gộp thành một khung (viền
`between`); một từ đơn trong khúc dòng đều hai bên cạnh hình (gen-16 "nhằm") bản đối chiếu đẩy sát phải; office-30
(chữ trong hình — giới hạn bộ chấm), gen-14 (drop cap), images-03.

Kiểm tra (mục 6): `cargo test --release -p bo-engine` (108 tệp test, `fuzz_smoke` bỏ qua) — 1 074 test qua; ảnh chụp
insta biểu đồ (`chart_elements`, `doc_charts`, `slides`) cập nhật theo giao diện tự động của biểu đồ vòng 5 (đã
xem: chỉ phần biểu đồ đổi); còn đỏ `editing::mouse_keyboard_undo_find_clipboard` (dán "hai" thành " hai" — cắt dán
thông minh của bo-edit từ vòng BlueDoc trước, không thuộc vòng này). `cargo test -p bo-cli` 46 / 46 (ảnh mẫu văn bản
và corpus slide biểu đồ sinh lại, 5 tệp pptx qua OpenXmlValidator); bo-layout (gồm ảnh chụp insta, không đổi), bo-docx,
bo-model, bo-render, bo-pdfread (202) xanh; clippy sạch; `pnpm build:wasm` (release) + `pnpm --filter
@blueoffice/platform test` 185 / 185. Tệp khứ hồi có đường chéo / bóng / mẫu tô nền qua OpenXmlValidator.

Ảnh (đối chiếu trái, BlueDoc trước, BlueDoc sau): `scratchpad/show/docfid-39-cell-diagonals.png`,
`docfid-40-tbloverlap-never.png`, `docfid-41b-box-shadow-frame-corners.png`, `docfid-42b-shading-patterns-fixed-reader.png`,
`docfid-42c-shading-patterns-size-rule.png`, `docfid-43-page-setup-mirror-gutter-valign.png`,
`docfid-44-office25-cv-paragraph-boxes.png`, `docfid-45-gen16-picture-moves-paragraph.png`.

## Dàn trang vòng 7 — BlueDoc so với trình soạn thảo đối chiếu (2026-11-23)

Cách chấm như vòng 6 (`SCORER=3`, PDF xuất bằng COM trong instance riêng trên bản sao scratch, không in). Hiệu chuẩn
mới: mẫu tô nền trên màn hình (36 mẫu × 4 cặp màu, cửa sổ đối chiếu ở 100 % / 200 %, PrintWindow), khung đoạn liền
nhau (gb-a … gb-j: 3 đoạn cùng khung, `w:between`, khoảng cách đoạn, thụt lề / cỡ viền khác, chỉ tô nền, chỉ viền
bên), một từ trong khúc dòng cạnh hình (sw-a … sw-g), hình mờ chữ do chính trình soạn thảo đối chiếu tạo
(`AddTextEffect` trên tài liệu mới trong scratch, có / không `trim`, xoay 0° / 315°), khoảng cách ô (cs-a … cs-f).

| | Tệp | Số trang khớp | Đầu dòng khớp (TB tệp) | Đầu dòng khớp (theo dòng) | Điểm ảnh lệch TB |
|---|---|---|---|---|---|
| Trước → sau | 96 | 96 / 96 | 98,06 → 98,17 % | 99,36 → 99,44 % | 0,01491 → 0,01486 |

Theo tệp (không tệp nào lùi): layout-02 94,8 → 100 % (0,0186 → 0,0160), gen-20 96,7 → 100 %, notes-05 98,6 → 100 %,
gen-16 0,0101 → 0,0100.

Sửa (test: `crates/bo-layout/tests/borders_shading.rs`, `word_fidelity.rs`, `page_design.rs`, `table_tools.rs`,
`features.rs`, `src/charfx.rs`, `src/hyphen.rs`; `crates/bo-raster`, `crates/bo-gpu-win` — ô mẫu đúng điểm ảnh thiết bị,
cả vẽ theo dải):
1. **Mẫu tô nền trên màn hình** (§17.18.78): bản đối chiếu vẽ mẫu bằng ô 8 × 8 *điểm ảnh thiết bị* neo ở góc trang,
   không đổi theo thu phóng (100 % và 200 % giống hệt); nhiều mức dùng chung một mẫu chấm (pct10 / 12 / 15, pct35 / 37,
   pct40 / 45, pct50 / 55, pct60 / 62 / 65, pct85 / 87, pct90 / 95); sọc chu kỳ 4 điểm ảnh. Riêng mẫu phần trăm màu
   tự động trên nền tự động hiện thành xám phẳng (pct5 = 242, pct50 = 127). Lệnh display list mới `FillPattern` (sau
   `FillRect` màu trộn): Direct2D (bitmap brush, nearest, neo theo gốc trang kể cả vẽ theo dải), bo-raster (pattern
   tiny-skia); PDF / canvas web / SVG giữ màu trộn như bản xuất của đối chiếu; in xám / đen trắng đổi màu mẫu.
2. **Đoạn liền nhau cùng khung** (§17.3.1.24): cùng viền và cùng thụt lề → một khung: chỉ một viền trên / dưới, viền
   bên và tô nền chạy qua khoảng cách giữa đoạn; `w:between` nằm *sau* khoảng cách, cách chữ `space` ở cả hai phía
   (đoạn trên thêm `space`, đoạn dưới thêm bề rộng nét + `space`). Thụt lề hoặc cỡ viền khác → khung riêng. Đoạn chỉ có
   tô nền cũng nối tô nền. Tô nền rộng tới mép trong của viền (`space` + 1,4 / 1,5 pt; không viền 1,44 / 1,57 pt). 10
   tệp hiệu chuẩn: đường cơ sở lệch ≤ 0,12 pt, viền / tô nền ≤ 0,05 pt.
3. **Một từ trong khúc dòng đều hai bên cạnh hình** (gen-16 "nhằm"): khúc bắt đầu ở mép hình chứa một từ → từ sát
   phải (khúc ở lề trái giữ trái). Từ rộng hơn mọi khúc cạnh hình nhưng vừa cột → xuống dưới đáy hình, không bị cắt
   ("internationalisation" 88 pt bên khúc 85 pt).
4. **Hình mờ chữ** (VML textpath): đo trên bản đối chiếu tự tạo — có `trim="t"` thì mực chữ lấp đúng khung (khớp
   tuyệt đối); không `trim` (BlueOffice ghi kiểu này) thì bề rộng = advance, chiều cao em = chiều cao khung, đường cơ
   sở cách đỉnh 0,9745 × ascent / (ascent + descent) (Calibri 0,731, TNR 0,784, Arial 0,788; lệch ≤ 1 pt với phông
   thay thế). `TextPath::trim` đọc / ghi lại. Còn: hình mờ *xoay* của đối chiếu lệch dọc vài pt (2–12 pt tuỳ khung) so
   với tâm lề — chưa rõ quy tắc.
5. **3 tệp tệ tiếp theo**: layout-02 — gạch nối un-der-stand-ing, in-de-pend-ent (điểm ngắt trong tiền tố); notes-05
   — số chú thích chân trang chỉ theo footnotePr của section (đối chiếu bỏ qua numFmt / numStart toàn văn bản: "1"
   chứ không "III"); gen-20 — đường dẫn ngắt *trước* dấu "/". (gen-09: ký hiệu đầu dòng vùng riêng bị bộ chấm bỏ,
   không phải lệch dàn trang; office-17 / 36 / 09 như vòng 6.)
6. **Khoảng cách ô** (§17.4.44 tblCellSpacing, yêu cầu thêm của chủ dự án): khung viền bảng bao ngoài; ô cách khung
   và cách nhau 2 × spacing (ngang và dọc); ô chia phần còn lại theo tỉ lệ cột lưới; mỗi ô tự vẽ đủ 4 viền và tô nền
   riêng. 6 bảng hiệu chuẩn: đường cơ sở ≤ 0,08 pt, mép ô ≤ 0,3 pt.

Kiểm tra vòng 7: bo-layout (17 tệp test, gồm ảnh chụp insta — không đổi) xanh trên cây đã gộp
`work/desktop-performance` (83cb5178, không xung đột), `cargo check --workspace --exclude bo-desktop --tests` sạch;
bo-gpu-win (gồm `incremental`), bo-raster, bo-render, bo-pdf, bo-text, bo-docx, test thiết kế bo-edit xanh;
`cargo test -p bo-cli` 46 / 46; clippy sạch (bo-layout, bo-render, bo-raster, bo-pdf, bo-gpu-win, bo-engine, bo-ui,
bo-pdfread, bo-docx, bo-model, bo-edit). **Chưa chạy xong**: `cargo test --release -p bo-engine`, `pnpm build:wasm` +
`pnpm --filter @blueoffice/platform test` — tiến trình bị dừng do máy thiếu bộ nhớ, cần chạy lại.
Còn: gộp khung đoạn trong ô bảng / đầu trang (stack_blocks), vị trí dọc hình mờ xoay, mẫu tô nền trên canvas web,
khoảng cách ô theo `tblPrEx` / kiểu bảng / `pct`, ô gộp dọc trong bảng có khoảng cách ô.

Ảnh (đối chiếu trái, BlueDoc trước, BlueDoc sau): `scratchpad/show/docfid-46-shading-patterns-screen-100.png`,
`docfid-46b-shading-patterns-zoom4x.png`, `docfid-46c-shading-patterns-screen-200.png`,
`docfid-47-grouped-boxes-between.png`, `docfid-48-grouped-boxes-shading.png`,
`docfid-49-single-word-beside-picture.png`, `docfid-50-watermark-notrim.png`, `docfid-51-watermark-trim-rotated.png`,
`docfid-52-cell-spacing-grid.png`, `docfid-53-cell-spacing-shaded.png`.

## Dàn trang vòng 8 — BlueDoc so với trình soạn thảo đối chiếu (2026-11-23)

Cách chấm như vòng 7 (`SCORER=3`, PDF tham chiếu của vòng 7, 96 tệp). **Không xuất được PDF đối chiếu mới** trong
vòng này: từ ~14:00 trình soạn thảo đối chiếu (instance COM riêng, ẩn hay hiện thu nhỏ) treo ở `SaveAs2` /
`ExportAsFixedFormat` dù tệp nằm ở scratch hay ổ E:, dù máy in mặc định là máy mạng (không phân giải được tên) hay
"Microsoft Print to PDF" (chủ dự án cho đổi tạm); `Documents.Add`, tô nền và `WordOpenXML` vẫn chạy — nên XML tô nền
trang lấy từ chính trình đối chiếu (`WordOpenXML`), còn ảnh đối chiếu của hiệu ứng tô nền để vòng sau.

| | Tệp | Số trang khớp | Đầu dòng khớp (TB tệp) | Đầu dòng khớp (theo dòng) | Điểm ảnh lệch TB |
|---|---|---|---|---|---|
| Trước → sau | 96 | 96 / 96 | 98,17 → 98,31 % | 99,44 → 99,6 % | 0,01486 → 0,01480 |

Theo tệp (không tệp nào lùi): gen-14 (drop cap) 90,0 → 100 % (điểm ảnh 0,0108 → 0,0088), layout-01 (drop cap + cột)
96,5 → 99,1 % (0,0156 → 0,0112), office-32 (ô gộp dọc qua trang) 98,8 → 100 %.

Sửa (test: `crates/bo-docx/tests/page_fill.rs`, `src/page_fill.rs`, `crates/bo-layout/src/page_fill.rs`,
`tests/markup.rs`, `borders_shading.rs`, `page_layout.rs`, `features.rs`, `crates/bo-render/src/page_fill.rs`,
`crates/bo-engine/tests/page_fill.rs`, `crates/bo-ui/src/doc_fill18.rs`, `doc_fill18_tests.rs`):
1. **Hiệu ứng tô nền trang** (Design › Page Color › Fill Effects; §17.2.1 background + VML `v:background` / `v:fill`,
   Part 4 §19.1.2.2, §19.1.2.5): model `DocDesign::background_fill` (`PageFill`: kiểu gradient / gradientRadial /
   tile / pattern / frame, `color2` hay công thức `fill darken(n)` / `fill lighten(n)`, góc, `focus`, `focusposition`,
   `colors` của mẫu sẵn, ảnh, `o:title`, khoá tỉ lệ); đọc / ghi khứ hồi (giữ nguyên văn khi không đổi; khi sửa ghi
   lại VML với quan hệ ảnh); dàn trang `PageDecor::fill`; display list: chuyển màu tuyến tính theo góc VML (0 = trên
   xuống, −90 = trái sang) trải hết trang theo hướng đó, `focus` đặt màu 2 (100 % cuối, 0 % đầu, giữa thì đối xứng, âm
   thì đổi màu), chuyển màu "radial" là hình chữ nhật đồng tâm quanh điểm focus (96 dải), kết cấu = ảnh lát theo độ
   phân giải của ảnh (pHYs / JFIF / BMP, mặc định 96 dpi; ảnh quá nhỏ gộp ô để ≤ 4 096 ô mỗi trang), hoa văn = ảnh
   GIF / BMP 8 × 8 hai màu (giải mã LZW / BMP tự viết) → hoa văn điểm ảnh thiết bị trên màn hình như tô nền đoạn, màu
   trộn trong PDF, ảnh = kéo giãn cả trang. Engine `setPageFill` (một bước hoàn tác, ảnh thêm vào media; ảnh hoa văn
   giữ định dạng). Hộp thoại **Hiệu ứng tô nền** (`doc_fill18.rs`) bốn thẻ Chuyển màu / Kết cấu / Hoa văn / Ảnh: một
   màu (tối ↔ sáng), hai màu, mẫu sẵn của BlueOffice; 6 kiểu chuyển màu × 4 biến thể vẽ thật; 25 kết cấu tự sinh của
   BlueOffice; 48 hoa văn với màu hoa văn / nền; Chọn ảnh… / Kết cấu khác… qua hộp chọn tệp của host; ô Mẫu; mở lại
   đúng thẻ của hiệu ứng đang có. Trước đây tài liệu có hiệu ứng tô nền mất cả màu trang (`v:background` lồng bên trong
   ghi đè). Ảnh PNG phóng to lấy mẫu bicubic (màn hình vốn là Direct2D cubic); PDF giữ `/Interpolate false` như mọi
   ảnh trong 12 / 12 PDF đối chiếu có ảnh.
2. **Tuỳ chọn Theo dõi thay đổi nâng cao** (phần cần dàn trang): chèn / xoá đậm, nghiêng (đổi mặt chữ trước khi định
   hình); xoá dạng dấu mũ / dấu #: đoạn bị xoá thay bằng một ký hiệu ^ / # màu xoá; định dạng (gạch chân, gạch kép, gạch ngang,
   gạch ngang kép, đậm, nghiêng, chỉ màu) với màu riêng; di chuyển (theo dõi hay không, kiểu và màu từ / tới); vạch
   thay đổi bên phải. `setMarkup` nhận `fmtMark`, `fmtColor`, `trackMoves`, `moveFromMark`, `moveToMark`,
   `moveFromColor`, `moveToColor`, các giá trị `bold` / `italic` / `caret` / `hash`, `changedLines: "right"`.
   Chưa làm: màu tô ô bảng chèn / xoá / gộp / tách theo tuỳ chọn (cần đo bản đối chiếu).
3. **Khung đoạn gộp trong ô bảng, đầu / chân trang, chú thích** (`stack_blocks`): như thân văn bản vòng 7 — một khung,
   đường `between`, viền bên và tô nền chạy qua khoảng cách đoạn.
4. **Hoa văn tô nền trên canvas web** (§17.18.78): ô 8 × 8 điểm ảnh thiết bị neo ở góc trang (`createPattern` trên
   OffscreenCanvas), giữ màu trộn khi không vẽ được.
5. **3 tệp tệ tiếp theo**: gen-14 / layout-01 — chữ thả (§17.3.1.11) đặt dòng riêng của nó (giãn dòng chính xác,
   `w:position`) từ đỉnh đoạn mà nó thả vào, không phải đường cơ sở dòng thứ `lines`; chữ cao hơn `lines` dòng giữ
   chữ bên cạnh tới đáy dòng của nó; chữ thả lề neo theo văn bản (`hAnchor="text"`, `FrameProps::text_anchor` mới)
   đứng ở mép chữ như chữ thả thường; dòng chữ thả ghi sau chữ của trang (thứ tự nội dung như bản đối chiếu); đoạn
   chảy sang cột rộng hơn được ngắt dòng lại kể cả khi vùng bao của chữ thả phía trên còn trên trang. office-32 — ô gộp
   dọc căn giữa kéo sang trang sau: nội dung căn trong phần ô ở trang này (trước: căn trên cả chiều cao ô gộp, rơi
   xuống dưới đáy trang, không thấy).

Còn: vị trí dọc hình mờ xoay — dữ liệu vòng 7 cho thấy với `trim` hộp mực đúng cỡ nhưng dịch (a, −a) trong khung hình
(tức lên trên 1,41·a: 2,2 / 5,9 / 12,1 pt cho wm-a / c / d), không `trim` thì không — cần thêm mẫu từ trình đối chiếu;
ảnh đối chiếu cho hiệu ứng tô nền và đo màu / dải chuyển màu (sigma) thật; kiểm vị trí ký hiệu ^ / # với bản đối chiếu;
màu tô ô theo dõi thay đổi trong bảng.

Kiểm tra vòng 8: bo-layout (gồm ảnh chụp insta, không đổi), bo-docx, bo-model, bo-render, bo-raster, bo-gpu-win (`incremental`),
`cargo test -p bo-cli` 46 / 46, test Hiệu ứng tô nền của bo-ui, test bo-engine `page_fill` / `page_design` / `markup` / `print_job` / `collab_objects` (debug, 41 test),
canvas-host 57 / 57 + `tsc`; clippy sạch (bo-layout, bo-render, bo-raster, bo-docx, bo-model, bo-edit, bo-engine, bo-ui).
`cargo test --release -p bo-engine`, `pnpm build:wasm` (release) + `pnpm --filter @blueoffice/platform test`: chạy trên cây
đã gộp vào `main` (một lần build release chung, theo kế hoạch của main). Xuất PDF đối chiếu ngừng được cả vòng (xem đầu mục).

Ảnh (đối chiếu trái, BlueDoc trước, BlueDoc sau; tô nền: trước | sau, chưa có cột đối chiếu):
`scratchpad/show/docfid-54-page-fill-effects-gallery.png`, `docfid-55-picture-fill-smoothing.png`,
`docfid-56-drop-caps-layout01.png`, `docfid-57-drop-caps-gen14.png`, `docfid-58-merged-cell-across-pages-office32.png`.

## Dàn trang vòng 10 — khung đoạn, hộp văn bản liên kết, màu ô theo dõi thay đổi (2026-11-29)

Đo trình soạn thảo đối chiếu bằng phiên COM riêng (mở chỉ đọc bản sao trong scratch), `Range.Information(5/6)`
(lượng tử 0,6 pt), `Frames`, `Shapes`, ảnh `PrintWindow` ở zoom 100 % / 125 % DPI. Không dùng phím / chuột thật.
Mẫu sinh bằng python-docx trong scratch (`l10/genstyle.py`, `gentb.py`, `gencells.py`, `gentext.py`). Ảnh
(đối chiếu trái, BlueDoc phải): `scratchpad/show/doclayout-10-01…21-*.png`.

1. **Sửa thuộc tính khung ghi lại XML** (§17.3.1.11 framePr). `bo-docx` ghi `w:framePr` từ `FloatingFrame`: giữ
   nguyên văn phần tử nguồn khi các thuộc tính mô hình còn trùng (kể cả thứ tự), khi khác thì ghi các thuộc tính mô
   hình và giữ thuộc tính mô hình không có (`w:anchorLock`, `w:dropCap="none"`, `w:lines`…). Lệnh mới
   `formatParagraph {kind:"frame", frame}` (Format Frame; `null` bỏ khung cùng phần tử nguồn); Clear / Reset
   Formatting bỏ khung. Test `crates/bo-engine/tests/frames10.rs` (mở → sửa → dàn trang → lưu → mở lại, hoàn tác,
   bỏ khung, giữ XML nguồn khi chỉ sửa chữ, khung mới). Tệp đã sửa và lưu (khung 108 × 72 pt, x 4320, y 360,
   `notBeside`, vSpace 120) mở trên đối chiếu: khung (216, 90), dòng thân 1 ở 72, dòng 2 ở 168 (đáy khung + vSpace),
   dòng 3 ở 179,35; BlueDoc 216 / 90 / 72 / 168 / 179,5 (ảnh 01).
2. **framePr trong kiểu đoạn**. Kiểu có khung 1 inch và kiểu kế thừa: FrameMarker (72, 72), chữ thân cạnh khung từ
   x 154,2 — BlueDoc vốn dàn theo thuộc tính đã giải. Hai đoạn cùng kiểu hoặc kiểu + khung trực tiếp cùng giá trị
   chung một khung (đoạn 2 thấp hơn 13,8 pt). **framePr trực tiếp chỉ có `w:w` + `w:wrap` trên khung kiểu đặt bằng
   `w:x` / `w:y` theo trang giữ vị trí của kiểu** (khung 150 pt ở 216, 144): framePr kế thừa theo từng thuộc tính;
   BlueDoc trước đó thay cả khung → nay `FloatingFrame::inherit` (ảnh 02–04).
3. **Khung còn lại vòng 9**: khung header / footer neo trang / lề trước đó chạy như đoạn thường, đẩy chữ header; đối
   chiếu: kiểu `w:x` 7200 / `w:y` 360 theo trang → (360, 18), HeadBody vẫn ở 36; neo lề x 1440 / y −360 → (144, 54);
   footer `xAlign=center` trang + `yAlign=bottom` lề → x 256, dòng y 706, chữ footer y 742. BlueDoc: `Stack::placed`
   + `placed_shifts` (cùng công thức thân văn bản), cùng số (ảnh 05, 06). Khung trong ô bảng neo trang / lề: đối chiếu
   giữ trong luồng của ô — BlueDoc vốn vậy, thêm test (ảnh 10). Viền phức tạp (pBdr đủ cạnh + between + bar): đối
   chiếu một hộp có đường between, không vẽ bar, đoạn 2 thấp hơn 16,7 pt; BlueDoc trước đó hộp của đoạn đầu quanh
   cả khung, không between, đoạn 2 thấp hơn nữa → nay `regroup` + vẽ từng phần hộp (ảnh 07). Ảnh nổi trong khung:
   đối chiếu đặt theo cột và theo `w:y` của khung tính từ mép trên trang (offset 20/20 pt → (92, 20) khi không có
   `w:y`, (92, 92) khi `w:y` 1440), không chữ nào bao quanh; BlueDoc trước đó đặt ở góc khung và cho chữ khung bao
   quanh → nay như đối chiếu (ảnh 08, 09).
4. **Hộp văn bản liên kết**: bề rộng khác nhau (100 / 300 / 180 pt; hai đoạn qua ba hộp) — đối chiếu ngắt lại dòng
   theo từng hộp; BlueDoc trước đó giữ ngắt dòng của hộp đầu. Nay `stack_linked_story`: story dàn ở bề rộng lớn
   nhất với vùng hẹp (`WrapZone` qua `Ctx::story_zones`) theo hộp mà mỗi dòng sẽ vào, điểm bắt đầu các hộp tìm lại
   bằng chính phép rót (`pour_plan`) đến khi ổn định; khoá cache đoạn có kích thước các khung. Ngắt dòng trùng từng
   dòng (ảnh 11, 12). Hộp xoay trong chuỗi (hộp 2 xoay 30°, hộp 1 xoay 20°): BlueDoc trước đó bỏ cả chuỗi; nay dòng
   xoay theo khung chứa nó (ảnh 13, 14). Chữ dọc với chiều cao hộp khác nhau: cột ở hộp 2 ngắt theo hộp 2 (ảnh 15).
   Hiệu ứng chữ (đậm đỏ gạch chân tô sáng sang hộp 2): mục tô sáng / gạch chân đi theo dòng (`story_items`); tô
   sáng trong hộp có nền trước đó bị nền hộp che (lớp Back) → nay cùng lớp với hộp (ảnh 16). Dấu cách cuối dòng ngắt
   tự động không tô sáng, không gạch chân (đối chiếu, cả thân văn bản) — BlueDoc trước đó kéo qua (ảnh 17).
5. **Hộp `wrap="none"`**: đối chiếu nới rộng hộp theo dòng dài nhất (giữ mép trái), giữ chiều cao và cắt dòng tràn;
   spAutoFit cao theo chữ. BlueDoc khớp từ vòng 9, không sửa (ảnh 18–20).
6. **Ô theo dõi thay đổi trong bảng** (All Markup): ô chèn #E1F2FA, xoá #FCE6F4, gộp #FEF4DE (`cellMerge` có
   `w:vMerge`), tách #FCE3D0 (chỉ `w:vMergeOrig`), tô cả ô, không gạch chéo; mỗi ô một bóng "Inserted Cells" /
   "Deleted Cells" / "Merged Cells" / "Split Cells", thanh bóng và đường nối màu #70B7ED / #EF70BC / #E5B030 /
   #C77840; chỉ có thanh thay đổi xám của markup (x 34,8 pt, như thanh của chữ thay đổi), không có thanh riêng của
   bảng. BlueDoc trước đó tô nhạt màu tác giả, gạch chéo ô xoá, thêm thanh đỏ màu tác giả cạnh bảng, không có bóng
   cho ô chèn / xoá. Nay `CELL_HIGHLIGHT` + `MarkFilter::cell_colors` (`setMarkup` nhận `cellInsColor` /
   `cellDelColor` / `cellMergeColor` / `cellSplitColor`), `Mark::color` cho bóng theo loại (ảnh 21; test
   `crates/bo-engine/tests/cells10.rs`, `crates/bo-layout/tests/layout10.rs`).

Còn lại: đường nối bóng của ô bắt đầu ở đầu chữ trong ô (đối chiếu: mép phải hàng); thanh thay đổi của BlueDoc đứng
cách chữ 12 pt (x 60 pt) trong khi đối chiếu ở x 34,8 pt cho cả chữ lẫn ô — cần đo lại riêng; ảnh vùng markup của
bảng chỉ so được trong app native (bo-cli render không vẽ vùng markup).

Kiểm tra vòng 10: `cargo test -p bo-layout -p bo-docx -p bo-model -p bo-edit` (gồm ảnh chụp insta, không đổi),
bo-engine `frames10`, `cells10`, `markup` (lib); clippy sạch (bo-layout, bo-docx, bo-model, bo-edit, bo-engine).

## Dàn trang vòng 11 — vùng markup, Transform, hiệu ứng ảnh, hình mờ xoay (2026-11-29)

Đo trình soạn thảo đối chiếu bằng phiên COM riêng (bản sao trong scratch, mở chỉ đọc), ảnh `PrintWindow` ở 125 % DPI
và bản xuất PDF của chính nó (đường vẽ đọc bằng PyMuPDF). Mẫu hiệu ứng do chính đối chiếu dựng qua mô hình đối tượng
(`AddTextbox`, `AddPicture`, `Reflection`, `AutoShapeType`, `PictureEffects.Insert`, `AddTextEffect` như lệnh Watermark)
rồi lưu trong scratch; Transform đặt bằng sửa `a:prstTxWarp` trên tệp đối chiếu đã lưu. Không dùng phím / chuột thật.
Tuỳ chọn ứng dụng `RevisedLinesMark` chỉ đổi tạm trong phiên riêng và đã đặt lại (3). Ảnh (đối chiếu trái, BlueDoc
phải): `scratchpad/show/doclayout-11-01…10-*.png`.

1. **Thanh thay đổi** (§17.13.5): đối chiếu đặt thanh trong lề, cách mép chữ `min(lề / 2, 36 pt)`, không phụ thuộc thụt
   lề, ô bảng hay thu phóng (100 / 120 %). Lề trái 36 / 48 / 54 / 60 / 66 / 72 / 90 / 108 / 144 pt → mép trái thanh
   16,8 / 22,8 / 25,8 / 28,8 / 31,8 / 34,8 / 52,8 / 70,8 / 106,8 pt (2 px = 1,2 pt); Right border: lề phải 108 / 36 pt →
   538,8 / 592,8 pt; Outside border (lề không đối xứng): bên trái ở mọi trang. BlueDoc trước đó: mép chữ − 12 pt (60 pt).
   Nay `bo_layout::change_bar_x` từ lề của section (`text_edges`: gutter, lề đối xứng trang chẵn) qua
   `page_markup_with`; app native đo 16,8 / 34,8 / 70,8 pt. Màu thanh All Markup đối chiếu #A4A4A4 (BlueDoc #595959) →
   sửa; thanh chạy từ đỉnh dòng tới đỉnh dòng kế (gồm khoảng sau đoạn: đối chiếu 96,0…121,2, BlueDoc trước 96,6…111,6,
   nay 96,6…121,2; `gap_below`); hàng bảng chỉ cao bằng hàng. Host vẽ thanh Right border bị lật hai lần (ra lề trái) →
   sửa (`doc_markup6`). Ảnh 01–03, 02b.
2. **Bóng của ô bảng**: đường nối nét đứt màu theo loại đi từ góc trên phải của hàng (BlueDoc trước: đầu chữ trong ô),
   ngang 15 pt rồi xiên tới mép bóng 5,4 pt dưới đỉnh bóng; tác giả và nhãn "Inserted Cells"… in Segoe UI đậm 700; chữ
   cách thanh bóng 8 pt; bóng đầu bắt đầu 21,6 pt trên đỉnh hàng (`Mark::cell`, `Balloon::rise`, `row_right`). Ảnh 04
   (trước), 09 (sau). Ảnh native chụp với `BLUEOFFICE_HIDE_SPELLING=1` (đối chiếu tắt kiểm tra chính tả).
3. **Transform** (§20.1.9.19 prstTxWarp): các kiểu bao (Wave, Inflate, Triangle, Slant, Chevron, Deflate, Can, Fade,
   Curve, Double Wave, Stop, Plain) khớp sẵn. Follow Path (Arch, Arch Down, Circle, Button): đối chiếu giữ cỡ chữ, chữ
   chạy dọc đường từ điểm đầu theo căn lề, không kéo giãn hết đường; Button một dòng đi theo cung trên. BlueDoc trước
   đó kéo chữ phủ cả đường và phóng cao chữ; nay `TextWarp::warp_segs_natural` / `new_natural` (BlueSlide giữ cách cũ).
   Ảnh 05, 06.
4. **Hiệu ứng ảnh**: phản chiếu mờ (blurRad 0 / 4 / 10 pt): mẫu dọc lệch ≤ 9 mức xám — khớp, không sửa. Viền ảnh: đối
   chiếu vẽ **ngoài** ảnh với mọi hình cắt (viền 6 pt của ảnh x 72…222: mực 66…72 và 222…228; viền 2 pt: 270…272);
   BlueDoc trước đó vẽ giữa mép → nay chữ nhật dịch ra nửa độ dày, hình cắt (ellipse, roundRect, star5) vẽ nét gấp đôi
   dưới ảnh. Hiệu ứng nghệ thuật: đối chiếu lưu blip là bản đã vẽ hiệu ứng, bản gốc trong `a14:imgLayer` là HD Photo
   `.wdp` (BlueDoc không giải được) → BlueDoc trước đó áp hiệu ứng lần hai lên bản đã vẽ; nay khi bản gốc không vẽ
   được thì blip là `PicArtistic::rendered` và layout vẽ nguyên bản đó (cả khi bản gốc là PNG); ghi lại giữ nguyên lớp.
   Chín hiệu ứng khớp từng ảnh. Ảnh 07, 08. Bevel / 3-D Rotation của chữ (`w14:props3d` / `w14:scene3d` của run): mô
   hình chưa có — chưa làm; ngôi sao viền dày: mũi nhọn của đối chiếu dài hơn (miter).
5. **Hình mờ xoay** (VML textpath `trim`, căn giữa lề): 13 mẫu do đối chiếu dựng (DRAFT 0 / 315 / 330, ASAP, SAMPLE 300,
   CONFIDENTIAL 0 / 315 / 330, DO NOT COPY, URGENT, TOP SECRET, OOO, III), đọc trong PDF: tâm dọc hộp mực sau khi xoay
   luôn ở tâm lề (395,7…396,2 pt), tâm ngang trong 6 pt; tâm hộp hình thì lệch tới 12,6 pt (đây là "dịch (a, −a)" của
   vòng 7/8). BlueDoc trước đó xoay đúng hộp nên mực lệch: DRAFT 315 (−10,4; 0), DRAFT 330 (−12,6; 0), ASAP (−4,2; +8,4),
   URGENT (−4,4; −7,2), TOP SECRET (0; −5,8). Nay hộp mực đã xoay được căn giữa theo trục căn giữa (`centre_ink`): dọc
   lệch ≤ 0,8 pt mọi mẫu; ngang ≤ 0,5 pt với DRAFT / ASAP / SAMPLE / OOO / III, còn 3,4…6,1 pt với URGENT, CONFIDENTIAL,
   DO NOT COPY, TOP SECRET (quy tắc ngang của đối chiếu chưa rõ). Trên màn hình đối chiếu làm nhạt hình mờ của header
   (238 so với 223 của `bo-cli render`; PDF giống nhau). Ảnh 10.
6. **Hộp văn bản liên kết**: không có khác biệt mới ngoài phần đã ghi ở vòng 10.

Kiểm tra vòng 11: `cargo test -p bo-layout -p bo-drawingml -p bo-docx`, bo-engine `markup11` (mới), `cells10`, `markup`;
test mới: `turned_trimmed_watermark_centres_its_ink`, `picture_border_is_drawn_outside_the_picture`,
`artistic_effect_with_a_rendered_copy_draws_the_copy`, `natural_follow_keeps_the_text_size`; clippy các crate đã sửa.

Sau phản hồi của main (vòng 11): (a) màu hình mờ: trên màn hình đối chiếu vẽ DRAFT 50 % bạc thành #EEEEEE (238),
BlueDoc native #E0E0E0 (224); PDF hai bên giống nhau (bạc, alpha 0,502) — đối chiếu phủ màn trắng của header lên cả
hình mờ khi đang sửa thân văn bản. BlueDoc nay giảm alpha hình mờ của header trong display list màn hình theo đúng
màn trắng 120 / 255 của `paint_story_frame` (`Engine::set_view_header_fade`, `DocView::set_header_fade`, tắt khi sửa
header / footer, Read Mode, Web Layout): native đo 239 (ảnh 11); in / PDF không đổi. (b) Transform "Warped text 0 / 3":
đo hộp mực theo từng khung (8 mẫu bao): rộng 185,1 pt ở đối chiếu, 185,2 pt ở BlueDoc, cả hộp lệch đều +0,8 pt cả
ngang lẫn dọc — là lệch 1 px khi tìm góc trang trong ảnh, không phải lề trong; thử lấy bề rộng theo advance thì hẹp đi
1,6 pt nên bỏ, không sửa. (c) Lệch ngang 3,4…6,1 pt của các chữ dài (URGENT, CONFIDENTIAL, DO NOT COPY, TOP SECRET)
ghi lại, chưa tìm được quy tắc.

## Vòng 26 — BlueDoc: mọi phím tắt của đối chiếu, Auto-hide Ribbon, lệnh còn mờ (2026-11-29)

**Bảng phím của đối chiếu (việc 1).** Đọc thẳng từ phiên đối chiếu riêng trên tài liệu trống
(`Application.FindKey` trên mọi tổ hợp Ctrl / Shift / Alt × chữ, số, dấu, phím điều hướng, F1–F12):
**267 phím gán, 0 tuỳ biến** (bản 16.0.20625). Các phím khác trang hướng dẫn công khai được bấm thật
trong phiên riêng (khoá `bo-real-input.lock`, kiểm tra cửa sổ trước mỗi phím): Ctrl+= / Ctrl+- phóng to /
thu nhỏ 10 % (100 → 110, 100 → 90), Ctrl+0 về 100 %, Ctrl+Shift+- chỉ số dưới, Ctrl+Shift+V dán chỉ chữ,
Ctrl+Shift+C không làm gì, Ctrl+Alt+C / Ctrl+Alt+V sao chép / dán định dạng (không mở hộp Paste Special;
Ctrl+Alt+C trên máy này hỏi chọn giữa Format Painter và add-in Claude), Ctrl+Alt+- gạch nối tuỳ chọn
(U+001F), Alt+Shift+- gạch nối không ngắt (U+001E), Ctrl+Shift+F / P mở hộp Font, Ctrl+Shift+S mở ngăn
nổi Apply Styles (288 × 206 px), Alt+Shift+O mở Mark Table of Contents Entry (442 × 202 px, ghi
`TC "x" \f C \l "1"` — đọc bằng `TablesOfContents.MarkEntry`), Alt+X (`Selection.ToggleCharacterCode`:
"é" → "00E9", "1e9" → "ǩ", "U+00e9" → "é"), Ctrl+T / Ctrl+Shift+T (WordBasic HangingIndent / UnHang:
0/0 → 36/−36 → 72/−72 pt, dòng đầu 36 pt → 36/0).

BlueDoc (`crates/bo-ui/src/doc_r26.rs`): đổi theo đo đạc các phím trên; thêm F2 / Shift+F2 (di chuyển /
sao chép tới chỗ Enter, thanh trạng thái hỏi "Move to where?"), spike Ctrl+F3 / Ctrl+Shift+F3, Shift+F5 /
Ctrl+Alt+Z (4 chỗ sửa gần nhất), Shift+F8 thu vùng chọn, F3 / Alt+F3 AutoText, phím trường (F9,
Alt+Shift+U, Shift+F9, Alt+F9, F11 / Alt+F1, Shift+F11 / Alt+Shift+F1, Ctrl+F9, Ctrl+F11 / Ctrl+3,
Ctrl+Shift+F11 / Ctrl+4, Ctrl+Shift+F9 / Ctrl+6, Ctrl+Alt+L LISTNUM, Alt+Shift+F9 mở liên kết), khung nhìn
(Ctrl+Alt+P / O / N, Ctrl+Alt+I, Ctrl+F2), dàn ý (Alt+Shift+A / L / 1–9 / + / -), trộn thư
(Alt+Shift+K / N / M / E / F), Alt+Shift+R, cửa sổ (Ctrl+F6 / Alt+F6 và Shift — `Request::CycleWindow`,
Ctrl+F10, Ctrl+F5, Alt+Ctrl+F2), Alt+F8 / Alt+F11, € ¡ ¿ …, Alt+=, Alt+Backspace / Alt+Shift+Backspace /
Alt+Enter, Ctrl+Shift+G / W / Q / 8 / B / I / U / Z / O, Ctrl+Alt+S / Alt+Shift+C, Ctrl+Alt+H, Ctrl+Alt+Y /
Shift+F4, Ctrl+Alt+Space. Máy chủ chuyển các phím Alt / Alt+Shift (trừ Alt+F4, Alt+Space) cho cửa sổ.
Kiểm thử `every_reference_binding_has_an_effect` chạy cả 267 phím trên mẫu "giàu" (bảng / dàn ý theo lệnh):
mọi phím có tác dụng, trừ 34 phím còn lại (có lý do trong `LEFTOVERS`) và 25 phím cần trạng thái riêng
(có kiểm thử riêng). Còn lại: phím bàn phím số và Insert (bo-ui chưa có phím), căn đều phân bố
(§17.18.44 distribute chưa có trong mô hình), dấu tách kiểu (specVanish), AutoFormat toàn văn bản, Select
Browse Object, F6 / Shift+F6 đi qua các vùng, F1 trợ giúp, Copilot / Dictate, Alt+← / → (web), Ctrl+F8 /
Ctrl+Shift+F10 / Ctrl+\ / Ctrl+Shift+X / Ctrl+Shift+F7, Ctrl+Alt+U / 5 / G / F1 / F7, Alt+F12.

**Auto-hide Ribbon (việc 2).** Đo trên đối chiếu (125 %, chụp bằng PrintWindow + UI Automation trên phiên
riêng): bật Auto-hide thì cửa sổ phủ màn hình, thanh tiêu đề thay bằng một dải 30 px #E6E6E6 với đường
#C6C6C6 bên dưới, không thanh trạng thái; bên phải có `…` (ba chấm 4 px #7E7E7E cách 9 px, tâm cách mép
phải 97 px), Ribbon Display Options 40 px, Close 40 px. Nhấp dải thì thanh tiêu đề + ribbon và thanh trạng thái
nổi lên đè tài liệu. BlueDoc làm theo (`r26_bar*`, `Request::FullScreen`); `BLUEOFFICE_NO_FULLSCREEN=1` giữ
cửa sổ khi chụp đo (swap chain toàn màn hình cho PrintWindow ảnh trắng).

**Lệnh còn mờ (việc 3).** View › Macros › Record Macro… / Stop Recording / Pause Recording – Resume Recorder:
ghi chữ gõ, phím, lệnh giao diện và lệnh JSON của hộp thoại (không ghi chuột, như đối chiếu), lưu
`%APPDATA%\BlueOffice\bluedoc-macros.json`; hộp Macros chạy / xoá macro đã ghi (VBA vẫn chỉ xem). Hộp
Record Macro 594 × 383 px như đối chiếu (tên chọn sẵn, phím truy cập gạch chân, ô Button / Keyboard 66 × 52 px
vẽ riêng). Insert Citation › Add New Placeholder… (Placeholder Name 432 × 205 px, PlaceholderN, nguồn chỉ có
thẻ). Review › Language › Language Preferences… (Options › Language). Define New Bullet / Number Format áp
ô Alignment (§17.9.7 lvlJc; `ListLevelSpec.align`). Tiêu đề hộp thoại BlueDoc 1,1 × cỡ chữ thân (đối chiếu:
cao chữ hoa 12 px so với 11 px). Còn lại: Ink Equation, Add-ins › Manage / Go…, Quick Access Toolbar ›
Modify…, các mục ngăn Format (mũi tên / cap / join, gradient line, Alt Text, màu ảnh), gán macro vào nút /
phím (Button / Keyboard bắt đầu ghi, chưa gán), cỡ chữ thân hộp thoại nhỏ hơn đối chiếu ~1 px.

**Tốc độ gõ (việc 4).** Bản release của vòng so với `out\desktop\bluedoc-native.exe` đang phát hành, phase1-sample,
100 %, 62 ký tự WM_CHAR cách 60 ms, 3 lần xen kẽ (handle + prepare + paint): vòng 26 p50 2,26 / 2,42 / 2,32 ms,
p95 2,80 / 2,98 / 2,88 ms; bản phát hành p50 2,41 / 2,22 / 2,13 ms, p95 2,89 / 2,84 / 2,52 ms — trong nhiễu, không
chậm đi (vòng 24 trên big300: p50 ≈ 2,9 ms). Ngăn Format: thêm mục Alt Text (Layout & Properties) mở hộp Alt Text.
Ảnh (đối chiếu trái / trên): `scratchpad/show/doc-26-01-autohide-bar.png`, `doc-26-02-record-macro.png`,
`doc-26-03-mark-toc-entry.png`, `doc-26-04-apply-styles.png`, `doc-26-05-placeholder-name.png`,
`doc-26-06-autohide-window.png`, `doc-26-07-autohide-peek.png` (cả hai 100 %). Để vòng sau: mũi tên / cap / join của
đường, gradient line, nhiệt độ màu ảnh (cần trường mô hình + .docx + vẽ trong bo-layout).

## Dàn trang vòng 12 — chữ 3-D, viền sao, vạch thay đổi, ảnh .wdp, các trang tệ nhất của corpus (2026-11-30)

Đo trình soạn thảo đối chiếu bằng phiên COM riêng (ẩn, bản sao trong scratch, mở chỉ đọc, `ExportAsFixedFormat`, không in);
đọc PDF của nó bằng PyMuPDF. Không dùng phím / chuột thật. Mẫu sinh bằng python-docx / sửa XML trong scratch (`l12/`).
Ảnh (đối chiếu trái, BlueDoc trước, sau): `scratchpad/show/doclayout-12-01…06-*.png`.

1. **Chữ 3-D của run** ([MS-DOCX] `w14:scene3d` / `w14:props3d`). Mô hình mới `TextScene3d` (camera, `rot` lat / lon / rev,
   lightRig) và `TextProps3d` (bevelT / bevelB, extrusionH, contourW, vật liệu, màu đùn / viền); đọc, ghi nguyên văn khi
   không đổi, sinh lại khi sửa (test `scene3d_and_props3d_round_trip`). Phép đo (Calibri đậm 40 pt #2070C0, mẫu do đối
   chiếu dựng bằng `Font.ThreeD` và XML viết tay): đối chiếu **không xoay** chữ thân văn bản (rot, phối cảnh, độ sâu đều
   phẳng — `Font.ThreeD.RotationX/Y/Depth` báo "not implemented"), xuất chữ có 3-D thành ảnh raster trong PDF; chỉ đổi độ
   sáng: có scene ×1,04, lon 40° ×0,875, lat 30° ×0,73, rev / phối cảnh không đổi. Bevel: mặt tối ×0,76, dải sáng ở mép
   trong trên-trái, dải tối ở mép dưới-phải (độ sáng mực trong L10 / L50 / L90: circle 40 / 69 / 99, angle 49 / 73 / 105,
   softRound 49 / 75 / 102, relaxedInset 38 / 68 / 98; chữ đen giữ đen); contour = nét `contourW` đặt giữa đường viền
   chữ, dưới chữ. Cách vẽ phẳng (`bo_layout::Fx3d`, `bo-render::textfx::bevel`): màu mặt nhân hệ số; trong vùng cắt theo
   chữ, đường viền chữ dịch xuống-phải vẽ dải sáng (×1,08), dịch lên-trái vẽ hai dải tối (×0,55 / ×0,4); bề rộng dải =
   min(w / 2, cỡ / 28) × hệ số preset (angle 0,85, softRound 0,8, relaxedInset 1,1). BlueDoc nay 47 / 74 / 105,
   47 / 74 / 105, 51 / 74 / 105, 39 / 74 / 105 (trước: chữ phẳng 97 / 97 / 97). Ảnh 01, 01b, 01c, 02.
2. **Viền sao dày**: mũi nhọn hai bên của star5 kéo dãn (ảnh 150 × 100 pt) có tỉ lệ miter 4,29; bo-raster dùng giới hạn
   miter mặc định của tiny-skia (4) nên vát mũi; PDF và Direct2D vốn 10. Nay bo-raster 10 (test
   `miter_joins_up_to_ratio_ten_stay_sharp`). Ảnh 03.
   **Vạch thay đổi sau dòng cuối của đoạn**: PDF có markup của đối chiếu (space after 0 / 6 / 12 / 24 pt; cuối văn bản,
   trước ngắt trang, chân trang): vạch kéo thêm đúng space after của đoạn, dừng ở lề dưới (12 pt: 184,46 → 196,46; chân
   trang 719,4; 24 pt dừng ở 720,12). `bo_layout::page_markup_doc` (engine dùng), test
   `change_bar_runs_on_by_space_after_at_the_end`.
   **Tâm ngang hình mờ xoay**: thêm phân tích 13 PDF vòng 11 trong hệ toạ độ của chính hình (bỏ xoay): tâm mực trong hệ
   đó trùng tâm lề với DO NOT COPY, CONFIDENTIAL 315 / 330, OOO, III, 0°; lệch 5–12 pt với DRAFT 315 / 330, URGENT, ASAP
   — chiều cao mực ≠ chiều cao hình (vd DO NOT COPY hình 93,6 pt, mực 155,9 pt). Chưa có quy tắc chung, không sửa.
3. **Ảnh có bản gốc `.wdp`** (hiệu ứng nghệ thuật): bản gốc HD Photo nay giữ trong media (`PicArtistic::original`) và
   ghi lại làm `a14:imgLayer` (quan hệ hdphoto, `image/vnd.ms-photo`) khi XML ảnh được viết lại (đổi cỡ, …); trước đó
   mất. Test `crates/bo-docx/tests/artistic_layer.rs` (giữ nguyên / đổi cỡ / mở – sửa – lưu lần hai).
4. **Corpus** (96 tệp, `SCORER=3`, PDF đối chiếu của vòng 7–8):


| | Tệp | Số trang khớp | Đầu dòng khớp (TB tệp) | Đầu dòng khớp (theo dòng) | Điểm ảnh lệch TB |
|---|---|---|---|---|---|
| Trước → sau | 96 | 96 / 96 | 98,3 → 98,3 % | 99,6 → 99,6 % | 0,0147 → 0,0145 |

   Không tệp nào lùi. Xếp theo điểm ảnh: office-17 / 36 / 09, gen-13 đứng đầu nhưng chỉ là khác biệt khử răng cưa chữ
   (mọi đường cơ sở lệch ≤ 0,1 pt — `l12/dy.py`, như vòng 4–6); các tệp có lệch vị trí thật được sửa, mỗi quy tắc đo
   trước bằng tài liệu hiệu chuẩn riêng xuất từ đối chiếu (test `crates/bo-layout/tests/layout12.rs`):
   - **tables-01** — chữ màu `auto` trên nền tối (§17.3.2.6): đối chiếu vẽ trắng khi luma Rec. 601 của nền
     (0,299 R + 0,587 G + 0,114 B) làm tròn < 60 — 70 màu nền, như nhau cho tô ô, tô đoạn, tô run (#3B3B3B, #900090 →
     trắng; #3C3C3C, #C80000, #8000C0 → đen). "STT" trên ô #1F3A68 trước đen, nay trắng (`style::auto_text_on`,
     `Ctx::background` của ô). Điểm ảnh gần như không đổi (đen trên xanh đậm dưới ngưỡng 64 mức xám của bộ chấm). Ảnh 04.
   - **office-40** 0,0319 → 0,0217 — chiều cao hàng `atLeast` (§17.4.81) tính giữa các viền của hàng (`exact` gồm cả
     viền); hàng cuối của bảng còn để viền dưới ra ngoài. Hiệu chuẩn 600 tw dưới viền sz 4 / 12 / 24: trước trôi tới
     8 pt, nay ≤ 0,15 pt. Ảnh 05, 05b.
   - **gen-02** 0,0254 → 0,0183 — giãn dòng bội số < 1 (§17.3.1.33): đối chiếu thu cả phần trên đường cơ sở theo bội số
     (đường cơ sở = m × (ascent + leading)), bước dòng không đổi. 0,5 / 0,7 / 0,8 / 0,9 với Calibri 11 / 20, Times 12,
     Arial 10: trước dòng đầu thấp 1–9 pt, nay ≤ 0,2 pt. Ảnh 06.
   - **office-10** 0,0283 → 0,0231 — đoạn phân cách chú thích cuối (§17.11.23) ngay sau thân văn bản không lấy space
     before của Normal (0 / 6 / 12 pt trước, dòng thân 1 / 1,3 / 1,5): chú thích cuối đầu tiên ≤ 0,04 pt, đường kẻ
     ≤ 0,16 pt; trước thấp 4,5 pt. Phân cách chú thích chân trang giữ quy tắc vòng 3. Ảnh 07.

Còn lại: tâm ngang hình mờ xoay (mục 2); độ sâu (đùn) của chữ 3-D đối chiếu không vẽ trên thân văn bản nên BlueDoc cũng không vẽ;
office-29 (phông toán), office-22 (biểu đồ), office-30 / gen-09 / office-39 (giới hạn bộ chấm), tables-01 vẫn đứng cao về
điểm ảnh do kẻ hàng lệch 1 px khi làm tròn (vị trí ≤ 0,1 pt).

Kiểm tra vòng 12: `cargo test -p bo-layout -p bo-render -p bo-docx -p bo-model -p bo-raster` (gồm ảnh chụp insta, không
đổi), bo-engine `markup11`, `cells10`, `char_effects`, `frames10`; clippy sạch (bo-model, bo-docx, bo-layout, bo-render,
bo-raster, bo-engine).

## Dàn trang vòng 13 — corpus mới dựng trong trình soạn thảo đối chiếu (2026-11-30)

Bộ 96 tệp cũ đã bão hoà; vòng này dựng **30 tài liệu mới dày tính năng** (`tests/corpus/doc/r13-*.docx`) ngay trong
trình soạn thảo đối chiếu: phiên COM riêng (ẩn, tài liệu mới trong scratch, nội dung tự sinh từ kho từ tiếng Việt,
không mở tài liệu nào của chủ dự án; `ExportAsFixedFormat`, không in); thuộc tính core đổi thành "BlueOffice corpus".
PDF đối chiếu giữ ngoài git như các vòng trước (scratch `l13/refpdf`). Nội dung: công văn / quyết định / tờ trình /
biên bản theo NĐ 30, hợp đồng đánh số nhiều cấp gắn Heading, tab dẫn, báo cáo TOC + SEQ + REF + chú thích, chú
thích dài qua trang, section dọc / ngang / dọc với số trang La Mã, đầu trang đầu / lẻ / chẵn + gutter, đánh số
dòng, 2 / 3 cột + ngắt cột + cân bằng, ảnh square / tight / through / top-bottom / sau / trước chữ, bảng lồng, bảng
lặp tiêu đề / không tách hàng, chuỗi keepNext + widow, drop cap, SmartArt, biểu đồ, phương trình, bullet ảnh, phông
hỗn hợp Latin / Việt / CJK (bảng ở `tests/corpus/README.md`). Không dùng phím / chuột thật. Ảnh (đối chiếu, BlueDoc
trước, sau): `scratchpad/show/doclayout-13-01…06-*.png`.

| 30 tệp r13 (`SCORER=3`) | Số trang khớp | Đầu dòng khớp (TB tệp) | Đầu dòng khớp (theo dòng) | Điểm ảnh lệch TB |
|---|---|---|---|---|
| Trước | 29 / 30 | 94,4 % | 96,6 % | 0,0362 |
| Sau | 29 / 30 (30 / 30 với phông hệ thống) | 95,9 % | 97,9 % | 0,0273 |

Bộ 96 tệp cũ: 96 / 96, 98,3 %, 99,6 %, 0,0145 như trước; không tệp nào lùi (office-29 0,0270 → 0,0257). Mỗi quy tắc
có test (`crates/bo-layout/tests/layout13.rs`, `crates/bo-docx/tests/page_number_format.rs`, test đơn vị `math`):

1. **Định dạng số trang của section** (§17.6.12 pgNumType @w:fmt: i, ii / A / - 1 -) chưa có trong mô hình — trang
   lời nói đầu hiện "1" thay vì "i". Nay `SectionLayout::page_number_format`, đọc / ghi; PAGE không có switch số
   (`\* MERGEFORMAT` không tính) dùng định dạng của section. r13-08 98,5 → 99,2 %, r13-28 97,2 → 100 %. Ảnh 01.
2. **keepNext trước đoạn không để dòng đầu một mình**: đoạn keepNext đi cùng những dòng đoạn sau giữ với nhau — cả
   đoạn nếu keepLines, cả đoạn ≤ 3 dòng có widow control, ngược lại 2 dòng (trước: 1 dòng). r13-04: "Điều 7." trước
   khoản 3 dòng keepLines bị bỏ lại cuối trang, nay sang trang như đối chiếu (0,0337 → 0,0221). Ảnh 02, 02b.
3. **Dấu đoạn sau ngắt cột chiếm một dòng** ở đầu cột / trang sau rồi mới đến space after; ngắt trang thì không.
   Hiệu chuẩn `cb-*` (Calibri 11: đoạn sau thấp hơn 13,44 pt, 19,44 pt với after 6; compat 14 và 15; 1, 2, 3 cột).
   r13-11 0,0564 → 0,0149. Ảnh 03.
4. **Tham chiếu chú thích dính chữ trước nó**: ký tự đối tượng cho phép ngắt hai bên (UAX #14 CB), BlueDoc đưa số
   "1" xuống dòng một mình; đối chiếu giữ "dung.¹" và nén dòng (r13-28). Ảnh 04.
5. **Phương trình** (r13-24 0,0394 → 0,0335): "-" trong toán là dấu trừ U+2212 (PDF đối chiếu "−𝑏±√𝑏2−4𝑎𝑐"), dấu đầu
   ô / sau toán tử là một ngôi (không cách); cận tích phân hiển thị: cận trên ở advance, cận dưới lùi italic
   correction (đối chiếu: "1" ở advance, "0" lệch trái 0,37 em) — trước đó toán tử bị coi là "ký tự đơn" nên cận nằm
   sát đường cơ sở; toán tử hiển thị mà biến thể lớn nhất của phông thấp hơn DisplayOperatorMinHeight (∑ của STIX
   Two Math 1,33 em) được phóng tới mức đó (∑ đối chiếu 1,9 em, nay 1,8 em); cột ma trận cách 1 em (đối chiếu
   12,3 pt ở 12 pt; snapshot `math_caret` rộng tương ứng). Ảnh 05.
6. **SmartArt vẽ trên nền trong suốt**: ảnh của sơ đồ trước đây nền trắng đục, che sơ đồ / chữ phía sau (r13-22
   0,0626 → 0,0504). Ảnh 06.
7. **Gói ghi mới (bỏ gói nguồn) giữ phông / màu chủ đề** trong một theme part tối thiểu: các tệp có theme làm test
   `corpus` (model-stable sau khi sinh lại) xuống 81,6 %; nay 100 %.

Còn lại (theo điểm): r13-26 (1 trang thay vì 2) do Georgia / Verdana / Courier New / SimSun / MS Gothic không có
trong phông đóng gói — `bo-cli` nhận `BLUEOFFICE_SYSTEM_FONTS=1` (như ứng dụng desktop), khi đó 2 / 2 trang; dòng có
chữ CJK vẫn thấp hơn đối chiếu ~1,5 pt. r13-16: hình neo ở đoạn sau nhưng nằm cao hơn (đối chiếu dời neo khi đặt
vị trí) chưa đẩy chữ các đoạn phía trên. r13-23 biểu đồ: `schemeClr tx1` + lumMod / lumOff của lưới / chữ bị bỏ biến
đổi (vẽ đen), tiêu đề tự động "Chart Title" chưa vẽ — mô hình biểu đồ dùng chung với BlueSheet (đổi màu khi đọc sẽ
làm lưu lại mất schemeClr), chưa sửa. r13-21 / r13-15: ngắt dòng căn đều của Caladea (thay Cambria) và ngưỡng nén.

Kiểm tra vòng 13: `cargo test -p bo-layout -p bo-render -p bo-docx -p bo-model` (gồm `--test corpus`: 174 tệp lossless
100 %, model-stable 100 %), bo-engine `smartart`; clippy sạch (bo-model, bo-docx, bo-layout, bo-engine, bo-cli).

## Vòng 27 — BlueDoc: định dạng đường, phím Insert / bàn phím số, F6 / F1, căn phân bố, dấu tách kiểu, AutoFormat, gán macro (2026-11-30)

**Định dạng đường (việc 1).** Mô hình `bo_model::shape_style::LineFormat` (mũi tên đầu / cuối §20.1.8.38 / §20.1.8.57 kiểu +
cỡ, `cap` §20.1.10.31, nối round / bevel / miter, `cmpd` §20.1.10.15, gradient line §20.1.8.33 trong `a:ln`) trong
`ShapeStyle.line_format`; đọc / ghi .docx ở `crates/bo-docx/src/linefmt.rs`; lệnh `shapeLineFormat`
(`bo-engine/src/doc_shapestyle.rs`); bo-layout chỉ thêm `PathStyle.line` (`linefmt.rs`), bo-render vẽ bằng lệnh sẵn có
(`bo-render/src/linefmt.rs`: nét kép = các nét lệch, mũi tên = đường tô / nét, gradient = 32 dải cắt clip). Đo trên đối chiếu
(tài liệu nháp dựng bằng COM, 100 %, 125 % DPI): mũi tên = 2 / 3 / 5 × độ dày đường (sm / med / lg) lấy từ ít nhất 2 pt
(mũi tên med trên đường 3 pt: 9 × 9 pt; trên 0,75 pt: 6 × 5,4 pt); nét kép 9 pt: dbl 1:1:1, thickThin 3:1:1, thinThick 1:1:3,
tri 1:1:2:1:1, khe để lộ nền (không tô). Ngăn Format: Gradient line (Preset, Type, Angle, điểm dừng, Color, Position,
Transparency), Compound type, Cap type, Join type, Begin / End Arrow type + size (ô có hình mẫu vẽ riêng). Ảnh: Picture Color ›
Color Tone (Presets 4700–11200 K, Temperature 1500–11500) = [MS-ODRAWXML] `a14:colorTemperature`, đọc / ghi, tô lại điểm ảnh
trong `bo-raster::picfx` (một nửa cân bằng trắng theo vật đen 6500² / K, giữ độ sáng; đo trên đối chiếu — hiệu ứng
đặt bằng COM `PictureEffects.Insert(7)` — 11 200 K cho R × 1,12, G × 0,99, B × 0,85, BlueDoc 1,10 / 0,98 / 0,87). Đối chiếu
lưu ảnh đã áp hiệu ứng trong `a:blip` và ảnh gốc trong `a14:imgLayer`: BlueDoc giờ đọc ảnh gốc khi có sharpen / saturation /
colorTemperature (không áp hai lần); khi ảnh gốc là HD Photo (.wdp, BlueOffice chưa giải mã) thì `a:blip` đã là ảnh
đã áp hiệu ứng nên không áp lại (đo lại sau sửa: lệch ≤ 3/255 so với đối chiếu, ảnh `doc-27-06-color-tone.png`). Gradient line
trộn màu theo ánh sáng tuyến tính (đỏ → xanh qua hồng tím như đối chiếu) và các dải chồng 0,5 pt cho khỏi vệt sáng ở mép
cắt. Hình tự do: `a:custGeom` của `wps:wsp` được giữ (`ShapeStyle.cust_geom`), vẽ và ghi lại đúng (trước đây là hình chữ nhật
bao) — ảnh `doc-27-05-freeform-gradient-line.png` (70 %). Ngăn Format: Compound / Dash type vẽ mẫu đường, ô mũi tên trống vẽ
hình của thư viện, phím truy cập gạch chân như đối chiếu (Cap type: "a", Begin Arrow size: "s", End Arrow size: "n"),
đường kẻ dưới các nút chọn; khoảng dòng đo trên đối chiếu dao động 38–46 px (trung bình ≈ 43), BlueDoc 42 px; khung quanh
tiêu đề "Line" là trạng thái "tiêu đề vừa bấm" đo ở vòng 22 (đối chiếu mở bằng lệnh thì không có). Join mặc định hiển thị Miter như đối chiếu. Ảnh: `scratchpad/show/doc-27-01-line-arrows-compound.png`,
`doc-27-02-format-shape-line.png`, `doc-27-03-help-f1.png`, `doc-27-04-autoformat-ink-equation.png`.

**Phím (việc 2).** bo-ui `Key::Insert / NumPlus / NumMinus / NumStar / Num5`, máy chủ ánh xạ VK_INSERT, VK_ADD / SUBTRACT /
MULTIPLY khi có Ctrl / Alt, VK_NUMPAD5 với Ctrl, VK_CLEAR (Num5 khi NumLock tắt); Alt + số bàn phím số với NumLock bật vẫn để
Windows tạo mã ký tự (Alt+0233 → é). Gán như bảng FindKey của đối chiếu: Ctrl+Num− "–", Ctrl+Alt+Num− "—", Ctrl+Num5 chọn tất
cả, Alt+Num5 chọn bảng, Alt+Shift+Num5 kiểu Normal, Alt+Shift+Num+ / Num− mở / thu đề mục, Ctrl+Alt+Num+ Customize Keyboard,
Shift+Insert dán, Ctrl+Insert chép; Insert: chế độ ghi đè hoặc dán theo Options › Advanced (ô mới "Use the Insert key to
control overtype mode", "Use overtype mode", "Use the Insert key for paste"; mặc định như đối chiếu: Insert không làm gì).
F6 / Shift+F6 đi vòng tài liệu → ngăn đang mở (Navigation, ngăn phải) → thanh trạng thái (←/→ chọn mục, Enter bấm) → ribbon
(mẹo phím) → tài liệu. F1 mở hộp "BlueDoc Help" (chủ đề + nội dung của BlueOffice). Kiểm thử bảng phím vòng 26 giờ chạy cả
phím Num / Insert, F1, F6, Ctrl+Shift+J, Ctrl+Alt+Enter, Ctrl+Alt+K.

**Mô hình (việc 3).** `Alignment::Distribute` (§17.18.44 `distribute`, đọc / ghi, Ctrl+Shift+J, `format.distribute`): mọi
dòng kể cả dòng cuối dàn đều tới hai lề, chia khoảng trống cho mọi ký tự (bo-layout: một nhánh nhỏ `is_distributable`).
Ctrl+Alt+Enter: `Command::InsertStyleSeparator` — tách đoạn, dấu đoạn của phần đầu ẩn + `w:specVanish`
(`bo-edit/src/stylesep27.rs`, giữ khi lưu). Ctrl+Alt+K / `format.autoFormat`: hộp AutoFormat (AutoFormat now / and review
each change → các thay đổi được theo dõi để duyệt, Options… mở AutoCorrect); `Command::AutoFormatDocument` chạy các quy tắc
AutoFormat mà AutoCorrect gõ đã có (ngoặc kép thông minh, số thứ tự, phân số, gạch nối, *đậm* / _nghiêng_, liên kết, danh
sách) trên cả văn bản, không thay chữ / viết hoa (như đối chiếu).

**Macro (việc 4).** Record Macro › Button: nút macro lên Quick Access Toolbar (`macro:<tên>|<tên>|view.macros`, lưu trong
tuỳ chọn) rồi bắt đầu ghi; bấm nút chạy macro. Keyboard: mở Customize Keyboard cho `macro:<tên>`, Assign lưu phím (khoá
người dùng của vòng 17) và bắt đầu ghi; phím đó chạy macro.

**Cỡ chữ hộp thoại (việc 5).** Đo lại trên ảnh chụp vòng 26 (đối chiếu `*-bosa_sdm_msword.png`, BlueDoc `o-*.png`): Record
Macro "acro name:" cao x 7 px cả hai, chiều rộng nhãn 76 / 78, 88 / 90, 68 / 70 px (BlueDoc rộng hơn ~2 %); Mark Table of
Contents Entry "Table identifier:" 89 × 12 px cả hai. Không có chênh lệch 1 px có hệ thống → không đổi cỡ chữ.

**Ink Equation (việc 6).** Mở bảng viết (`doc_ink27.rs`): dải xem trước có thông báo "Handwriting recognition is not
available in BlueDoc yet.", vùng viết có dòng kẻ, Write / Erase / Clear, Insert (chèn phương trình mới để gõ) / Cancel. Đây là
chỗ giữ duy nhất của vòng: chưa có nhận dạng chữ viết tay (cần mô hình nhận dạng toán; không dùng dịch vụ ngoài).

Còn lại: dấu tách kiểu chưa hiển thị nối dòng (run-in) trong bo-layout (mô hình + tệp đúng); các tuỳ chọn Line cho ảnh
(compound / cap / join / mũi tên của Picture Border); danh sách lệnh QAT "AutoFormat Now"; danh sách thả xuống Compound / Dash /
mũi tên vẫn là danh sách chữ (đối chiếu: thư viện hình); khi lưu ảnh có hiệu ứng a14, `a:blip` vẫn là ảnh gốc (đối
chiếu chờ ảnh đã áp hiệu ứng).

**Vòng 13, phần hai** (theo yêu cầu điều phối; ảnh 07–09):

8. **Màu biểu đồ theo chủ đề + biến đổi màu** (dùng chung BlueSheet / BlueSlide): `ChartColor::SchemeMod` giữ
   lumMod / lumOff / shade / tint của `schemeClr` (§20.1.2.3) khi đọc, ghi lại nguyên, và giải qua chủ đề khi vẽ
   (BlueSheet không có chủ đề: màu mặc định rồi áp biến đổi, `apply_color_mods`). Lưới / trục / chữ của biểu đồ mặc
   định đối chiếu (tx1 lumMod 15 % lumOff 85 % = #D9D9D9, chữ 65 / 35 % = #595959) trước vẽ đen. Khi chartSpace không
   có txPr, cỡ / màu chữ lấy từ txPr của trục / chú giải (9 pt xám). **Tiêu đề tự động** (§21.2.2.210 title không
   có tx, autoTitleDeleted 0): tên chuỗi duy nhất, ngược lại "Chart Title" như đối chiếu giao diện en-US; lưu lại
   giữ `<c:title>` không chữ. Chú giải dưới / trên xếp sát và căn giữa (khoá 0,5 em, chữ cách 0,72 em, 0,85 em tới
   mục sau). Viền vùng biểu đồ của chính tệp (chartSpace spPr ln, ghi 9525 EMU) vẽ 0,75 pt như đối chiếu
   (#D9D9D9; khung mặc định của ứng dụng và kiểu cổ điển giữ 0,5 pt). r13-23 86,4 → 90,6 %, 0,0647 → 0,0517. Ảnh 07.
9. **Hình nằm trên đoạn neo đẩy chữ phía trên**: khi một hình neo ở đoạn sau được đặt (lệch âm) đè lên dòng đã
   xếp trên cùng trang, vùng bao của nó được ghi cho trang và trang được xếp lại từ khối đầu tiên của trang; mọi
   hình của trang giữ chỗ của lượt đầu (đối chiếu không dời hình theo chữ bị đẩy). r13-16 89,7 → 95,7 %,
   0,0861 → 0,0469. Ảnh 08.
10. **Chiều cao dòng của phông Đông Á**: đo `cjk-*` (Times 12 pt + run SimSun / MS Gothic / Microsoft YaHei / Malgun
    Gothic, cả 20 pt): dòng = 1,3 × (usWinAscent + usWinDescent), phần thêm chia đều trên / dưới, không cộng external
    leading (SimSun 1,0 em → 15,56 pt, đường cơ sở thấp hơn dòng Times 0,96 pt; YaHei 20,58; Malgun 20,76). BlueDoc
    nay 15,60 / 20,59 / 20,75, đường cơ sở lệch ≤ 0,07 pt; phông nhận diện qua OS/2 ulCodePageRange1 bit 17–21, và
    chữ vẽ bằng phông slot Đông Á lấy chiều cao dòng của phông đó (trước: của phông Latin). Lưới ký tự (docGrid) mặc
    định của tài liệu không có `type` nên không áp. `bo-cli` mọi lệnh tài liệu nhận `BLUEOFFICE_SYSTEM_FONTS=1`.
    r13-26 với phông hệ thống: 55,6 → 97,8 %, 0,0764 → 0,0168 (2 / 2 trang). Ảnh 09.

Sau phần hai — 30 tệp r13: 29 / 30 trang (30 / 30 với phông hệ thống), 96,2 %, 98,1 %, 0,0256; 96 tệp cũ không đổi.
Kiểm tra thêm: bo-text, bo-xlsx, bo-sheet, bo-pptx, bo-engine `chart`; clippy sạch (bo-model, bo-text, bo-xlsx,
bo-sheet, bo-pptx, bo-layout, bo-engine, bo-cli).

## Dàn trang vòng 14 — quy tắc căn đều, corpus mới thứ hai, dàn trang khi sửa (2026-11-30)

Đo trình soạn thảo đối chiếu bằng phiên COM riêng (ẩn, tài liệu mới trong scratch, nội dung tự sinh, `ExportAsFixedFormat`,
không in); PDF đọc bằng PyMuPDF. Không dùng phím / chuột thật. Ảnh (đối chiếu, BlueDoc trước, sau):
`scratchpad/show/doclayout-14-01…09-*.png`. Lưu ý quy trình: mẫu r14-02 đã đặt `Application.UserName` qua COM (giá trị
này ghi vào HKCU); từ nay tên tác giả chỉ ghi trong XML của tài liệu.

1. **Ngắt dòng căn đều** (r13-21 / r13-15 / r13-29). Hiệu chuẩn `jc-*`: 36 đoạn căn đều mỗi tệp, Times New Roman, Arial,
   Calibri, Cambria 10–14 pt, chế độ tương thích 15 và 14, kerning tắt; với mỗi chỗ ngắt dòng của đối chiếu tính bề rộng
   tự nhiên (hmtx) của dòng giữ / dòng thêm từ sau. Kết quả: ở chế độ 15 dòng giữ từ cuối khi tràn / n ≤ c (từ cuối − tràn)
   / (n − 1) và dấu cách co tối đa 25 %, c ∈ [0,49994; 0,5003) cho mọi phông và cỡ → c = ½ (trước 0,499); chế độ 14 không
   bao giờ nén. Bề rộng dùng cỡ danh định — PDF của đối chiếu ghi cỡ làm tròn tới 1/600 in (13 → 12,96, 11 → 11,04;
   214 039 ký tự của 30 tệp) nhưng các chỗ ngắt chỉ khớp với cỡ danh định (với cỡ làm tròn c mâu thuẫn ở 10, 11, 13 pt).
   Nguyên nhân r13-15: kerning giữa dấu cách và chữ sau (" V" của Times New Roman / Tinos −37 / 2048 em) bị mất vì từ và
   dấu cách được shape riêng — nay áp cặp kern đó vào dấu cách (`kern_trailing_space`, `kern_across_spaces`). r13-21: dùng
   Cambria thật (`BLUEOFFICE_SYSTEM_FONTS=1`) thì khớp; với Caladea, kerning của phông thay thế khác. r13-29: không phải quy
   tắc căn đều mà là `wp:effectExtent` (mục 2). Dòng kết thúc bằng ngắt dòng (Shift+Enter) trong đoạn căn đều được dàn đều
   như đối chiếu, trừ khi tài liệu có `doNotExpandShiftReturn` (đo cả hai, `jc-shiftret*`; đọc / ghi). Bộ hiệu chuẩn với
   phông hệ thống: 98,8 → 99,0 % (Arial 13, Calibri 12 về 100 %). Ảnh 01.
2. **effectExtent của đối tượng nổi** (§20.4.2.6): bao vuông / trên-dưới tính cả phần hiệu ứng (hộp văn bản viền 1,5 pt,
   r = 1 pt: chữ bắt đầu 1 pt + distR sau hộp). Mô hình `Anchor.effect`, đọc / ghi. r13-29 98,6 → 100 %, r13-22 (SmartArt)
   điểm ảnh 0,0504 → 0,0071, r13-16 95,7 → 100 %. Ảnh 02, 03.
3. **Corpus mới thứ hai** (25 tệp `tests/corpus/doc/r14-*.docx`, bảng ở `tests/corpus/README.md`): content control và trường
   biểu mẫu cũ, chú thích + theo dõi thay đổi in kèm markup, viền trang nghệ thuật / đường, đánh số dòng theo section, gạch
   nối (tự động, thủ công, vùng), hướng chữ trong ô, ô gộp qua trang, bảng nổi, RTL Ả Rập / Do Thái và bảng hai chiều, chữ
   Thái, lưới tài liệu, hộp chữ dọc, đánh số kiểu pháp lý (isLgl, vá XML rồi xuất lại), chú thích trong cột, chú thích cuối
   theo section, INDEX / TOA, trộn thư hiện kết quả, OLE, hình mờ ảnh. Sửa theo thứ tự tệ nhất:
   - **Lưới tài liệu** (§17.6.5 docGrid `lines` / `linesAndChars`, §17.3.1.32 snapToGrid; mô hình `SectionLayout.doc_grid`,
     `ParaProps.snap_to_grid`, đọc / ghi). Hiệu chuẩn `grid-*` (bước 23,25 pt; Times / Calibri 8–28 pt; 1 / 1,15 / 1,5 / 2
     dòng; exact): dòng đơn / bội số chiếm số dòng lưới đủ cho chiều cao đơn × bội số, chữ căn giữa (Times 12 pt: đường cơ
     sở 15,93 pt dưới đỉnh, đo 15,98; 28 pt chiếm 2 dòng lưới); exact và snapToGrid tắt giữ chiều cao. r14-22 3 / 3 trang,
     điểm ảnh 0,0892 → 0,0109. Ảnh 05.
   - **Content control bao cả ô bảng** (§17.5.2.32 `CT_SdtCell`): các hàng trước đây mất hết ô; nay đọc ô và giữ control
     (`CellProps.controls`, ghi lại bao `w:tc`). r14-25 48,8 → 100 %, 0,0783 → 0,0102. Ảnh 04.
   - **Đánh số dòng**: đoạn trống chỉ chứa ngắt section không được đếm (section sau tiếp tục từ dòng chữ cuối). r14-04
     86,1 → 99,4 %, r13-10 99,4 → 100 %. Ảnh 06.
   - **RTL**: bảng `bidiVisual` cột đầu ở bên phải; ký tự có dạng đối xứng trong đoạn phải-sang-trái hiện dạng đối xứng
     (UAX #9 L4: "(1)" thay vì ")1("). Ảnh 07.
   - **Hộp chữ dọc** `mongolianVert` vẽ như `vert` (đối chiếu xoay chiều kim đồng hồ, dòng đầu bên phải). r14-13
     52,8 → 61,4 %. Ảnh 08.
   - **Chú thích trong section nhiều cột**: đối chiếu dàn vùng chú thích theo cột, rộng bằng cột, mỗi cột một đường phân
     cách, nội dung chảy từ cột này sang cột kia và cân bằng; BlueDoc đặt mỗi chú thích dưới cột chứa tham chiếu (cùng kết
     quả khi chú thích ngắn). Chú thích cuối văn bản sau văn bản nhiều cột: cân bằng cột rồi chảy theo cột bên dưới.
     r14-15 3 → 2 trang, 79,4 → 89,4 %, 0,0833 → 0,0445; r14-24 3 → 2 trang (điểm ảnh 0,1016 → 0,1352 vì chú thích không
     chảy qua cột như đối chiếu). Ảnh 09.

| 25 tệp r14 (`SCORER=3`) | Số trang khớp | Đầu dòng khớp (TB tệp) | Đầu dòng khớp (theo dòng) | Điểm ảnh lệch TB |
|---|---|---|---|---|
| Trước | 20 / 25 | 72,8 % | 75,1 % | 0,0518 |
| Sau | 23 / 25 | 76,5 % | 78,5 % | 0,0440 |

30 tệp r13: 96,2 → 96,5 %, 0,0256 → 0,0222, 29 / 30 trang; 96 tệp cũ không đổi (96 / 96, 98,3 %, 99,6 %, 0,0145).

4. **Dàn trang khi sửa** (`crates/bo-engine/tests/edit_layout14.rs`): 6 tệp r14 (đánh số dòng theo section, bảng gộp qua
   trang, bảng nổi, hộp chữ dọc, chú thích hai cột, chú thích cuối theo section); ở đầu / giữa / cuối: gõ chữ, xoá một
   đoạn, hoàn tác, đổi lề + hai cột cho section, dời và đổi cỡ hình nổi — sau mỗi bước bố cục và display list cập nhật
   tăng dần bằng bố cục làm lại từ đầu. Không có lệch. Lưới tài liệu nằm trong khoá bộ nhớ đệm đoạn (`CachedPara.grid`),
   vùng chú thích theo cột nằm trong checkpoint.

Còn lại: r14-02 in kèm markup — đối chiếu thu nhỏ trang cho vừa khổ giấy cùng vùng bóng ghi chú, và việc xoá hiện trong
bóng hay gạch ngang phụ thuộc tuỳ chọn người dùng của đối chiếu; r14-06 / r14-05 điểm gạch nối (quy tắc tiếng Anh tự viết
khác từ điển của đối chiếu: devel-op / deve-lop, re-spon / res-pon); r14-11 / r14-23 ngắt dòng tiếng Thái (cần từ điển từ)
và phông Leelawadee UI; r14-12 lưới ký tự `linesAndChars` cho chữ Đông Á và phông MS Mincho; r14-10 / r14-21 vị trí ký tự
trung tính (₪, số) ở cuối dòng RTL; r14-19 ảnh xem trước OLE (bộ chấm đếm chữ trong ảnh EMF của đối chiếu); chú thích chảy
qua cột (r14-24); bảng nổi lệch 0,3–0,6 pt; PDF của BlueDoc với Cambria hệ thống ghi sai ToUnicode cho chữ tiếng Việt có dấu
(trích chữ "đáng ván hoá" thay vì "đang văn hóa").

Kiểm tra vòng 14: `cargo test -p bo-layout -p bo-render -p bo-docx -p bo-model` (gồm `--test corpus` với 25 tệp mới:
lossless và model-stable; `picture::tests::key_round_trip` của bo-model hỏng từ trước, không liên quan), bo-engine
`edit_layout14`, `incremental`; clippy sạch (bo-model, bo-docx, bo-layout). Snapshot insta không đổi.

## Vòng 28 — BlueDoc: dấu tách kiểu nối dòng, thư viện hình của ngăn Line, viền ảnh kép, ảnh đã áp hiệu ứng khi lưu, F6, menu chuột phải theo ngữ cảnh, hộp Columns (2026-11-30)

Đối chiếu chạy phiên riêng mở bằng COM trên bản sao trong scratch (chỉ đọc, không lưu, không in). **Vòng này không dùng
nhập liệu thật**: menu chuột phải mở bằng `WM_CONTEXTMENU` (dạng bàn phím, lParam = −1) *gửi qua PostMessage* tới cửa sổ
tài liệu của phiên mình, các dòng đọc bằng UI Automation; danh sách thả của ngăn Format mở bằng ExpandCollapse / Invoke của
UI Automation; hộp thoại mở bằng `Dialogs(n).Display()` / `ExecuteMso` ở runspace thứ hai, thẻ chọn bằng nhấp gửi qua
PostMessage, đóng bằng `WM_COMMAND IDCANCEL`. BlueDoc chụp bằng PrintWindow với tùy chọn trong scratch.

**Việc tồn vòng 27 (việc 1).**
- *Dấu tách kiểu nối dòng* (`bo-layout/src/stylesep28.rs`): đoạn có dấu đoạn ẩn + `w:specVanish` (§17.3.2.36) được dàn cùng
  dòng với đoạn sau — đoạn sau dàn với thụt dòng đầu bằng chỗ dòng cuối của đoạn trước kết thúc, hai dòng gộp thành một dải
  trên cùng đường chân chữ; mỗi đoạn giữ id thân và vị trí con trỏ; khoảng cách sau lấy của đoạn sau; dàn lại từng phần lùi về
  đoạn có dấu tách khi đoạn sau đổi. Tệp do đối chiếu tạo (`InsertStyleSeparator`, Heading 1 + Normal) mở giống: một dòng,
  chữ thân tiếp sau đề mục, dòng thứ hai về lề trái.
- *Thư viện hình* cho Compound / Dash / Begin–End Arrow type / size (`popup_pictures28.rs`, `doc_linegal28.rs`), đo ở 125 %:
  khung #828790, nét #5E5E5E, mục đang chọn nền #D2D0CE viền #888A86; Compound 110 × 34 px mỗi dòng (nét 12 / 3+3 / 6+3 /
  3+6 / 3+6+3 px), Dash 159 × 28 px (8 dòng, nét 3 px), Arrow type 3 × 2 và size 3 × 3 ô 51 × 49 px (155 × 100 / 155 × 149
  như đối chiếu). Hình mũi tên là hình riêng.
- *Line của ảnh*: Format Picture › Line có Compound / Cap / Join (Join mặc định Round như đối chiếu), ô mũi tên mờ như đối
  chiếu; mô hình `PicLine.compound / cap / join` (§20.1.2.2.24 `cmpd` / `cap`, §20.1.8.52 round, §20.1.8.9 bevel,
  §20.1.8.43 miter), đọc / ghi .docx, lệnh `pictureLineFormat`; viền kép vẽ bằng đường khép kín ngoài ảnh với `LineDeco`.
- *QAT*: "AutoFormat Now" và "AutoFormat…" trong Commands Not in the Ribbon / All Commands.
- *Ảnh có hiệu ứng khi lưu*: sharpen / saturation / colour temperature — engine vẽ bản sao đã áp hiệu ứng (`fxbake28.rs`,
  `fxcopy-<FNV>.png`), `a:blip` trỏ bản sao, `a14:imgLayer r:embed` trỏ ảnh gốc như đối chiếu; mở lại thì ảnh là ảnh gốc +
  hiệu ứng (không áp hai lần).
- *F6 vào dải lệnh*: khung phím ở thẻ đang mở, không phải File.

**Hộp thoại (việc 2).** Chụp cùng tỉ lệ 22 hộp / thẻ của đối chiếu (Font hai thẻ, Paragraph hai thẻ, Tabs, Borders and
Shading, Columns, Page Setup, Find and Replace, Insert Table, Symbol, Bookmark, Insert Hyperlink, Caption, Cross-reference,
Index, Table of Contents, Envelopes and Labels, Word Count). Kích thước khớp (ảnh đối chiếu có viền vô hình 8 px hai bên + đáy:
Font 600 × 665 → 584 × 657 = BlueDoc; Paragraph 584 × 705; Tabs 401 × 453; Borders 755 × 536; Page Setup 523 × 709; Caption
447 × 307; Cross-reference 572 × 439; Index / TOC 766 × 598; Envelopes 715 × 619). Đã sửa:
- *Phím truy cập gạch chân* (đối chiếu luôn vẽ trên máy này): bảng theo nhãn tiếng Anh đọc từ ảnh đối chiếu
  (`doc_access28.rs`) cho Font, Font › Advanced, Paragraph, Columns (UI Automation không trả AccessKey của hộp sdm).
- *Xem trước Font*: không có vùng chọn thì xem trước từ tại con trỏ (đối chiếu: "paragraph"), không phải tên phông.
- *Xem trước Paragraph*: đoạn thật của con trỏ giữa các đoạn xám, không phải "Sample Text".
- *More Columns…* trước mở Page Setup; nay là hộp Columns 572 × 444 px (`doc_forms28.rs`): Presets One / Two / Three / Left /
  Right (hình riêng), Number of columns, Line between, Width and spacing (3 dòng, mờ theo số cột / Equal column width),
  Preview, Apply to (Whole document / This point forward), Start new column (mờ); OK đặt §17.6.4 cols (`setColumns`).
Còn khác: Symbol… của đối chiếu là hộp hai thẻ (Symbols / Special Characters, Font, Subset, lưới 16 cột, Recently used,
Unicode name, Character code, from, AutoCorrect…, Shortcut Key…) — BlueDoc vẫn là lưới More Symbols; câu hướng dẫn dài giữ
lời riêng (clean-room); ô Size của Font cuộn khác; tiêu điểm khi mở (đối chiếu chọn sẵn Alignment / danh sách Style); phím
truy cập các hộp còn lại và các thẻ; Page Setup / Word Count / Find and Replace / Hyperlink cần chụp lại (ảnh đối chiếu vẽ dở
hoặc khung BlueDoc khác màu nên chưa cắt được).

**Menu chuột phải (việc 3).** 14 ngữ cảnh của đối chiếu (16.0.20625) so với BlueDoc trên cùng tệp (`dump_context_menus`):
- *Copy as Markdown* sau Copy (đề mục `#`, danh sách `-` / `1.`, `**` / `*`); *Copy Link to Location…* (bookmark ẩn `_LocN`
  + `tệp#_LocN` vào clipboard; `bookmarkAdd` có `hidden`, `Session::add_hidden_bookmark`);
- trường: Update Field / *Edit Field…* / Toggle Field Codes rồi Font… / Paragraph…; siêu liên kết, chú thích (*Edit / Reply To /
  Delete / Resolve Comment*), danh sách (bullet: Adjust List Indents…, Separate List, Join To Previous List mờ) đứng trước
  Font…; thay đổi theo dõi: *Accept / Reject Insertion* (Deletion, Formatting Change theo loại) + *Track Changes*, Link / New
  Comment; phương trình: *Professional / Linear / Save as New Equation…*, Font… / Paragraph…;
- ô bảng: Search / Synonyms / Read Aloud / Translate trước Insert ▸ / Delete Cells… / Split Cells…; từ sai: *Add to
  AutoCorrect ▸* (gợi ý + AutoCorrect Options…; chọn gợi ý thì thay từ và thêm vào danh sách), không Font… / Synonyms; đầu
  trang: không Copy Link, Read Aloud / New Comment mờ;
- ảnh: Convert… / Edit Picture (mờ như đối chiếu), *Save as Picture…* (`Request::SaveBytes`), Change Picture ▸, Group ▸ (mờ),
  *Bring to Front ▸ / Send to Back ▸*, Link, Insert Caption…, Wrap Text ▸, View Alt Text…, Size and Position…, Format
  Picture…; hình / hộp văn bản: *Add Text / Edit Text* (lệnh mới `shapeAddText`), Edit Points (mờ), như trên, Set as Default
  Shape / Text Box Style (mờ), More Layout Options…, Format Shape…; hình chọn bằng chuột phải được Cut / Copy.
Còn lại: Edit Points, Set as Default … Style (mờ — chưa làm); "Search" hiện cả khi không chọn; kiểm tra ngữ pháp đánh dấu chữ
thường đầu ô bảng mà đối chiếu không.

**Duyệt của main (cùng vòng).** Kích thước hộp: ảnh đối chiếu gồm viền vô hình 8 px trái / phải / đáy — trừ 16 × 8 px thì bằng
BlueDoc ở mọi hộp. Table of Contents: tiêu đề theo lối vào (Table of Contents / Index / Table of Figures / Table of
Authorities thay "Index and Tables"), Modify… mở kiểu TOC 1, đường kẻ 1 px giữa Print / Web Preview (x 389, y 88–378), chấm
dẫn của ô xem trước cách chữ một khoảng, bước 5 px như dấu chấm của phông, dừng trước số trang; Show levels đọc `\o "1-n"`
của trường TOC đầu tiên (không có thì 3 như đối chiếu mở từ References › Custom — số 9 ở ảnh đầu là do mở bằng
`Dialogs(InsertTableOfContents)`); mở hộp thì bàn phím ở thẻ Table of Contents (khung chấm, ← / → đổi thẻ, Tab vào điều
khiển — `Form::focus_tab`); phím truy cập Show page numbers / Right align / Tab leader / Formats / Show levels / Print Preview /
Web Preview / hyperlinks / Options / Modify. Borders and Shading: mặt ô Color là trắng ở cả hai (đo 255), viền xanh của
BlueDoc là tiêu điểm — nay mở với tiêu điểm ở danh sách Style như đối chiếu; phím truy cập Box / Shadow / 3-D / Color / Width.
Thư viện Line: kích thước hộp khớp từng px (110 × 172, 159 × 226, 155 × 100, 155 × 149); đầu mũi tên med 15 × 13 px và chu
kỳ nét đứt 1,6 × độ dày như đối chiếu. Menu chuột phải: biểu tượng (hình của BlueOffice) cho các dòng mới và dòng đối tượng.
Ảnh: `scratchpad/show/doc-28-01` … `doc-28-21` (thư viện, hộp thoại trước / sau, 10 menu chuột phải).

**Menu chuột phải mở bằng chuột (nhập liệu thật).** Để so cùng điều kiện (cả hai có thanh công cụ mini), menu của đối chiếu
được mở lại bằng *cú nhấp chuột phải thật* trên phiên riêng (khoá `%TEMP%\bo-real-input.lock`; trước mỗi cú nhấp kiểm cửa sổ
phía trước và cửa sổ dưới điểm là của tiến trình mình, hai lần; đóng menu bằng Escape gửi qua PostMessage; trả lại cửa sổ
phía trước và vị trí con trỏ; không phím nào khác). Kết quả: dòng giống menu mở bằng bàn phím; *không* có dòng Search khi chỉ
có con trỏ (BlueDoc nay chỉ hiện Search "…" khi có vùng chọn) và *không* gợi ý viết hoa cho chữ đầu ô bảng ("cell" — BlueDoc
bỏ gợi ý `capitalize` trong bảng). Biểu tượng của dòng mờ nay mờ theo nhãn (`popup.rs`), dòng mới có biểu tượng của BlueOffice.

## Dàn trang vòng 15 — chữ trong PDF, chú thích chảy qua cột, gạch nối tiếng Anh (2026-11-30)

Đo trình soạn thảo đối chiếu bằng phiên COM riêng (ẩn, tài liệu mới trong scratch, nội dung tự sinh, `ExportAsFixedFormat`,
không in, không đổi tuỳ chọn ứng dụng; tuỳ chọn gạch nối là thuộc tính của tài liệu). Không dùng phím / chuột thật. Ảnh:
`scratchpad/show/doclayout-15-01…04-*.png`.

0. **Hồi quy dàn trang tăng dần** (do điều phối báo): xoá khối cuối của section làm đoạn trống trước nó thành đoạn giữ ngắt
   section (dàn như dấu section, không chiếm chiều cao); bố cục tăng dần bắt đầu lại từ khối bị đổi nên giữ chỗ đặt cũ. Nay khi
   thay đổi chạm cuối section thì bắt đầu lại sớm hơn một khối. `PROPTEST_CASES=512` xanh.
1. **Chữ trong PDF** (nhân viên xuất PDF hằng ngày). Nguyên nhân: `ccmp` của Cambria tách "ă / ế" thành chữ gốc + dấu; CMap
   ToUnicode gán cả cụm cho glyph chữ gốc (dùng chung với chữ không dấu, lần đầu thắng) và glyph dấu không có ánh xạ. Sửa:
   mỗi cặp (glyph, chữ) một CID (bảng `CIDToGIDMap` khi glyph dùng chung); cụm chữ + dấu ánh xạ từng glyph theo dạng tách
   chuẩn (NFD), cụm khác giữ chữ ở glyph đầu + ActualText; PDF/A giữ chữ của glyph `.notdef` bị bỏ trong ActualText; cuối
   cụm tính theo cụm lớn kế tiếp (RTL). PDF của đối chiếu với Cambria có một glyph cho mỗi chữ tiếng Việt → chữ Latin / Hy
   Lạp / Kirin dựng sẵn được shape không có `ccmp` (văn bản có dấu rời dạng NFD vẫn dùng `ccmp`). Mẫu tiếng Việt, ký tự trích
   sai (MuPDF / Poppler / pypdf / pdfminer): Cambria 202 / 130 / 202 / 703 → 0 / 0 / 0 / 0; Times New Roman, Arial, Calibri và
   4 phông đóng gói 0 → 0. Độ giống chữ (bộ chấm) của corpus r14: Thái 0,386 → 1,000, bảng Thái 0,029 → 1,000, Đông Á
   0,520 → 1,000, Do Thái 0,419 → 0,984, Ả Rập 0,584 → 0,859. Test `bo-engine/tests/pdf_text.rs`: mọi .docx của corpus xuất PDF
   thường và PDF/A-2b có thẻ, đọc lại bằng bộ giải mã CMap / ActualText riêng (`bo_pdf::probe::page_texts`), so với chữ của
   từng dòng chữ (NFC); trên Windows thêm corpus tiếng Việt với phông hệ thống. Ảnh 01.
2. **Chú thích trong section nhiều cột** (thay cách đặt theo cột của vòng 14). Hiệu chuẩn `fn-01…06` (2 / 3 cột, chú thích
   1–16 dòng, tham chiếu ở cột sau) cùng r14-15 / r14-24: một đường phân cách (ở cột đầu); chú thích của trang chảy từ cột
   đầu sang cột sau ở bề rộng cột, phần ở mỗi cột bắt đầu cùng độ cao; chiều cao vùng là nhỏ nhất để mọi chú thích vừa với
   kiểm soát dòng mồ côi / goá (chú thích bị tách giữ ≥ 2 dòng mỗi bên: r14-24 4 + 4 + 4 + 3 dòng trong 3 cột → 6 dòng mỗi
   cột, 5 dòng sẽ để một dòng lẻ); chữ của mọi cột dừng trên vùng. Khi chú thích tham chiếu ở cột sau làm vùng cao lên dưới
   cột đã xong, trang được dàn lại với vùng đó (sàn theo trang; bố cục tăng dần không bắt đầu từ checkpoint của trang đang
   có sàn). r14-24 điểm ảnh 0,1352 → 0,0328, r14-15 0,0445 → 0,0187; bộ fn: 5 / 6 → 6 / 6 trang, 91,5 → 93,0 %,
   0,0795 → 0,0137. Ảnh 02–04.

| Corpus (`SCORER=3`) | Vòng 14 | Vòng 15 |
|---|---|---|
| 96 tệp cũ | 96 / 96, 98,3 %, 0,0145 | 96 / 96, 98,3 %, 0,0145 |
| 30 tệp r13 | 29 / 30, 96,5 %, 0,0222 | 29 / 30, 96,5 %, 0,0222 |
| 30 tệp r13, phông hệ thống | 30 / 30, 98,0 %, 0,0086 | 30 / 30, 98,3 %, 0,0086 |
| 25 tệp r14 | 23 / 25, 76,5 %, 0,0440 | 23 / 25, 82,3 %, 0,0388 |
| 6 tệp fn (mới) | 5 / 6, 91,5 %, 0,0795 | 6 / 6, 93,0 %, 0,0137 |

Không tệp nào kém đi (so từng tệp: đầu dòng khớp, điểm ảnh, số trang). Bảng đo với bản có mục 0–3 (PDF, chú thích, gạch
nối); lưới ký tự, bảng nổi và in kèm markup (mục 4–6) đo riêng trên r14-12 / r14-09 / r14-02.

3. **Gạch nối tiếng Anh** (quy tắc tự viết, ADR-0011). Danh sách đối chiếu: 984 từ tiếng Anh trong cột hẹp căn đều có gạch
   nối tự động (9 lần xuất, 3 / 4 / 5 cột, Times New Roman 9–11 pt; chỉ thuộc tính tài liệu), đối chiếu gạch 849 từ ở 1 237 vị
   trí khác nhau (dữ liệu để ngoài repo; `crates/bo-layout/tests/hyphen_eval.rs` đọc từ `BO_HYPHEN_REF`). Thêm: ngắt trước đuôi
   -ity, -ical, -ous, -ance, -ence, -able, -ible, -ary, -ian, -ics, -ism, -ist, -ally (-ent / -ant sau d / r); âm tiết cuối
   phụ âm + "le" nhận phụ âm (possi-ble); hai nguyên âm đọc tách (actu-ally, vi-olence, audi-ence); de- / re- / pre- / pro- /
   co- giữ cụm phụ âm đầu âm tiết hoặc ngắt trước nguyên âm (de-scribe, re-spond, pro-gram, co-operation); dis- / un-; "qu"
   không tách. Vị trí của đối chiếu mà quy tắc cũng cho phép 79,7 → 88,5 %, từ có đủ mọi vị trí 72,0 → 83,6 %; r14-06
   đầu dòng khớp 39,7 → 43,7 %. Phần còn lại phụ thuộc trọng âm (ben-efit, crit-ical nhưng ba-sically, de-cision): thử một
   heuristic theo âm tiết đầu cho 77 đúng / 96 sai nên không dùng. Ảnh 05.
   Tiếng Thái: cần từ điển từ để ngắt dòng; libthai (LGPL) và từ điển của ICU (giấy phép Unicode) không thuộc danh sách giấy
   phép cho phép; `words_th.txt` của PyThaiNLP theo `pythainlp/corpus/corpus_license.md` là CC0-1.0 (không thuộc danh sách
   MIT / Apache-2.0 / BSD / ISC / MPL-2.0 / Zlib / OFL) → không thêm dữ liệu, chưa làm.
4. **Lưới ký tự Đông Á** (§17.6.5 docGrid `linesAndChars`, r14-12): mỗi ký tự tiến thêm `w:charSpace` / 4096 pt (1157 →
   0,28 pt: MS Mincho 11 pt trên bước 11,28 pt, chữ Times New Roman rộng thêm 0,28 pt mỗi chữ); đoạn `snapToGrid` tắt giữ
   bề rộng. Thêm: MS Mincho không có trong Windows (đi theo phông riêng của đối chiếu) → BlueDoc dùng Tinos và vẽ mọi chữ
   CJK thành `.notdef`; nay họ phông Đông Á thiếu lấy một phông CJK đã cài (Mincho / Song trước, ở máy này MS Gothic).
   r14-12 với phông hệ thống: đầu dòng khớp 45,5 → 95,5 %, điểm ảnh 0,0558 → 0,0141. Ảnh 06.
5. **Bảng nổi** (r14-09): đối chiếu đặt mép ngoài đường viền trái lên vị trí (lưới 0,5 pt ở lề: 72,0–72,48 pt; BlueDoc vẽ
   giữa đường tại 72) và chữ bên cạnh bắt đầu sau mép ngoài đường viền phải + rightFromText. Bảng dời nửa đường viền ngoài,
   vùng bao gồm cả đường viền: chữ cạnh bảng lệch 0,61 → 0,11 pt, điểm ảnh 0,0264 → 0,0233.
6. **In / PDF kèm markup** (r14-02; đo thêm bản sao cỡ A4, Letter, A5 xuất "document showing markup"): vùng bóng khi in
   rộng 194,2 pt (2,7 in) với mọi khổ giấy (màn hình 236 pt), trang + vùng thu nhỏ về khổ của trang, hệ số
   rộng / (rộng + 194,2), căn trái, giữa theo chiều dọc (A4 0,7542, Letter 0,7592, A5 0,6833 — cả ba khớp); nền vùng xám
   (242, 242, 242) từ 63,5 pt trong mép phải trang. BlueDoc: in kèm markup dàn lại bóng cho 194,2 pt rồi thu trang về khổ
   gốc (đường in native và `bo-cli convert --to pdf --markup`). r14-02: cỡ chữ tiêu đề 10,56 = đối chiếu, vị trí lệch
   ≤ 0,1 pt. Còn khác: xoá hiện trong bóng ("Deleted: …") hay gạch ngang tại chỗ tuỳ tuỳ chọn người dùng của đối chiếu
   (BlueDoc gạch tại chỗ). Ảnh 07.

Còn lại (chưa làm vòng này): vị trí ký tự trung tính / số ở cuối dòng RTL (r14-10 / r14-21: đối chiếu đặt "₪" của
"1,250.50 ₪" đầu dòng bên phải và "(1)" cuối dòng bên trái — cần đo thêm cách sắp xếp lại theo dòng); chữ Đông Á cỡ khác
cỡ lưới (chiếm nhiều ô); gạch nối theo trọng âm; ngắt dòng tiếng Thái.

Kiểm tra vòng 15: bo-layout toàn bộ (gồm `PROPTEST_CASES=512` `incremental`, insta không đổi), bo-render, bo-pdf
(`to_unicode`), bo-text (`fonts`: NFD, Cambria hệ thống, phông CJK thay MS Mincho), bo-engine `pdf_text`, `edit_layout14`,
`incremental`, `print_job`, `markup`; clippy sạch (bo-text, bo-pdf, bo-layout, bo-engine, bo-cli).

## Dàn trang vòng 17: chỗ xuống dòng và sang trang so từng dòng với bản đối chiếu

Cách đo: bản sao của tệp mở chỉ đọc trong bản đối chiếu, đọc từng dòng (chữ, trang, vị trí) qua giao diện tự động hoá;
BlueDoc in cùng dạng bằng `cargo run -p bo-layout --example breaks -- --system <thư mục> *.docx` (phông hệ thống: hai bên
dùng cùng tệp phông). Hai chuỗi chữ được so bằng diff; một dòng khớp khi hai bên bắt đầu ở cùng một chữ, một trang khớp khi
chữ đầu trang nằm đầu một trang của BlueDoc. Tệp: 186 tệp của `tests/corpus/doc` và ba bộ tự sinh (30, 20 và 20 tệp; bộ
cuối chỉ độc lập ở đợt sửa đầu: 96,90 → 98,19 % số dòng; sau đó cũng được xem để tìm quy tắc).

| Bộ tệp | Dòng khớp trước | Dòng khớp sau | Đầu trang khớp trước | sau |
|---|---|---|---|---|
| tự sinh 1 (30) | 4217 / 4273 = 98,69 % | 4269 = 99,91 % | 125 / 136 | 132 |
| tự sinh 2 (20) | 3328 / 3439 = 96,77 % | 3411 = 99,19 % | 62 / 112 | 92 |
| tự sinh 3 (20) | 3314 / 3420 = 96,90 % | 3386 = 99,01 % | 66 / 107 | 93 |
| `tests/corpus/doc` (186) | 7885 / 8112 = 97,20 % | 7994 = 98,55 % | 351 / 362 | 352 |

Hàng bảng tách qua trang không so được bằng cách trên (bản đối chiếu đọc lần lượt từng ô); so theo chữ của từng trang trong
PDF: năm tệp bảng khớp 36 / 37 trang.

Quy tắc đo được và đã làm (test: `crates/bo-layout/tests/layout17.rs`, `word_fidelity.rs`, `char_props.rs`, `src/breaks.rs`):

1. **Chỗ được xuống dòng** (§17.3.1.45 wordWrap): chữ La-tinh, Hy Lạp, Ki-rin chỉ xuống dòng sau dấu cách và sau dấu
   gạch nối / gạch ngang, không sau "/", "?", "%", ")" hay giữa số và đơn vị. Từ dài hơn một dòng bắt đầu ở dòng mới và bị cắt
   ở chỗ đầy dòng.
2. **Dấu tab** (§17.3.1.37): xuống dòng trước tab, không giữa tab và chữ sau nó; tab không có chữ theo sau không làm xuống
   dòng; điểm dừng phải / giữa / thập phân nằm ngoài lề phải căn tại thụt lề phải.
3. **Chữ ghép**: không ghép "ti", "ft", "fi" khi tệp không có `w14:ligatures` (Calibri: dòng dài thêm).
4. **Chữ hoa nhỏ** (§17.3.2.33): chữ thường và dấu cách vẽ ở 0,8 cỡ chữ, làm tròn nửa point; chiều cao dòng theo cỡ gốc.
5. **Nâng / hạ chữ** (§17.3.2.24 position): cả ô chữ dời đi nên dòng cao thêm đúng số đó, không nhân theo giãn dòng.
6. **Giữ với đoạn sau** (§17.3.1.14 keepNext, 46 ca + 320 vị trí đoạn nhiều dòng mỗi chế độ): cả chuỗi sang trang cùng nhau,
   kể cả chuỗi dài hơn một trang; đoạn hay bảng cao hơn một trang kết thúc chuỗi. Đoạn nhiều dòng để lại những dòng nó để
   lại được: từ chế độ tương thích 15 chỉ hai dòng cuối (một dòng khi tắt widowControl) đi theo khối sau. Hàng bảng thuộc
   chuỗi khi đoạn đầu của ô đầu có keepNext. Hàng tiêu đề giữ với hàng sau, và chuỗi của bảng xét riêng, chỉ từ chế độ 15.
   Dòng cuối phải ở lại trang chỉ cần chỗ cho chữ, không cần phần giãn dòng bên dưới (360 vị trí).
7. **Chú thích cuối trang** (§17.11, 73 vị trí): chú thích theo widowControl: mỗi bên ngắt có ít nhất hai dòng, chú thích ba
   dòng không tách; không đủ chỗ thì dòng mang số chú thích sang trang. Hai chú thích trên một dòng: chú thích cuối phải bắt
   đầu trên trang; trước chế độ 15 chỉ cần chú thích đầu.
8. **Mục nhiều cột bắt đầu giữa trang** (§17.18.77 continuous, 70 ca): khi phần đầu không vừa, mục sang trang mới, không sang
   cột bên. Cột cân bằng giữ keepNext, keepLines và widowControl (18 ca).
9. **Hàng bảng tách qua trang** (§17.4.6, 110 + 242 + 432 vị trí): chỉ tách khi ô nào cũng hiện ít nhất một dòng (ô có ảnh
   không vừa: cả hàng sang trang). Dòng cuối của một đoạn chỉ ở lại khi khoảng cách sau đoạn cũng vừa, và phần sau của
   hàng tính cả khoảng cách đó. widowControl trong ô chỉ có từ chế độ tương thích 15.
10. **Bề rộng bảng** (§17.4.63 tblW, §17.18.90): phần trăm tính trên bề rộng chữ trừ đường viền.
11. **Tab thập phân** (§17.18.84): số trong ô có điểm dừng thập phân căn theo điểm đó không cần ký tự tab; phần trước dấu
    thập phân không vừa thì xuống dòng (office-38: "9." rồi "876.543.210"). Đo trên máy có dấu thập phân là "." theo vùng
    của Windows. Ngoài trường hợp này, các dấu ". , / :" không cho xuống dòng trong số hay từ.
12. **U+00AD trong chữ** là dấu gạch nối thấy được; chỉ `w:softHyphen` (§17.3.3.29) là gạch nối tuỳ chọn. Đọc HTML và .doc
    đổi U+00AD / 0x1F thành gạch nối tuỳ chọn. Lỗi cũ đã sửa: từ ngắt ở `w:softHyphen` không hiện dấu gạch nối và không tính
   bề rộng của nó.
13. **Đoạn trống sau bảng lồng** ở cuối ô không chiếm chỗ.
14. **contextualSpacing** (§17.3.1.9): bỏ đúng phần khoảng cách của đoạn mang thuộc tính.
15. **Cạnh ảnh chữ chảy quanh** (§20.4.2.17, 314 ca): thụt lề tính từ mép ảnh khi ảnh đẩy dòng; đoạn rời trang có ảnh được
    dàn lại đủ bề rộng.
16. **Tab cuối dòng** (160 ca): tab chỉ còn điểm dừng mặc định ngoài lề phải mở dòng mới.
17. **Trước chế độ 15**: phần giãn dòng dưới dòng cuối trang được lấn vào vùng chú thích và lề dưới.
18. **Gạch nối tiếng Anh**: quy tắc, số đo và quyết định ở ADR-0011, bổ sung vòng 17. Trong dòng căn đều, phần dài hơn của từ
    được giữ khi dấu cách thu lại không quá 1/4 và không quá nửa khoảng hở mà phần ngắn hơn để lại (960 dòng).
    hyphenationZone (§17.15.1.52) không có tác dụng từ chế độ 15; trước đó vùng tính sau dấu cách cuối (432 dòng).

Còn lại: vị trí dấu câu / số cuối dòng ở đoạn phải sang trái (r14-10, r14-21: thứ tự hiển thị của "₪" và "(1)");
ngắt dòng tiếng Thái (cần từ điển); một tệp (chế độ 14) mà bản đối chiếu giữ dòng mang số chú thích và để cả chú thích sang
trang sau; vài dòng đơn lẻ chưa rõ nguyên nhân; từ tiếng Anh mà quy tắc chia khác. Phần lớn dòng lệch của corpus là do cách
so: phương trình, biểu đồ, SmartArt, thứ tự ký tự phải sang trái, chữ đã xoá có theo dõi.

## Dàn trang vòng 18: khung chữ, danh sách ảnh, ô gộp, chữ Đông Á, chữ trên trang chiếu

Cách đo: hai bên xuất PDF với cùng phông hệ thống, so từng hàng chữ nhìn thấy (cùng chữ và cùng trang). Các bộ tệp tự sinh
được chạy một lần và ghi số trước khi xem chi tiết; bộ thứ hai chỉ mở sau khi sửa xong.

| Bộ tài liệu tự sinh | tệp | dòng | trước | sau |
|---|---:|---:|---:|---:|
| Văn bản, bộ dùng để tìm quy tắc | 39 | 10 697 | 91,32 % | 99,30 % |
| Văn bản, bộ chưa xem (chạy một lần) | 39 | 9 666 | 92,49 % | 98,70 % (nay 99,15 %) |
| Văn bản, bộ thứ ba (chạy một lần, sau đó dùng để tìm quy tắc) | 61 | 21 066 | 93,66 % | 98,39 % |
| Trang chiếu, bộ dùng để tìm quy tắc | 15 | 5 911 | 90,44 % | 99,44 % |
| Trang chiếu, bộ chưa xem (chạy một lần) | 15 | 6 109 | 90,70 % | 98,92 % (nay 99,56 %) |
| Văn bản, bộ thứ tư (chưa xem, chạy một lần cuối vòng) | 61 | 20 714 | 88,91 % | 97,65 % |
| Trang chiếu, bộ thứ ba (chưa xem, chạy một lần cuối vòng) | 15 | 6 064 | 90,83 % | 99,22 % |

Bộ thứ tư: số trang bằng nhau 51 → 59 trên 61 tài liệu; yếu nhất là chú thích cuối trang với cột (85,16 %, hai trên bảy
tài liệu ngắt trang khác). Tỉ lệ này không đo chỗ đứng theo chiều dọc; riêng trang chiếu, dòng cùng chữ đứng lệch không quá
0,5 pt: 99,60 / 99,98 / 99,62 % (ba bộ), trước mục 25 và 26 là 81,17 / 77,48 % (hai bộ đầu).

Tỉ lệ: dòng có cùng chữ trên cùng trang. Bộ chưa xem theo loại, trước → sau: khung chữ 89,88 → 95,72; đầu/chân trang
95,23 → 95,23; ô gộp dọc 98,32 → 99,74; danh sách ký hiệu ảnh 50,00 → 100; chữ Đông Á 66,22 → 96,79; quyết định 100 → 100;
hợp đồng 98,13 → 100; biên bản 98,35 → 98,35 (hàng chấm dẫn, chỉ khác khi đọc PDF); hồ sơ thầu 99,67 → 99,67.

Quy tắc đo được và đã làm (test: `crates/bo-layout/tests/layout18.rs`, `src/breaks.rs`, `src/bidi.rs`,
`bo-pptx/src/text_layout.rs`):

1. **Khung chữ và hình có chữ chảy quanh** (§20.4.2.17–19, 960 + 600 vị trí): vật vượt cuối vùng chữ được nâng lên cho vừa;
   khi đó nó nằm cạnh dòng đầu của đoạn thì cả đoạn sang trang. Trước chế độ tương thích 15 nó ở lại, chỉ cần nằm trong
   trang. Vật kiểu trên-và-dưới sang trang cùng đoạn khi không còn chỗ cho dòng bên dưới; dòng ở trên nó cần cả phần giãn
   dòng. Vật không ra ngoài hai mép trang. Khung vừa chữ (§21.1.2.1.4 spAutoFit) lấy chiều cao của chữ, không theo số lưu
   trong tệp. Đoạn phía trên chảy quanh vật rồi đẩy đoạn neo sang trang: vật đi theo, đoạn trên trở lại như cũ.
2. **Dấu đầu dòng bằng ảnh** (§17.9.10 lvlPicBulletId, §17.9.21 numPicBullet): đọc, giữ khi lưu, vẽ. Chiều cao = số ghi trong
   tệp × (cỡ chữ − 2 pt) / cỡ gốc. Dòng có ảnh cao hơn chữ không có external leading ở trên.
3. **Danh sách nhiều cấp**: cấp bị nhảy qua được tính là đã dùng (15 danh sách).
4. **Ô gộp dọc qua trang** (§17.4.84 vMerge, 640 ca): chữ tiếp tục ở trang sau, phần của mỗi trang căn theo vAlign trong phần
   đó; hàng cuối chỉ cao thêm theo chữ còn lại. Hàng cuối bị tách thì phần đầu cũng cao thêm theo chữ gộp.
5. **Hàng cuối trang** (287 ca mỗi chế độ, viền 0 / 0,5 / 1,5 / 3 pt): hàng nào cũng cần chỗ cho đường viền dưới, không chỉ
   hàng cuối bảng.
6. **Khoảng cách giữa chữ Đông Á và chữ khác** (§17.3.1.2 autoSpaceDE, §17.3.1.3 autoSpaceDN, 76 cặp × 5 phông): 1/4 cỡ chữ
   sau ký tự Đông Á, nửa bề rộng trung bình của phông sau chữ La-tinh hay số. Dòng căn đều thu khoảng này tối đa một nửa,
   và không quá nửa phần mà mỗi khoảng sẽ giãn ra nếu từ cuối xuống dòng.
7. **Chỗ xuống dòng Đông Á** (§17.3.1.16 kinsoku, §17.3.1.21 overflowPunct, 110 dấu): theo ngôn ngữ `w:lang@eastAsia`: danh sách
   riêng cho ja, zh-CN, zh-TW; ko chỉ xuống dòng ở dấu cách và gạch nối. Dấu câu được treo ngoài lề: từ chế độ 15 chỉ ở đoạn
   căn đều.
8. **Căn đều chữ Đông Á**: dòng không có dấu cách giãn đều giữa các ký tự; có dấu cách hay khoảng ở mục 6 thì chỉ giãn các
   khoảng đó, theo cùng tỉ lệ.
9. **Phải sang trái** (UAX #9): chữ số, dấu tiền và ngoặc theo cấp của run (`w:rtl`): 1108 / 1108 thứ tự khớp; ngoặc 3544 / 3564 và
   2926 / 3564, phần còn lại là lỗi hiển thị của bản đối chiếu, không làm theo.
10. **Chữ trên trang chiếu**: bề rộng mỗi ký tự làm tròn 1/576 inch, kerning chỉ khi `a:rPr@kern` cho phép (762 / 762 chỗ xuống
    dòng của 168 khung); dòng cao 1,2 × cỡ chữ với mọi phông (181 khung, 26 phông); chữ tự thu theo cỡ nguyên point; khoảng
    cách đoạn theo phần trăm tính trên dòng gần nhất; dòng được kết thúc ở chỗ hai run gặp nhau (lỗi cũ); đoạn cấp cao hơn
    làm danh sách số ở cấp dưới đếm lại từ đầu.
11. **Chữ xoay trong khung trang chiếu** (§20.1.10.83: `vert`, `vert270`, `eaVert`, `mongolianVert`): lề giữ nguyên cạnh của
    khung; `mongolianVert` xếp cột từ trái sang; khung tự co giãn theo bề rộng, cạnh ở phía neo đứng yên (18 khung).
    Chữ không ngắt dòng (`wrap="none"`) rộng hơn khung thì tràn đều hai bên khi căn giữa, tràn trái khi căn phải.

12. **Chữ xếp đứng từng ký tự** (`wordArtVert`, `wordArtVertRtl`): mỗi ký tự một ô, xếp từ trên xuống (1096 ký tự
    trong 65 khung); cột `wordArtVert` đi từ trái sang; ngoặc, mũi tên và dấu … nằm nghiêng như chữ xoay; chữ Do Thái, Ả Rập theo thứ tự đọc. Dấu 。 và 、 chưa đứng đúng góc ô của chữ dọc.
13. **Chữ nâng / hạ trên trang chiếu**: ngưỡng kerning (§21.1.2.3.9 `kern`) so với cỡ đầy đủ của chữ, không phải cỡ nhỏ
    của chỉ số trên / dưới; chữ tự thu thì so với cỡ sau khi thu (395 từ, sai 28 → 4).
14. **Nét mảnh và nét thường**: phông mảnh cùng họ (Calibri Light trong họ Calibri) được hỏi trước không còn thay cho nét thường.
15. **Chú thích trong mục nhiều cột** (§17.11, 260 cặp mục ở các chế độ 11, 12, 14, 15): từ chế độ 15 mọi chú thích của trang dùng số
    cột của mục có chú thích đầu tiên; trước đó mỗi cột có vùng chú thích riêng sát chân cột (kể cả khi
    vài dòng cuối của chú thích sang cột sau), và mục liền trang có chú thích thì
    kết thúc trang. Mục kiểu nextColumn chỉ ở lại trang khi số cột bằng nhau.
16. **Đầu và chân trang**: chữ thân trang tránh cả vật của đầu / chân trang (48 ca × 3 chế độ). Trang trống chèn trước mục trang
    lẻ / chẵn không có đầu và chân trang. Đoạn trống chỉ mang dấu ngắt mục không mở trang mới.
17. **Hàng cao cố định và ô gộp ở cuối trang**: chữ và ảnh thừa của hàng `exact` bị cắt; ô gộp dọc có đường đóng ở cuối trang.
18. **Dòng có dấu đầu dòng bằng ảnh** cao theo phông của chữ, không theo phông của cấp danh sách.
19. **Nhiều vật cạnh nhau** (§20.4.3.7 `largest`, 32 cặp × 2 chế độ): từ chế độ 15 bên rộng hơn tính trên cả dòng, trước đó tính trên
    khoảng mà vật khác chừa lại. Dòng bị vật trên-và-dưới đẩy xuống được ngắt theo chỗ mới, không theo chỗ cũ.
20. **Phông Đông Á mặc định của tệp** (§17.7.5.1 docDefaults, §17.8.3.2 charset, 47 tệp): khi đó không phải phông chủ đề, không phải
    phông Đông Á quen tên (Yu Gothic, Malgun Gothic, Microsoft YaHei… chỉ được ứng dụng đối chiếu nhận khi đã có chữ dùng tới, và
    nhớ tới hết phiên chạy: 24 tệp mở theo thứ tự) và bảng phông không ghi bộ ký tự Đông Á, thì không có khoảng cách ở mục 6 và không treo dấu câu.
    Kiểu đoạn và phông của run không ảnh hưởng.
21. **Chữ dọc trong khung và ô** (84 khung về bước cột; 54 khung và 30 ô mỗi chế độ về chỗ đặt): chiều cao của phông tăng 1,63 % cỡ
    chữ ở mỗi phía, giãn dòng theo hệ số nhân cả phần này; dòng cao cố định, cao tối thiểu và khoảng cách đoạn không đổi. Khi
    cột không vừa: từ chế độ 15 luôn thấy từ cột đầu, trước đó giữ theo neo (giữa hoặc cuối).
22. **Khung nhiều cột trên trang chiếu** (§21.1.2.1.1 numCol, 22 đoạn văn × 16 chiều cao): chữ vừa thì lấp đầy từng cột; chữ quá
    dài cho mọi cột thì chia đều, tức lấy chiều cao cột nhỏ nhất để vừa số cột.
23. **Chữ tự thu khi tràn khung** (§21.1.2.1.3 normAutofit): trang chiếu chỉ hiện tỉ lệ đã lưu trong tệp; tệp không có tỉ lệ thì chữ
    hiện đủ cỡ và có thể tràn khung. Tỉ lệ được tính và ghi vào tệp khi sửa chữ, định dạng hoặc kích thước khung, trong cùng bước
    hoàn tác. Tệp chuyển từ định dạng khác (.odp, .ppt) được ghi tỉ lệ ngay khi mở. Phần hình vẽ
    của sơ đồ do ta xếp ghi sẵn cỡ chữ cuối cùng (point nguyên) và giãn dòng, không ghi tự thu, như tệp của ứng dụng đối chiếu;
    phần hình vẽ có sẵn trong tệp thì giữ nguyên.
    Tính lại tỉ lệ khi đổi chủ đề, cỡ trang chiếu hoặc bố cục là giả định, chưa đo được trên ứng dụng đối chiếu.
24. **Phương trình trên trang chiếu** ([MS-ODRAWXML] a14:m, 144 dòng, 14–48 pt): dòng cao ít nhất như dòng chữ cùng cỡ (0,973 trên và
    0,227 dưới đường gốc); phân số và phần cao hơn được chừa thêm khoảng 0,15 cỡ chữ ở trên. Căn thức còn lệch tới 0,07 cỡ chữ.
25. **Hàng bảng trên trang chiếu** (§21.1.3.18 tr `h`, 10 bảng): `h` là chiều cao ít nhất; khi mở tệp, hàng thấp hơn chữ của nó
    được nâng lên. Ô gộp dọc: hàng cuối nhận phần còn thiếu. Chữ xoay không tính. Tệp giữ chiều cao cũ
    cho tới khi chính chiều cao của bảng được sửa: mở rồi lưu không đổi trang chiếu.
26. **Chân của chữ trên trang chiếu** (§21.1.2.2.5 lnSpc, 14 hộp + 7 bảng): dưới dòng cuối luôn là phần dưới đường chân của
    giãn dòng đơn, dù giãn dòng là bao nhiêu; quyết định chỗ đứng khi neo giữa/dưới, chiều cao hàng bảng và hộp tự giãn.

Còn lại: chú thích một dòng cuối trang bản đối chiếu dời sang trang sau (bộ thứ tư, tài liệu 50);
vật trên-và-dưới trong đầu trang chưa đẩy chữ của chính đầu trang ở chế độ 15;
phông thay thế khi phông Đông Á thiếu chữ (dòng cao khác); một mục hai cột ở chế độ 15 không được chia đều; vài dòng đơn lẻ; tiếng Thái còn vài chỗ cuối
dòng (r14-11 65/67 dòng, r14-23 26/30 dòng, so theo chữ không tính dấu).

## Dàn trang vòng 19: dấu đầu dòng, khoảng cách đoạn cạnh hình, chữ Đông Á không ghi ngôn ngữ

1. **Dấu đầu dòng cao hơn chữ** (§17.3.1.33 spacing@line, 88 trường hợp, Times New Roman / Calibri 12 pt, Symbol, Courier New 20 pt, số
   20 pt): nâng dòng một lượng không đổi ở mọi giãn dòng từ 0,8 đến 3; trước đây lượng này bị nhân với giãn dòng.
2. **Khoảng cách đoạn và hình neo theo đoạn** (§20.4.2.11 positionV, §20.4.2.17, §20.4.2.19): gốc đo là cuối đoạn trên cộng khoảng sau của nó,
   tức nằm trên phần khoảng trước vượt khoảng sau; trước đây ta đo từ dưới phần đó nên hình thấp hơn đúng bằng nó. Như nhau ở chế độ 14 và 15,
   hình không bao, bao vuông, trên-và-dưới, trong ô bảng và đầu mục. Phần khoảng trước ấy thuộc dòng đầu của đoạn: hình chỉ chạm phần
   này cũng đẩy hoặc thu hẹp dòng đầu, và dòng bị đẩy giữ nguyên khoảng ấy dưới hình. Trước chế độ 15, khoảng sau thuộc dòng cuối: hình bắt
   đầu trong khoảng đó đứng cạnh dòng ấy, và dòng cùng khoảng sau phải vừa trang. Từ chế độ 15, hình có chữ chảy quanh không lên quá lề
   trên. Trước chế độ 15, đoạn có "ngắt trang trước" giữ khoảng trước (trừ khoảng sau của đoạn trên) ở đầu trang.
   Hình bao sát (đa giác): xem vòng 20. **Trong ô bảng** (78 ô): chữ chảy quanh hình neo trong ô, kể cả dòng phía trên đoạn neo; canh trái /
   giữa / phải theo bề rộng chữ của ô, vị trí theo "trang" tính từ mép ô, hình có chữ chảy quanh không ra khỏi ô; hàng cao tới đáy hình, từ chế độ
   15 cộng thêm khoảng cách dưới của hình. Hình không bao không làm hàng cao thêm. Hình đặt ngoài ô
   (`layoutInCell` tắt): xem vòng 20.
   Hình không bao đi theo chỗ cuối cùng của đoạn khi chữ bị hình khác đẩy xuống (r13-16: 26,9 pt).
   Một dấu cách cũng co với chữ đầu từ sau (" T", " Y", " A" của Arial, Times New Roman): 1.796 trên 1.800 khung khớp (trước đó 1.712).
   **Sơ đồ trong tài liệu** (SmartArt, nhóm hình, khung vẽ) và biểu đồ trong nhóm hình được vẽ bằng hình và chữ thật trên màn hình, trong PDF và khi
   in, không còn là ảnh 144 dpi; PDF có thẻ, PDF/A và PDF có dấu trang vẽ cả biểu đồ và nét mực như trang (trước đó là ảnh, nét mực bị mất).
   **Aptos** (phông chỉ có trong kho riêng của bộ văn phòng, ta không đọc): Carlito thay thế, bề rộng chữ nhân một hệ số trung bình cho mỗi
   kiểu, đo trên 24 dòng Việt và Anh (Aptos 1,043, đậm 1,072; Display 0,970 / 0,997; Narrow 0,957 / 0,968). Từng dòng còn lệch tới 1,7 %.
   **Hàng tiêu đề bảng** (§17.4.78) không bị cắt ở cuối trang mà sang trang sau nguyên hàng (54 bảng mỗi chế độ 14, 15); hàng cao hơn một trang
   thì sang trang rồi mới cắt (chế độ 14 của đối chiếu bỏ phần thừa, ta vẫn hiện hết). Ô canh giữa / dưới canh theo phần hàng nằm trên trang
   đầu; phần còn lại bắt đầu từ trên.
   **Trong đầu trang và chân trang** (168 trường hợp): gốc đo như trên; từ chế độ 15 chữ đầu trang chảy quanh hình của chính nó và hình trên-và-dưới làm đầu
   trang cao thêm; ở chế độ 14 thì không. Đầu trang cũng chảy quanh hình đặt theo trang
   hay lề trên (chân trang: vòng 20).
3. **Chữ Đông Á không ghi ngôn ngữ** (§17.3.2.20 lang@eastAsia, 135 dấu, 5 tệp): không dấu nào bị giữ ở đầu hay cuối dòng.
4. **Kerning** (§17.3.2.19 kern, 112 dòng, 7 phông, 28 pt): khi bật kerning, chữ ghép dấu của Cambria được tách như phông quy định nên "Yế"
   kern như "Ye"; khi bật chữ ghép (`w14:ligatures`), bảng `kern` cũ không còn tác dụng ở phông không kern chữ Latinh qua GPOS (Tahoma). Ứng dụng trình chiếu
   đối chiếu chỉ dùng bảng `kern` cũ khi phông có (14 phông, 22 cặp chữ, 40 pt, lệch dưới 5/1000 em): "kế" của Calibri Light không kern, còn
   Segoe UI, Palatino Linotype, Garamond, Century kern khác với GPOS.
   Bề rộng cả dòng, tính cả kern, được làm tròn lên bội của 1/8 pt trước khi so với chỗ có (1.800 hộp hẹp dần từng 0,03 pt, 30 dòng, 6 phông:
   29 dòng đúng, Arial 16 pt lệch một nấc xuống).
   Cặp dấu cách – chữ đầu từ sau (" T", " Y", " A" của Arial, Times New Roman) cũng được kern.

## Dàn trang vòng 20: văn bản hành chính, cột bảng, cuối trang gạch nối, chân trang

Bộ mới chưa từng dùng để sửa (42 tệp, 16.542 dòng; 37 tệp tự sinh theo kiểu văn bản hành chính, hồ sơ thầu, hợp đồng, biên bản, hoá đơn, 5 tệp do
chính bản đối chiếu ghi), đo trước khi sửa gì: 96,13 % dòng cùng chữ trên cùng trang, 39/42 tệp cùng số trang; riêng 37 tệp tự sinh 99,76 %, 5 tệp kia
71,4 %. Các quy tắc đo được:

1. **Cột co theo nội dung** (§17.4.53 tblLayout, §17.4.72 tcW `auto`): bề rộng cột lấy theo chữ, không theo canh lề. Hàng đầu canh giữa trước đây
   làm mọi cột ngắn rộng thêm 18 pt, cột chữ hẹp đi và xuống dòng nhiều hơn; giờ sáu cột của bảng mẫu lệch dưới 0,1 pt.
2. **Bề rộng ô và lưới** (§17.4.72 tcW, §17.4.16 gridCol, 208 bảng): bảng không có bề rộng riêng lấy cột theo ô, khác lưới một twip cũng tính; các hàng
   khác nhau thì lấy ô rộng nhất. Bảng có bề rộng riêng (`tblW` dxa) co các cột ấy theo tỉ lệ. Như nhau ở chế độ 14, 15, cố định hay tự động.
3. **Dòng chạm mép** (252 dòng mỗi chế độ): dòng vừa khít còn ở lại, dài hơn từ 0,0008 pt là xuống dòng. Dòng căn đều giữ từ cuối
   bằng cách thu dấu cách thì được quá giới hạn thu tới 0,003 pt (r13-16).
4. **`isLgl`** (§17.9.4) đổi mọi số thành số thường nhưng giữ số 0 đứng đầu của `decimalZero`: "Section 1.01".
5. **Gạch nối ở cuối trang hay cột** (§17.15.1.10, 47 cột chữ): từ chế độ 15, dòng cuối kết thúc giữa một từ thì sang trang sau, một lần (dòng trên nó
   được phép gạch nối), cả khi nó là dòng duy nhất của đoạn, và trước khi xét dòng mồ côi. Dấu gạch nối tuỳ chọn (§17.3.3.29) không bị xét; chế độ 14
   không có quy tắc này. Chỗ ngắt của năm từ thường gặp theo bản đối chiếu (ad-min-istra-tion, doc-u-men-ta-tion…).
6. **Hình bao sát** (§20.4.2.20 wrapTight, wrapThrough, 7 đa giác, 3 chỗ đặt): từ chế độ 15, dòng giữ cả `distT` / `distB` với đa giác nên cạnh dốc đẩy
   chữ ra thêm khoảng ấy nhân độ dốc; chế độ 14 chỉ dùng `distL` / `distR`.
7. **Chân trang quanh hình đặt theo trang hay lề** (84 chân trang): từ chế độ 15, chân trang đứng ở chỗ nó có khi không có các hình ấy rồi chữ chảy
   quanh từ đó, có thể xuống quá mép trang; chế độ 14 không chảy quanh.
8. **Khung cao theo chữ** (`spAutoFit`, 288 khung, 4 phông, 6 cỡ, 3 kiểu giãn dòng): đã khớp, không sửa.
9. **Chữ trong sơ đồ và nhóm hình của tài liệu** (một nhóm 90 khung, 4 phông; sơ đồ của ba tệp mẫu): theo quy tắc của tài liệu, không theo trang trình chiếu.
   Dòng cao bằng dòng của chính phông, cả khoảng dẫn ngoài (hhea lineGap) phía trên chữ (trang trình chiếu: 1,2 × cỡ chữ), phần thêm của giãn dòng nằm dưới dòng, chữ cao hơn khung bắt đầu từ mép trên
   dù canh giữa hay dưới, bề rộng dòng không làm tròn lên 1/8 pt. Nhóm hình còn thụt chữ thêm nửa nét viền và theo giãn dòng, khoảng cách ghi trong
   đoạn; sơ đồ thì không thụt. Tài liệu không có chủ đề: chữ sơ đồ dùng Arial. Chữ trong nhóm hình lấy
   phông, cỡ, đậm, canh lề, giãn dòng từ kiểu đoạn và mặc định của tài liệu (trước đây chữ không ghi cỡ ra 18 pt).
   Chữ không vừa hình trong **nhóm hình** bị cắt ở hình (1.505 hình, 3 tệp): vùng thấy được là khung chữ của hình, bớt lề trên và dưới; dòng
   được ra hết hai bên dù có lề trái, phải. Hình xoay thì vùng xoay theo; chữ xoay (`vert`) thì hai đầu dòng bớt lề trên trừ lề trái; chữ
   không xuống dòng (`wrap` none) không bị cắt hai bên. Sơ đồ (SmartArt) không cắt. Chưa đo: hình co theo chữ (`spAutoFit`), chữ có hiệu ứng.
   Còn lại: bản đối chiếu nới hình không xuống dòng ra bằng bề rộng trang; hình trong nhóm nằm ngoài khung nhóm bị ta cắt, bản đối chiếu thì không.
10. **Số thứ tự theo dấu đoạn** (§17.3.1.29 pPr/rPr, §17.9.24 rPr của cấp, 17 thuộc tính, mỗi cái ở dấu đoạn, ở cấp và cả hai): số lấy phông, cỡ,
   đậm, nghiêng, màu, giãn chữ, chữ hoa… của dấu đoạn, thuộc tính của cấp thắng; gạch chân, nền và chữ ẩn của dấu đoạn không áp cho số; chữ hoa
   nhỏ không bao giờ áp cho số. Chữ của số không kern (48 số, 4 phông), chữ ghép (`w14:ligatures`) thì có.
   Canh số (§17.9.7 lvlJc, 252 số, như nhau ở chế độ 14 và 15): canh phải thì số kết thúc ở thụt lề dòng đầu, canh giữa thì có tâm ở đó, dấu cách
   sau số (`suff` space) được tính vào bề rộng; tab sau số được dừng ngay ở thụt lề trái mà số vừa chạm. Đoạn phải sang trái chưa đo.
   Dấu cách sau số lấy phông Arial khi cấp không nêu phông, dù số ở phông nào (84 số).
11. **Chú thích cuối trang của đoạn giữ liền** (§17.3.1.14 keepLines, §17.3.1.15 keepNext, §17.11; 1.752 chỗ mỗi chế độ 14 và 15, khớp hết; trước
   khi sửa lệch 420): đoạn giữ nguyên dòng phải vừa trang cùng chú thích của nó, riêng chú thích cuối cùng được chia (ít nhất hai dòng). Đoạn
   giữ với đoạn sau tính cả chú thích ở các dòng đầu mà đoạn sau phải giữ; chế độ 14 đòi chú thích của tiêu đề nằm trọn, chế độ 15 cho chia.
   Khi đoạn và chú thích vừa nhưng đoạn sau không vừa: chế độ 15 chỉ đưa hai dòng cuối sang trang, chế độ 14 đưa cả đoạn.
   Chú thích trong mục 2–3 cột có một, hai chú thích: 304 trên 304 trường hợp khớp.
   Để ngỏ, không đoán: (a) `ww-16`, trang 9 chỉ gồm một chuỗi tiêu đề giữ liền dài hơn trang; ở đó cả chú thích sang trang sau, bỏ keepLines
   thì trở lại bình thường (8 biến thể); (b) `fb-47`, `fb-50`, `ft-47`, mục nhiều cột có từ mười chú thích: bản đối chiếu dừng trang sớm hơn.
12. **Hình đặt ngoài ô** (§20.4.2.3 anchor@layoutInCell tắt, 112 bảng mỗi chế độ): trước chế độ 15 hình tính từ cột chữ (ngang) và từ chỗ đoạn neo
   khi chưa bị đẩy (dọc); hàng nào chạm hình thì xuống dưới hình, kể cả hàng phía trên, chữ quanh bảng chảy quanh hình. Hình không bao chỉ lấy gốc
   ngang của cột. Từ chế độ 15 thuộc tính này không có tác dụng và hình có chữ chảy quanh không lên quá mép trên của ô.
   Chưa đo: bảng lồng, bảng nổi, bảng trong đầu trang.
13. **Đường kẻ trên chú thích** (§17.11.23 separator, 9 kiểu × 2 chế độ, khi có và không có tên trong settings): là một đoạn thường, tính đủ khoảng
   trước, sau, giãn dòng và cỡ chữ mà tệp ghi cho nó. Trước đây ta luôn lấy khoảng trước của kiểu Normal nên trang mất tới một dòng khi tệp ghi 0.
   Settings không nêu tên nó (§17.11.9) thì bản đối chiếu dùng một dòng đơn không khoảng cách.
14. **Chữ sang trang mới gặp hình neo ở đoạn phía dưới**: chảy quanh hình, cả đoạn sang nguyên lẫn phần dòng còn lại; trước đây chữ đè lên hình.
15. **Dấu dẫn của tab** (§17.3.1.37 leader, 238 dòng, 5 phông, cả trong ô bảng; chấm, gạch, gạch dưới): dấu đứng ở bội của một bước tính từ mép trái
   trang, bước là bề rộng dấu làm tròn tới 1/600 inch ở cỡ chữ cũng làm tròn như vậy, nên các dòng thẳng cột nhau. Chưa có: `middleDot` (đang vẽ như dấu chấm).
16. **Chữ nghiêng của phông không có bản nghiêng** (Tahoma, phần lớn phông Đông Á): nghiêng 1/3 quanh đường chân chữ, bề rộng không đổi.
17. **Độ cao của chỉ số trên, dưới** (25 phông × 12/24/36 pt): 0,34 em và 0,085 em, nhưng không quá độ dời phông tự ghi (`OS/2`): Cambria, Georgia,
   Century, Book Antiqua, Palatino Linotype chỉ nâng 0,25–0,28 em. Chưa khớp: Garamond (bản đối chiếu nâng 0,35 dù phông ghi 0,23), Segoe UI và
   Ebrima (0,38–0,41), cỡ chữ nhỏ của Garamond, Palatino, Sylfaen, Impact (0,53–0,60 thay vì 0,65).
18. **Ảnh GIF, BMP, TIFF khi xuất PDF**: trước đây ra ô xám (gồm cả dấu đầu dòng bằng hình); nay ghi điểm ảnh, trên màn hình vốn đã đúng.
19. **Khoảng sau của đoạn cuối trang có chú thích** (28 kiểu × 100 vị trí, thêm 22 × 90): từ chế độ 15 phải nằm trên vùng chú thích, nếu không cả đoạn (theo
   quy tắc dòng mồ côi) sang trang sau; ở chế độ 14 chỉ khi chính dòng cuối gọi chú thích. Trang không có chú thích thì khoảng này vẫn được tràn lề dưới.
   `contextualSpacing` bỏ khoảng này thì không tính.
20. **Ký tự chèn từ bảng ký hiệu** (§17.3.3.30 sym, 40 ký tự của 7 phông): trước đây **không hiện gì**. Nay hiện bằng đúng phông ký hiệu nếu máy có, không
   thì ký tự Unicode gần nhất (☐ ☑ ✔ ➢ α ≥ …); là một chữ của từ chứa nó, không tạo chỗ ngắt dòng. Dấu đầu dòng Wingdings / Symbol cũng dùng phông thật
   (trước đây lấy ký tự emoji rộng hơn nên chữ sau bị đẩy sang mốc tab kế tiếp).
21. **San đều cột trước dấu ngắt mục liền trang** (§17.18.77 `continuous`; 420 mục mỗi bộ: hai cột, ba cột, cỡ chữ lẫn, có chú thích; chế độ 14 và 15):
   cột bắt đầu cao bằng tổng chiều cao chữ (kể cả khoảng sau cuối cùng) chia số cột, chưa đủ chỗ thì cao thêm một dòng trung bình (chế độ 14), khoảng
   sau cuối cùng được tràn; chế độ 15 cao thêm ít hơn (ta lấy 0,75 dòng, chưa rõ quy tắc đúng) và chữ cao đúng bằng cột thì coi như không vừa.
   Khoảng cách giữa hai đoạn nằm ở chỗ hết cột được trả lại khi cả hai vào một cột; đoạn đầu cột giữ phần khoảng trước lớn hơn khoảng sau của đoạn
   trên. Mục kế tiếp bắt đầu dưới khoảng sau của đoạn kết thúc mỗi cột. Mô hình khớp chỗ ngắt cột 577/597 mục (chế độ 14), 533/592 (chế độ 15).

Bộ mới thứ tám chưa từng dùng để sửa (16 tệp do chính bản đối chiếu ghi, kiểu thông báo hành chính, 4.162 dòng): 97,07 % dòng khớp cả chữ lẫn trang,
16/16 tệp đúng số trang trước khi sửa mục 13–16.
Bộ mới thứ chín, cũng chưa từng dùng để sửa (16 tệp hợp đồng, biên bản do chính bản đối chiếu ghi: tab dấu dẫn, ký hiệu chèn, danh sách, khung chữ, hai cột,
bảng tiền, chú thích, mục lục; 5.575 dòng), đo sau mục 13–20 và trước mục 21: 99,16 % dòng khớp cả chữ lẫn trang (mã khác nhau của cùng một ký hiệu trong
hai tệp PDF không tính là lệch; tính cả thì 98,01 %), 15/16 tệp đúng số trang.
