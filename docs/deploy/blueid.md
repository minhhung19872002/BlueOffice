# Đăng nhập bằng BlueID (bộ Blue)

BlueOffice dùng BlueID làm nhà cung cấp định danh chung của bộ Blue (BlueMail, BlueChat, BlueDrive, BlueAdmin…).
Hợp đồng: `docs/05-hop-dong-tich-hop.md` của kho BlueID, **phiên bản 1.26** (R-OFFICE-01 đăng ký tài nguyên BlueOffice).
Gói: `BlueID.AspNetCore` 1.38.0 từ GitHub Packages (`nuget.config`, biến `GITHUB_PACKAGES_TOKEN` — token cổ điển chỉ
`read:packages`; CI dùng secret `BLUEID_PACKAGES_TOKEN`; Docker: `--secret id=nuget_token,env=GITHUB_PACKAGES_TOKEN`).

Không cấu hình `BlueId:Issuer` thì server chạy như trước (OIDC chung `Auth:*` hoặc khoá dev), một tenant `""`.

## Đăng ký ở BlueID

| Thứ | Giá trị |
|---|---|
| Tài nguyên | `BID_RESOURCE_OFFICE` = `https://api.office.<domain>` (dev `https://api.office.blue.test`) |
| Phạm vi | `office.read`, `office.write`; `office.admin` chỉ ứng dụng BlueAdmin (dùng ở `/blueadmin/v1`) |
| Giấy phép | `office.standard` |
| Vai trò | `Office.Admin` (quản trị BlueOffice của tổ chức); `AdminCenter.Read` (BlueAdmin) |
| Ứng dụng bí mật | `blueoffice`, `private_key_jwt` |
| Máy khách công khai | `blueoffice-desktop` (BlueDoc / BlueSheet / BlueSlide desktop, loopback `http://127.0.0.1/oauth/callback`) |

Mục trong `deploy/dev/products/product-clients.json` của BlueID (dev, API BlueOffice ở cổng **5300**, web dev ở **5310**):

```json
{ "clientId": "blueoffice", "name": "BlueOffice", "resource": "https://api.office.blue.test", "jwksFile": "blueoffice.jwks.json",
  "redirectUris": ["http://localhost:5310/signin-oidc", "http://localhost:5300/signin-oidc"],
  "postLogoutRedirectUris": ["http://localhost:5310/signout-callback-oidc", "http://localhost:5300/signout-callback-oidc"],
  "backchannelLogoutUri": "http://localhost:5300/blueid/backchannel-logout",
  "eventEndpoint": "http://localhost:5300/blueid/events", "eventTypes": ["user.*", "tenant.*", "role.*"],
  "tenantStatusBaseUrl": "http://localhost:5300", "publicClientRefreshTokenDays": 60 },
{ "type": "public", "clientId": "blueoffice-desktop", "name": "BlueOffice cho máy tính", "resource": "https://api.office.blue.test",
  "redirectUris": ["http://127.0.0.1/oauth/callback"] }
```

Khoá: `python scripts/dev-product-key.py blueoffice` trong kho BlueID → `blueoffice.key.pem` (giữ ở BlueOffice) và
`blueoffice.jwks.json` (kid `blueoffice-1`, ở BlueID). Không đưa khoá riêng vào kho.

## Cấu hình server (`BlueId:*`)

| Khoá | Ý nghĩa |
|---|---|
| `Issuer` | Issuer đúng như discovery, có `/` cuối (dev `https://id.blue.test:54443/`) |
| `Resource` | Định danh tài nguyên (`aud`) |
| `ClientId`, `KeyFile`, `KeyId` | Ứng dụng bí mật và khoá riêng PEM của nó |
| `EventBearerToken` | Bearer BlueID gửi kèm sự kiện (nếu tài nguyên khai) |
| `PollEvents` | Kéo sự kiện (RFC 8936) khi BlueID không đẩy tới được |
| `SharedStore` | Nơi giữ thu hồi và sự kiện đã xử lý: `Database` (mặc định từ 2026-12-25; bảng `BlueIdRevocations`, `BlueIdEventJtis`, `BlueIdEventSeqs` trong CSDL BlueOffice), `Redis` (`ConnectionStrings:Redis`, khoá `blueoffice:blueid:*`; Redis phải bật AOF/RDB), `Memory` (một nút, chỉ để thử: khởi động lại là quên, trong khi cookie còn sống) |
| `CaFile`, `DevHosts` | Chỉ dev: tin CA của Caddy dev, `id.blue.test=127.0.0.1` |
| `DesktopClientId` | Máy khách công khai của ứng dụng desktop |
| `Licenses` | SKU cho phép dùng BlueOffice (mặc định `office.standard`) |

## Hành vi

- **Web**: BFF. `GET /api/auth/signin?returnUrl=&claims=` → BlueID (code + PKCE + `resource` + `private_key_jwt`, luôn
  `xms_cc=cp1`); thẻ nằm ở máy chủ, trình duyệt chỉ có cookie `__Host-bo_session`. Mọi yêu cầu ghi bằng cookie phải có
  tiêu đề `X-BlueOffice-Csrf`. `GET /api/auth/session`, `POST /api/auth/signout` (RP-Initiated Logout).
- **Desktop**: `GET /api/auth/desktop` cho issuer, `clientId`, `resource`, phạm vi; ứng dụng gửi access token BlueID
  (`Authorization: Bearer`, hoặc `?access_token=` chỉ ở `/collab`).
- **Kiểm thẻ** theo hợp đồng §5.2 (gói làm): `typ at+jwt`, `iss`, `aud`, thời hạn, thu hồi. Thêm ở BlueOffice: phải có
  `tid`; người dùng phải có giấy phép (`403 license_required`); thẻ `office.admin` chỉ dùng ở `/blueadmin`.
- **Đa tenant**: mọi bảng có `TenantId` (chuỗi mờ, so nguyên văn); EF lọc theo `tid` của người đang gọi và gắn tenant vào
  dòng mới; dữ liệu trước BlueID thuộc tenant `""`. Việc nền và sự kiện chạy không gắn tenant và ghi tenant tường minh.
- **Sự kiện** `/blueid/events` (RFC 8935): gói ghi thu hồi (`user.disabled`, `user.deleted`, `user.sessions_revoked`,
  đổi mật khẩu, `tenant.suspended`…) trước khi gọi `BlueOfficeEventHandler`; `tenant.deleted` xoá mọi dữ liệu và đối
  tượng của tenant; `user.deleted` vĩnh viễn xoá dữ liệu cá nhân, tài liệu riêng của người đó chuyển sang đã xoá (mềm).
- **Đăng xuất kênh sau** `/blueid/backchannel-logout`: kiểm `logout+jwt`, thu hồi phiên `sid` (cookie và thẻ).
- **Tình trạng tenant** `/blueid/tenants/{tid}/status` (§7.7): đã khởi tạo, số người, dung lượng.
- **Quản trị add-in**: vai trò `Office.Admin`, hoặc `GLOBAL_ADMIN` / `OFFICE_ADMIN` trong `bid_admin_roles` (hợp đồng 1.27 §3.1: gán cho cả tenant; `MAIL_ADMIN`… của sản phẩm khác không tính).

Thu hồi và chống trùng sự kiện nằm trong CSDL BlueOffice (mặc định), nên còn sau khi khởi động lại. **Nhiều nút api** (`docker-compose.multi.yml`):
sự kiện đẩy và đăng xuất kênh sau chỉ tới **một** nút, nên phải đặt `BlueId__SharedStore` = `Database` (mặc định của bản
nhiều nút, dùng PostgreSQL chung) hoặc `Redis`. Mọi nút cùng từ chối một thẻ bị thu hồi và bỏ qua sự kiện nút khác đã xử lý
(cùng `jti`, `bid_seq` cũ hơn). Luật giống bản trong bộ nhớ của gói: thu hồi người không yếu đi, phiên/người quên sau
31 ngày (`BlueIdSetup.RevocationRetention`; phải dài hơn cookie phiên 14 ngày, không chỉ hơn thẻ truy cập — hợp đồng 1.69 §7.5), tenant tạm ngừng giữ tới `tenant.resumed`. Phép thử chạy hai nút:
`apps/server/BlueOffice.Tests/BlueIdSharedStoreTests.cs` (CSDL; Redis thật qua Testcontainers khi có Docker).

## Ứng dụng web

Web đăng nhập qua máy chủ (backend for frontend): trang không giữ thẻ nào, chỉ có cookie `__Host-bo_session`
của máy chủ; mọi lệnh ghi gửi kèm `X-BlueOffice-Csrf: 1` (`BffSession`, `packages/platform/src/web/bff.ts`).

- Khi mở, web gọi `GET /api/auth/session`; có trả lời là dùng phiên máy chủ (nút "Đăng nhập" / tên người dùng),
  không có thì quay về cấu hình OIDC cũ (`Auth:WebClient`) hoặc ẩn danh.
- Đăng nhập: chuyển tới `/api/auth/signin?returnUrl=<đường dẫn hiện tại>`; BlueID trả về `/signin-oidc` của cùng origin.
- Đăng xuất: `POST /api/auth/signout` với `Accept: application/json` trả `{ url }` (end-session của BlueID kèm
  `id_token_hint`), web tự chuyển tới đó.
- Sau khi đăng nhập, web đọc `GET /api/org/policy` (cài đặt tổ chức đặt ở BlueAdmin, `docs/deploy/blueadmin.md`).

Web và API phải cùng origin. Dev: `BLUEOFFICE_API_PROXY=http://localhost:5300 pnpm dev` (web ở **5310**, đổi bằng
`BLUEOFFICE_WEB_PORT`; cổng 5173 là của BlueChat/BlueMail). Proxy Vite giữ nguyên `Host` cho `/api/auth`, `/signin-oidc`,
`/signout-callback-oidc` để BlueID trả về đúng `http://localhost:5310`. Production: `deploy/web/nginx.conf` (cùng origin sẵn).

## Ứng dụng desktop

BlueDoc / BlueSheet / BlueSlide desktop đăng nhập bằng máy khách công khai `blueoffice-desktop` (hợp đồng 1.19 §3.1,
RFC 8252): PKCE S256, `resource` = API BlueOffice, refresh token xoay vòng.

- Desktop đọc `GET /api/auth/desktop` của máy chủ BlueOffice (issuer, clientId, resource, scope); có trả lời là dùng
  BlueID, không có thì dùng cấu hình OIDC cũ (`/api/auth/config`, redirect `bluedoc://auth/oidc`).
- Trang đăng nhập mở trong trình duyệt hệ thống; redirect về bộ nghe loopback một lần của ứng dụng
  `http://127.0.0.1:{cổng chọn lúc chạy}/oauth/callback` (đăng ký ở BlueID là `http://127.0.0.1/oauth/callback`, cổng tuỳ ý).
- Discovery và token endpoint gọi từ phía Rust (`apps/desktop/src-tauri/src/oidc_cmds.rs`, `ureq` + rustls, gốc Mozilla):
  BlueID không trả CORS cho web view. Dev với CA riêng của BlueID: `BLUEOFFICE_OIDC_CA=<blueid-dev-root.crt>`.
- Webview vẫn gọi máy chủ BlueOffice trực tiếp, nên `Cors__Origins` phải có `http://tauri.localhost` (Windows/Linux) và
  `tauri://localhost` (macOS) — xem `docs/deploy/README.md`.
