GAME HUB • SAVELEARN 2.0.2 | Bản thử Windows x64
Tiện ích riêng để lấy save Windows/Proton đã lưu từ GPD hoặc PC và chuyển vào vị trí vừa ghi trên PC. Cần Game Hub đã kết nối đúng Drive và đã có phiên bản nguồn trong lịch sử cục bộ. Chạy riêng bên cạnh Game Hub.exe. Không tải save ngược lên Drive.

Khởi động
1. Giải nén trọn thư mục vào nơi có quyền ghi. Nếu có SaveLearn.exe thì mở trực tiếp. Nếu chưa có EXE, chạy Start.cmd bằng tài khoản Windows đang dùng Game Hub, không cần quyền quản trị.
2. Start.cmd dùng trình biên dịch .NET Framework 4.x x64 có sẵn nếu máy đã có để tạo SaveLearn.exe. Các lần sau có thể mở EXE đó. Nếu Windows thiếu trình biên dịch, file CMD sẽ báo lỗi. Không cần tắt antivirus. Nếu bị chặn, dừng và kiểm tra cảnh báo.
3. Tiện ích chạy bài tự kiểm tra bằng dữ liệu tạm trước khi mở giao diện. Nếu bài thử không đạt, công cụ sẽ dừng. Bản thử đã kiểm tra logic bằng Mono, chưa thử giao diện trên Windows thật.

Cách dùng cho The Last of Us Part I
• Sao lưu riêng save quan trọng trước. Đợi các dịch vụ đồng bộ hoàn tất. Thoát hẳn Game Hub, kể cả ở khay hệ thống. Không mở trên thiết bị khác trong lúc chuyển.
• Chọn đúng bản nguồn theo game, máy và ngày lưu. Nếu không thấy, kiểm tra lịch sử trong app và tài khoản trước khi thử. Không ép đồng bộ khi đang có xung đột.
• Chọn 1 Học vị trí. Chọn đúng EXE của tiến trình game đang chạy khi chơi, không chọn launcher. Chọn thư mục save chung của game, chẳng hạn Saved Games\The Last of Us Part I\users trong hồ sơ người dùng. Công cụ gợi ý đường dẫn này nếu nhận đúng game và tìm thấy thư mục.
• Sau khi đã ghi nhận hiện trạng, mở game ngoài Game Hub. Chỉ tạo save thử ở slot trống nếu an toàn. Không chọn New Game nếu có thể làm mất autosave cũ. Thoát hẳn game, đợi cloud ngừng ghi.
• Chọn 2 Kiểm tra. Xem kỹ thư mục ID đích, tên game và các file sẽ thay. Nếu hai bản giống nhau thì không cần chép lại.
• Chọn 3 Sao lưu và chép khi đúng tài khoản và phiên bản tương thích. Nếu thiếu dữ liệu cục bộ, tiện ích ưu tiên rclone.exe nằm cạnh Game Hub.exe. Tiện ích dùng cấu hình cũ để tải bản đã chọn, kiểm tra SHA-256 và lưu bản dự phòng. Không mở game trong lúc này.
• Sau khi chép hãy vào Load Game kiểm tra trước khi mở lại Game Hub. File giống nhau chưa đảm bảo game chấp nhận save.

Khôi phục khi gặp sự cố
Đóng game và Game Hub. Chọn Hoàn tác, vào thư mục tương ứng với thời điểm đã chép và chọn restore.json. Bản sao được giữ trong %LOCALAPPDATA%\GameHub-SaveLearn. Nếu đang chép dở, có thể dùng cùng biên nhận để trả lại file cũ. Nếu có tiến độ mới, công cụ từ chối ghi đè. Không tự xóa bản sao.

Giới hạn
Dò theo nội dung thay đổi giữa hai lần quét trong thư mục bạn chọn. Không theo dõi trực tiếp tiến trình ghi. Chỉ nhận các bộ file đã tồn tại có thể ánh xạ một-một, tối đa 256 file nguồn và 512 MiB. Thư mục liên kết, bộ nhiều ID không rõ ràng, thiếu slot và định dạng chưa hỗ trợ có thể bị từ chối. Không sửa ID bên trong file hay chuyển đổi định dạng. Không đảm bảo chống ghi đồng thời từ app khác. Đồng bộ thường và tải PC lên Drive vẫn do Game Hub hiện có đảm nhiệm.
