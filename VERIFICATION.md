# Xác minh VT Audio Check 0.2.1

## Build và test

Rust/Cargo 1.99.1, egui/eframe 0.37.0, RustFFT 6.4.1 qua realfft 3.5.1, rodio 0.23.0, FFmpeg/ffprobe n9.0.1 tối giản (audio-only, LGPL-2.1+, build bằng scripts/build-ffmpeg-audio.sh; trước 16/11/2026 là 9.0.1-full_build-www.gyan.dev). Cargo.lock ghi toàn bộ dependency; build.ps1 kiểm tra phiên bản compiler.

Đã chạy:

```text
cargo fmt --check
cargo clippy --all-targets --offline -- -D warnings
cargo test --all-targets --offline
cargo build --release --bins --target x86_64-pc-windows-msvc --offline
```

Build đóng gói thêm target-feature=+crt-static. Bản dev thông thường và bản đóng gói có thể khác hash do cờ liên kết, nên các log benchmark lưu hash riêng để truy lại.

## 25 test tự động

10 unit test:

- Peak/RMS/DC của tone biết trước và các ranh giới khối.
- Khoảng lặng qua ranh giới khối, đúng biên thời gian.
- FFT đúng tần số/mức sau chuẩn hóa Hann.
- Hai kênh đảo dấu không triệt tiêu phổ.
- Parser EBU summary và giá trị không hữu hạn.
- CSV quote/newline và công thức bảng tính.
- Cache key không thể thoát thư mục cache; kiểm tra phạm vi cấu hình/NaN.
- Regression: tone 1 kHz đổi sang 4 kHz không kéo dải tần cũ sang các cột sau.
- Cửa sổ FFT cuối dùng mẫu âm thanh thực khi đủ độ dài, tránh tạo vệt broadband giả do đệm zero tại mép vùng chọn.

10 advanced integration test:

- Zoom giải mã riêng vùng 4 kHz, không lẫn đoạn 1 kHz trước đó; PNG 3840 px, chọn đúng kênh.
- Ngưỡng khoảng lặng tùy chỉnh và tương quan L/R.
- LUFS/true peak/LRA đối chiếu triển khai Rust ebur128 độc lập với FFmpeg.
- Giữ đủ 8 kênh, RMS từng kênh đúng biên độ đã tạo.
- File hai audio stream: chọn stream thứ hai và xác minh tần số của stream đó.
- Click cô lập được phát hiện; tone sạch không có cảnh báo click.
- Trục log đơn điệu và phép ánh xạ ngược đúng.
- Tín hiệu LRA hai mức của EBU: khoảng 10 ±1 LU.
- Cache/lịch sử round-trip và hash nội dung phát hiện thay nguồn dù giữ nguyên kích thước/mtime.
- Tone lossless hợp lệ vẫn có dấu hiệu giới hạn dải tần, chứng minh heuristic không thể được dùng làm chứng nhận nguồn lossy.

5 pipeline integration test:

- Backend thật, metadata/PCM/số đo, PNG mở được, CSV/JSON và nội dung file nguồn không thay đổi.
- Phổ hoàn tất được phát trước kiểm tra sâu; hủy sau phổ vẫn giữ phổ.
- Hủy decoder dưới 3 giây và không giữ handle nguồn.
- Input hỏng không được báo thành công.
- WAV, FLAC, MP3, AAC/M4A, Vorbis, Opus; không gán bit depth giả cho codec lossy.

Không có test nào thất bại trong lần chạy cuối của toàn bộ 25 test trên máy phát triển. Ví dụ playback_smoke cũng đã mở thiết bị phát mặc định và hoàn tất 300 ms ở âm lượng 0.

## Đối chiếu tiêu chuẩn

Test LRA tạo lại tín hiệu stereo 1 kHz ở −20 dBFS trong 20 s rồi −30 dBFS trong 20 s. Đây là test case 1 trong [EBU Tech 3342](https://tech.ebu.ch/files/live/sites/tech/files/shared/tech/tech3342v2_0.pdf); kết quả mục tiêu 10 ±1 LU. Đây không phải tuyên bố đã chạy trọn bộ chứng nhận EBU.

## Hiệu năng quan sát

Máy hiện tại: AMD64 Family 23 Model 96, 12 logical processors. Dữ liệu tổng hợp, file cục bộ; một số lần chạy đồng thời với build/ứng dụng khác. RAM lấy mẫu mỗi khoảng 200 ms, gồm CLI và tiến trình backend trong thư mục dự án khi quan sát được; không phải profiler chứng minh peak tuyệt đối.

| Trường hợp | Metadata | Phổ đầu | Phổ xong | Tổng xử lý | RAM lấy mẫu |
|---|---:|---:|---:|---:|---:|
| Stereo FLAC 5 phút, 44,1 kHz | 100 ms | 229 ms | 2,224 s | 7,683 s | 44,42 MB |
| Stereo FLAC 2 giờ, 44,1 kHz | 69 ms | 204 ms | 50,120 s | 131,107 s | 45,37 MB |
| 1.000 file (999 WAV 0,25 s + 1 FLAC hỏng) | tùy file | tùy file | tùy file | 632,68 s cả export | 165,40 MB |

Hai dòng đầu dùng core 0.2 trước tối ưu ghi cache, SHA `4AAC19BA34F5D46790A524607F598B9F45887166B63CF3C466709E0582FADAD6`. Dòng hàng loạt dùng bản đã tối ưu buffer, SHA `ED6A2E3D50DC86234128F1DB9E437D7713439C4B05879728E487B0EC343685C5`. Chúng là bằng chứng từng lần chạy, không giả định hash trùng executable đóng gói cuối cùng sau sửa renderer/linkage. Test regression độc lập đã xác minh renderer sửa sau đó. Revision đóng gói hiện tại là stft-v4-valid-tail-window, với cửa sổ cuối không tạo mép zero-padding giả khi đã có đủ mẫu.

Bài 1.000 file: exit code 1 là kết quả mong đợi do input lỗi cố ý; có 999 JSON/CSV/HTML/PNG cho file hợp lệ. Lỗi xuất hiện gần giữa log và còn nhiều file được xử lý sau đó. Lần chạy dở trước tối ưu đã dừng ở 39 file, không tính vào nghiệm thu.

Log và JSON đo ở `test-output/bench-results`; script tái lập ở `scripts/benchmark.ps1`. File dài được tạo bằng sine 997 Hz, không phải mẫu đại diện cho mọi nội dung nhạc/codec.

## Giao diện

Đã quan sát cửa sổ native, luồng metadata/phổ/đo sâu, các tab/cấu hình và cuộn cửa sổ cấu hình. Tín hiệu quét tần số giúp phát hiện lỗi kéo màu giữa cột; đã sửa thuật toán và thêm regression test/cache revision mới.

Người dùng dừng Computer Use bằng Escape trước khi hoàn tất vòng kiểm tra GUI sau sửa. Không thực hiện thêm đầu vào GUI sau đó. Chưa xác minh đầy đủ drag zoom trên Windows, mọi hộp thoại xuất, các mức DPI 125–200% hoặc layout trên mọi màn hình. Có ô nhập mốc thời gian để chọn vùng bằng bàn phím; phần giải mã vùng và xuất ảnh được kiểm tra ở integration test.

## Gói và phạm vi chưa nghiệm thu

- ZIP/installer được build, có manifest checksum và inventory dependency. Kiểm tra import DLL và CLI với PATH giới hạn được ghi bổ sung theo kết quả đóng gói.
- Chưa chạy installer trên máy/VM Windows sạch; chưa có kết quả mọi driver đồ họa/audio.
- Chưa ký số, chưa có corresponding-source hoàn chỉnh để phân phối công khai build FFmpeg nhiều thư viện hiện tại.
- Detector thử nghiệm chưa có corpus đại diện/độ chính xác được hiệu chuẩn; không dùng làm nhãn nguồn gốc xác thực.

## Smoke test gói CRT tĩnh

Đã kiểm tra import PE của cả GUI và CLI: chỉ còn các DLL hệ thống Windows; không còn VCRUNTIME140.dll. Kết quả đầy đủ ở `test-output/static-imports.json`.

CLI trong `dist/portable` đã chạy với PATH chỉ chứa System32 và profile dữ liệu mới. Backend được tìm đúng trong `dist/portable/tools`, qua kiểm tra manifest SHA-256; phân tích fixture stereo 12 giây và xuất báo cáo thành công. Lần khởi động lạnh có kiểm tra hash: metadata 1.240 ms, phổ đầu 1.460 ms, phổ hoàn tất 1.601 ms, tổng 1.913 ms. Vì vậy chưa tuyên bố đạt metadata dưới 1 giây ở lần kiểm tra hash lạnh; phổ đầu vẫn trong mục tiêu 2 giây trên fixture này.

SHA của binary đóng gói cuối cùng nằm trong `dist/portable/checksums.json`; file đó được tạo lại sau mỗi build. Các log benchmark giữ SHA của đúng binary dùng trong lần đo đó, không được thay bằng hash mới.

Đây là kiểm tra tách PATH trên máy phát triển, không thay thế việc chạy trên Windows sạch/VM.

## Logo và giao diện mới (2026-10-31)

Đã kiểm tra trực tiếp bản Windows: màn hình mở file, logo trên thanh tiêu đề/thanh công cụ, mở fixtures/test-tone.wav và hiển thị phổ hai kênh. Logo gốc và bản sao trong assets có cùng SHA256 123F5936FB4D5B3566ECA8B328153CC62C2406EEC1E41C2D50ABB544974D9D0A. Cargo fmt, Clippy -D warnings và 25 kiểm thử đều đạt. Các chỉnh sửa cuối về hàng file và nhãn trục được Clippy kiểm tra lại. Ảnh và build.rs được kèm trong gói mã nguồn; Windows SDK cần thiết khi build icon.


## Đánh giá, hướng dẫn và cài đặt (2026-10-31)

27 kiểm thử đạt (12 unit, 10 advanced, 5 pipeline); Clippy -D warnings và định dạng đạt. Kiểm thử mới bao phủ codec lossy/unknown, thông số Hi-Res, file đổi đuôi, WavPack nhiều chế độ, thiếu bit depth, kết quả chưa đủ thời lượng và lỗi giải mã. Đã xem trực tiếp giao diện: còn ba tab, nhãn Lossless, đánh giá toàn bài và danh mục giải thích thuật ngữ. HTML có mục lục hợp lệ và 11 mục thuật ngữ mở rộng, kèm phần định dạng và bản quyền. Trang lựa chọn sau cài đặt được kiểm tra qua biên dịch NSIS; chưa thực hiện cài/gỡ trên Windows sạch cho phiên thay đổi này.


## Sửa mã hóa và tối ưu bộ cài (2026-10-31)

NSIS được lưu UTF-8 BOM, khai báo coding utf-8 và build với /INPUTCHARSET UTF8; thêm lựa chọn khởi động ngay, mặc định bật. Bản xem thử trang hoàn tất đã hiển thị đúng tiếng Việt qua ảnh và accessibility tree trước khi người dùng dừng Computer Use bằng Escape. Sau đó đã thu gọn khoảng cách và bỏ chữ (HTML) theo yêu cầu; không tiếp tục tự động điều khiển cửa sổ. Bộ cài chuyển từ zlib sang LZMA solid, dictionary 64 MB; không loại bỏ thành phần. Dung lượng bộ cài zlib trước thay đổi: 178422709 byte.


## Tách đánh giá nguồn Lossless / Hi-Res (2026-10-31)

33 kiểm thử đạt (16 unit, 11 advanced, 6 pipeline); cargo fmt --check và Clippy all-targets -D warnings đạt. Đã kiểm tra kết quả cũ thiếu observations, thiếu/sai thời lượng, decoder warning, tín hiệu im lặng, mẫu nằm trên/ngoài lưới 16 bit và sự độc lập giữa cảnh báo nguồn với đánh giá kỹ thuật. Integration test mã hóa WAV 16 bit thành FLAC 24 bit bằng backend thật, chạy CLI --experimental và xác minh trạng thái nguồn cùng số đo lưu trong JSON schema 3. Kiểm tra xuất HTML/CSV có mục nguồn riêng. Revision observations-v2 tách cache cũ.

Nhãn và màu Hi-Res dùng chung quy tắc. Nút Dò dấu hiệu nguồn bật nhận xét thử nghiệm và kiểm tra sâu toàn bài. Chưa kiểm tra trực tiếp bố cục/thao tác GUI cho thay đổi này; không tuyên bố độ chính xác phân loại nguồn Thật/Giả. Các phép dò vẫn là heuristic thử nghiệm, chưa hiệu chuẩn trên corpus đại diện.

## Sửa nhãn bị che và âm lượng nghe thử (2026-10-31)

37 kiểm thử đạt (17 core unit, 3 GUI headless, 11 advanced, 6 pipeline); cargo fmt --check và Clippy all-targets -D warnings đạt. Regression test xác minh nhãn công tắc/núm nằm trong vùng bố cục đã cấp, gồm layout phải sang trái; cụm transport không tràn ở 360/600/1000 px và thanh công cụ không tràn ở 900/1100/1280 px với style sản phẩm.

Kiểm thử Rodio không cần thiết bị phát dùng cùng nguồn đã xếp hàng, đổi gain 100% → 20% → 0% và xác minh biên độ mẫu đầu ra tương ứng. Luồng phát đồng bộ gain chia sẻ trong lúc giải mã, chờ hàng đợi và chờ phát hết (chu kỳ chờ 30 ms). VU hiển thị theo gain đầu ra.

Đã quan sát trực tiếp bản debug Windows: nhãn Tự kiểm tra sâu và Tần số log hiển thị đủ; mở fixtures/test-tone.wav, cuộn tới cụm nghe thử và kéo núm làm thay đổi giá trị từ khoảng 51% xuống 16%. Có thêm thanh phần trăm và điều khiển phím mũi tên. Bố cục các nhóm được kiểm thử headless lại sau tinh chỉnh cấp vùng; chưa kiểm tra mọi DPI/thiết bị âm thanh.

## Tối ưu hiệu năng và mở mặc định maximized (2026-10-31)

38 kiểm thử đạt (17 core unit, 4 GUI headless, 11 advanced, 6 pipeline); Clippy all-targets -D warnings và cargo fmt --check đạt. Đã thêm test danh sách 1.000 file chỉ tạo các thẻ trong vùng nhìn thấy. Mỗi lần mở app đặt ViewportBuilder.maximized = true và tắt khôi phục hình học cửa sổ qua persist_window.

Tối ưu: tái sử dụng mảng bin FFT, bỏ cấp phát vector cột theo từng khung FFT, ghi các ô phổ liên tiếp theo hàng; dùng lại phổ hoàn tất cho nhận xét nguồn và giải phóng bộ đệm FFT trước kiểm tra sâu; bỏ dựng ảnh trung gian khi hàng đợi sự kiện đầy; chọn một kênh không clone toàn bộ các kênh rồi bỏ đi; tái sử dụng texture GPU và trì hoãn tải ảnh phổ khi ở tab khác; tránh clone toàn báo cáo mỗi khung; giới hạn ghi cấu hình còn tối đa hai lần/giây và lưu phần còn chờ khi đóng app. Không đổi thuật toán/độ phân giải hoặc số lượt giải mã.

Đo forced analysis với cùng file test-output/bench/five-minutes.flac, cùng backend/cấu hình, 3 lượt trước và 3 lượt sau, không chạy nén gói đồng thời. total_ms trước: 5123, 5159, 4913; sau: 4552, 4637, 4677. Trung vị 5123 → 4637 ms, giảm 9,49%. Wall time gồm xuất và lấy mẫu tiến trình: trung vị 5,377 → 4,944 giây. Peak RAM được lấy mẫu vẫn khoảng 44–46 MB, chưa có bằng chứng giảm peak đáng kể. Đây là file tổng hợp trên máy hiện tại, không suy ra mức cải thiện cho mọi bài nhạc.

CLI baseline SHA256: 6E16262A5B09C93BA0B856BCCC40A4F3110C754CCB690A88E44F923D70FBA07C. CLI tối ưu SHA256: 6020EE8EB2881D4DB64F556226C17BAB202998C5762F5CF8BE4865CA54AE9F24. Số đo deep JSON lượt đầu trước/sau giống hệt nhau; PNG có cùng SHA256 624692448A1134F62C1C742645F3821DF710C0090CD08F5AEF71D959A1B83AE7. Log/JSON ở test-output/bench-results/perf-before-* và perf-after-*. Không đổi revision cache vì giữ nguyên kết quả tính toán.

Đã thử mở bản debug để xác minh maximized. Computer Use bị dừng bằng Escape trước khi chụp trạng thái cửa sổ; sau khi người dùng cho phép tiếp tục, công cụ vẫn báo đã dừng. Không tiếp tục đầu vào GUI; trạng thái maximized đã được kiểm tra trong cấu hình/mã nguồn, chưa được xác nhận trực tiếp trên Windows cho lượt thay đổi này.

## Dò lossless giả qua lỗ phổ 16–20 kHz (2026-12-10)

Đã thêm số đo `hf_hole_fraction` vào kết quả phân tích; **chưa dùng cho bất kỳ kết luận nào**, hành vi đánh giá nguồn không đổi. Cổng quyết định (báo nhầm bản thật ≤ 2% và bắt ≥ 60% MP3 320 trên ít nhất 15 bài gốc để đánh giá) **chưa được chạy** vì chưa có bộ nhạc lossless thật (cần ≥ 30 bài). Hai script `scripts/make-real-corpus.ps1` và `scripts/score-corpus.ps1` mới chỉ chạy thử trên 4 file nhiễu tổng hợp để kiểm tra đường ống; số liệu đó không nói gì về độ chính xác.

Khi có nhạc: `scripts\make-real-corpus.ps1 -Source <thư mục lossless> -Out <thư mục ngoài repo>`, `cargo build --release`, rồi `scripts\score-corpus.ps1 -Corpus <thư mục>`.

## Giai đoạn 3, bản 0.5.0 (2026-12-10)

Đã kiểm tra tự động: cargo fmt, Clippy -D warnings, cargo test. Xuất PNG và PDF tiếng Anh từ fixtures/test-tone.wav và đã mở xem. `cargo run --example playback_smoke` phát được trên cả hai thiết bị âm thanh của máy; id thiết bị không tồn tại chuyển về mặc định. `package.ps1 -CertThumbprint` với thumbprint không tồn tại dừng ngay trước khi build.

Chưa kiểm tra, cần trước khi phát hành 1.0.0:

- Ký số thật và `Get-AuthenticodeSignature` trên ba file (chưa có chứng chỉ ký mã). Trình gỡ cài đặt bên trong bộ cài chưa được ký.
- Cài, mở, phân tích, nghe, xuất, menu chuột phải, gỡ cài đặt trên máy Windows sạch; DPI 100%, 150%, 200%.
- Thử tay trên giao diện: Album, Bài trùng, CUE, chọn thiết bị phát, dán ảnh phổ vào Paint, "Chép đường dẫn".
- Báo bản mới với địa chỉ thật (chưa có `version.json`).
- Dò lossless giả bằng `hf_hole_fraction`: cần ít nhất 30 bài lossless thật.
