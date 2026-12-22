# VT Audio Check 0.7.0

Ứng dụng Windows viết bằng Rust để xem phổ nhạc, đọc thông tin và tự kiểm tra sâu. Mọi xử lý chạy trên máy, không cần tài khoản hoặc tải nhạc lên mạng. Ngoại lệ duy nhất là mục báo bản mới (mặc định bật, tắt được trong Cấu hình → Giao diện): lúc khởi động app hỏi file.vppdangngoan.shop phiên bản mới nhất và không gửi dữ liệu nào về file của bạn.

## Chạy

- Mở `VT Audio Check.exe` ở thư mục gốc hoặc trong `dist/portable`. Mỗi lần khởi động, cửa sổ mặc định maximized (phóng to vùng làm việc); vẫn có thể khôi phục kích thước cửa sổ.
- Gói portable: `dist/VT-Audio-Check-0.7.0-Windows-x64.zip`.
- Installer theo người dùng, không yêu cầu admin: `dist/VT-Audio-Check-0.7.0-Setup.exe`.
- Mã nguồn đóng gói: `dist/VT-Audio-Check-0.7.0-Source.zip`.

Nếu executable cũ đang mở và không thể thay thế, bản mới được đặt tên `VT Audio Check 0.7.0.exe`. Giữ thư mục `tools` cạnh executable khi di chuyển.

Luồng mặc định: **Mở file → metadata và phổ vẽ dần → phổ tổng quan hoàn tất → tự kiểm tra sâu**. Dừng kiểm tra sâu vẫn giữ phổ. Không tự thay liên kết định dạng nhạc của Windows.

## Các chức năng

| Nhóm | Đã có |
|---|---|
| Nhập file | Ctrl+O, kéo thả, nhiều file, thư mục và thư mục con; hàng đợi 1.000 file |
| Danh sách file | Lọc theo kết luận (Lossless giả, Hi-Res giả, Nghi ngờ…); gỡ từng file (nút ✕, phím Delete) hoặc xóa cả danh sách, không xóa file trên ổ đĩa; chuột phải: mở thư mục chứa, chép đường dẫn, phân tích lại; ↑/↓ chuyển file |
| Thông tin | Codec/container, thời lượng, dung lượng, sample rate, bit depth khi xác định được, số kênh và danh sách stream |
| Phổ | FFT 2048/4096/8192, periodic Hann/overlap 75%, linear/log, dải màu tùy chỉnh, từng kênh |
| Zoom | Kéo vùng hoặc nhập mốc thời gian; giải mã lại vùng chọn và tạo phổ mới, không chỉ phóng ảnh tổng quan |
| Đồ thị | Phổ trung bình của vùng đang xem; đã bỏ tab Dạng sóng |
| Kiểm tra sâu | Peak, RMS, DC offset, số mẫu gần đỉnh, LUFS, LRA, true peak, khoảng lặng, lệch L/R, tương quan/kênh trùng, lỗi decoder |
| Ngưỡng | Tùy chỉnh khoảng lặng, thời lượng, lệch L/R, chạm đỉnh và DC; hồ sơ mặc định/khoảng lặng ngắn |
| Nghe thử | Nghe vùng chọn hoặc đoạn quanh cảnh báo, chỉnh âm lượng và dừng; dùng thiết bị Windows mặc định |
| Đối chiếu | Hai file cạnh nhau, tạo lại phổ với chung thang màu/tần số; không tự coi hai file cùng master |
| Lịch sử/cache | Lưu kết quả qua phiên, xem kết quả lịch sử khi nguồn không còn, cache có ngân sách và nút dọn |
| Cấu hình | Lưu qua phiên, mở lại file gần đây tùy chọn, phóng giao diện, nhãn chính VI/EN |
| Xuất | PNG rộng 1920/3840 pixel từ dữ liệu phân tích mới; toàn bài/vùng đang xem/kênh đã chọn; CSV/JSON/HTML offline |
| Phát và con trỏ | Click trên phổ để nghe từ vị trí đó; con trỏ (playhead) chạy theo âm thanh thật; Space phát/dừng, ←/→ tua 5 giây (Shift 1 giây, Ctrl 30 giây), PageUp/PageDown nhảy giữa các điểm cảnh báo, Home về đầu vùng |
| Điểm cảnh báo theo thời gian | Clipping (≥ 3 mẫu liên tiếp sát đỉnh), inter-sample clipping và vùng true peak vượt ngưỡng (từ log EBU R128), khoảng lặng, lệch kênh, mẫu bị giữ nguyên ("stuck samples"), tụt dải tần; vẽ thành dải màu dưới phổ, có tooltip và nút ‹ › |
| Loudness theo thời gian | Đường LUFS-S (3 s) và LUFS-M (400 ms) dưới phổ, thẳng hàng với trục thời gian; PLR, PSR, LUFS-S/M cao nhất |
| Hồ sơ chuẩn | Streaming −14, Apple Music −16, EBU R128 −23, ATSC A/85 −24, Podcast −16, Master CD; Đạt/Không đạt theo từng giới hạn, ghi vào HTML/CSV/JSON/PDF |
| Bảng tổng hợp | Lưới sắp xếp/lọc theo LUFS, LRA, true peak, PLR, codec, sample rate, số cảnh báo, hồ sơ; cột Nguồn (lossless thật/giả); xuất CSV các dòng đang lọc, CSV có cột `source_verdict` |
| Hồ sơ tự tạo | Tối đa 16 hồ sơ riêng (khoảng LUFS, trần true peak, cấm clipping), dùng được trong giao diện, báo cáo và CLI |
| Điểm DR | Dải động kiểu DR14 theo khối 3 giây; hiện ở rack đo, bảng, CSV và HTML; có thể lệch ±1 so với công cụ khác |
| Album | Gom theo thư mục và tag album: loudness ước tính, chênh lệch giữa các bài, DR trung bình, lệch sample rate/bit depth, thiếu số bài; xuất CSV |
| CUE | Album gộp một file kèm `.cue`: đo từng bài trong tab công cụ, hoặc `vt-audio-check-cli cue album.cue --out thư_mục` |
| Bài trùng | Tìm bản có thể trùng theo tag hoặc tên file và thời lượng, gợi ý bản nên giữ; không xóa file |
| Báo cáo tiếng Anh | HTML, PNG, PDF theo ngôn ngữ giao diện; CLI thêm `--lang en`. CSV và JSON giữ nguyên |
| Thiết bị phát | Chọn loa/USB DAC trong Cấu hình → Giao diện & nghe thử; thiết bị bị rút thì phát bằng mặc định |
| Chép ảnh phổ | Menu Xuất kết quả → Chép ảnh phổ, dán thẳng vào chat hoặc trình vẽ |
| Bố cục phổ | Cấu hình → Giao diện: A. Co giãn (mặc định, phổ cao theo cửa sổ), B. Cột đo bên phải, C. Toàn phổ; F11 bật/tắt nhanh toàn phổ |
| Hiệu ứng giao diện | Vạch phát chạy mượt và phổ đang phóng to tự sang trang theo nhạc, vạch quét khi dựng phổ, chuyển mờ sang phổ chi tiết, nháy sáng điểm cảnh báo vừa nhảy tới. Tắt bằng Cấu hình → Giao diện → Giảm chuyển động |
| Báo bản mới | Mặc định bật; so với phiên bản đăng trên [Kho Phần Mềm](https://file.vppdangngoan.shop/ung-dung?id=19). Chỉ hiện liên kết, không tự tải hay cài |
| A/B có đồng bộ | Căn thời gian bằng tương quan chéo (90 giây đầu), phổ hiệu A − B, nghe A/B tức thì tại cùng vị trí (phím B), khớp loudness bằng cách giảm bản to hơn |
| Toàn vẹn | FLAC: MD5 nhúng so với âm thanh giải mã + CRC từng frame; WavPack/APE/TAK/TTA/ALAC: giải mã toàn bộ có kiểm CRC. AccurateRip/CUETools cần cơ sở dữ liệu trực tuyến nên không có trong công cụ ngoại tuyến này |
| Phân tích trực tiếp | Phổ tức thời và phổ cuộn khi đang nghe, lấy từ chính mẫu âm thanh đang phát |
| Tag và ảnh bìa | Tên bài/nghệ sĩ/album, ảnh bìa (FLAC, MP3, M4A), ReplayGain; cảnh báo khi ReplayGain lệch hơn 1,5 dB so với LUFS đo được |
| Phát hiện bổ sung | Dải tần tối đa theo thời gian, tương quan L/R theo 4 dải (stereo giả theo dải), encoder delay MP3/AAC so với im lặng đầu file |
| Giao diện phổ | Bảng màu Inferno/Viridis/Cividis (cho người mù màu)/thang xám; trục Hz tuyến tính, Hz log, Mel, Bark |
| Theo dõi thư mục | Bật trong Cấu hình → Theo dõi thư mục; chỉ phân tích file mới/đổi và đã ổn định kích thước; thông báo Windows khi batch xong |
| Lịch sử | Tìm/lọc theo tên, codec, nghệ sĩ, mã cảnh báo; xuất danh sách ra CSV |
| Windows Explorer | Cấu hình → Tích hợp: thêm/gỡ mục chuột phải "Kiểm tra bằng VT Audio Check" (chỉ người dùng hiện tại); chọn nhiều file chỉ mở một cửa sổ; kéo thả vào icon vẫn hoạt động |
| Báo cáo | HTML một file có nhúng ảnh phổ (base64) và đường loudness; PDF (mỗi trang là ảnh, không chọn được chữ); CSV mở rộng (LRA, peak/RMS từng kênh, PLR/PSR, hồ sơ…) |
| CLI | Phân tích hàng loạt, render vùng, chọn stream, theo dõi thư mục và Ctrl+C để dừng an toàn |

## Cách dùng phổ chi tiết

1. Chọn tab **Phổ nhạc** rồi kéo một khoảng trên đồ thị hoặc nhập mốc bắt đầu/kết thúc bằng giây.
2. Ảnh tổng quan hiện tạm trong khi vùng chọn được giải mã lại ở nền; khi xong, ảnh chi tiết thay thế.
3. Chọn **Toàn bài** để trở về tổng quan. Đổi thang log hoặc dải màu sẽ tạo lại ảnh phù hợp.
4. Trong **Xuất kết quả**, chọn chiều rộng 1920/3840, bật **Chỉ vùng thời gian đang xem** nếu cần và chọn PNG.

Phổ dùng biên độ đỉnh một phía có bù Hann; gộp cực đại theo ô ảnh. Phổ trung bình là RMS biên độ theo frame STFT, không phải PSD trên mỗi Hz. Mỗi kênh được xử lý riêng, không cộng L+R gây triệt tiêu.

## Stream, đa kênh, nghe và so sánh

- Tab **Công cụ / So sánh** có bộ chọn audio stream và nút áp dụng/kiểm tra lại.
- Hỗ trợ tới 8 kênh và giữ riêng từng kênh. Nếu không xác định được vị trí loa của file đa kênh, LUFS/LRA không được công bố như số đo đáng tin cậy.
- Chọn vùng trên phổ trước khi nghe. Âm lượng nghe thử không làm thay đổi số đo hoặc file nguồn.
- Thêm hai file vào phiên, chọn file A rồi chọn file B trong tab công cụ. Nút tạo phổ so sánh sẽ dùng chung cấu hình và giới hạn tần số tới Nyquist thấp hơn của hai file, không resample nguồn phân tích.
- Thời gian hai đồ thị so sánh được chuẩn hóa theo độ dài từng bài; đây chưa phải công cụ căn chỉnh sample/null-test.

## Nhận xét thử nghiệm

Tab đánh giá có mục **Dấu hiệu nguồn — Lossless / Hi-Res** riêng với đánh giá kỹ thuật. Bấm **Dò dấu hiệu nguồn (toàn bài)** để bật nhận xét thử nghiệm và kiểm tra lại. Ba phép dò hiển thị độc lập: dấu hiệu lossy chuyển sang lossless qua giới hạn phổ, upsample và lưới 16 bit trong file khai báo bit depth cao hơn. Trạng thái gồm **Có dấu hiệu / Chưa phát hiện dấu hiệu / Chưa đủ dữ liệu / Không áp dụng**. “Chưa phát hiện” không có nghĩa là nguồn thật; “Không áp dụng” chỉ nói file ngoài phạm vi phép dò. File ngắn, im lặng, kết quả cũ hoặc giải mã thiếu/lỗi không được suy thành nguồn thật.

Huy hiệu **Hi-Res (thông số)** chỉ xác nhận đạt quy ước thông số ứng dụng, không xác thực master. JSON (schema 3), CSV và HTML xuất cùng kết luận nguồn; JSON/lịch sử mới lưu số đo quan sát để phân biệt đã dò với chưa dò. Cache cũ được tách bằng revision thuật toán mới.

Mặc định tắt. Bật trong **Cấu hình → Ngưỡng cảnh báo** để ghi thêm:

- Xung cô lập tương thích click/pop; đoạn zero ngắn có biên nhảy tương thích dropout.
- Tập trung năng lượng phổ ở dải thấp, tương thích nhiều nguyên nhân gồm lọc phổ hoặc nguồn lossy.
- Dải tần hữu dụng thấp trong file sample rate cao, có thể tương thích upsample.
- Mẫu nằm trên lưới lượng tử 16 bit dù metadata khai báo cao hơn.

Đây là **các quan sát có thể sai về nguyên nhân**, không phải chứng nhận nguồn nhạc. Bộ test cố ý bao gồm tone lossless hợp lệ vẫn bị nhận xét giới hạn dải tần để thể hiện khả năng false positive. Chưa có bộ dữ liệu đủ đại diện để công bố độ chính xác hay phần trăm tin cậy về lịch sử lossy/upsample. Chạm đỉnh không tự chứng minh clipping; khoảng lặng hoặc lệch kênh có thể là chủ ý nghệ thuật. LRA không phải điểm DR truyền thống.

## Lưu dữ liệu và bảo toàn nguồn

- Bản cài thường: dữ liệu trong `%LOCALAPPDATA%/VT Audio Check`.
- Portable có file `portable-mode`: dữ liệu ở thư mục `data` cạnh exe. Installer bỏ marker để dùng thư mục người dùng.
- `VT_AUDIO_DATA_DIR` cho phép chọn thư mục dữ liệu riêng để thử nghiệm.
- Cache xét đường dẫn, kích thước/mtime, stream, thuật toán, cấu hình và định danh build backend; tùy chọn hash toàn nội dung phát hiện cả trường hợp cùng kích thước/mtime.
- Lưu tối đa 4 phổ trong RAM; phổ cũ có thể được nạp lại từ cache. Cache đĩa mặc định 512 MB và lịch sử tối đa 200 kết quả.
- Thay đổi thuật toán làm đổi cache key; cache từ thuật toán vẽ cũ không được dùng lại.
- Ứng dụng không sửa nguồn. Tên xuất trùng được thêm số; hàm ghi luôn tạo file mới.
- JSON/CSV/HTML chia sẻ dùng tên file thay đường dẫn nguồn, trong khi lịch sử nội bộ giữ đường dẫn để mở lại. Xem log trước khi chia sẻ vì diagnostic có thể có thông tin do decoder cung cấp.
- Gỡ cài đặt giữ dữ liệu người dùng và không xóa file nhạc.

## Backend và bản phát hành

FFmpeg/ffprobe được tìm theo `VT_AUDIO_BACKEND_DIR`, thư mục tools cạnh exe, cạnh exe rồi PATH (bản debug/test tìm thêm tools ở thư mục làm việc; bản release thì không, để không nạp nhầm một ffmpeg.exe lạ). Khi có `checksums.json`, backend đóng gói được đối chiếu SHA-256 trước khi dùng (kết quả được nhớ trong `backend-verified.json` ở thư mục dữ liệu, chỉ hash lại khi binary đổi); phiên bản được ghi trong báo cáo. Backend lấy từ `VT_AUDIO_BACKEND_DIR` hoặc PATH không được kiểm checksum: app hiện cảnh báo trên thanh trạng thái, CLI in `warning:` và lệnh `backend` ghi `source: external`.

Backend đóng gói là bản FFmpeg 9.0.1 tối giản chỉ phục vụ audio (khoảng 4 MB mỗi file thay vì 222 MB), build từ mã nguồn bằng `scripts/build-ffmpeg-audio.sh` trong MSYS2. Test cần thêm encoder để tạo file mẫu nên dùng bản `tools\test-backend` (cùng script, tùy chọn `--with-test-encoders`); `build.ps1` tự trỏ `cargo test` vào đó. Chạy test thủ công: đặt `VT_AUDIO_BACKEND_DIR` tới `tools\test-backend`.

Bản đóng gói dùng Rust/MSVC x64 với CRT tĩnh để giảm phụ thuộc runtime ngoài. Installer và portable chưa ký số. Đã kiểm tra trên máy phát triển hiện tại; chưa có kết quả trên máy Windows sạch/VM và chưa hoàn tất kiểm tra mọi mức DPI/driver. Điều khiển giao diện tự động đã dừng theo thao tác Escape của người dùng; không coi các thao tác GUI chưa kiểm tra là đã đạt.

Mã ứng dụng dùng MIT. FFmpeg đóng gói theo giấy phép LGPL 2.1 trở lên (cấu hình không có thành phần GPL hay thư viện ngoài); nguồn tương ứng là tag FFmpeg `n9.0.1` cùng script build, và khi phân phối cần cung cấp nguồn đó theo LGPL. Gói có danh sách dependency, các notice tìm được và LICENSE của backend. Gói hiện tại vẫn dành cho dùng thử nội bộ, chưa được rà soát pháp lý để phân phối công khai. Xem `THIRD_PARTY_NOTICES.md`.

## CLI

```powershell
./vt-audio-check-cli.exe analyze "D:/Music" --out "D:/Reports"
./vt-audio-check-cli.exe analyze "song.flac" --stream 1 --experimental --force --out "reports"
./vt-audio-check-cli.exe render "song.flac" --start 30 --end 45 --width 3840 --log --out "region.png"
./vt-audio-check-cli.exe watch "D:/Incoming" --seconds 60 --out "reports"
./vt-audio-check-cli.exe backend
./vt-audio-check-cli.exe profiles
./vt-audio-check-cli.exe integrity "D:/Rips" --jsonl
# CI: một dòng JSON cho mỗi file trên stdout, không ghi file, exit 2 nếu có cảnh báo hoặc không đạt hồ sơ
./vt-audio-check-cli.exe analyze "D:/Masters" --jsonl --no-reports --profile ebu_r128 --fail-on profile
./vt-audio-check-cli.exe analyze "song.flac" --integrity --pdf --out "reports"
./vt-audio-check-cli.exe render "song.flac" --axis mel --colormap viridis --out "mel.png"
```

JSON Lines (`--jsonl`) mỗi dòng gồm `file`, `status` (`clean`/`attention`/`decode_problem`/`incomplete`), loudness/LRA/true peak/PLR/PSR, `finding_counts`, `findings` (mã, thời gian), `profile` (kết quả từng giới hạn) và `integrity`. Log tiến trình vẫn ra stderr. Exit code: 0 thành công, 1 có file không xử lý được, 2 vi phạm `--fail-on findings|profile` hoặc toàn vẹn thất bại. Với `--fail-on profile`, file chưa đo được (ví dụ chạy cùng `--no-deep`) cũng tính là không đạt.

Watch bỏ qua file không đổi, xử lý lại file mới/đã đổi và kết thúc sau lần xử lý đang chạy khi hết thời gian theo dõi. Ctrl+C yêu cầu dừng decoder/hàng đợi. Exit code 1 báo có file chưa hoàn tất; file lỗi không chặn các file còn lại.

## Build, kiểm thử và đóng gói

Rust 1.98.1, MSVC C++ Build Tools và backend hoạt động. `toolchain-version.txt` và `build.ps1` kiểm tra phiên bản compiler; `Cargo.lock` khóa dependency. Dùng toolchain stable hiện có nếu bản 1.98.1 được cài riêng trên máy bị hỏng; không có bước tự thay đổi toolchain toàn hệ thống.

```powershell
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
$env:VT_AUDIO_DATA_DIR = "$PWD/target/test-profile"
cargo test --all-targets --locked
./build.ps1
./package.ps1 -SkipBuild
```

Build script tạo binary CRT tĩnh tại `target/x86_64-pc-windows-msvc/release`. Package script cần 7-Zip và NSIS portable; không cần cài NSIS lên hệ thống. Thư mục công cụ build được bỏ qua trong Git. Có thể chỉ định `-NsisCompiler` cho đường dẫn compiler khác.

## Kết quả và giới hạn kiểm chứng

Đã có 38 test tự động, gồm kiểm tra loudness/true peak bằng triển khai Rust độc lập, test LRA theo tín hiệu công bố của EBU, 8 kênh, chọn stream, zoom/render 4K, cache/hash, cảnh báo và bảo toàn nguồn. Xem `VERIFICATION.md` và `test-output/bench-results` để biết bằng chứng, phiên bản binary và cách đo hiệu năng.

Giới hạn còn cần kiểm chứng bên ngoài: tập nhạc thực tế đa dạng, DSD/APE theo mẫu đối chứng cụ thể, độ chính xác các heuristic nguồn, máy sạch/driver/DPI và quy trình phát hành có ký số. Chưa có waveform audio editing, chuyển đổi định dạng, normalize, nhận diện bài hát hay cloud sync; các mục này nằm ngoài phạm vi kế hoạch.

### Giao diện và logo

Logo neon do người dùng cung cấp được nhúng trực tiếp vào ứng dụng, icon Windows và bộ cài. Giao diện dùng nền xanh than, thanh công cụ gọn, thông tin file dạng nhãn và vùng phổ rộng. Xem assets/branding/SELECTED-LOGO.md. Build Windows cần Windows SDK (rc.exe) để biên dịch icon.


## Đánh giá, định dạng và hướng dẫn

Phần mềm VT Audio Check viết bởi **Vong Tình Tán Nhân** (VPP Đặng Ngoan — http://vppdangngoan.shop). © 2026 Vong Tình Tán Nhân. Xem [hướng dẫn và giới thiệu HTML](HUONG_DAN.html) hoặc menu Trợ giúp trong ứng dụng. Mã nguồn ứng dụng theo MIT; các thành phần bên thứ ba giữ giấy phép riêng.

Từ bản 0.2.1, thẻ **Lossless thật hay giả?** đứng đầu tab Rack kiểm tra sâu: một kết luận dễ hiểu (Lossless thật, Hi-Res giả, Nghi ngờ, Lossless giả, File nén lossy, Chưa rõ), nguồn gốc ước đoán khi thấy vết cắt MP3/AAC, thanh tần số so với mốc MP3 128/320 và CD, và checklist dạng câu hỏi có/không. Danh sách file hiện nhãn kết luận tương ứng; báo cáo HTML/JSON có thêm `source_verdict`. Giới hạn: MP3 320 kb/s chuyển sang lossless vẫn có thể được báo là thật.

Kiểm tra sâu có đánh giá kỹ thuật theo mức cần chú ý và giải thích LUFS, LRA, true peak, RMS, DC offset cùng các thuật ngữ khác. Phân loại Lossless/Lossy dựa trên codec; Hi-Res là quy ước thông số của ứng dụng: codec lossless, từ 24 bit và sample rate trên 48 kHz. Không chứng nhận nguồn gốc master; codec không rõ hoặc có nhiều chế độ được ghi chưa phân loại.

Sau khi cài đặt xong, chọn độc lập tạo lối tắt Start Menu, Desktop và mở hướng dẫn HTML. Mặc định: Start Menu bật, Desktop tắt, hướng dẫn bật. Bấm Hoàn tất để áp dụng. Không chọn tạo lối tắt khi nâng cấp không xóa lối tắt đã có. Cài im lặng bỏ qua trang lựa chọn, không tự tạo lối tắt hoặc mở trình duyệt.

## Bộ cài tối ưu

Bộ cài dùng LZMA solid với dictionary 64 MB, giữ nguyên toàn bộ executable, FFmpeg/ffprobe và giấy phép. Trang cuối có bốn lựa chọn: Start Menu, Desktop, mở hướng dẫn và khởi động ngay. Mặc định bật Start Menu, hướng dẫn và khởi động; Desktop tắt. Script NSIS dùng UTF-8 BOM và khai báo charset; lệnh đóng gói ép UTF-8 để bảo toàn tiếng Việt.
