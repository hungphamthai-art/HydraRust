# Nối Google Drive

Làm một lần, dùng chung cho cả hai máy. rclone (và Ludusavi) từng dùng chung
một mã Google, nhưng mã đó đang ngừng trong năm 2026 nên mỗi người cần mã riêng.
Xem https://rclone.org/drive/#making-your-own-client-id

1. Mở https://console.cloud.google.com, tạo project, ví dụ `GameHub`.
2. Tìm **Google Drive API**, bấm **Enable**.
3. Mở **Google Auth Platform**, bấm **Get started**, điền tên app và email, chọn
   **External**.
4. Ở **Audience**, bấm **Publish app**. Nếu để ở chế độ Testing, đăng nhập sẽ
   hết hạn sau 7 ngày.
5. Ở **Clients**, bấm **Create client**, chọn loại **Desktop app**, rồi tải file
   JSON (`client_secret_….json`) về thư mục Downloads.

Windows: trong Game Hub, mở **Save game** ở thanh bên, bấm **Đăng nhập Google**.
Bazzite: chép cùng file JSON đó vào Downloads, mở plugin Game Hub, bấm Đăng nhập.
Dùng **cùng một file** trên hai máy: app chỉ thấy file do chính mã này tạo ra.

File JSON và đăng nhập nằm trên máy bạn, đừng gửi cho ai. App chỉ xin quyền với
file do nó tạo (`drive.file`), trong thư mục `GameHub` trên Drive.
