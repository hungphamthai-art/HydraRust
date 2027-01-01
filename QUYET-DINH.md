# Game Hub — Các quyết định đã chốt

## 31/12/2026

- Dùng source trong gói bàn giao. Làm Decky trên Bazzite trước, Windows sau. Mỗi đợt gửi ZIP có phiên bản tăng dần, bắt đầu từ 1.0.37.
- Hỏi từng quyết định, chờ duyệt từng phần. Gửi ảnh mẫu trước khi viết giao diện. Hỗ trợ tay cầm, giữ nhiều màu và bố cục, tránh nhân vật và logo có bản quyền.
- Ưu tiên sửa trình chọn file. B lùi một cấp, chỉ đóng ở ngoài cùng. Có nút quét .exe trong thư mục. Nhận diện tên, ảnh và file chạy, chỉ hỏi khi chưa chắc.
- Từ Tải game có thể chọn .exe và thêm vào Steam. Tự đưa vào Thư viện và đồng bộ save, thành tựu theo quy tắc an toàn.
- Trang chính đổi theo game đang chọn, cuối dải có ô Thư viện.
- Thành tựu và Dấu ấn cần bằng chứng thật, tách theo tài khoản. Không tạo giả, không đánh dấu tay. Báo rõ những gì chưa thử.
- Chỉ làm việc với dữ liệu cần cho dự án. Không đọc hoặc chép thông tin đăng nhập. Không sửa hay xóa save gốc. Chỉ thử trên bản sao. Không can thiệp Steam Cloud, không crack lại hay thay bộ giả lập.
- Hỏi trước khi cài phần mềm, xóa file hoặc đổi cài đặt máy. Không đẩy lên GitHub cho đến khi người dùng test xong và nói OK.

### Đã chốt B — Tự nhận diện, xác nhận một lần

- Sau khi cài hoặc giải nén, tự tìm file chạy, tên và ảnh game. Nếu chỉ thấy bộ cài thì không coi đó là game đã cài.
- Hiện một bảng có ảnh bìa, tên game, file chạy và lựa chọn Proton. Khi nhận diện chắc chắn, chỉ cần bấm A một lần để thêm vào Steam, đưa vào Thư viện và thiết lập đồng bộ save cùng thành tựu theo quy tắc an toàn.
- Khi chưa chắc, cho chọn lại ngay trong bảng trước khi xác nhận. Không tự thêm vào Steam khi chưa bấm A.

### Đã chốt mẫu 2
Bảng xác nhận dùng ảnh ngang, tên game trên ảnh và thao tác bằng tay cầm trong khung Decky.
- Cho phép cài các gói npm theo khóa phiên bản của Decky trong dự án tạm.
- Dùng đúng lõi ZIP 1.0.36 đã nhận cho đợt giao diện Decky 1.0.37.
- Mở rộng toàn bộ giao diện theo từng đợt duyệt. Tất cả thao tác phải có đường đi bằng tay cầm, gồm cả hủy, quay lại, xử lý lỗi và chọn file.
- Khảo sát nhiều tầng bằng chứng thành tựu cho cả game không hỗ trợ. Nêu công cụ cần thêm trước khi cài.

### Đã chốt C — Nâng cấp theo từng trang
- Mỗi đợt hoàn thiện đồng thời giao diện, tính năng, xử lý lỗi và điều khiển tay cầm cho một trang. Duyệt ảnh trước khi viết giao diện. Gửi ZIP thử nghiệm và chờ duyệt trước khi chuyển trang.
- Lựa chọn này không xác nhận kết quả thử bản 1.0.37 và không cho phép phát hành.

### Nâng cấp tổng thể 1.0.38
- Theo yêu cầu mới, gộp các phần vào cùng đợt, giữ cả hai kiểu thành tựu đã gửi mẫu. Chưa cho phép phát hành GitHub.
- Đối chiếu dữ liệu từng bản game, gồm Voices38. Tách danh sách, bằng chứng và dữ liệu chưa xác minh. Không cài các trình theo dõi bên ngoài.
- Cho phép cài Rust và Cargo trong thư mục tạm để kiểm thử lõi.
- Giữ Hydra làm danh mục và bộ tải game chính. Steam chỉ là nguồn metadata và danh mục bán chạy dự phòng khi Hydra không phản hồi; kiểm tra nguồn vẫn qua thư viện Hydra hiện có.

### Đợt Decky 1.1.0
- Người dùng yêu cầu gộp nâng cấp thành đợt lớn, gửi kế hoạch rồi làm ngay. Dùng tiếp mẫu đã chọn. Giao ZIP Decky trước, chỉ làm Windows sau khi người dùng thử và báo OK. Chưa cho phép phát hành GitHub.
- Lựa chọn kỹ thuật của đợt thử này gồm tách Dấu ấn khỏi tổng chính thức, không tự chọn mục dọn, giữ thiết lập theo dõi trực tiếp đã có và để người dùng chủ động bật nếu chưa từng chọn.
### Đợt 1.2.0 (31/12/2026)
- Người dùng giao MASTER PROMPT 1.2.0 và gói 1.1.0. Chia nhiều đợt, mỗi đợt một ZIP. Decky trước, Windows sau khi OK. Không đẩy GitHub.
- Người dùng yêu cầu ảnh không rung và nét hết cỡ.
- Ô game ở dải trang chính giữ cùng một cỡ, ô đang chọn chỉ khác viền.
- File .exe tìm thấy một mình chỉ được tự gắn khi tên khớp game.
### Đợt 1.3.0 (31/12/2026)
- Người dùng yêu cầu làm hết các phase rồi gửi một bản, chỉnh dần sau; không cần chờ duyệt mẫu cho đợt này.
- Không có nút hay dòng chữ nào mang tên phím tay cầm. X và Y chỉ hiện ở thanh dưới của Steam.
- Mọi ô trong một hàng cùng cỡ. Trang chính phải vừa khung khoảng 310 × 330 px.
- Thành tựu đọc từ bản save cũ không ghi ngày đạt. Mỗi bản save được xét riêng, không ghép bằng chứng của hai bản.
- Từ Hydra mới chỉ lấy phần ghi file của bộ tải. Phần thư viện để đợt Windows.
