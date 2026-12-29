# Smart Save Discovery

Crate `crates/hub-discovery`, dùng chung cho Windows và Bazzite. Chỉ đọc: không
ghi, chuyển hay xóa file nào nó tìm thấy.

## Mức tin cậy khi có manifest

| Mức | Điều kiện | Hành động |
|---|---|---|
| High | ID của store, hoặc tên cùng file chạy, xác định đúng game; manifest đánh dấu đường dẫn; không game nào đang cài khác cũng nhận file đó | được phép liên kết tự động |
| Medium | manifest đánh dấu đường dẫn, nhưng game không cài ở đây hoặc chỉ khớp tên | hỏi |
| Low | nhiều game cùng nhận, chỉ trông giống save, hoặc quá 5.000 file | chỉ liệt kê |

## Game không có trong manifest

Chụp trạng thái file trước khi game chạy, so lại sau khi game đóng và file đã
ổn định. High chỉ khi thấy chính process của game mở file để ghi **và** đường dẫn
thuộc hoặc mang tên game. Không thấy process ghi thì luôn đánh dấu nghi vấn. Kết
quả học luôn chờ người dùng xác nhận một lần.

## Dùng thử

    hub-scan manifest.yaml [--games DIR]... [--json FILE]
    hub-scan --learn game.exe --title "Tên game" --db learned.json

Chạy `--learn` trước, rồi mở game.

## Trạng thái

| Phần | Trạng thái |
|---|---|
| Steam nhiều thư viện, Proton, Flatpak, Heroic, Lutris, prefix của Hydra | có test trên cây thư mục dựng sẵn |
| Phân loại file, ánh xạ Windows và Proton, UUID chung | có test |
| Học save của game lạ trên Linux | đã chạy với process thật |
| Phần đọc registry và Known Folders của Windows | đã viết, **chưa biên dịch** |
| Biết process nào ghi file trên Windows | chưa có; mọi kết quả học là nghi vấn |
| Theo dõi bằng sự kiện (inotify, ReadDirectoryChangesW), quét định kỳ | chưa có |
| Save trong registry | chỉ báo tên game, chưa đọc |
| EA, Ubisoft, Battle.net, Xbox, itch.io | nhận ra launcher (trừ các dịch vụ ít gặp), chưa đọc danh sách game đã cài |
| Game giả lập | chưa nối với `hydra-emulators` |
| Backup ban đầu, Save Manager, giao diện | chưa có |

Giới hạn đã biết: trên Linux, việc xem process nào ghi file lấy mẫu mỗi 100 ms,
nên một lần ghi rất ngắn có thể bị bỏ lỡ; khi đó kết quả là nghi vấn.
`machine.rs` có bộ đọc thư viện Steam riêng để crate biên dịch độc lập; sẽ gộp
với `hydra-core/src/steam_apps.rs` ở P2.
