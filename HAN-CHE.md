# Hạn chế của 1.3.0

## Cần nhớ
- Ghim bản save và số bản giữ lại chỉ chắc chắn khi **mọi máy** đều dùng 1.3.0. App Windows cũ (1.0.x) chưa biết phần này: khi nó đồng bộ, nó vẫn dọn các bản cũ hơn 4 bản mới nhất vào thùng rác Google Drive (Drive giữ 30 ngày).

## Chưa thử được
- Chưa chạy trên Bazzite thật, tay cầm thật và theme CSS Loader của bạn. Bố cục mới kiểm bằng mô phỏng khung 310 px, chữ monospace.
- Google Drive thử bằng ổ giả lập, chưa phải Drive thật giữa hai máy. Mạng Hydra, Steam, Epic bị chặn trong môi trường làm việc, nên tìm bằng AppID chưa gọi được Steam thật.

## Thành tựu
- AC Shadows: save bị khóa, chưa đọc được. 007, Control Resonant, TLOU Part I, RDR2, Dispatch: cần file báo cáo từ máy bạn mới viết được bộ đọc.
- Elden Ring 38/42: còn ba kết thúc và cúp tổng.
- Khôi phục thành tựu cũ chỉ dùng được cho game đã có bộ đọc save.
- Dấu hiệu Voices38 chỉ để hiển thị. Bản này không có một kiểu ghi thành tựu chung, nên không có bộ đọc riêng.
- Registry (Unity PlayerPrefs) mới đếm số mục, chưa đổi thành thành tựu.
- Alan Wake 2: chưa đối chiếu tên với save thật.

## Chưa làm trong MASTER PROMPT
- P3: đọc trực tiếp GOG và Ubisoft Connect.
- P6: tab DLC (nguồn không cho biết mục nào thuộc DLC), lọc theo nguồn xác minh, chỉnh vị trí popup (Decky không cho).
- P7: Dấu ấn "không chết", "mọi kết thúc", "độ khó cao": chưa có dữ liệu chứng minh.
- P8: mới ghép một phần của bộ tải Hydra mới. Phần thay đổi lớn ở thư viện của Hydra để dành cho đợt Windows. Chưa kiểm tra checksum, chưa báo game có phiên bản mới.
- P10: dòng thời gian chưa hiện phiên bản game và số giờ chơi lúc lưu.
- P11: chưa tìm file trùng, chưa kiểm tra shortcut hỏng. Tìm file chỉ trong thư mục đang mở.
- P12: chưa quản lý nhiều cấu hình Proton, chưa có dung lượng save, shader, prefix trong Thống kê (xem ở Dọn dẹp).
- P2: kiểm tự động mới soát tràn khung và nút quá nhỏ, chưa mô phỏng đường đi của tay cầm.
- gamehub-store cần GLIBC 2.39. Bazzite hiện tại đáp ứng, SteamOS cũ thì chưa chắc.
