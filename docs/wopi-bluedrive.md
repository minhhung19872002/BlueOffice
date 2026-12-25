# Hợp đồng WOPI: BlueOffice (WOPI client) ↔ BlueDrive (WOPI host)

Phiên bản 1.2 · 2026-12-24 (1.1: 2026-12-13, 1.0: 2026-12-07) · Nhánh `feat/blueid`

1.2 (thống nhất với phiên BlueDrive 2026-12-24): token mới qua PostMessage (§8a), loại trừ với trình soạn khác trên cùng host và
quy tắc PutRelativeFile (§5), tệp đòi đóng dấu mờ (§9). Host cũ vẫn chạy như trước.

1.1: thêm `edit` / `editnew` cho `.odt`, `.ods`, `.odp` (§2). Host không phải đổi gì ngoài tải lại discovery.
**Hiện tắt mặc định (2026-12-25):** ba loại này chỉ có `view` cho tới khi đặt `Wopi__OdfEditing=true` (§2).

BlueOffice là **WOPI client**: nó có trình soạn và gọi tới host. BlueDrive là **WOPI host**: nó giữ tệp, cấp token và đặt trình
soạn trong iframe. BOHP (`docs/bohp.md`) vẫn chạy song song. Hợp đồng này cho phép BlueDrive (hoặc host WOPI bất kỳ) mở
tệp trong BlueOffice theo giao thức WOPI chuẩn.

Nguồn: tài liệu WOPI của Microsoft trên learn.microsoft.com, đọc ngày **2026-12-07**:

| Chủ đề | Trang |
|---|---|
| Khái niệm, access token, `access_token_ttl`, khoá | `/microsoft-365/cloud-storage-partner-program/rest/concepts` |
| Discovery | `/microsoft-365/cloud-storage-partner-program/online/discovery` |
| Trang host (POST form vào iframe) | `/microsoft-365/cloud-storage-partner-program/online/hostpage` |
| Proof key | `/microsoft-365/cloud-storage-partner-program/online/scenarios/proofkeys` |
| Tạo tệp mới (`editnew`) | `/microsoft-365/cloud-storage-partner-program/online/scenarios/createnew` |
| CheckFileInfo | `/microsoft-365/cloud-storage-partner-program/rest/files/checkfileinfo/checkfileinfo-response` |
| Lock, GetLock, RefreshLock, Unlock, UnlockAndRelock | `/microsoft-365/cloud-storage-partner-program/rest/files/{lock,getlock,refreshlock,unlock,unlockandrelock}` |
| PutFile, PutRelativeFile | `/microsoft-365/cloud-storage-partner-program/rest/files/{putfile,putrelativefile}` |

Thêm [MS-WOPI] (Microsoft Open Specifications) cho các mục §3.1.5.1 discovery và §3.3.5 files endpoint.

## 1. Tổng quan luồng

```
Người dùng ─► BlueDrive: "Mở bằng BlueDoc"
BlueDrive  ─► GET  https://office…/hosting/discovery           (cache 12–24 h, lấy urlsrc + proof key)
BlueDrive  ─► trang host: <form method=POST target=iframe action="{urlsrc}&WOPISrc=…">
                 access_token, access_token_ttl
iframe     ─► POST https://office…/edit?action=edit&WOPISrc=…   (BlueOffice tạo phiên, trả trang soạn)
BlueOffice ─► BlueDrive  CheckFileInfo / GetFile / Lock / PutFile / RefreshLock / Unlock   (ký proof key)
```

## 2. Discovery: `GET /hosting/discovery` (BlueOffice)

Bản chạy thật: `https://office.bluestar.com.vn/hosting/discovery` (chưa có DNS; [deploy/README.md](deploy/README.md) §3).

Không cần xác thực, trả `application/xml`. Host nên tải lại sau 12–24 giờ, và tải lại ngay khi kiểm proof key thất bại
hoặc chỉ khớp được bằng khoá cũ.

```xml
<wopi-discovery>
  <net-zone name="external-https">
    <app name="BlueDoc" favIconUrl="https://office…/favicon.ico">
      <action name="view"    ext="docx" default="true" urlsrc="https://office…/edit?action=view&amp;&lt;ui=UI_LLCC&amp;&gt;" />
      <action name="edit"    ext="docx" requires="locks,update" urlsrc="https://office…/edit?action=edit&amp;&lt;ui=UI_LLCC&amp;&gt;" />
      <action name="editnew" ext="docx" requires="locks,update" urlsrc="https://office…/edit?action=editnew&amp;&lt;ui=UI_LLCC&amp;&gt;" />
      …
    </app>
    <app name="BlueSheet" …/>  <app name="BlueSlide" …/>
  </net-zone>
  <proof-key value="…" modulus="…" exponent="…" oldvalue="…" oldmodulus="…" oldexponent="…" />
</wopi-discovery>
```

Bảng hành động theo đuôi tệp:

| Ứng dụng | `view` | `edit`, `editnew` |
|---|---|---|
| BlueDoc | docx, docm, dotx, dotm, doc, odt | docx, docm, dotx, dotm, odt |
| BlueSheet | xlsx, xlsm, xltx, xltm, xls, ods | xlsx, xlsm, xltx, xltm, ods |
| BlueSlide | pptx, pptm, potx, potm, ppsx, ppsm, ppt, odp | pptx, pptm, potx, potm, ppsx, ppsm, odp |

**doc, xls, ppt chỉ có `view`**: PutFile không đổi được đuôi tệp, và BlueOffice không ghi các định dạng nhị phân cũ.
Server cũng tự chặn: mở phiên WOPI cho một tệp có đuôi chỉ-xem thì phiên ở chế độ xem, dù action là `edit`.

**odt, ods, odp chỉ sửa được khi `Wopi__OdfEditing=true`** (mặc định `false` từ 2026-12-25, vì ghi về ODF còn làm mất một
số nội dung, `docs/PROGRESS.md` mục hạn chế). Khi tắt, discovery chỉ khai `view` và server chặn ghi như với doc, xls, ppt; bảng
trên là khi bật. Trình soạn vẫn làm việc trên OOXML; khi ghi về host (lưu tay, tự lưu, phòng cộng tác,
đồng bộ offline và bản sao xung đột), server chuyển nội dung sang đúng loại của tệp bằng bộ ghi ODF của BlueOffice (cùng bộ
ghi với "Lưu thành" trong trình soạn) rồi mới gọi PutFile. Nội dung đã là ODF đúng loại (gói có mục `mimetype` khớp, ODF 1.3
phần 2 §3.3) được ghi nguyên. Không chuyển được thì không ghi gì: lưu tay nhận 422, phòng cộng tác báo `save-error`.
Bộ ghi ODF giữ: .odt — đoạn văn, định dạng chữ, bảng, ảnh, danh sách, đầu/chân trang, chú thích, liên kết, hình, hộp văn
bản, nhóm hình, viền và nền đoạn, viền trang (thay đổi đang theo dõi lưu ở trạng thái đã chấp nhận); .ods — giá trị, công
thức, kiểu ô (chưa giữ biểu đồ); .odp — trang chiếu như đang hiển thị: hình (cả hình tự do), chữ, danh sách, bảng, SmartArt (thành hình),
biểu đồ (thành ảnh), ảnh, tô chuyển sắc và hoa văn, nền, ghi chú chuyển trang, video/âm thanh nhúng, hiệu ứng động (xuất hiện, biến mất, nhấn mạnh, đường chuyển động).

Placeholder trong `urlsrc` theo quy tắc Microsoft:
- `<ui=UI_LLCC&>`: thay bằng ngôn ngữ, ví dụ `ui=vi-VN&`; bỏ cả cụm nếu không dùng.
- Host **nối thêm** `WOPISrc=<URL-encoded>` vào cuối `urlsrc`, như trang host mẫu của Microsoft.

Ứng dụng gốc khi mở một tệp chỉ-xem là `view`, vì `view` có `default="true"`.

## 3. Mở trình soạn: `POST /edit?action=…&WOPISrc=…` (BlueOffice)

Host POST form (`application/x-www-form-urlencoded`) vào iframe, **không** đưa token vào query:

| Trường | Ý nghĩa |
|---|---|
| `access_token` | Token của host cho người dùng và tệp này (§4). |
| `access_token_ttl` | Thời điểm token hết hạn, **mili-giây từ 1970-01-01 UTC** (mốc tuyệt đối, không phải khoảng thời gian). `0` là không rõ (không khuyến khích). |

BlueOffice xử lý yêu cầu như sau:
1. Chỉ nhận `WOPISrc` thuộc một host đã cấu hình (`Hosts:N:Protocol=Wopi`, `BaseUrl` là tiền tố). URL lạ trả 403, để
   chống SSRF.
2. Kiểm token (§4), gọi CheckFileInfo, rồi tạo phiên.
3. Trả về trang HTML: trang này đưa phiên cho trình soạn qua `sessionStorage` rồi chuyển sang `/edit?wopi=1`. Token phiên
   không đi qua URL hay lịch sử trình duyệt.
   - Header `Content-Security-Policy: frame-ancestors <AllowedOrigins của host>`.
   - Client không phải trình duyệt (`Accept: application/json`) nhận JSON phiên như `POST /api/sessions`.

`action`:
- `view`: chế độ xem, dù người dùng có quyền ghi.
- `edit`: soạn, nếu CheckFileInfo cho ghi.
- `editnew`: như `edit`. Tệp **0 byte** được mở thành một tài liệu trống đúng loại; lần lưu đầu ghi nội dung thật bằng PutFile.

Lỗi: 400 thiếu `WOPISrc`; 401 thiếu token; 403 `WOPISrc` lạ, token sai tenant, hoặc host trả 401/403/404 khi
CheckFileInfo.

## 4. `access_token` và tenant

WOPI coi token là chuỗi mờ, chỉ host đọc. Với BlueDrive, hai bên dùng **cùng loại token đã thống nhất cho BOHP**
(`docs/bohp.md` §A) để BlueOffice biết tenant mà không cần hỏi thêm:

- JWT ký RS256 hoặc ES256. BlueOffice kiểm bằng JWKS của BlueDrive (`Hosts:N:JwksUrl`).
- `iss`: issuer của BlueDrive (`Hosts:N:Issuer`). `aud`: `blueoffice`.
- `sub`: id người dùng. `name`: tên hiển thị.
- `exp`: hạn của token. Nên trùng `access_token_ttl`; Microsoft khuyến nghị token sống 10 giờ.
- **`tid`: tenant BlueID** (bắt buộc khi `Hosts:N:TenantFromToken=true`). Thiếu thì 403.
- **`fid`: id tệp WOPI.** Phải khớp đoạn cuối của `WOPISrc`, khác thì 403.
- Người đã đăng nhập BlueID ở tenant khác mà dùng phiên này thì bị từ chối (403), giống BOHP.

BlueOffice chuyển **nguyên token** vào mọi lời gọi WOPI (`?access_token=`), và BlueDrive kiểm token như với mọi yêu cầu
khác của nó. Cấu hình host phía BlueOffice:

```
Hosts__N__Name=bluedrive-wopi
Hosts__N__Protocol=Wopi
Hosts__N__BaseUrl=https://drive…/wopi/files
Hosts__N__JwksUrl=https://drive…/.well-known/jwks.json
Hosts__N__Issuer=https://drive…
Hosts__N__TenantFromToken=true
Hosts__N__AllowedOrigins__0=https://drive…
Wopi__ProofKey=/run/secrets/wopi-proof.pem      # khoá RSA riêng (PEM); Wopi__OldProofKey khi xoay khoá
```

Host không phải BlueDrive (Nextcloud, SharePoint…) để `TenantFromToken=false`: token là chuỗi mờ, tenant lấy từ
`Hosts:N:TenantId`.

**Token hết hạn.**
- Phiên ghi lại `access_token_ttl` (hoặc `exp`) và trả về trong `accessTokenExpiresAt`.
- Sau mốc đó, hoặc khi host trả 401, BlueOffice không dùng token đó nữa:
  - Phòng soạn chung lưu bằng token còn hạn của một người khác đang soạn.
  - Nếu không còn ai có token hạn, trình soạn báo `token-expired`. Các thay đổi vẫn nằm trong phòng (được lưu bền phía
    BlueOffice), không mất.
- Host gửi token mới bằng một trong ba cách:
  - PostMessage `Host_AccessToken` từ trang host (§8a, từ 1.2): không tải lại trang.
  - `POST /api/sessions/{id}/refresh {"token","tokenTtl"}`; token mới phải cùng `sub` và `tid`.
  - Mở lại trang (POST form mới); phiên mới vào lại đúng phòng.

## 5. Lệnh host phải có (BlueDrive cài, BlueOffice gọi)

Gốc: `{BaseUrl}/{file_id}`. Mọi yêu cầu có `?access_token=` cùng ba header proof key (§6).

| Lệnh | Yêu cầu | Trả về |
|---|---|---|
| CheckFileInfo | `GET /wopi/files/{id}` | 200 JSON (bên dưới); 401 token sai hay hết hạn; 404 |
| GetFile | `GET /wopi/files/{id}/contents` | 200 nội dung, header `X-WOPI-ItemVersion`; 401; 404 |
| PutFile | `POST /wopi/files/{id}/contents`, `X-WOPI-Override: PUT`, `X-WOPI-Lock`, `X-WOPI-Editors` | 200, header `X-WOPI-ItemVersion` = phiên bản mới; 409 kèm `X-WOPI-Lock` hiện tại; 413 quá lớn; 401; 404 |
| Lock | `POST /wopi/files/{id}`, `X-WOPI-Override: LOCK`, `X-WOPI-Lock` | 200; cùng lock thì làm mới hạn và trả 200; khác lock thì 409 kèm `X-WOPI-Lock` hiện tại (`X-WOPI-LockFailureReason` chỉ để ghi log) |
| GetLock | `X-WOPI-Override: GET_LOCK` | 200, `X-WOPI-Lock` = lock hiện tại, hoặc chuỗi rỗng nếu chưa khoá |
| RefreshLock | `X-WOPI-Override: REFRESH_LOCK`, `X-WOPI-Lock` | 200, đặt lại hạn 30 phút; khác lock hoặc chưa khoá thì 409, `X-WOPI-Lock` (rỗng nếu chưa khoá) |
| Unlock | `X-WOPI-Override: UNLOCK`, `X-WOPI-Lock` | 200; khác lock hoặc chưa khoá thì 409, `X-WOPI-Lock` |
| UnlockAndRelock | `X-WOPI-Override: LOCK`, `X-WOPI-Lock` (mới), **`X-WOPI-OldLock`** (cũ) | 200, làm nguyên tử; lock cũ không khớp thì 409, `X-WOPI-Lock` |
| PutRelativeFile | `POST /wopi/files/{id}`, `X-WOPI-Override: PUT_RELATIVE`, `X-WOPI-SuggestedTarget` (UTF-7) | 200 JSON `{"Name","Url"}` (`Url` = WOPISrc mới kèm access_token; tuỳ chọn `HostViewUrl`, `HostEditUrl`; không trường nào `null`); 413; 501 nếu không hỗ trợ |

Quy tắc khoá và ghi (Microsoft):
- Lock hết hạn sau **30 phút** nếu không được làm mới. BlueOffice làm mới mỗi `LockDurationSeconds/2` (mặc định 15 phút).
- Lock là chuỗi ASCII. BlueOffice dùng 32 ký tự hex, nên không cần `SupportsExtendedLockLength`.
- **PutFile lên tệp chưa khoá**: nếu tệp đang 0 byte (luồng `editnew`) thì cho ghi; nếu tệp có nội dung thì trả **409**.
  Vì vậy BlueOffice luôn khoá trước khi ghi:
  - Có phòng soạn chung: dùng lock của phòng.
  - Một người lưu ngoài phòng: khoá tạm (Lock, PutFile, Unlock). Nếu tệp đang bị khoá bởi người khác thì báo xung đột,
    không ghi đè.
- `Version` của CheckFileInfo và `X-WOPI-ItemVersion` phải **đổi mỗi lần nội dung đổi**, và không lặp lại giá trị cũ.
- Mã lỗi:
  - **409**: lock không khớp, hoặc ghi lên tệp chưa khoá có nội dung.
  - **412**: chỉ khi host tự kiểm thêm điều kiện phiên bản (không bắt buộc). BlueOffice coi 412 như xung đột phiên bản.
  - **404**: không có tệp, hoặc token không được thấy tệp.
  - **401**: token sai hoặc hết hạn.
  - **500**: proof key sai (theo Microsoft).
  - **501**: lệnh không hỗ trợ.

**Gỡ quyền giữa chừng.** Host kiểm lại quyền ở **mỗi** lời gọi, dù token còn hạn. BlueOffice phân biệt các mã như sau:

| Host trả | BlueOffice hiểu là | Hệ quả |
|---|---|---|
| **404** (hoặc 403) | Người dùng hết quyền thấy tệp | Đóng phiên của người đó. Phiên kiểm lại quyền theo nhịp (`Collab:PermissionRecheckInterval`), và ngay khi một lời gọi nhận mã này. |
| CheckFileInfo `UserCanWrite=false` | Chỉ còn quyền xem | Chuyển người đó sang chế độ xem. |
| **401** | Token hết hạn hoặc không hợp lệ, **không phải** bị gỡ quyền | Giữ phiên ở chế độ hiện tại, chờ token mới (§4). |

Vì vậy BlueDrive **không** nên trả 401 để báo bị gỡ quyền: phiên sẽ không đóng.

**PutRelativeFile (1.2).** `UserCanNotWriteRelative=false` khi người đó được thêm tệp vào thư mục. Host nhận cả hai header của
Microsoft: `X-WOPI-SuggestedTarget` (tên đầy đủ hoặc `.đuôi`; trùng tên thì host tự chọn tên khác) và `X-WOPI-RelativeTarget`
(trùng tên mà không có `X-WOPI-OverwriteRelativeTarget: true` thì 409 kèm `X-WOPI-ValidRelativeTarget`). BlueOffice chỉ gửi
`SuggestedTarget` với tên đầy đủ, và lấy id tệp mới từ đoạn cuối đường dẫn của `Url`.

**Hai trình soạn trên một host (1.2).** Một tệp chỉ có một trình soạn ghi tại một thời điểm.
- Tệp đang sửa ở ONLYOFFICE: CheckFileInfo trả `UserCanWrite=false`, `ReadOnly=true`; LOCK và PutFile trả 409 với
  `X-WOPI-Lock: onlyoffice`. Host giữ khoá này tới khi callback của ONLYOFFICE đã lưu xong, không nhả lúc đóng tab.
- BlueOffice đang giữ khoá: ONLYOFFICE chỉ mở để xem.
- Khoá của BlueOffice hết hạn 30 phút (máy chủ dừng khi phòng còn thay đổi) rồi tệp được sửa nơi khác: `Version` đổi, phòng báo
  xung đột ở lần lưu tiếp theo và không ghi đè.

CheckFileInfo: BlueOffice đọc các trường sau.
- **Bắt buộc:** `BaseFileName`, `OwnerId`, `Size`, `UserId`, `Version` (chuỗi).
- **Quyền và khả năng:** `UserFriendlyName`, `UserCanWrite`, `ReadOnly`, `SupportsLocks`, `SupportsGetLock`,
  `SupportsUpdate`, `UserCanNotWriteRelative`.
- **Khác:** `SupportsRename`/`UserCanRename`, `DisableExport`, `DisablePrint`, `FileSharingUrl`, `LastModifiedTime`
  (ISO 8601, UTC).

Phiên được sửa khi `UserCanWrite && !ReadOnly && SupportsUpdate` và đuôi tệp có `edit` (§2).

`DisablePrint` / `DisableExport` (ví dụ nhãn độ nhạy của thư) được tuân ở cả hai phía:
- Trình soạn từ chối lệnh in, và từ chối lưu bản sao hay xuất ra tệp khác (PDF, CSV, Lưu thành…).
- Server từ chối báo cáo audit `print` / `export` / `download` (403).
- Nút vẫn hiện trên giao diện; bấm thì nhận thông báo lỗi.
- Lưu về chính tệp trên host (khi được sửa) không bị chặn.

## 6. Proof key (BlueDrive kiểm yêu cầu đến từ BlueOffice)

Mỗi yêu cầu BlueOffice gửi tới host có ba header:
- `X-WOPI-TimeStamp`: thời điểm UTC tính bằng tick .NET (100 ns kể từ 0001-01-01).
- `X-WOPI-Proof`: chữ ký bằng khoá hiện tại.
- `X-WOPI-ProofOld`: chữ ký bằng khoá cũ, hoặc khoá hiện tại nếu chưa xoay khoá.

Dữ liệu được ký (các độ dài là 4 byte big-endian):

```
len(token) ‖ token (UTF-8) ‖ len(URL) ‖ URL đầy đủ kể cả query, VIẾT HOA (UTF-8) ‖ len = 8 ‖ timestamp (int64 big-endian)
```

Chữ ký là RSA PKCS#1 v1.5 với SHA-256, mã Base64.

Host chấp nhận khi khớp **một** trong ba cách, và `X-WOPI-TimeStamp` không cũ quá **20 phút**:
1. `X-WOPI-Proof` kiểm bằng khoá hiện tại.
2. `X-WOPI-ProofOld` kiểm bằng khoá hiện tại.
3. `X-WOPI-Proof` kiểm bằng khoá cũ.

Sai thì trả **500**. URL dùng để kiểm là URL BlueOffice đã gọi, đúng như trên dây, kể cả `access_token`. Sau reverse proxy,
host phải dựng lại scheme, host và path gốc.

Khoá công khai nằm ở `<proof-key>` trong discovery:
- `modulus`, `exponent`: Base64, big-endian.
- `value`: CryptoAPI `PUBLICKEYBLOB` dạng Base64.
- `old*`: cùng các trường cho khoá cũ.

Mã .NET mẫu cho host: `WopiProofValidator` trong `apps/server/BlueOffice.Infrastructure/Hosts/WopiProof.cs`.

**Xoay khoá** (khoá RSA 2048 bit trở lên, chỉ ở máy chủ BlueOffice, không vào kho mã):
1. Tạo khoá mới. Đặt `Wopi__OldProofKey` là khoá đang dùng, `Wopi__ProofKey` là khoá mới.
2. Khởi động lại các nút BlueOffice. Discovery lúc này công bố cả hai khoá. Host đang dùng discovery cũ vẫn kiểm được nhờ
   cách 3 (khoá cũ).
3. Sau ít nhất 24 giờ (một chu kỳ cache discovery của host), bỏ `Wopi__OldProofKey`.

Ở Production phải cấu hình `Wopi:ProofKey` khi có host WOPI. Không cấu hình thì server không khởi động; khoá tự sinh chỉ
dùng khi phát triển.

## 7. Soạn chung trên một tệp WOPI

- Mọi người mở cùng một tệp vào **chung một phòng soạn** (y-sync, `docs/bohp.md` §C). Khoá phòng là
  `{host}@{tid}/{file_id}`, nên hai tenant không bao giờ chung phòng.
- Phòng giữ **một lock WOPI** cho mọi người: người soạn đầu tiên lấy lock, phòng làm mới lock theo nhịp, và mở khoá khi
  người cuối cùng rời phòng.
- **Tự lưu** về host khi có thay đổi: 45 giây một lần (`Collab:AutosaveInterval`), sau 2 giây không gõ. Ngoài ra lưu khi
  bấm Lưu, và lưu lần cuối khi người cuối cùng rời phòng.
  - `X-WOPI-Editors` liệt kê `UserId` của những người đã sửa từ lần lưu trước.
  - Mỗi lần lưu dùng token còn hạn của một người đang soạn.
- **Mất khoá:** RefreshLock, Lock hoặc PutFile nhận 409 (có thể do host khác hay người dùng đã khoá tệp).
  - Phòng ngừng ghi và chuyển mọi người sang chế độ xem với lý do `locked`. Thay đổi chưa lưu vẫn nằm trong phòng.
  - Không có lần ghi đè nào.
- **Phiên bản đổi ngoài BlueOffice:** `Version` khác với phiên bản phòng đang dựa vào.
  - Lần lưu tiếp theo báo xung đột (`save-conflict`). Người dùng chọn ghi đè, hoặc lưu bản sao xung đột qua PutRelativeFile.
  - Sau khi ghi, phòng theo phiên bản mới mà host trả về.
- Token hết hạn: xem §4.

## 8. Những gì BlueDrive cần làm (phía host)

1. Cấp token theo §4: JWT có `iss`, `aud=blueoffice`, `sub`, `name`, `exp`, `tid`, `fid`. Công bố JWKS.
2. Cài các lệnh ở §5 tại `/wopi/files/{id}`. CheckFileInfo phải trả `Version` đổi theo nội dung, và
   `SupportsLocks`/`SupportsGetLock`/`SupportsUpdate` = true.
3. Khoá 30 phút. Trả 409 kèm `X-WOPI-Lock` hiện tại (rỗng khi chưa khoá). Cho PutFile lên tệp 0 byte chưa khoá; trả 409
   khi tệp chưa khoá đã có nội dung.
4. Kiểm proof key theo §6 bằng khoá trong discovery: cache 12–24 giờ, tải lại khi kiểm thất bại. Sai thì trả 500.
5. Trang host: form POST `access_token` + `access_token_ttl` vào iframe, `action = urlsrc` của discovery (thay
   placeholder, nối `WOPISrc`).
6. `editnew`: tạo tệp 0 byte đúng đuôi (docx/xlsx/pptx) trong thư mục người dùng chọn, rồi mở bằng action `editnew`.
7. Báo cho BlueOffice:
   - `BaseUrl` của files endpoint, `JwksUrl`, `Issuer`, origin của trang host (`AllowedOrigins`).
   - BlueOffice cấu hình như §4.

BlueOffice không gọi API riêng nào khác của BlueDrive trong luồng WOPI. Webhook, danh bạ @mention và lịch sử phiên bản
vẫn đi qua BOHP nếu BlueDrive bật cả hai giao thức.

## 8a. PostMessage (iframe ↔ trang host)

Theo Microsoft "Using PostMessage to interact with the Office for the web application frame" (đọc 2026-12-08). Host bật bằng
CheckFileInfo:

| Thuộc tính | BlueOffice làm |
|---|---|
| `PostMessageOrigin` | Origin trang host. Phải nằm trong `Hosts__N__AllowedOrigins`, nếu không thì bỏ qua (không gửi tin nào) |
| `ClosePostMessage` | Nút Đóng trên thanh trên cùng: lưu thay đổi rồi gửi `UI_Close` |
| `FileSharingPostMessage` | Nút Chia sẻ: gửi `UI_Sharing` |
| `FileVersionPostMessage` | Nút Lịch sử phiên bản: gửi `UI_FileVersions` |
| `EditNotificationPostMessage` | `Edit_Notification` một lần, khi người dùng sửa lần đầu |

Trang host gửi `Host_PostmessageReady` khi iframe đã tải; gửi một lần là đủ, kể cả khi tài liệu còn đang mở (BlueOffice nghe từ lúc
trang bắt đầu chạy). Tin gửi trước khi khung nhận được trang thì mất, nên nhắc lại tới khi có tin đầu tiên của BlueOffice vẫn là cách chắc nhất.

Luôn gửi `App_LoadingStatus` (`Values.DocumentLoadedTime`) khi tài liệu đã hiện.

**Token mới (1.2).** Hai tin riêng của BlueOffice và BlueDrive, không có trong tài liệu của Microsoft:

| Tin | Chiều | `Values` |
|---|---|---|
| `App_TokenExpiring` | BlueOffice → host | `ExpiresAt`: hạn của token đang dùng, mili giây từ 1970-01-01 UTC; `null` nếu không biết |
| `Host_AccessToken` | host → BlueOffice | `AccessToken`: token mới; `AccessTokenTtl`: hạn, mili giây từ 1970-01-01 UTC (như `access_token_ttl`) |

- BlueOffice hỏi 15 phút trước hạn, hoặc ngay khi host trả 401 lúc lưu; chưa có token mới thì hỏi lại mỗi phút. Host được gửi
  `Host_AccessToken` bất cứ lúc nào, không cần đợi hỏi.
- Token mới phải cùng `sub` và `tid` (BlueOffice kiểm), và cho đúng tệp đó (`fid`, host kiểm ở lời gọi kế tiếp). Token sai bị từ chối, phiên giữ nguyên và BlueOffice hỏi lại.
- Chỉ nhận tin từ đúng `PostMessageOrigin`. Trang nhúng chuyển token thẳng tới `/refresh`, không lưu lại.

**Đổi tên (RenameFile).** Khi CheckFileInfo có `SupportsRename` và `UserCanRename`, và người dùng có quyền sửa, tên tệp trên thanh
trên cùng bấm được để sửa (giữ phần mở rộng). BlueOffice gửi `X-WOPI-Override: RENAME_FILE`, `X-WOPI-RequestedName` (UTF-7, không
có phần mở rộng) và `X-WOPI-Lock` nếu đang giữ khoá. Host từ chối tên thì trả 400 kèm `X-WOPI-InvalidFileNameError`: nội dung header
được hiện cho người dùng. Đổi tên xong, nếu có PostMessage, BlueOffice gửi `File_Rename` (`Values.NewName`) để trang host cập nhật.

Tin là chuỗi JSON `{ "MessageId", "SendTime", "Values" }`, gửi tới `window.parent` với `targetOrigin` = `PostMessageOrigin`.
BlueOffice giữ tin trong hàng đợi tới khi host gửi `Host_PostmessageReady` (từ đúng origin đó); tin từ origin khác bị bỏ qua.

## 9. Chưa làm ở phiên bản này

- Dấu mờ theo chữ host gửi: chưa vẽ được. Tệp đòi đóng dấu mờ thì host không mở bằng BlueOffice (`DisablePrint` / `DisableExport`
  vẫn được tuân). Làm sau này thì cần chặn cả sao chép.
- Sửa trên trình duyệt điện thoại (cảm ứng, bàn phím ảo): chưa kiểm, host chưa mở để sửa trong WebView.
- `edit` cho định dạng nhị phân cũ .doc/.xls/.ppt (§2).
- Bộ kiểm WOPI Validator của Microsoft kiểm host chứ không kiểm client. Đã chạy với host giả lập: 32/32 ca lõi đạt (2026-12-07). Kết quả và lý do bỏ nhóm ProofKeys ở `docs/PROGRESS.md` mục "Hạn chế đã biết" 11. Drive có thể chạy bộ kiểm này với host thật của mình.
