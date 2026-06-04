# ProxyX

**ProxyX** là một ứng dụng Reverse Proxy mạnh mẽ viết bằng Rust, cho phép bạn forward traffic HTTP một cách bảo mật thông qua cơ chế đăng nhập bằng Token. Ứng dụng hỗ trợ cấu hình linh hoạt qua dòng lệnh (CLI), biến môi trường (ENV) và quản lý dữ liệu bằng SQLite.

## Tính năng nổi bật
- **Bảo mật**: Bắt buộc nhập Token truy cập trước khi forward traffic.
- **Cấu hình động**: Thay đổi địa chỉ đích (Target URL) ngay khi đang chạy mà không cần khởi động lại.
- **Quản lý Token**: Thêm, liệt kê, xóa token trực tiếp qua terminal.
- **Lưu trữ SQLite**: Tự động lưu Token và cấu hình vào file `data.sqlite`.
- **Hiệu năng cao**: Xây dựng trên nền tảng Axum và Hyper 1.0.

## 1. Hướng dẫn Cài đặt & Chạy
### Cấu hình Host và Port lắng nghe
Thứ tự ưu tiên: **Đối số CLI > Biến môi trường > Mặc định**.

| Tham số CLI | Biến môi trường | Mặc định | Mô tả |
|-------------|-----------------|----------|-------|
| `-h`, `--host` | `ENV_PROXYX_HOST` | `0.0.0.0` | Host ứng dụng sẽ lắng nghe |
| `-p`, `--port` | `ENV_PROXYX_PORT` | `12345` | Cổng ứng dụng sẽ lắng nghe |
| `--db` | `ENV_PROXYX_DATA` | `data.sqlite` | Đường dẫn file SQLite |

### Cấu hình Địa chỉ đích (Forward Target)
Bạn có thể cấu hình URL đích mặc định khi khởi chạy lần đầu:

| Tham số CLI | Biến môi trường | Mặc định | Mô tả |
|-------------|-----------------|----------|-------|
| `--fwt` | `ENV_FORWARD_PROTO` | `http` | Giao thức (http/https) |
| `--fwh` | `ENV_FORWARD_HOST` | `localhost` | Host đích |
| `--fwp` | `ENV_FORWARD_PORT` | `4096` | Port đích |
| `-t`, `--target` | `TARGET_URL` | - | URL đầy đủ (Ghi đè 3 cái trên) |

### Ví dụ lệnh chạy:
```bash
# Chạy với tham số dòng lệnh
cargo run -- -h localhost -p 8000 --db ./mydata.sqlite --fwt https --fwh google.com --fwp 443

# Chạy với biến môi trường
ENV_PROXYX_DATA=/tmp/data.sqlite ENV_PROXYX_HOST=localhost ENV_PROXYX_PORT=8000 cargo run
```

## 2. Quản lý Terminal (Interactive CLI)
Khi ứng dụng đang chạy, bạn có thể gõ lệnh trực tiếp vào terminal để quản lý:

### Quản lý Token:
- `add <token>`: Thêm một mã token mới để đăng nhập.
- `list`: Xem toàn bộ danh sách token hiện có.
- `delete <token>`: Xóa một mã token.

### Quản lý Forwarding:
- `set-forward <url>`: Đổi địa chỉ đích tức thì (VD: `set-forward http://localhost:3000`).
- `get-forward`: Xem địa chỉ đích hiện tại đang được sử dụng.

### Lệnh khác:
- `help`: Xem danh sách lệnh terminal.
- `exit`: Thoát giao diện quản lý (Server vẫn tiếp tục chạy).

## 3. Cách sử dụng phía người dùng (Web)
1. Truy cập vào địa chỉ Proxy (VD: `http://your-server:12345`).
2. Bạn sẽ thấy giao diện yêu cầu nhập **Access Token**.
3. Nhập một token hợp lệ (đã thêm qua lệnh `add` ở trên).
4. Sau khi đăng nhập, toàn bộ request sẽ được forward sang địa chỉ đích bạn đã cấu hình.

## Giải đáp thắc mắc
- **Bảo mật**: Khuyến khích chạy ProxyX phía sau một lớp HTTPS (như Nginx + Certbot) để bảo vệ Token khi truyền tải.
- **Xung đột tham số**: Lưu ý lệnh xem hướng dẫn ứng dụng hiện tại là `--help` (do `-h` đã được dành riêng cho `host`).

---
Phát triển bởi Gemini CLI Agent.
