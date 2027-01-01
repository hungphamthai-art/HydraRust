# Kiểm thử 1.3.0

## Đã chạy
| Phần | Cách thử | Kết quả |
|---|---|---|
| Lõi Rust | 149 bài tự động, clippy không cảnh báo | đạt |
| App Windows | Kiểm tra biên dịch (cargo check) | đạt, chưa chạy thử |
| Giao diện | 21 trang × 3 bố cục × 3 chủ đề và cỡ chữ, khung 310 px | còn 1 nút hơi nhỏ, đã sửa sau đó |
| Thư viện 100, 500, 1.000 game | Đo trong trình duyệt mô phỏng | mở trang tối đa 133 ms |
| Python | 4 bộ, gồm lệnh ghim, giữ bản, cài đặt, giới hạn tốc độ với chương trình đã đóng gói | đạt |
| TypeScript | 7 bộ kiểm tra logic | đạt |
| Đồng bộ save, tìm save, giờ chơi, quét | Ổ đĩa giả làm Drive | đạt |
| Khôi phục thành tựu từ bản save cũ | Save giả, hai bản trái nhau; không ghép bằng chứng của hai bản | đạt |
| Tác vụ nền | 120 game giả | khoảng 0,3–2% một nhân lúc nghỉ, 118 MB RAM sau khi quét |

## Chưa thử
Bazzite thật, tay cầm thật, Google Drive thật, mạng Hydra/Steam/Epic thật, ảnh hưởng FPS.

## Bạn thử giúp
1. Cài ZIP, mở Game Hub: trang chính có vừa khung không, rê qua từng game có đổi ngay không.
2. Thư viện: thanh dưới có ghi "Đổi kiểu xem" và "Tùy chọn", bấm thử.
3. Cài đặt: đổi vài chủ đề, đổi cỡ chữ, sắp lại trang chính.
4. Mở một game, vào Save: ghim một bản, so sánh hai bản. Khoan đổi bản save của game đang chơi thật.
5. Thư viện, kéo xuống cuối, bấm Xuất báo cáo mọi game. Gửi mình file trong Downloads.

## Quay lại bản cũ
Cài lại ZIP 1.2.0 bằng Decky như lúc cài mới. Save, thành tựu và cài đặt vẫn giữ. Bản 1.2.0 không biết phần ghim, nên có thể dọn bản save đã ghim nếu nó cũ hơn 4 bản mới nhất.
