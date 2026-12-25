# Quản trị BlueOffice từ BlueAdmin (`/blueadmin/v1`)

BlueOffice cài **hợp đồng quản trị sản phẩm 1.0** của BlueAdmin (`docs/05-hop-dong-quan-tri.md` của kho BlueAdmin). Khoá sản
phẩm ở BlueAdmin: `OFFICE`. Chỉ bật khi có `BlueId:Issuer` (xem [blueid.md](blueid.md)); không có BlueID thì `/blueadmin/v1` trả 404.

| Thứ | Giá trị |
|---|---|
| `baseUrl` dev | `http://localhost:5300` |
| `resource` | `https://api.office.blue.test` |
| `adminCenterUrl` | trang web BlueOffice (`BlueAdmin:WebUrl`, dev `http://localhost:5310`) — BlueOffice không có trang quản trị riêng, BlueAdmin là nơi quản trị |
| Thẻ thay mặt người | phạm vi `office.admin`; người đó có vai trò `Office.Admin`, hoặc `GLOBAL_ADMIN` / `OFFICE_ADMIN` trong `bid_admin_roles` (BlueID 1.27) |
| Thẻ ứng dụng | `AdminCenter.Read`: chỉ `GET /health`, `/summary`, `/reports…` |
| Phiên hỗ trợ (`act.bid_support`) | chỉ đọc (`403 support_session_read_only`) |

## Endpoint

| Mục | Endpoint | Nội dung |
|---|---|---|
| 4 | `GET /summary` | Người hoạt động 30 ngày, số tài liệu, dung lượng, tài liệu đang mở; việc cần làm: add-in chưa xác minh, tài liệu của người đã khoá/xoá, liên kết ai cũng mở được, ký số chưa có dấu thời gian |
| 5 | `GET\|PATCH /users/{sub}/card`, `GET …/provisioning` | Được dùng BlueOffice (sửa được — tắt là đóng ngay tài liệu đang mở, mọi yêu cầu sau đó `403 access_blocked`), tài liệu, dung lượng, liên kết, tài liệu đang mở, hoạt động gần nhất, add-in, script theo lịch |
| 6, 8 | `GET\|POST /users/{sub}/offboarding`, `GET /operations/{id}` | `transferDocuments` (vào một thư mục mới của người nhận, giữ chia sẻ), `revokeSessions` (đóng phiên soạn + thu hồi mọi thẻ đã cấp), `revokeSharingLinks`, `stopScheduledScripts`, `removeAddins`, `blockAccess`; `dryRun`, `requestId` lặp lại trong 24 giờ trả kết quả cũ |
| 7 | `GET /domains/{domain}/records` | Luôn `items: []` (BlueOffice không cần bản ghi DNS) |
| 9 | `GET\|PATCH /settings` | Xem bảng dưới; ETag/`If-Match`, nguyên tử, ghi nhật ký |
| 10 | `GET /reports`, `GET /reports/{name}` | `activeUsers`, `documentActivity`, `coAuthoring` (`DAILY`), `storagePerUser` (`PER_USER`); D7/D30/D90/D180; `adoption` (`PER_USER`, mục 10.3: `contentCollaboration` = số ngày người đó sửa hoặc nhận xét tài liệu — mỗi lần lưu thay đổi, kể cả lưu trong phòng soạn chung; `lastActivityDate` = ngày UTC gần nhất trong kỳ có hoạt động đó; chỉ D7/D30; không có cột `mobility` vì chưa có app di động); CSV |
| 11 | `GET /audit` | Nhật ký tài liệu và quản trị (`document.*`, `settings.update`, `user.update`, `user.offboard`) |
| 11.1 | `GET /feedback` | Góp ý sản phẩm (P-OFFICE-13). Người dùng đã đăng nhập gửi qua nút "Góp ý" cạnh tên tài khoản (web, desktop) → `POST /api/feedback`. Nội dung: loại `PRAISE`/`PROBLEM`/`SUGGESTION`, chấm 1–5 hoặc không, nội dung ≤ 4000 ký tự, khu vực `doc`/`sheet`/`slide`. Không kèm ảnh, tệp hay nhật ký. Tên người gửi chỉ lưu khi họ đồng ý cho quản trị viên liên hệ. Lọc `from`/`to` (≤ 90 ngày), `kind`; phân trang `top`/`cursor` |
| 12 | `GET /links` | `admin_center` |
| 13 | `GET /health` | Dịch vụ, CSDL, kho tài liệu, điều phối (Redis), soạn chung |

## Cài đặt tổ chức (mỗi tenant một dòng `OrgSettings`)

| Khoá | Giá trị | Nơi áp dụng |
|---|---|---|
| `addins` | `ALL` / `TRUSTED_ONLY` / `NONE` | Máy chủ: danh mục add-in của người dùng và cài đặt add-in |
| `vbaMacros` | `KEEP` / `BLOCK_UPLOAD` | Máy chủ: tải lên/đổi tên thành `.docm .dotm .xlsm .xltm .xlam .pptm .potm .ppsm .ppam` → 422 (BlueOffice không bao giờ chạy VBA) |
| `blueScript` | `ALLOWED` / `NO_SCHEDULES` / `DISABLED` | Máy chủ: tạo lịch và chạy theo lịch. Web và desktop (`GET /api/org/policy`): `DISABLED` tắt mọi lệnh `script.*` trừ xem mã VBA |
| `digitalSignatures`, `signatureTimestampUrl` | `ALLOWED` / `DISABLED`; URL RFC 3161 | Web và desktop: `DISABLED` tắt ký, dòng chữ ký, xuất PDF đã ký (kiểm chữ ký vẫn còn); URL dấu thời gian thay mặc định của bản build (desktop: điền sẵn trong hộp ký) |
| `externalSharing` | `ANYONE` / `ORG_ONLY` / `DISABLED` | Máy chủ: tạo liên kết, mở liên kết (`ORG_ONLY` cần đăng nhập cùng tenant) |
| `linkMaxDays` | 0–3650 (0 = không giới hạn) | Máy chủ: liên kết mới phải có hạn ≤ số ngày này |
| `defaultDocFormat`, `defaultSheetFormat`, `defaultSlideFormat` | `DOCX`/`ODT`, `XLSX`/`ODS`, `PPTX`/`ODP` | Web và desktop: `ODT`/`ODS`/`ODP` thì lần Lưu đầu của tài liệu/bảng tính/trình chiếu mới mở hộp kiểu tệp, chọn sẵn ODF kèm ghi chú phần không giữ được (bộ ghi ODF giữ đoạn văn, định dạng chữ, bảng, ảnh, danh sách, đầu/chân trang, chú thích, liên kết, hình, hộp văn bản, nhóm hình / giá trị, công thức, định dạng số, ngày giờ, kiểu ô (cả viền, căn dọc), độ rộng cột, chiều cao hàng, hàng/cột ẩn, ô gộp, ghi chú, trang tính ẩn / mọi trang chiếu như đang hiển thị: hình, chữ, ảnh, bảng, nền, ghi chú, chuyển trang, hiệu ứng động, video/âm thanh nhúng; biểu đồ và SmartArt thành hình/ảnh — không giữ tệp đa phương tiện liên kết ngoài); lưu lại giữ ODF |

Desktop đọc cài đặt sau khi cấu hình máy chủ và mỗi lần đăng nhập/đăng xuất (kể cả đăng nhập/đăng xuất ở cửa sổ khác của app:
các cửa sổ dùng chung kho thẻ và nghe sự kiện `storage`); cửa sổ soạn thảo đang mở áp dụng ngay (lệnh bị tắt không chạy được;
trạng thái nút trên ribbon cập nhật ở lần vẽ lại kế tiếp).
Cài đặt được đệm 30 giây ở mỗi nút api (nhiều nút: có thể trễ tới 30 giây). Trạng thái người dùng ở thẻ lấy từ thẻ BlueID
(`lic` ở lần dùng gần nhất) và sự kiện `user.disabled` / `user.enabled` / `user.deleted` / `user.restored`.

Phép thử hợp đồng: `apps/server/BlueOffice.Tests/BlueAdminContractTests.cs`; phía BlueAdmin chạy `tests/BlueAdmin.ContractTests` với
`BA_CONTRACT_OFFICE_BASEURL=http://localhost:5300`.

## Ô ứng dụng tuỳ chỉnh (hợp đồng 2.5, P-OFFICE-14)

Ô ứng dụng quản trị viên đặt ở BlueAdmin (Cài đặt › Hồ sơ tổ chức) hiện ở chip **Ứng dụng** cạnh chip tài khoản (web và desktop),
chỉ khi tổ chức có ô; mỗi ô mở liên kết https trong thẻ mới. Máy chủ BlueOffice phục vụ `GET /api/launcher/tiles` (người đã đăng
nhập): đổi thẻ của người đó (Token Exchange bằng ứng dụng bí mật của BlueOffice, BlueID 1.38 §3.5) lấy `launcher.read` của BlueAdmin,
gọi `GET {BlueAdmin:ApiUrl}/api/launcher/tiles`, đệm 1 giờ theo người (theo `Cache-Control` của BlueAdmin, không quá 1 giờ). Khách,
BlueAdmin không trả lời, thẻ hết hạn → `{"items": []}` (đệm 5 phút), trang không bị chặn.

| Khoá | Ý nghĩa |
|---|---|
| `BlueAdmin:ApiUrl` | địa chỉ API BlueAdmin (vd `https://admin.blue.test`); trống thì không có ô |
| `BlueAdmin:Resource` | identifier tài nguyên BlueAdmin ở BlueID (`BID_RESOURCE_ADMIN`) |

Cần BlueID có hợp đồng 1.38 (phạm vi `launcher.read`); máy chủ dùng gói `BlueID.AspNetCore` 1.80.0 (`IBlueIdTokenExchange`). Web (BFF) dùng thẻ của lần đăng nhập lưu trong phiên: thẻ đó hết hạn sau 15 phút, nên ô được đọc ở lần mở trang đầu rồi giữ
trong đệm. Phép thử: `apps/server/BlueOffice.Tests/LauncherTileTests.cs` (BlueID và BlueAdmin giả), `packages/platform/test/launcher.test.ts`,
`packages/hosted/test/appTiles.test.tsx`.
