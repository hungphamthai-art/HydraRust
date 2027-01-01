# Game Hub 1.8, một save cho mọi bản của game

- Cùng một game nhưng lưu ở nhiều ID tài khoản (như The Last of Us), hoặc ở chỗ riêng của Goldberg, GSE, RUNE, CODEX: mọi chỗ dùng chung một save. Chơi bản nào thì bản đó thành mới nhất, rồi được chép sang các chỗ kia.
- Sửa: chơi lại bản cũ sau khi đã đổi bản, tiến độ mới không được sao lưu mà vẫn báo Đã đồng bộ.
- Chỗ có save riêng chưa từng lên Drive thì không ghi đè. Trang save của game hiện chỗ đó và nút Dùng save này cho mọi chỗ. Bản bị thay luôn được cất lại.
- Chưa gộp: hai bản nằm ở hai prefix Proton khác nhau (vẫn chọn tay), game dùng Steam Cloud, và game ghi ID trong file save như Elden Ring (vẫn dùng Chép save sang ID khác).

# Game Hub 1.8, sửa phần cài game và tải xuống

- Mở trình cài: chọn thư mục ngay trong Game Hub bằng tay cầm, trình cài nhận sẵn thư mục đó. Không phải cuộn trong cửa sổ của nó.
- Thẻ Trình cài đã mở hiện CPU, công suất, tốc độ ghi ổ, và báo khi trình cài đứng yên quá một phút.
- Lúc cài, xin hệ thống chế độ hiệu năng cao và trả lại khi xong. Không đổi giới hạn điện của máy.
- Mục Xong ghi lại game đã rời danh sách và lý do. Game bị lỗi ngay lúc bắt đầu tải không còn mất im lặng.

# Game Hub 1.8

App PC (Windows)
- Trang mới Điều khiển từ xa: ghép với GPD bằng 6 số, chọn quyền cho từng thiết bị, chọn thư mục được xem, tạm ngừng, xem nhật ký. Chỉ nhận máy trong mạng nhà hoặc Tailscale.
- Trang Thành tựu có nút Bản này có ghi cúp không?

Remote PC trên GPD (sau khi ghép với app PC)
- Mở mọi game có trên PC, không chỉ mục trong Sunshine. Tiếp tục hoặc thoát game đang chạy.
- Màn PC tự về 1080p lúc chơi rồi trả lại như cũ, kể cả khi app bị tắt ngang.
- Nguồn máy, âm lượng, cửa sổ, gõ chữ tiếng Việt, chụp màn hình, xem và chép file hai chiều.

Đồ họa
- Mặc định DLSS → XeFG với game có DLSS Frame Generation. Game đã cài kiểu cũ tự chuyển một lần. Game nào tác giả OptiPatcher hỗ trợ (như Black Myth: Wukong) thì không giả card NVIDIA, tránh hình xanh.
- Nguồn khung hình chọn được: DLSS FG, FSR FG, hoặc Không có FG (tạo từ bộ nâng ảnh).
- Nâng cao: 29 mục chỉnh chia năm nhóm Ảnh, FG, FPS, Màn, Khác. Mục nào không đụng thì để OptiScaler tự quyết.

Cúp
- Bản này có ghi cúp không: kết luận Chắc chắn ghi được, Nhiều khả năng, Khó ghi được hoặc Chắc chắn không ghi, kèm nên giữ hay đổi bản. Chỉ nói chắc chắn khi có cúp thật, hoặc khi bạn đã đạt cúp trong game mà không có gì được ghi.
- Gợi ý cúp dễ nhất để thử. Đổi sang bản khác thì tính lại từ đầu.

Save
- Game lưu ở hai chỗ (như 007 First Light): chỗ không dùng nữa không còn bị báo vàng.

# Game Hub 1.7.0

Remote PC (Công cụ, Remote PC)
- Chơi game trên PC qua Moonlight và Sunshine đang có. Cài đặt và ghép nối của Moonlight giữ nguyên.
- Một nút: kiểm tra PC, bật máy nếu cần (cùng mạng nhà), chờ Sunshine, mở game. Hiện từng bước, có Hủy và Thử lại. Bấm nhiều lần vẫn chỉ mở một lần.
- Game đang chạy trên PC thì nút chính là Tiếp tục. Không đóng game khác khi chưa hỏi.
- Trả về PC: ngắt hình, game trên PC vẫn chạy. Thoát game là nút riêng, có hỏi lại.
- LAN trước, rồi Tailscale. Chọn được Chỉ LAN, Chỉ Tailscale. So chứng chỉ của PC với bản đã ghép trước khi kết nối.
- Mất mạng giữa chừng: tự nối lại phiên cũ tối đa 5 lần, hủy được.
- Kiểu hình chung, riêng khi qua Tailscale, và riêng từng game.
- Không tính giờ chơi, cúp, save của game trên PC vào máy này.
- Kiểm tra app có thêm nhóm Remote PC, 7 mục.

Sửa theo file ghi lỗi
- Game có cả bản 32-bit và 64-bit (như Hades): chọn bản 64-bit trước. Trang Đồ họa có nút đổi sang EXE 64-bit.
- Không đếm là đã cài khi chỉ còn save của Steam.
- Thư mục game đổi tên: hồ sơ đồ họa tự đi theo. Game đã xóa thì có nút bỏ hồ sơ cũ và trả Launch Options.
- EXE không còn ở chỗ cũ: bấm Tìm lại EXE, app tự tìm file cùng tên quanh đó.
- Trang cúp: nút lên trên, không phải cuộn xuống mới thấy.
- Uplay không còn bị ghi là không đọc được.

# Game Hub 1.6.0

Tải xuống
- Tải tới 3 game cùng lúc (mặc định 2, chỉnh ở Tải cùng lúc). Mỗi lượt có mã riêng, tiến độ, lỗi và nút bấm riêng. Giải nén lần lượt từng game.
- Sửa: bấm Tải tiếp một game trong lúc game khác giải nén làm game kia bị ghi thành tạm dừng.
- Sửa: giải nén xong thẻ biến mất trước khi thêm vào Steam.
- Sửa: lỗi giải nén bị quên sau vài phút; tắt máy giữa lúc giải nén thì bị coi là xong. Nay nhớ lỗi và giải nén lại.
- Sửa: tải xong vẫn hiện tốc độ và thời gian cũ. Không biết dung lượng thì hiện số đã tải, không hiện phần trăm giả.
- Chọn EXE ngay trên thẻ bằng một lần bấm, có lý do. Không chắc thì hiện 3 file. Không tự mở cửa sổ nào.
- Tắt màn hình lần đầu tự mở lại sau 15 giây. Có thể cho máy ngủ khi mọi thứ tải xong.

Đang chơi
- Chỉ hiện game đó, save, cúp và giờ chơi. Chưa nhận ra game thì báo Đang nhận diện, không hiện game khác.
- Game thoát thì tự dò file cúp vừa ghi.

Save
- Trong một bản save: chọn từng file, đổi tên, đổi ID, đổi thư mục, xem tên trên Drive hoặc chỗ ghi, chỉ lần này hoặc nhớ. File chỉ có trên máy được giữ nguyên.
- Có ảnh chụp Steam gần lúc lưu thì hiện kèm.

Khác
- Lịch sử: bấm một lần chơi để xem công suất, nhiệt độ, pin và dấu hiệu game bị lỗi.
- Kiểm tra file game theo danh sách .sfv, .md5, .sha256 kèm game, hoặc nhờ Steam.
- Kiểm tra app: 40 mục, thêm đo khung hình, độ trễ, bộ nhớ và các lỗi tải.
- Thông báo: gộp trùng, lọc theo game. Cài đặt: Quay lại bản trước.

# Game Hub 1.5.1

- Đang chơi: Home hiện thành tựu và các lần chơi của đúng game đó, thay cho biểu đồ chung và cúp của game khác. Mục Cúp mở thẳng cúp của game đang chạy, có nút xem tất cả game. Thoát game thì mọi thứ về như cũ.
- Bấm vào một bản save: thấy từng file, dung lượng, giờ lưu, sẽ ghi vào đâu, file nào bị thay.
- Ghi save vào ID khác hoặc thư mục khác. Save đang có ở chỗ đó được cất lại và lấy lại được ở mục Theo dõi save.
- Thẻ Home hiện —/N khi chưa đọc được cúp.

# Game Hub 1.5.0

- Công cụ, Kiểm tra app: quét nhanh hoặc toàn bộ 34 mục, tạm dừng, dừng, chạy lại từng mục, so với lần trước, sửa an toàn rồi kiểm tra lại, lưu báo cáo Markdown vào Downloads. Mục chưa kiểm tra được ghi là chưa kiểm tra.
- Cúp, Kiểm tra cúp: danh sách, file của game, bộ theo dõi, đọc file mẫu, chống báo trùng, thay file, cúp thật không đổi, thông báo thử. Người dùng xác nhận đã thấy hay không.
- Assassin's Creed Shadows và game Ubisoft: tự cấp danh sách cúp cho bộ Uplay (R1, R2), có bản cất của file cấu hình. Đọc thêm Goldberg Uplay, R1 Uplay, RUNE Ubisoft (achievements.cfg) và Ubisoft Connect (.spool). Ghép số cúp với danh sách Steam chỉ khi đúng một cúp khớp, chưa có danh sách thì đọc lại sau.
- Kiểm tra cúp có thêm Dò lại nguồn (file vừa được ghi trong 6 giờ qua) và chọn hồ sơ khi nhiều người chơi cùng có file cúp.
- Có thể không tự bật ghi cúp cho riêng một game (nút ⋯ trong trang game).
- Báo cáo kiểm tra app lưu dạng TXT vào Downloads, có nút sao chép cho Claude.
- Số cúp chưa đọc được hiện là —/N, không hiện 0/N. Có nút Tải lại danh sách.
- Tải xuống: công suất APU, nhiệt độ, pin, mở ra xem CPU, GPU, RAM, mạng, ổ, SSD, quạt. Cảm biến không có thì hiện dấu gạch.
- Save: chữ ngắn hơn, nút Khôi phục từ Drive một lần bấm.
- Elden Ring: chép save sang ID khác thì sửa luôn ID ghi bên trong file, kiểm tra đủ 11 mã MD5 trước và sau, có bản cất để hoàn tác. File khác định dạng thì từ chối.

# Game Hub 1.4.7

- Cúp: tự bật ghi cho mọi game có thể ghi, kể cả game vừa cài. Trạng thái bằng biểu tượng: Hoạt động, Sẵn sàng, Đang chờ bật, Không đọc được. Có nút Thử thông báo, chạy trên file riêng, không đụng file của game.
- Trang game: ba ô Cúp, Save, Frame Gen ở trên cùng, không lặp thông tin, bỏ chữ Non-Steam và nút Vào Steam thứ hai.
- Thẻ trên trang game của Steam: mỗi mục một dòng.
- Save: chép save từ ID này sang ID khác ngay trên máy, có bản cất lại để hoàn tác. Tải lại game thì save trên Drive tự về khi máy chưa có save. Mỗi game một dòng. File mục lục của Steam không còn bị tính là save.
- Bấm nút nào cũng có phản hồi ngay, và vòng xoay kèm số giây khi việc còn chạy.
- Tắt màn hình khi tải: tắt cả tấm màn hình qua gamescope, bấm nút bất kỳ để mở lại.

# Game Hub 1.4.6

- Đồ họa: game đã cài đổi được Frame Gen (tắt, ×2 đến ×6), bộ upscale (FSR 4.1, FSR 3.1, XeSS, của game) và mức ảnh ngay trên trang, không phải cài lại. Trang đọc đúng số đang có trong OptiScaler.ini, kể cả khi đổi bằng bảng Insert trong game.
- Trang game của Steam: thẻ Game Hub luôn hiện đủ, không thu nhỏ hay đổi cao thấp sau khi hiện.
- Thẻ, trang cúp và mục "Game nào ghi được cúp" nói rõ từng game: đang ghi, có file nhưng trống, thiếu danh sách, hay không có file.
- Thư viện: ảnh game to hơn, khung bên phải nhỏ lại.
- Home: thứ tự game theo trang chính của Steam, tối đa 20 game, cuối hàng có ô Tất cả, thêm nút Tùy chọn.
- Tải xuống: tắt màn hình mà máy vẫn tải.
- Đo khung đúng trên bản trình duyệt của Steam (Chrome 126).

# Game Hub 1.4.5 (Decky, 31/12/2026)

Sửa theo báo cáo đo trên GPD WIN 5 thật:
- Save: tìm đúng thư mục cài khi file chạy nằm sâu bên trong, như Phantom Blade Zero. Lần đầu hỏi người dùng xác nhận.
- Trang Lịch sử không còn bị lỗi khi có mục mở cúp.
- Đồ họa: OptiScaler của công cụ khác không còn bị nhầm là của game; thay được bản đó và trả lại khi hoàn tác; nhận ra game DirectX 11 và MAKO đang bật.
- Ghi lỗi: thử nhiều cách quay màn hình, bớt báo nhầm.

# Game Hub 1.4.4 (Decky, 31/12/2026)

- Công cụ, Ghi lỗi và gửi: test toàn bộ app, test cả lúc mở game, hoặc ghi lại lúc người dùng thao tác.
- Tự nhận ra: khung và icon bị lệch, nút bị che, ảnh hoặc icon không hiện, trang trống, thông báo bị cắt, cài đồ họa lỗi, không thấy save, sao lưu lỗi, phần nền báo lỗi kèm dòng mã.
- Quay bảng và thông báo; quay cả màn hình nếu máy có sẵn gstreamer. Không ghi tiếng, không dùng camera.
- Báo cáo ở Downloads và Google Drive của người dùng. Video chỉ ở Downloads. App không tự tắt game, không tự cài gì khi test.

# Game Hub 1.4.3 (Decky, 31/12/2026)

- Hàng mục dưới: 6 ô bằng nhau, cố định. RB/LB chỉ đổi màu. Không còn biến mất ở mục Game.
- Cuộn: lên nút trên cùng thì trang về sát đầu, xuống nút cuối thì xuống hết. Lên mũi tên cũng về đầu.
- Tiêu đề không còn che dòng đầu. Tiêu đề, chuông và nút trên đầu không bị cắt.
- Thư viện: ảnh to hơn, vẫn 3 game mỗi hàng, khung bên phải nhỏ lại.
- Đồ họa: sửa lỗi cài xong tự gỡ, luôn hiện đang làm gì và kết quả. Mặc định XeMFG ×3 và FSR 4.1, Insert mở bảng OptiScaler.
- Thông báo: vẽ lại, một khung một chiều cao, icon thẳng hàng.
- Khung trên trang game của Steam: save, thành tựu, OptiScaler, runtime. Bỏ tên thiết bị.
- Mở game mới thì bảng mở đúng game đang chơi.

# Game Hub 1.3.0 (Decky, 31/12/2026)

## Sửa theo lời bạn
- Trang chính gọn vừa khung nhỏ: 5 ô game bằng nhau, không bị cắt; tên, giờ chơi, thành tựu, save và nút Chơi đều thấy ngay.
- Bỏ mọi nút ghi chữ của tay cầm (Y, X, A). Tên phím chỉ hiện ở thanh dưới của Steam.
- Các trang dùng chung một cỡ ô, một kiểu nút, một viền chọn.
- Xuất báo cáo hiện khung xanh "Đã lưu vào Downloads". Có nút xuất tất cả game một lần, ở cuối Thư viện.

## Mới
- **Giao diện:** thêm 10 chủ đề (tổng 20), tự chọn màu nhấn, cỡ chữ 90–120%, bo góc, độ tối, chế độ tiết kiệm pin. Sắp lại hoặc ẩn từng phần ở trang chính. Cài đặt chia 5 mục.
- **Thư viện:** 3 cột ô vuông, áp phích hoặc danh sách. Bộ sưu tập riêng, chọn game ngẫu nhiên, thêm hai cách xếp.
- **Thành tựu:** tab Đã đạt, Chưa đạt, Đang làm, Ẩn, Dấu ấn. Biểu đồ theo tuần, mục mới đạt và hiếm nhất.
- **Dấu ấn:** 9 thử thách, mỗi cái 7 bậc từ Đồng tới Huyền thoại, tính từ thành tựu có bằng chứng. Không cộng vào tổng thành tựu.
- **Khôi phục thành tựu cũ:** Quét toàn bộ đọc cả những bản save cũ còn trên Drive. Chỉ báo một lần cho mỗi game.
- **Save:** ghim bản save kèm ghi chú, so sánh hai bản, chỉnh số bản giữ lại (2–20). Đổi bản thì save hiện tại được cất trước.
- **Tải game:** đưa lên trước trong hàng đợi, giới hạn tốc độ, danh sách Muốn chơi, nhớ từ đã tìm, tìm bằng số AppID.
- **File:** tìm trong thư mục, thư mục hay dùng. File trùng tên: giữ cả hai, thay (bản cũ vào thùng rác) hoặc bỏ qua.
- **Thống kê:** theo tháng, lịch nửa năm, chuỗi ngày, theo máy, dung lượng từng game.
- **Kiểm tra toàn diện:** nhận diện bản game và engine, có nút sửa ngay ở mục bị lỗi.
- **Tiện ích:** ghi chú cho game, lưu và lấy lại cài đặt bằng file.

## Bên trong
- Lấy phần ghi file tốn ít RAM hơn của bộ tải Hydra mới nhất.
- Không còn file nào phụ thuộc vòng tròn vào nhau.
