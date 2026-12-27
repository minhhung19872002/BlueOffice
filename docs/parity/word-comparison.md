# BlueDoc so với Word (bản desktop Microsoft 365 và bản web)

Bảng đối chiếu từng tab, nhóm, lệnh của Word với BlueDoc. Nguồn phía Word: tài liệu công khai trên
support.microsoft.com / learn.microsoft.com và quan sát black-box (clean-room, `CLAUDE.md`). Nguồn phía BlueDoc:
ribbon trích từ bản web đang chạy (`tests/e2e`, 2026-12-15, cửa sổ 2560 px, tiếng Anh), `EditCommand`
(`packages/platform/src/types.ts`) và `docs/parity/MATRIX.md`.

Trạng thái: **Có** (dùng được như Word) · **Một phần** (có nhưng thiếu tuỳ chọn, hoặc nằm ở chỗ khác) · **Chưa** ·
**Cố ý khác** (có lý do ghi bên cạnh) · **Ngoài phạm vi** (Copilot, dịch vụ AI / đám mây riêng của Microsoft).
Tổng số ở cuối tệp do `python scripts/word-comparison-count.py` đếm lại.

## File (Backstage)

| Word | BlueDoc | Trạng thái | Ghi chú |
|---|---|---|---|
| Home (trang chủ Backstage) | Home (New, Open, Recent) | Có | trang mặc định khi chưa mở tài liệu; có tài liệu thì mở Info |
| New › Blank document | File › New | Có | |
| New › Templates | New from template | Có | mẫu riêng (8 mẫu NĐ 30 + mẫu chung) |
| Open › Recent, pinned | Open › Pinned and recent | Có | |
| Open › Browse / This PC | Open › Browse | Có | |
| Open › OneDrive / SharePoint | BlueDrive / host WOPI | Cố ý khác | kho của bộ Blue thay cho OneDrive |
| Info › Properties | Info › Properties | Có | 13 thuộc tính core/app |
| Info › Protect document | Info › Protect (mật khẩu, chỉ điền biểu mẫu, đánh dấu bản cuối) | Một phần | chưa có Restrict editing theo vùng người dùng |
| Info › Inspect document | Check document | Có | thông tin cá nhân, nội dung ẩn, trợ năng, tương thích |
| Info › Version history | Version history | Có | |
| Info › Manage document (khôi phục bản chưa lưu) | Khôi phục khi mở lại, Info › Recover unsaved documents | Có | bản tự lưu (15 s) mở thành tài liệu mới "… - Recovered"; chỉ giữ bản gần nhất |
| Save | Save (Ctrl+S) | Có | |
| Save As | Save as | Có | .docx / .docm / .dotx / .dotm |
| Save As › định dạng khác | PDF, HTML, MHT, Flat XML, EPUB, ODT | Có | |
| Save a Copy | Save a copy | Có | tệp mới "… - Copy"; tài liệu đang mở giữ tên và trạng thái chưa lưu |
| Print (xem trước + thiết lập) | Print | Có | luồng in chung CORE-PRINT-001 |
| Share › mời người | Share | Một phần | chỉ khi mở từ BlueDrive / server |
| Share › gửi email / PDF đính kèm | Send a copy, Send as PDF | Có | bảng chia sẻ của hệ điều hành (Web Share); không có thì lưu tệp và mở thư mới để đính kèm |
| Export › Create PDF/XPS | Export PDF, PDF/A, PDF có thẻ | Có | không có XPS (Cố ý khác) |
| Export › Change file type | Save as | Có | |
| Transform (Sway) | — | Ngoài phạm vi | dịch vụ riêng của Microsoft |
| Close | Close | Có | |
| Account | Tài khoản BlueID | Cố ý khác | BlueID thay tài khoản Microsoft |
| Options | Options (ngôn ngữ, giao diện, mật độ, chính tả, Display: dấu định dạng / thước / lưới / ngăn điều hướng, Save: tự khôi phục mỗi N phút) | Một phần | có Proofing (chính tả / ngữ pháp khi gõ) và Advanced (mã trường, vùng được sửa); Trust Center (chỉ đọc: macro không chạy, không tải nội dung ngoài); thiếu phần còn lại của Advanced; tự lưu mặc định 15 s tới khi người dùng chọn |
| Feedback | — | Ngoài phạm vi | |

## Home

| Word | BlueDoc | Trạng thái | Ghi chú |
|---|---|---|---|
| Undo / Redo | Undo, Redo | Có | thanh truy cập nhanh + Home |
| Clipboard › Paste (tuỳ chọn dán) | Paste + tuỳ chọn dán | Có | CORE-PASTE-001 |
| Clipboard › Paste Special | Paste special… | Có | |
| Clipboard › Cut / Copy | Cut, Copy | Có | |
| Clipboard › Format Painter | Format Painter | Có | |
| Clipboard › ngăn Clipboard | Show clipboard history | Có | |
| Font › Font, Size | Font, Font size | Có | |
| Font › Grow / Shrink | Increase / Decrease font size | Có | |
| Font › Change Case | Change case | Có | |
| Font › Clear Formatting | Clear formatting | Có | |
| Font › Bold / Italic / Underline (kiểu gạch) | Bold, Italic, Underline + menu kiểu gạch | Có | 8 kiểu gạch, màu gạch (tự động + 8 màu; More colors trong hộp thoại Font) |
| Font › Strikethrough, Sub/Superscript | Có đủ | Có | |
| Font › Text Effects and Typography | Text effects and typography | Có | 6 mẫu riêng + viền, bóng, phản chiếu, phát sáng, kiểu số, chữ ghép, bộ kiểu |
| Font › Highlight, Font Color | Highlight, Font colour | Có | |
| Font › hộp thoại Font (Ctrl+D) | Character effects…, Set as default (phông, cỡ của vùng chọn cho tài liệu này) | Có | Set as default chưa có lựa chọn "mọi tài liệu mới" |
| Font › Phonetic Guide, Enclose characters | Pronunciation guide…, Two lines in one… | Một phần | chưa có Enclose characters |
| Paragraph › Bullets, Numbering (+ thư viện) | Bullets, Numbering, thư viện | Có | |
| Paragraph › Multilevel List | Multilevel list | Có | |
| Paragraph › Decrease / Increase Indent | Có | Có | |
| Paragraph › Sort | Sort (hộp thoại Sort Text) | Có | theo đoạn: văn bản / số / ngày, tăng / giảm; chưa sắp theo cột trường (Then by) |
| Paragraph › Show/Hide ¶ | Formatting marks | Có | |
| Paragraph › Align L/C/R/Justify | Có | Có | |
| Paragraph › Line and Paragraph Spacing | Line spacing | Có | |
| Paragraph › Shading | Shading | Có | |
| Paragraph › Borders (menu + Borders and Shading) | Borders, Horizontal Line, Borders and Shading… | Một phần | 8 kiểu viền + đường kẻ ngang (đoạn riêng có viền dưới) + hộp thoại Borders / Page Border / Shading (kiểu, độ dày, màu, cạnh, đổ bóng, tô nền, viền trang); chưa có Draw Table |
| Paragraph › hộp thoại Paragraph | Paragraph… (Home / Layout) | Có | thụt lề (cả Mirror indents), giãn cách, cấp dàn ý, ngắt dòng / trang (hiện giá trị đang có theo style), Tabs… |
| Styles › gallery | Styles gallery | Có | |
| Styles › ngăn Styles | Styles pane | Có | |
| Editing › Find (Navigation) | Find | Có | CORE-FIND-001 |
| Editing › Replace | Replace | Có | |
| Editing › Find › Go To (Ctrl+G) | Go to | Có | trang, phần, đề mục, bình luận; số hoặc ±n; chưa có dòng, bookmark, chú thích, bảng |
| Editing › Select (All, Objects, Similar formatting, Selection Pane) | Select all; chọn khối Alt+kéo / Ctrl+Shift+F8 | Một phần | chưa có Select Objects, Similar formatting, Selection Pane |
| Voice › Dictate | Dictate | Có | qua provider |
| Editor (kiểm tra văn bản) | Home › Editor, Review › Spelling and grammar | Có | chính tả + ngữ pháp; chưa có gợi ý văn phong (Refinements) |
| Add-ins | Add-in (ADR-0014) | Một phần | danh mục tổ chức, mặc định tắt |
| Copilot | — | Ngoài phạm vi | BlueAI là tính năng riêng |

## Insert

| Word | BlueDoc | Trạng thái | Ghi chú |
|---|---|---|---|
| Pages › Cover Page | Cover page | Có | chưa có Remove Current Cover Page cho trang bìa chèn từ thư viện khối (engine chưa bọc content control Cover Pages — cần Rust) |
| Pages › Blank Page | Blank page | Có | một bước hoàn tác |
| Pages › Page Break | Page break | Có | |
| Tables › Table (lưới, Insert Table, Draw, Convert text, Excel, Quick Tables) | Table, Text to table…, Draw Table (khung → bảng 1 ô, kẻ dọc tách cột, kẻ ngang thêm hàng), Quick Tables (danh sách, ma trận, tiêu đề phụ, lịch tháng) | Một phần | kẻ ngang thêm cả hàng (chưa tách riêng một ô theo chiều dọc), chưa có tẩy; chưa có bảng tính nhúng |
| Illustrations › Pictures | Picture | Có | |
| Illustrations › Shapes | Shapes (14 hình: chữ nhật, bầu dục, tam giác, thoi, đa giác, mũi tên, sao, chú thích) | Một phần | chọn hình rồi kéo trên trang để vẽ (bấm: cỡ mặc định, Esc huỷ), kéo thân để dời, góc dưới phải để đổi cỡ; chưa đủ thư viện hình, chưa có tay nắm ở các cạnh |
| Illustrations › Icons | Icons | Có | thư viện riêng |
| Illustrations › 3D Models | — | Chưa | có ở BlueSlide |
| Illustrations › SmartArt | Smart diagram | Có | |
| Illustrations › Chart | Chart | Có | |
| Illustrations › Screenshot | Screenshot, Screen clipping | Có | cửa sổ / màn hình chọn trong trình chọn của hệ thống (getDisplayMedia) thay cho ô thu nhỏ; cắt vùng bằng kéo chuột hoặc chèn cả màn hình |
| Media › Online Video | Online video | Một phần | ảnh xem trước tự vẽ (tiêu đề, tên miền) + dòng liên kết tới video, không tải gì về; chưa phát video trong tài liệu (cần engine) |
| Links › Link | Insert link | Có | |
| Links › Bookmark | — | Chưa | engine đọc / giữ bookmark, chưa có lệnh chèn |
| Links › Cross-reference | References › Cross-reference | Có | Word có ở cả hai tab |
| Comments › Comment | Insert › Comments, Review › New comment | Có | |
| Header & Footer › Header, Footer, Page Number | Header, Footer, Page number | Có | |
| Text › Text Box | Text box: Draw text box (kéo trên trang) + 4 hộp dựng sẵn riêng (đơn giản, trích dẫn, thanh bên, băng tiêu đề) có chữ mẫu được chọn sẵn | Có | |
| Text › Quick Parts (AutoText, Document Property, Field, Building Blocks Organizer) | Building blocks, Field… | Có | |
| Text › WordArt | WordArt (6 kiểu riêng: tô, viền, chuyển sắc, bóng, phát sáng, phản chiếu) | Một phần | hộp chữ không nền / viền, chữ 36 pt có hiệu ứng w14, gõ thay chữ mẫu; chưa có Transform (uốn chữ), chưa đổi kiểu sau khi chèn |
| Text › Drop Cap | Large initial | Có | |
| Text › Signature Line | Signature line… | Có | |
| Text › Date & Time | Date & Time | Có | 17 định dạng (en) / 10 (vi), chèn chữ hoặc trường DATE / TIME tự cập nhật |
| Text › Object (đối tượng, Text from File) | Workbook object, Update links, Text from file | Một phần | Text from file nhận .txt / .html / .md / .csv / .docx / .odt (văn bản, đề mục, định dạng ký tự, căn lề, danh sách; bảng thành dòng cách tab); chưa nhận .doc |
| Symbols › Equation | Equation | Có | |
| Symbols › Symbol | Symbol | Có | |
| Content controls, legacy forms (tab Developer) | Content control…, Classic forms | Có | Word đặt ở tab Developer |

## Draw

| Word | BlueDoc | Trạng thái | Ghi chú |
|---|---|---|---|
| Tab Draw (bút, bút dạ, tẩy, chọn lasso) | — | Chưa | mực InkML có ở BlueSlide (CORE-INK-001), chưa có trong BlueDoc |
| Ink to Shape / Ink to Math | — | Chưa | |
| Drawing Canvas | — | Chưa | |
| Replay ink | — | Chưa | |

## Design

| Word | BlueDoc | Trạng thái | Ghi chú |
|---|---|---|---|
| Themes | Themes | Có | chủ đề riêng của BlueOffice |
| Style Set gallery | Style set, Reset, Save as New | Có | bộ kiểu riêng: cỡ, đậm, chữ hoa, giãn chữ của Title / Heading 1 / Heading 2 |
| Colors | Colors | Có | |
| Fonts | Fonts | Có | |
| Paragraph Spacing | Paragraph spacing | Có | 4 mức giãn cách |
| Effects | Effects | Có | |
| Set as Default | Set as default | Có | chủ đề, màu / phông chủ đề chọn riêng, giãn cách đoạn và bộ kiểu tài liệu đã chọn áp cho tài liệu trống mới (lưu trên thiết bị) |
| Watermark | Watermark (12 mẫu riêng), lưu vào thư viện | Có | |
| Page Color | Page colour, Fill Effects (chuyển màu, chất liệu, mẫu tô, ảnh) | Có | 8 bộ màu và 15 chất liệu riêng |
| Page Borders | Page borders | Có | |

## Layout

| Word | BlueDoc | Trạng thái | Ghi chú |
|---|---|---|---|
| Page Setup › Margins, Orientation, Size, Columns | Có đủ | Có | |
| Page Setup › Breaks | Breaks (trang, xuống dòng, 4 kiểu section) | Một phần | chưa có ngắt cột (cần lệnh engine) |
| Page Setup › Line Numbers | Line numbers | Có | |
| Page Setup › Hyphenation | Hyphenation | Có | quy tắc riêng, ADR-0011 |
| Page Setup › Text Direction | Page text direction | Có | |
| Page Setup › hộp thoại Page Setup | Page setup… | Có | |
| Paragraph › Indent Left / Right | Left, Right | Có | |
| Paragraph › Spacing Before / After | Before, After | Có | |
| Arrange › Position | Picture position | Một phần | chỉ ảnh trôi nổi, tắt khi không chọn ảnh |
| Arrange › Wrap Text | Wrap text (7 kiểu) | Có | ở Layout và Picture tools; chưa có Edit Wrap Points |
| Arrange › Bring Forward / Send Backward | Bring forward / to front, Send backward / to back | Có | |
| Arrange › Selection Pane | — | Chưa | |
| Arrange › Align, Group, Rotate | Align (6 cạnh theo lề), Rotate 90° / lật ngang, dọc | Một phần | chưa có Group (chưa có hình trong BlueDoc), căn theo trang |

## References

| Word | BlueDoc | Trạng thái | Ghi chú |
|---|---|---|---|
| Table of Contents (gallery, Custom, Remove) | Table of contents, Update, Remove table of contents | Có | |
| Add Text | Add text | Có | Level 1–3 áp kiểu Heading; "không hiện" đặt cấp dàn ý văn bản thường |
| Update Table | Update table | Có | |
| Footnotes › Insert Footnote / Endnote | Insert footnote, Insert endnote | Có | |
| Footnotes › Next Footnote, Show Notes | Next footnote (tiếp / trước, chú thích cuối trang / cuối tài liệu), Notes pane | Có | |
| Footnotes › hộp thoại (Convert…) | Convert notes | Có | |
| Research › Search / Researcher | — | Ngoài phạm vi | dịch vụ tìm kiếm của Microsoft |
| Citations › Insert Citation, Manage Sources, Style, Bibliography | Có đủ | Có | |
| Captions › Insert Caption, Table of Figures, Cross-reference | Có đủ | Có | Table of Figures có xem trước, Formats, Modify |
| Captions › Update Table (of figures) | Update table | Có | cập nhật các trường của tài liệu (bảng hình là trường TOC) |
| Index › Mark Entry, Insert Index | Mark entry, Insert index, AutoMark | Có | xem trước, Formats, Modify |
| Index › Update Index | Update index | Có | cập nhật các trường (chỉ mục là trường INDEX) |
| Table of Authorities › Mark Citation, Insert | Mark citation, Insert table of authorities | Có | |
| Fields (Update, codes, lock, unlink) | Fields group | Cố ý khác | Word chỉ có qua phím tắt / menu chuột phải; BlueDoc thêm nhóm |

## Mailings

| Word | BlueDoc | Trạng thái | Ghi chú |
|---|---|---|---|
| Create › Envelopes, Labels | Envelopes, Labels | Có | |
| Start Mail Merge (kiểu tài liệu, trình hướng dẫn) | Step-by-step merge wizard | Có | ngăn tác vụ 5 bước (kiểu tài liệu, người nhận, soạn thư, xem trước, hoàn tất) dùng các lệnh Mailings |
| Select Recipients | Select recipients | Có | CSV / sổ tính / danh sách mới |
| Edit Recipient List | Edit recipient list | Có | bật khi đã có nguồn |
| Highlight Merge Fields | — | Chưa | |
| Address Block, Greeting Line | Address block, Greeting line | Một phần | ghép từ cột của nguồn (tên, địa chỉ, thành phố…); có Match Fields; chưa có trường ADDRESSBLOCK / GREETINGLINE |
| Insert Merge Field | Insert merge field | Có | |
| Rules | Rules | Có | |
| Match Fields | Match fields | Có | chọn cột cho 11 phần địa chỉ, lưu theo bộ cột của nguồn; Address Block / Greeting Line dùng theo |
| Update Labels | Update labels | Có | |
| Preview Results, First / Previous / Next / Last, Go to Record | Preview results, First, Previous, ô số bản ghi, Next, Last , Find recipient | Có | |
| Check for Errors | Check for errors | Một phần | liệt kê trường trộn (thân, đầu / chân trang, chú thích) không có cột trong danh sách người nhận, mở Match Fields; chưa có chế độ "trộn thử rồi báo lỗi" |
| Finish & Merge (in, tài liệu, email) | Merge to document, Merge to PDF, Finish & merge (tài liệu, PDF, email) | Có | email qua dịch vụ gửi thư của máy chủ; không có thì lưu bản nháp .eml trong .zip để gửi bằng ứng dụng thư |

## Review

| Word | BlueDoc | Trạng thái | Ghi chú |
|---|---|---|---|
| Proofing › Spelling & Grammar (Editor) | Check spelling and grammar | Có | tiếng Việt + tiếng Anh |
| Proofing › Thesaurus | Thesaurus | Có | |
| Proofing › Word Count | Word Count | Có | |
| Speech › Read Aloud | Read aloud | Có | |
| Accessibility › Check Accessibility | Check document | Có | |
| Language › Translate | Translate, Translate document | Có | qua provider |
| Language › Language | Set proofing language…, ngôn ngữ hiển thị | Có | |
| Comments › New, Delete, Previous, Next, Show Comments | Có đủ, kể cả Delete all comments | Có | |
| Comments › Resolve, @mention | Resolve comment, @mention | Có | |
| Tracking › Track Changes (+ Lock Tracking) | Track changes, Lock tracking… | Có | |
| Tracking › Display for Review (Simple / All / No / Original) | How changes appear | Có | |
| Tracking › Show Markup | Marks to show | Có | |
| Tracking › Reviewing Pane | Change list pane / bottom | Có | |
| Changes › Accept / Reject / Previous / Next | Có đủ | Có | |
| Compare › Compare, Combine, Show Source Documents | Compare…, Combine… (hai tài liệu tuỳ chọn), Hide / Show Original / Revised / Both | Có | chưa có bảng chọn loại khác biệt (định dạng, hoa thường, khoảng trắng…) |
| Protect › Block Authors | — | Ngoài phạm vi | cần SharePoint |
| Protect › Restrict Editing | Save with password, Restrict to form filling… | Một phần | chưa có ngoại lệ theo người dùng |
| Ink › Hide Ink | — | Chưa | |
| OneNote › Linked Notes | — | Ngoài phạm vi | |
| Check administrative format (NĐ 30) | Check administrative format | Cố ý khác | tính năng riêng cho văn bản hành chính Việt Nam |

## View

| Word | BlueDoc | Trạng thái | Ghi chú |
|---|---|---|---|
| Views › Read Mode, Print Layout, Web Layout | Có đủ | Có | |
| Views › Outline, Draft | Outline, Draft | Có | |
| Immersive › Focus, Immersive Reader | Focus, Focused reader | Có | |
| Page Movement › Vertical / Side to Side | Page movement: Vertical, Side to side | Có | |
| Show › Ruler, Gridlines, Navigation Pane | Ruler, Gridlines, Navigation pane | Có | lưới 9 pt chỉ để hiển thị |
| Zoom › Zoom, 100 %, One Page, Multiple Pages, Page Width | Zoom, 100 %, One Page, Multiple Pages, Page Width | Có | hộp thoại Zoom: phần trăm, rộng trang, rộng chữ, cả trang, nhiều trang (tới 2 × 4) |
| Window › New Window, Arrange All, Split | Có đủ | Có | |
| Window › View Side by Side, Synchronous Scrolling, Reset Window Position | Có đủ | Có | hai nút sau bật khi đang so sánh |
| Window › Switch Windows | Switch windows | Có | tài liệu đang mở cùng ứng dụng; desktop đưa cửa sổ lên trước, trình duyệt tuỳ tab có cho không |
| Macros › View / Record Macros | BlueScript editor, Record actions, View macros (VBA) | Cố ý khác | VBA chỉ xem, không chạy; tự động hoá bằng BlueScript (ADR-0012) |
| SharePoint › Properties | — | Ngoài phạm vi | |

## Help

| Word | BlueDoc | Trạng thái | Ghi chú |
|---|---|---|---|
| Tab Help (Help, Contact Support, Feedback, Show Training, What's New) | Help: Help (tìm lệnh), Keyboard shortcuts, Show training (5 bài, nút Thử chạy lệnh), What's new (desktop) | Một phần | chưa có Contact Support (chưa có địa chỉ hỗ trợ trong chính sách tổ chức); Feedback ngoài phạm vi |

## Tab ngữ cảnh

| Word | BlueDoc | Trạng thái | Ghi chú |
|---|---|---|---|
| Table Design (kiểu bảng, shading, borders) | Table styles (8 kiểu riêng), Table style options (6 ô), bút viền (kiểu, độ dày, màu) + menu 10 kiểu viền, tô nền | Một phần | Border Painter tô viền ngoài theo bút cho ô được bấm / kéo qua (chưa tô từng cạnh như bản desktop); chưa có New Table Style |
| Table Layout (chèn / xoá / gộp / tách, kích thước, căn, sort, formula, convert) | Table tools | Có | |
| Picture Format (điều chỉnh, kiểu, viền, hiệu ứng, crop, alt text, wrap) | Picture Format: Corrections, Color, Transparency, Remove background, Crop (fill / fit / tuỳ chỉnh), Compress, Change, Reset, chuyển SVG thành hình, Picture position | Một phần | có nhóm Arrange (wrap, lớp, căn, xoay); chưa có kiểu ảnh, viền, hiệu ứng, alt text (engine đã có lệnh, cần build lại WASM) |
| Header & Footer (khác trang đầu / chẵn lẻ, liên kết, vị trí) | Header & footer tools | Có | |
| Equation (công cụ, ký hiệu, cấu trúc) | Equation tools | Có | sửa tại chỗ ADR-0015 |
| Chart Design / Format | Chart tools | Có | |
| SmartArt Design / Format | SmartArt tools | Có | |
| Shape Format | Shape Format: Shape fill, Shape outline (màu, độ dày), Change shape | Một phần | chưa có kiểu hình, hiệu ứng, WordArt, Arrange cho hình (lệnh ảnh của engine chưa nhận hình); dời / đổi cỡ bằng chuột có (góc dưới phải) |

## Ngoài ribbon

| Word | BlueDoc | Trạng thái | Ghi chú |
|---|---|---|---|
| Thanh trạng thái (trang, số từ, ngôn ngữ, track changes, chế độ xem, zoom) | Status bar | Có | |
| Menu chuột phải | Context menu | Có | |
| Mini toolbar | Thanh nổi | Có | |
| KeyTips (Alt) | KeyTips | Có | |
| Phím tắt chuẩn | Phím tắt | Có | `docs/ui/shortcuts.md` |
| Tell me / Search (Alt+Q) | Find a command (Alt+Q) | Có | |
| AutoCorrect, AutoFormat as you type | AutoCorrect options…, AutoFormat now (Ctrl+Alt+K) | Một phần | chưa có ở header / footer / text box |
| Đồng tác giả thời gian thực | Cộng tác (Yrs) | Có | khi mở từ host |
| Lịch sử phiên bản | Version history | Có | |
| Thu gọn ribbon, ribbon đơn giản | Có | Có | |
| Thước ngang / dọc | Ruler | Có | |
| Quick Access Toolbar tuỳ biến | Có | Có | |
| Copilot | — | Ngoài phạm vi | |

## Tổng (2026-12-15)

| Phần | Có | Một phần | Chưa | Cố ý khác | Ngoài phạm vi | Hàng |
|---|---|---|---|---|---|---|
| File (Backstage) | 18 | 3 | 0 | 2 | 2 | 25 |
| Home | 31 | 4 | 0 | 0 | 1 | 36 |
| Insert | 19 | 6 | 2 | 0 | 0 | 27 |
| Draw | 0 | 0 | 4 | 0 | 0 | 4 |
| Design | 9 | 1 | 0 | 0 | 0 | 10 |
| Layout | 9 | 3 | 1 | 0 | 0 | 13 |
| References | 12 | 0 | 0 | 1 | 1 | 14 |
| Mailings | 10 | 2 | 1 | 0 | 0 | 13 |
| Review | 15 | 1 | 1 | 1 | 2 | 20 |
| View | 9 | 0 | 0 | 1 | 1 | 11 |
| Help | 0 | 1 | 0 | 0 | 0 | 1 |
| Tab ngữ cảnh | 5 | 3 | 0 | 0 | 0 | 8 |
| Ngoài ribbon | 11 | 1 | 0 | 0 | 1 | 13 |
| **Tổng** | **148** | **25** | **9** | **5** | **8** | **195** |

Đạt (Có + Cố ý khác + ½ Một phần, không tính Ngoài phạm vi): 165.5/187 = 89 %

## Không hiện trong giao diện (chủ dự án chưa cần, 2026-12-28)

Không để nút xám: Online Pictures, Stock 3D Models, Ink Equation, mẫu lấy từ trang web của Microsoft, add-in trích dẫn.
Khi cần làm thì thêm nút cùng chức năng.

## Thứ tự làm tiếp (việc người dùng Word gặp hằng ngày trước)

1. Borders and Shading: đọc độ dày, màu, từng cạnh của viền đang có (engine mới trả kiểu viền).
2. Ngắt cột (cần lệnh engine).
3. Insert › Bookmark (cần lệnh engine).
4. Mailings › Highlight Merge Fields, Check for Errors (cần engine liệt kê trường trộn trong tài liệu), Match Fields.
5. Home › Select (Objects, Similar formatting) — cần engine.
6. Cần engine Rust (chờ biên dịch): Shapes, Text Box, WordArt, Wrap Text, thứ tự lớp, Selection Pane, Picture Format, tab Draw.
