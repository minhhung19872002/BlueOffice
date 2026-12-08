# BlueOffice trên VM dùng chung của Bluestar (office.bluestar.com.vn)

Bản chạy thật đầu tiên (2026-12-08): địa chỉ `https://office.bluestar.com.vn`, VM `14.225.83.93`, dùng chung với các
app khác sau Caddy `~/proxy`. Máy ít RAM trống (thường 2–4 GB, không swap), nên dùng **bản gọn**
[`deploy/vm/docker-compose.yml`](../../deploy/vm/docker-compose.yml):

| Container | Vai trò | Giới hạn |
|---|---|---|
| `blueoffice-api-1` | API + worker chuyển đổi trong một tiến trình (`Role=all`), SQLite `/data/blueoffice.db`, tệp ở `/data/objects`, hàng đợi job trong bộ nhớ | 1 GB, 1,5 CPU |
| `blueoffice-web-1` | nginx: web shell + proxy tới api ([`deploy/vm/nginx.conf`](../../deploy/vm/nginx.conf)) | 64 MB |

Không có Postgres, MinIO, Redis và không có cổng mở ra máy chủ. Caddy vào `blueoffice-web-1:8081` qua mạng
`blueoffice_default`, cấu hình ở [`deploy/vm/office.caddy`](../../deploy/vm/office.caddy). Muốn chạy nhiều nút hoặc
tải lớn thì chuyển sang stack đầy đủ ([README.md](README.md)).

## Image

Image **không build trên VM**. Workflow [`Images`](../../.github/workflows/images.yml) build trên GitHub Actions và đẩy
lên GHCR:
- `ghcr.io/minhhung19872002/blueoffice-server:<sha>` và `:latest`
- `ghcr.io/minhhung19872002/blueoffice-web:<sha>` và `:latest`

Kích hoạt bằng cách đẩy một tag `office-*` (từ nhánh nào cũng được) hoặc chạy tay (`workflow_dispatch`). Bản web không cố định
`VITE_EMBED_ORIGINS`: trang nhúng nhận origin theo các host cấu hình trên server (`Hosts__N__AllowedOrigins`).

## Cài lần đầu

```sh
# trên VM, user hung
git clone https://github.com/minhhung19872002/BlueOffice.git ~/BlueOffice   # chỉ cần deploy/vm
cd ~/BlueOffice/deploy/vm && cp .env.example .env
# Khoá proof WOPI ([MS-WOPI] §2.2.2): tạo trên VM, không bao giờ đưa vào kho; chủ là user trong image.
mkdir -p keys && docker run --rm -v "$PWD/keys:/k" alpine/openssl genrsa -out /k/wopi-proof.pem 2048
docker run --rm -v "$PWD/keys:/k" alpine sh -c 'chown 999:999 /k/wopi-proof.pem && chmod 400 /k/wopi-proof.pem'   # uid của user blueoffice: docker run --rm --entrypoint id <image> blueoffice
DOCKER_CONFIG=$(mktemp -d) docker compose --env-file .env pull && docker compose --env-file .env up -d
# Caddy: thêm mạng blueoffice_default vào ~/proxy/docker-compose.yml (sao lưu trước), gắn nóng, rồi nạp site
docker network connect blueoffice_default proxy-caddy
cp office.caddy ~/proxy/sites/office.caddy
docker exec proxy-caddy caddy validate --config /etc/caddy/Caddyfile && docker exec proxy-caddy caddy reload --config /etc/caddy/Caddyfile
```

Đã cài 2026-12-08 (image `7e9adb4c`): api ~100 MB, web ~11 MB lúc nghỉ.

Kiểm: `curl -s https://office.bluestar.com.vn/hosting/discovery`. `urlsrc` phải là `https://office.bluestar.com.vn/edit?…`.

## Cập nhật

```sh
cd ~/BlueOffice && git pull && cd deploy/vm
sed -i 's/^BLUEOFFICE_TAG=.*/BLUEOFFICE_TAG=<sha>/' .env
DOCKER_CONFIG=$(mktemp -d) docker compose --env-file .env pull && docker compose --env-file .env up -d
```

Image trên GHCR là public. `~/.docker/config.json` của VM có thông tin đăng nhập ghcr.io cũ làm `pull` bị `denied`,
nên kéo bằng `DOCKER_CONFIG` trống như trên (đừng sửa `~/.docker` của máy dùng chung).

Dữ liệu nằm trong volume `blueoffice_data`; sao lưu bằng `docker run --rm -v blueoffice_data:/d -v ~/backups:/b alpine tar czf /b/blueoffice-$(date +%F).tgz -C /d .`.

## Chưa có ở bản này

- Đăng nhập BlueID: cần BlueID thật (`id.bluestar.com.vn`) đăng ký sản phẩm `blueoffice` (client, khoá, redirect URI),
  rồi thêm nhóm `BlueId__*` ([blueid.md](blueid.md)). Chưa có BlueID thì mở tệp qua WOPI từ BlueDrive vẫn chạy (token host),
  còn trang `/doc` dùng ẩn danh.
- BlueMail làm host WOPI (`Hosts__1__*`): thêm khi BlueMail bật "mở bằng BlueOffice" trên VM.
- Kết nối BlueAdmin.
