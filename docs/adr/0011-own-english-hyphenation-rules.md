# ADR-0011: Gạch nối tự động bằng quy tắc tiếng Anh tự viết, không dùng tệp mẫu (pattern) bên thứ ba

- Trạng thái: Chấp nhận · Ngày: 2026-11-09
- Liên quan: parity DOC-LAYOUT-001; ECMA-376 Part 1 §17.15.1.10 autoHyphenation, §17.15.1.52 hyphenationZone,
  §17.15.1.21 consecutiveHyphenLimit, §17.15.1.40 doNotHyphenateCaps, §17.3.1.34 suppressAutoHyphens;
  `crates/bo-layout/src/hyphen.rs`.

## Bối cảnh
Gạch nối tự động cần biết chỗ được ngắt trong một từ. Cách phổ biến là thuật toán Liang với tệp mẫu TeX
(dự án hyph-utf8). Chính sách giấy phép của BlueOffice chỉ nhận MIT / Apache-2.0 / BSD / ISC / MPL-2.0 / Zlib / OFL
(CC0 / CC-BY cho dữ liệu). Các tệp mẫu tiếng Anh thông dụng không chắc nằm trong danh sách đó:
- `hyph-en-us` (mẫu gốc của Knuth/Liang) mang điều khoản riêng kiểu "chép tự do nhưng không được sửa mà giữ tên tệp" —
  không phải một giấy phép trong danh sách;
- `hyph-en-gb` theo LPPL — không nằm trong danh sách.
Không có mạng trong môi trường phát triển để kiểm chứng tiêu đề giấy phép của đúng tệp sẽ dùng, nên không đưa tệp nào vào.

## Quyết định
- Viết bộ quy tắc gạch nối tiếng Anh riêng, nhỏ (không dữ liệu ngoài, không ghi gì vào `THIRD_PARTY_NOTICES.md`):
  1. chỉ xét từ toàn chữ cái ASCII, dài ≥ 6; giữ ≥ 2 chữ trước và ≥ 3 chữ sau dấu gạch;
  2. tách hậu tố thường gặp (`-tion`, `-sion`, `-ment`, `-ness`, `-less`, `-ful`, `-able`, `-ible`, `-ship`, `-ing`;
     phụ âm đôi trước `-ing` tách giữa: run-ning) và vài tiền tố dài (`inter-`, `over-`, `under-`, `super-`, …);
  3. trong gốc từ: tìm nhóm nguyên âm (`y` sau phụ âm là nguyên âm, `u` sau `q` là phụ âm, `e` câm cuối không tính);
     một phụ âm giữa hai nhóm đi với âm tiết sau (V-CV; `x` ở lại âm tiết trước), hai phụ âm tách giữa trừ cặp đọc như
     một âm (`ch`, `sh`, `th`, `ph`, `wh`, `gh`; `ck` ở lại âm tiết trước), cụm dài hơn giữ lại phụ âm đầu hợp lệ
     (`st`, `dr`, `str`, …) cho âm tiết sau.
- Áp dụng khi dòng tràn: chọn điểm ngắt cuối cùng mà phần đầu + dấu gạch còn vừa dòng; không ngắt khi khoảng trống
  cuối dòng nhỏ hơn hyphenationZone (mặc định 0,25 in), khi đã đủ consecutiveHyphenLimit dòng gạch liên tiếp, với từ
  viết hoa toàn bộ khi doNotHyphenateCaps, hoặc đoạn có suppressAutoHyphens.
- Tiếng Việt viết theo âm tiết (có dấu) nên không bao giờ ngắt trong âm tiết — các từ có ký tự ngoài ASCII bị bỏ qua,
  văn bản tiếng Việt chỉ xuống dòng ở dấu cách.

## Hệ quả
- Không phụ thuộc giấy phép bên thứ ba; mã nhỏ, có test theo cách chia âm tiết của từ điển (in-for-ma-tion,
  es-tab-lish-ment, chil-dren, …).
- Kém chính xác hơn từ điển/mẫu đầy đủ: một số từ ngắt khác từ điển (vd. com-pu-ter thay vì com-put-er), các ngôn ngữ
  khác tiếng Anh không được gạch nối.
- Xem xét lại khi có một tệp mẫu tiếng Anh với giấy phép đã kiểm chứng nằm trong danh sách cho phép: thay `points()` bằng
  thuật toán Liang trên tệp đó, giữ nguyên phần áp dụng trong `paragraph.rs`.

## Bổ sung 2026-12-26 (vòng bố cục 16)
- Thêm quy tắc trọng âm tự viết: nguyên âm ngắn mang trọng âm giữ phụ âm theo sau (`ben-e-fit`, `tech-nol-ogy`,
  `pop-u-la-tion`), nguyên âm dài hoặc không trọng âm thì không (`de-ci-sion`, `stu-dent`). Trọng âm suy từ đuôi từ
  (`-ic`, `-ity`, `-ation`, …) hoặc âm tiết thứ ba từ cuối.
- Thêm danh sách ngoại lệ ngắn tự viết tay (`EXCEPTIONS` trong `hyphen.rs`) cho từ thường gặp mà quy tắc chia sai.
  Đây không phải tệp mẫu hay từ điển của bên thứ ba.

## Bổ sung 2026-12-26 (đo với bản đối chiếu, vòng 17)
- Danh sách đối chiếu đo black-box: 1 330 từ tự chọn đặt trong cột hẹp có gạch nối tự động, ghi 1 857 chỗ bản đối chiếu
  ngắt thật (178 từ không bao giờ bị ngắt). Danh sách để ngoài repo, đọc qua `BO_HYPHEN_REF` (`hyphen_eval`).
- Trước / quy tắc trọng âm / thêm `-ed`, `-es`: chỗ ngắt của đối chiếu có trong quy tắc 79,4 / 87,2 / 87,0 %; chỗ ngắt
  của quy tắc mà đối chiếu cũng dùng 65,3 / 75,7 / 83,4 %; từ khớp hoàn toàn 47,1 / 65,0 / 75,8 %; cùng chỗ ngắt ở một
  bề rộng cho trước 72,7 / 80,9 / 85,6 %.
- Với 1 241 từ không có tên trong `EXCEPTIONS`, từ khớp hoàn toàn 49,2 → 63,2 % (quy tắc trọng âm): cải thiện đến từ quy
  tắc, không từ danh sách. Quyết định: áp dụng.
- Quy tắc thêm: không tách âm tiết đọc liền của đuôi `-ed` / `-es` (57 / 57 và 35 / 36 từ đo được).
- Quy tắc thêm sau khi xem các từ còn lệch: `i` ngắn + phụ âm + `u` đóng âm tiết (min-ute), đuôi `-age`, không tách trước
  cụm hai chữ + `er`, từ hai âm tiết giữ phụ âm trước `-el`, `-en`, `-in`, `-it`, `-ish`… (fin-ish; level không tách), thêm
  từ vào `EXCEPTIONS`.
- Kiểm tra độc lập: 888 từ thông dụng khác, tự chọn và đo sau khi có quy tắc. Từ khớp hoàn toàn: quy tắc cũ 70,8 %, bản vá
  79,7 %, quy tắc vòng 17 84,5 %. Sau đó danh sách này cũng được dùng để tìm quy tắc hai âm tiết và ngoại lệ, nên số cuối
  không còn độc lập: 91,8 % (888 từ) và 81,0 % (1 330 từ; chỗ ngắt có trong quy tắc 90,0 %, chỗ ngắt đúng 87,0 %).
