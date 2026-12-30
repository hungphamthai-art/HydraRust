# P1: bản fork chạy cạnh Hydra

## Giữ như app gốc

Danh mục, thêm nguồn tải, tải game, giải nén, thư viện, đăng nhập và Big Picture
dùng nguyên code của Hydra v5.0.4. Địa chỉ dịch vụ nằm trong `.env.gamehub`, lấy
từ trang hướng dẫn build (https://hydra-docs.pages.dev/getting-started). Trang
này khuyên dùng staging cho nhánh khác `main`; ta dùng production vì tài khoản
hai bên không dùng chung. Đổi trong file đó nếu cần.

## Khác app gốc

| | Hydra | Game Hub |
|---|---|---|
| Thư mục dữ liệu | `hydralauncher-native` | `gamehub` |
| Kho khóa (Linux), overlay, tự chạy, thông báo | tên của Hydra | tên riêng |
| Liên kết `hydralauncher://` | Hydra nhận | không đăng ký |
| Tự cập nhật | từ kênh của Hydra | tắt: nếu bật sẽ thay app này bằng Hydra |
| Gỡ bản Electron cũ | có | tắt |
| Thống kê sử dụng | có | không có token, không gửi |

`crates/hub-discovery/tests/identity.rs` báo lỗi nếu một lần gộp code từ Hydra
đưa các tên cũ trở lại.

Không tải cùng một game vào cùng một thư mục bằng cả hai app.

## Đã kiểm

Trên Linux, với API giả trong máy: thêm nguồn qua giao diện, nguồn còn sau khi
mở lại app, ghép đúng game, tải bằng torrent từ một seeder cục bộ, hash khớp,
game vào thư viện. Chưa kiểm: API thật, đăng nhập, trình tải qua web và debrid,
bản Windows, máy Bazzite.

## Build

    cp .env.gamehub .env
    cargo build --release -p hydra-gpui

Bản cài cho Windows và Linux: workflow `Game Hub packages`.

## Cập nhật

Mỗi lần push lên `gamehub/main` mà build Windows đạt, `hub-packages.yml` ra một
release `v1.0.<số lần chạy>` gồm bản Windows, AppImage, plugin Decky và các file
`latest*.yml` / `latest-decky.json`.

- App: **Cài đặt > Chung > Cập nhật**. Tải bản mới, kiểm sha512, cài khi thoát;
  bản mới không chạy nổi thì quay lại bản cũ.
- Decky: mục **Cập nhật** trong plugin, cài bằng chính trình cài của Decky.
- Repo phải ở chế độ Public thì máy mới tải được. Không có mã bí mật nào trong app.
