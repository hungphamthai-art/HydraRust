# Game Hub: bàn giao mã nguồn

Cho người (hoặc AI) làm tiếp. Cập nhật 01/01/2027, bản 1.8. Thay đổi từng bản: `CHANGELOG.md`. Quyết định: `QUYET-DINH.md`. Hạn chế cũ: `HAN-CHE.md`.

## 1. App là gì

Ứng dụng cá nhân sửa từ Hydra Launcher v5.0.4, gồm hai phần dùng chung lõi Rust:

- **App Windows** (`crates/hydra-gpui`, giao diện GPUI).
- **Plugin Decky** cho Bazzite Gaming Mode (`decky/`, Python và React).

Việc chính: đồng bộ save qua Google Drive riêng của người dùng, giờ chơi, thành tựu, tải và cài game, đồ họa (OptiScaler, XeFG), chơi từ xa qua Moonlight và Sunshine, quản lý file.

Máy đích: GPD WIN 5 (Ryzen AI Max+ 395, Radeon 8060S, Bazzite) và PC Windows 11 có card NVIDIA. Người dùng không lập trình, nói tiếng Việt: trả lời ngắn, dễ hiểu, nói thật cái gì chưa thử.

## 2. Luật của dự án

- Không tự ghi đè save chưa xác minh. Không tự xóa save khi gỡ game. Không tắt game để ép đồng bộ.
- Không can thiệp Steam Cloud. Không sửa save hoặc file thật để tạo cúp. Cúp phải có bằng chứng.
- Không đưa save, token, tên người dùng hay đường dẫn riêng lên repo. Repo công khai. Không đọc `client_secret`, `rclone.conf`.
- Không chạy cả app bằng root. Hỏi trước khi cài phần mềm hoặc xóa file. Việt hóa không bao giờ tự cài.
- Không sửa DRM, không bẻ khóa, không thay bộ giả lập đi kèm game.
- Không làm nút giả. Không ghi hoàn thành khi chưa thử.
- Remote PC: không mở cổng ra Internet, không tắt firewall, không có cổng chạy lệnh tùy ý, không tự tắt máy, không tự đóng game.
- Giấy phép Apache-2.0 kèm Commons Clause: không bán. Không chép mã GPL. OptiScaler, MFG Unlocker, OptiPatcher không đi kèm plugin: tải từ trang của tác giả, so mã băm.
- Thông báo nổi chỉ cho: mở game, save, xung đột, cúp, tải xong.

## 3. Cập nhật đến máy người dùng như thế nào

Đẩy lên `gamehub/main` là **phát hành thật**. `.github/workflows/hub-packages.yml` build Windows, Linux và Decky rồi tạo Release `v1.8.<số lần chạy>`. App Windows và plugin đều xem Release mới nhất của repo này:

- Decky: đọc `latest-decky.json`, so số phiên bản, kiểm mã băm, rồi Decky Loader hỏi và cài.
- Windows: đọc `latest.yml`.

Số mới phải lớn hơn số người dùng đang có. Muốn thử trước thì đẩy `gamehub/check`: `hub-ci.yml` chạy định dạng, clippy và bài thử trên Windows và Ubuntu.

Quay lại bản cũ: plugin giữ hai bản gần nhất (Cài đặt, Bản trước). Windows: tải zip của Release trước.

## 4. Bản đồ mã nguồn

### `crates/hub-discovery`: tìm game và save
| File | Việc |
|---|---|
| `machine.rs` | Thư viện Steam, launcher khác, prefix Proton/Wine |
| `manifest.rs`, `scan.rs`, `expand.rs` | Đối chiếu dữ liệu Ludusavi, chấm điểm tin cậy |
| `learn.rs`, `learned.rs` | Tìm save của game không có trong dữ liệu |
| `mapping.rs` | Save máy này nằm ở đâu trên máy kia |
| `process.rs` | Chương trình đang chạy nào là game |
| `shortcuts.rs` | Đọc `shortcuts.vdf` của Steam |

### `crates/hub-sync`: đồng bộ, giờ chơi, thành tựu
| File | Việc |
|---|---|
| `engine.rs` | So save máy và Drive, quyết định gửi, lấy hoặc báo xung đột |
| `session.rs`, `store.rs`, `model.rs` | Ghép một lần đồng bộ, rclone, kiểu dữ liệu |
| `place.rs`, `guard.rs`, `trace.rs` | Ghi file an toàn, chống mất khi tắt máy, lịch sử và hoàn tác |
| `companion.rs`, `finder.rs` | Theo dõi lúc đang chơi |
| `near.rs` | Gửi save thẳng qua mạng nhà |
| `import.rs` | Nhập backup Ludusavi |
| `play.rs` | Giờ chơi và timeline chung các máy |
| `trophies.rs` | Hồ sơ thành tựu, gộp mọi nguồn. File lớn nhất |
| `accounts.rs` | Tài khoản Steam nào là của người dùng |
| `outside.rs` | Thành tựu từ Steam và giả lập PS3/PS4/Xbox 360 |
| `elsewhere.rs` | Tìm chỗ bộ giả lập Steam ghi thành tựu |
| `facts.rs` | Đọc save thành cặp tên và giá trị (JSON, XML, INI, SQLite, Unreal) |
| `packs.rs` | Bộ luật: giá trị nào trong save chứng minh thành tựu nào |
| `told.rs` | Thành tựu game tự ghi trong save |
| `elden_ring.rs`, `packs/elden-ring.json` | Đọc boss từ `ER0000.sl2` |
| `epic.rs` | Alan Wake 2 và game không có trên Steam |
| `check.rs`, `why.rs` | Kiểm tra trước; giải thích từng bước vì sao cúp hiện hoặc không |
| `pins.rs`, `retro.rs`, `repair.rs`, `shift.rs` | Ghim bản save, cúp từ save cũ, sửa ID, chuyển chỗ lưu |
| `milestones.rs` | "Dấu ấn" riêng của Game Hub |
| `support.rs` | Game nào ghi được thành tựu |
| `report.rs` | Quét toàn bộ và file báo cáo |
| `patches.rs` | Việt hoá từ PC sang Bazzite |
| `clean.rs` | Dọn prefix và shader cũ |
| `bin/gamehub-sync.rs` | Dòng lệnh; danh sách lệnh ở đầu file |

### `crates/hub-store`: tải game và quản lý file
`service.rs` (mọi lệnh), `files.rs` (chép, chuyển, thùng rác), `programs.rs` (**đoán file .exe nào là game**), `sweep.rs` (dọn máy), `speed.rs`, `shared.rs` (đồng bộ nguồn tải và thư viện).

Lệnh chính: `search`, `known`, `home` (hot, weekly, achievements), `options`, `start`, `downloads`, `pause/resume/cancel/unpack`, `library`, `choose`, `installed`, `programs`, `shortcuts`, `list`, `places`, `move/copy/unpack-file/pack`, `trash/bin/restore/empty`, `sweep*`, `add-source/remove-source`, `real-debrid`.

### `crates/hub-remote`: cửa của PC cho GPD
| File | Việc |
|---|---|
| `lib.rs` | `start`, `App`: ghép, quyền, thư mục, tạm ngừng |
| `far.rs` | TLS 1.3 hai chiều, cổng 48123. Chỉ mở khi đã ghép hoặc trang đang mở. Chỉ nhận địa chỉ riêng và Tailscale |
| `pair.rs` | 6 số, cam kết trước rồi mới lộ số, 2 phút, giới hạn số lần sai |
| `api.rs` | Danh sách lệnh cố định. Không có lệnh chạy đường dẫn tùy ý |
| `os/windows.rs` | Màn hình, cửa sổ, âm lượng, gõ, nguồn |
| `examples/remote.rs` | Cửa không có giao diện, dùng cho `decky/tests/pc180.py` |

### `decky/`
| File | Việc |
|---|---|
| `main.py` | Cầu nối: gọi hai chương trình trên, tải ảnh, cập nhật, danh sách Epic |
| `package.py` | Đóng gói zip. File Python mới phải thêm tên vào đây |
| `py_modules/gamehub_graphics.py` | OptiScaler, MFG Unlocker, OptiPatcher, MAKO: tải đúng mã băm, xem trước, cài, hoàn tác. `TUNES` là bảng các mục Nâng cao |
| `py_modules/gamehub_remote.py`, `gamehub_pc.py` | Moonlight; và nói chuyện với `hub-remote` trên PC |
| `py_modules/gamehub_session.py`, `gamehub_record.py`, `gamehub_facts.py`, `gamehub_rest.py` | Lượt tải, ghi lỗi, tự kiểm tra, tắt đèn màn hình |
| `src/graphics.tsx`, `tunes.tsx` | Trang Đồ họa và tab Nâng cao. Tên mục ở `tunes.tsx` phải trùng `TUNES` |
| `src/track.tsx`, `verdict.ts` | Kiểm tra cúp; kết luận bản game có ghi cúp không |
| `src/remotepage.tsx`, `remote.ts`, `pcparts.tsx`, `pc.ts` | Trang Remote PC |
| `src/health*.ts*` | Kiểm tra app |
| `live/play` | Script Steam chạy kèm game để nghe thành tựu |
| `src/index.tsx` | Khung plugin, chuyển trang, thông báo |
| `src/pages.tsx` | Trang chính (`Home`, `Shelf`, `Front`), thư viện, trang game, cài đặt |
| `src/achieve.tsx`, `cups.tsx`, `check.tsx` | Trang thành tựu, cúp, nút kiểm tra |
| `src/store.tsx`, `install.tsx` | Tải game, cài, thêm vào Steam |
| `src/game.tsx` | Chọn .exe (`Programs`, `Name`, `Sheet`, `toSteam`, `chooseProgram`, `addProgram`) |
| `src/browse.tsx` | Cửa sổ chọn thư mục hoặc file bằng tay cầm |
| `src/theme.tsx`, `scenes.tsx`, `kit.tsx` | Màu, bố cục, nền, thành phần dùng chung |
| `src/live.ts` | Sửa tuỳ chọn khởi chạy trong Steam cho RDR2/GTA |
| `src/data.ts` | Trạng thái chung, gộp game thành một danh sách |
| `src/folders.tsx`, `clean.tsx`, `viet.tsx`, `places.tsx`, `play.tsx`, `popup.tsx`, `scan.tsx` | Quản lý file, dọn dẹp, Việt hoá, chỗ save, giờ chơi, popup, quét |

### Windows
`crates/hydra-gpui/src/services/hub_sync.rs`, `services/remote.rs`, `pages/remote.rs`, `pages/trophies.rs`, `pages/saves.rs` và các trang trong `hydra-gpui`. Chữ giao diện ở `assets/locales/{vi,en}/translation.json`. Sau khi sửa file chữ phải `touch crates/hydra-i18n/src/lib.rs`.

## 5. Dựng và thử

Ubuntu 24.04, Rust ổn định, Node 22, Python 3. Gói cần cài: `.github/actions/linux-deps`, `.github/actions/windows-deps`.

```bash
cp .env.gamehub .env            # địa chỉ dịch vụ, không có khóa bí mật
cargo fmt -p hub-discovery -p hub-sync --check
cargo clippy --no-deps -p hub-discovery -p hub-sync --all-targets -- -D warnings
cargo test -p hub-discovery -p hub-sync -p hub-remote
cargo check -p hydra-gpui       # app còn biên dịch được
cd decky && npm ci && npm run typecheck && npm run build
```

Đóng gói Decky: làm theo job `decky` trong `hub-packages.yml`. Đóng gói Windows: `tools/package/package-windows.ps1`.

Bài thử của plugin: `decky/tests/README.md`. Giao diện trong Chrome: `decky/tests/preview/` (`run180.py` là bài mới nhất; đường dẫn ở đầu các file là của máy dựng cũ, phải sửa). `ui.jsx`, `api.js` đóng vai Decky và Steam.

Sau khi sửa file chữ của app Windows, chạy `touch crates/hydra-i18n/src/lib.rs`.

## 6. Ba phần mới ở 1.8, đọc trước khi sửa

**DLSS → XeFG.** `source_keys` chọn `FGInput`. Nguồn `dlss` ghi `dlssg`, `fsr` ghi `fsrfg`, `upscaler` tạo khung từ bộ nâng ảnh. Giả card NVIDIA (`Dxgi=true`) làm hình xanh trong Black Myth: Wukong, nên khi OptiPatcher biết EXE của game thì để `false` và thêm file `OptiPatcher.asi`. `always_dlss` chuyển mỗi game cài từ bản trước đúng một lần; người dùng đổi lại FSR thì không đụng nữa. OptiPatcher là bản cập nhật liên tục: khi tác giả đổi file, mã băm không khớp, phải cập nhật `CATALOGUE`. Không tải được nó thì phần còn lại vẫn cài.

**Kết luận cúp.** `verdict.ts` chỉ có hai câu chắc chắn: có cúp thật đã nhận; hoặc người dùng đạt cúp trong game, chờ một phút, không file nào đổi. Mọi dấu hiệu khác chỉ là khả năng. Đổi EXE thì tính lại từ đầu.

**PC và GPD.** Hai bên ghim chứng chỉ của nhau. `gamehub-sync device-key` tạo khóa cho GPD. Màn hình PC đổi độ phân giải thì có tiến trình canh (`--guard`) trả lại nếu app bị tắt ngang.

## 7. Đã thử tới đâu

| Phần | Tình trạng |
|---|---|
| Lõi đồng bộ, cúp, tải | Bài thử tự động đạt |
| Ghi cấu hình DLSS → XeFG, OptiPatcher, 29 mục chỉnh, hoàn tác | Đạt với gói OptiScaler thật và game giả |
| DLSS → XeFG chạy thật | Có bằng chứng từ log của 007 First Light. Wukong chưa có log |
| Ghép PC, file, chụp, gõ, cửa sổ | Đạt với bản Windows chạy trong Wine. Chưa thử trên PC thật |
| Remote PC qua Moonlight thật | Chưa có kết quả từ máy thật |
| Kết luận cúp | Bài thử logic đạt. Chưa có kết quả từ game thật |

## 8. Việc còn lại

1. Nhận file ghi lỗi của người dùng cho Wukong, Remote PC, kết luận cúp; sửa theo đó.
2. Remote PC: xem hàng đợi tải của PC, chép clipboard, bật máy từ ngoài nhà, ngủ sau khi chơi.
3. AC Shadows: chưa đọc được cúp. Alan Wake 2: chưa đối chiếu tên cúp với save thật. RDR2, GTA: bộ nghe mới thử trong Wine.
4. Bộ tải: chưa kiểm checksum, chưa báo game có bản mới.
5. `gamehub-store` cần GLIBC 2.39.
