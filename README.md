# ProxyX

Một ứng dụng Proxy trung gian viết bằng Rust, cho phép forward HTTP traffic sau khi đã đăng nhập thành công.

## Tính năng
- Forward toàn bộ traffic từ cổng public sang một địa chỉ localhost (hoặc server khác).
- Bắt buộc đăng nhập (Session-based Auth) trước khi forward.
- Tự động chuyển hướng về trang `/login` nếu chưa đăng nhập.
- Sử dụng Axum và Hyper 1.0 cho hiệu năng cao.

## Cách sử dụng

### 1. Cấu hình (Thứ tự ưu tiên: CLI > Env > Mặc định)
Bạn có thể cấu hình Host và Port linh hoạt:

#### Qua biến môi trường:
- `ENV_PROXYX_HOST`: Host lắng nghe (mặc định: `0.0.0.0`)
- `ENV_PROXYX_PORT`: Port lắng nghe (mặc định: `12345`)

#### Cấu hình Forward Target:
- `ENV_FORWARD_PROTO` / `--fwt`: Giao thức (mặc định: `http`).
- `ENV_FORWARD_HOST` / `--fwh`: Host đích (mặc định: `localhost`).
- `ENV_FORWARD_PORT` / `--fwp`: Port đích (mặc định: `4096`).
- `TARGET_URL` / `-t`: URL đầy đủ (ví dụ: `https://google.com`). Nếu dùng cái này sẽ ghi đè các cấu hình đơn lẻ ở trên.

#### Qua đối số dòng lệnh (CLI):
```bash
./proxyx -h localhost -p 8000
```

### 2. Chạy ứng dụng
```bash
# Sử dụng cargo
cargo run -- -h localhost -p 8000
```

# Hoặc sau khi build
cargo build --release
./target/release/proxyx -p 12345
```

## Quản lý Token (CLI)
Khi ứng dụng chạy, bạn có thể quản lý danh sách token truy cập trực tiếp từ terminal:
- `add <token>`: Thêm một token mới.
- `list`: Xem danh sách các token hiện có.
- `delete <token>`: Xóa một token.
- `set-forward <url>`: Thay đổi địa chỉ đích (ví dụ: `set-forward http://localhost:3000`).
- `get-forward`: Xem địa chỉ đích hiện tại đang được sử dụng.
- `help`: Xem hướng dẫn các lệnh.

Toàn bộ token được lưu trữ an toàn trong file `data.sqlite`.

## Cách sử dụng mới
1. Chạy ứng dụng: `cargo run`
2. Trong terminal của app, gõ: `add 123456` để tạo token đầu tiên.
3. Truy cập trình duyệt, nhập `123456` để vào hệ thống.

## Giải đáp thắc mắc
- **"Web localhost:4096 là một cơ chế web hoàn toàn khác, sợ là không làm được"**: 
  Cơ chế Proxy này hoạt động ở tầng HTTP, nó forward toàn bộ Request (Headers, Body, Cookies) và Response. Do đó, nếu web backend của bạn sử dụng cookie hay relative paths, nó vẫn sẽ hoạt động bình thường vì Proxy này đứng ở root path (`/`).

- **Security**: 
  - Nên chạy Proxy này sau một lớp HTTPS (như Nginx hoặc sử dụng Certbot) để bảo vệ mật khẩu đăng nhập.
  - Hiện tại sử dụng một mật khẩu tĩnh, bạn có thể dễ dàng mở rộng để sử dụng DB hoặc LDAP.
