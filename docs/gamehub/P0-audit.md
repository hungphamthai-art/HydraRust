# P0: audit Hydra và bản build gốc

Ngày 2026-12-29. Mọi nhận định dưới đây lấy từ source tại commit đã ghim.

## Bản gốc

| | |
|---|---|
| Hydra | tag `v5.0.4`, commit `b6b6f070dbdd62e54ec9f2d014cd4facdee533ce` |
| Tag đối chiếu | `baseline/hydra-v5.0.4` |
| Nhánh phát triển | `gamehub/main` |
| Ludusavi | `v0.32.2`, commit `527ea15428bf7960dfd7c282683e90676b5408ef` |

Rollback: `git switch --detach baseline/hydra-v5.0.4`.

## Vì sao chọn v5, không chọn v4

| | v4.4.3 | v5.0.4 |
|---|---|---|
| Nền tảng | Electron, TypeScript | Rust, GPUI; một codebase cho Windows và Linux |
| Giấy phép | MIT | Apache-2.0 kèm Commons Clause |
| Tình trạng | nhánh cũ | nhánh chính |
| Shared core | hai ngôn ngữ (TS và addon native) | crate Rust dùng chung |

v5 được chọn. Đổi lại: **không được bán** phần mềm này, kể cả thu phí hosting
hay hỗ trợ mà giá trị chủ yếu đến từ Hydra. Nếu cần bán thì phải quay về
v4.4.x (MIT).

## Nghĩa vụ giấy phép khi phân phối

- Kèm `LICENSE` (cả đoạn Commons Clause) và `NOTICE`; ghi rõ file nào đã sửa.
- Giấy phép không cho dùng tên và logo Hydra làm thương hiệu: bản phát hành cần
  tên và icon riêng.
- Legendary, umu-launcher và dữ liệu umu-database là GPL-3.0: giữ là chương
  trình hoặc dữ liệu riêng như hiện nay, kèm nguồn và giấy phép.
- FFmpeg, 7-Zip là LGPL; UnRAR có giấy phép riêng (cấm dùng để viết bộ nén RAR).
- 964 gói Rust bên thứ ba: hầu hết MIT/Apache/BSD. Cần để ý 7 gói MPL-2.0
  (sửa file của gói thì phải công bố file đó). Không gói nào chỉ có GPL.
- Ludusavi và ludusavi-manifest: MIT.

Đây là kết quả đọc giấy phép, không phải tư vấn pháp lý.

## Build gốc

Ubuntu 24.04, Rust 1.100.1, `cargo build --locked --workspace`, không sửa source.

- Build thành công. App mở được trên màn hình ảo, vẽ khung hình đầu sau khoảng
  1 giây, trang Thư viện hiển thị tiếng Việt, thoát bình thường.
- `docs/development.md` thiếu gói so với CI: `libxkbcommon-x11-dev`. Thiếu gói
  này thì lỗi ở bước link. Danh sách đủ nằm ở `.github/actions/linux-deps`.
- FFmpeg 8.0.1 build từ tag `n8.0.1` trên GitHub với cùng cờ cấu hình, vì môi
  trường build không vào được `ffmpeg.org`.
- Chưa kiểm: bản build Windows, gói AppImage/deb, máy Bazzite thật.

## Những gì tái sử dụng được

| Cần | Đã có trong Hydra |
|---|---|
| Merge ba bên, từng file, có conflict | `hydra-cloud-save/src/merge.rs` |
| Restore trước khi mở game, chặn khi conflict | `hydra-cloud-save/src/launch.rs` |
| Upload sau khi đóng game | `hydra-cloud-save/src/automatic.rs` |
| Ghi thay file qua staging, kiểm hash | `cloud_save/restore/replace_targets.rs` |
| Prefix Proton, Wine, umu | `hydra-core/src/wine.rs`, `hydra-launch` |
| Theo dõi process mỗi 2 giây | `hydra-launch/src/watcher.rs` |
| Lưu token bằng DPAPI / Secret Service | `hydra-safe-storage` |

## Bốn điểm quyết định kiến trúc

1. **Engine save gắn với máy chủ Hydra Cloud.** `remote.rs`, `upload.rs`,
   `restore.rs` gọi API Hydra và yêu cầu thuê bao. Google Drive sẽ là một
   backend riêng sau một trait lưu trữ. Backend Hydra Cloud và kiểm tra thuê bao
   của nó giữ nguyên.
2. **API Hydra không nằm trong source.** Build từ source thì URL API trống, nên
   Danh mục, tài khoản, bạn bè, thành tích online không có dữ liệu. Muốn dùng API
   chính thức trong bản fork cần hỏi nhóm Hydra.
3. **Fork đang dùng chung danh tính với Hydra đã cài:** thư mục dữ liệu
   `hydralauncher-native`, `hydra-neo`, giao thức `hydralauncher://`, tên trong
   kho khóa. Phải tách trước khi chạy fork trên máy có Hydra, nếu không hai app
   dùng chung một database. Đây là việc đầu tiên của P1.
4. **Ludusavi không tự chuyển save giữa hệ điều hành.** Tính năng chuyển đổi
   Windows và Wine của nó đang ở mức thử nghiệm và chỉ cho file, không cho
   registry. Ta giữ bảng ánh xạ riêng (`hub-discovery/src/mapping.rs`).

Hydra v5 nhận Steam, Epic và quét thư mục. GOG, Heroic và Lutris do
`hub-discovery` thêm. EA, Ubisoft, Battle.net, Xbox chưa có.
