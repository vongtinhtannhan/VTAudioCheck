# VT Audio Check 0.2.0 — Phân tích lỗi, hiệu năng và đề xuất tính năng

> Ngày phân tích: 15/11/2026. Phân tích độc lập từ mã nguồn hiện tại (`src/`, `tests/`, `Cargo.toml`); **không** dùng các tài liệu kế hoạch, báo cáo hay kết quả benchmark cũ trong `test-output/`.
> Mọi số đo dưới đây do lần phân tích này tự tạo, trên máy hiện tại, với file thử nghiệm tự sinh (sine 1 kHz, stereo, 44,1 kHz, 5 phút, FLAC 4,9 MB).

---

## 1. Tổng quan kiến trúc

| Lớp | File | Vai trò |
|---|---|---|
| Backend | `backend.rs` | Tìm `ffmpeg`/`ffprobe`, kiểm SHA-256 bản đóng gói, `ffprobe` → `Metadata`, giải mã PCM f32 qua pipe theo từng chunk |
| DSP | `dsp.rs` | `Spectrogram` (STFT Hann, hop = N/4, gộp max vào lưới ảnh 1280×256), `Meter` (peak/RMS/DC/khoảng lặng/lệch kênh/tương quan), đọc EBU R128 từ log FFmpeg |
| Thử nghiệm | `experimental.rs` | Click, dropout, lưới 16 bit, băng thông 99,9999% |
| Điều phối | `worker.rs` | probe → cache → **lượt 1 giải mã: phổ** → **lượt 2 giải mã: đo sâu + ebur128** → lưu cache/lịch sử |
| Lưu trữ | `storage.rs` | settings/history JSON, cache `*.json.gz` (report + preview) |
| Xuất | `report.rs` | JSON/CSV/HTML/PNG |
| GUI | `main.rs`, `extras.rs`, `ui/` | egui 0.37; 1 worker nền, job phổ chi tiết, so sánh, nghe thử (rodio) |
| CLI | `bin/vt-audio-check-cli.rs` | `analyze`, `render`, `watch`, `backend` |

Hiện trạng chất lượng: `cargo test --locked` **qua toàn bộ** (unit test + 11 test `advanced.rs` + 6 test `pipeline.rs`). Mã có nhiều biện pháp phòng thủ tốt: ghi file nguyên tử, không ghi đè nguồn, chặn CSV injection, giới hạn giải nén cache, kiểm tra file nguồn bị đổi trong lúc đo, `ChildGuard` kill tiến trình con.

---

## 2. Số đo hiệu năng (tự đo)

File 5 phút stereo 44,1 kHz FLAC, bản release:

| Hạng mục | Thời gian | Ghi chú |
|---|---:|---|
| `ffprobe` (probe) | 68 ms | |
| `ffmpeg -version` | 67 ms | gọi lại **mỗi file** |
| Kiểm SHA-256 `ffmpeg.exe` + `ffprobe.exe` (222 MB mỗi file) | ~350 ms | `metadata_ms` của CLI là 410–465 ms so với probe 68 ms |
| Giải mã PCM thuần qua pipe (bỏ mẫu) | 467 ms | 7.410 chunk, trung bình 14 KB/chunk |
| `Spectrogram::push` thuần CPU, 300 s | 1.174 ms | **điểm nóng CPU lớn nhất** |
| Giải mã + phổ (lượt 1) | 1.742 ms | |
| `snapshot()` một lần | 8,5 ms | gọi mỗi 180 ms khi đang tạo phổ |
| Giải mã + `ebur128=peak=true` (lượt 2, bỏ mẫu) | 1.476 ms | true-peak oversampling chiếm phần lớn |
| `Meter::push` thuần CPU, 300 s | 110 ms | rẻ |
| **CLI end-to-end, `--force`** | **3,5–3,9 s** | metadata 0,41 s → phổ xong 1,9–2,1 s → tổng 3,5–3,9 s |
| CLI khi trúng cache | ~1,0 s | gần như toàn bộ là SHA-256 + probe |
| Lần chạy “lạnh” đầu tiên | 11–15 s | nạp binary 222 MB từ đĩa lạnh |

Kết luận: phổ và đo sâu đang chạy **tuần tự, giải mã file hai lần**; khoảng 10% thời gian mỗi lần khởi động là hash backend; CPU của STFT gấp ~2,5 lần thời gian giải mã.

---

## 3. Lỗi phát hiện

Mức độ: 🔴 Cao, 🟠 Trung bình, 🟡 Thấp.

### ✅ 🔴 B1. Thừa 1 mẫu so với thời lượng khai báo làm hỏng độ phân giải thời gian của phổ — **đã xác nhận bằng thực nghiệm**
`dsp.rs:206-212` (`push`) và `dsp.rs:290-292` (`finish`).
Khi `time >= extent`, `resize_extent(extent * 2)` gộp mỗi 2 cột thành 1; lúc `finish()` lại co về `seconds()` bằng nearest-neighbor ⇒ ảnh cuối chỉ còn **nửa độ phân giải** và cột bị nhân đôi.
- Thực nghiệm: cùng tín hiệu 300 s, so 13.230.000 mẫu với 13.230.001 mẫu (duration = 300 s) ⇒ **1.012/1.280 cột lệch hơn 3 dB**.
- Xảy ra rất thường: duration trong metadata MP3 VBR/AAC/OGG thường ngắn hơn thực tế; `detail::render` truyền `Some(end - start)` trong khi `-ss/-t` hay trả dư vài mẫu do làm tròn frame ⇒ phổ zoom và PNG xuất cũng bị.
- Sửa: cho phép vượt `extent` một khoảng dung sai (ví dụ +2% hoặc +1 hop) rồi ghi vào cột cuối; hoặc chỉ nhân đôi khi `duration` là `None`. Thêm test hồi quy “N+1 mẫu”.
- ✅ **ĐÃ SỬA (16/11/2026)** — `dsp.rs`:
  1. Thêm `overflow_limit`: nếu đã khai báo duration thì cho phép vượt tới `extent × 1,02 + 1 cửa sổ FFT` mà không nhân đôi extent. Phần dư được ghi vào cột cuối, rồi `finish()` co giãn về đúng độ dài thực. Khi không rõ duration, cơ chế nhân đôi giữ nguyên.
  2. Sửa `resize_extent` để ánh xạ theo **tâm cột** (`(x + 0.5) × tỉ lệ`). Trước đây, với tỉ lệ gần 1, phép `floor(x × tỉ lệ)` đẩy gần như **mọi** cột lùi đi một ô (thử riêng bước 1: 1.278/1.280 cột lệch).
  3. Nâng `ANALYSIS_REVISION` lên `stft-v5-duration-overrun` để cache cũ chứa phổ lỗi tự hết hiệu lực.
  4. Test hồi quy `small_overrun_of_declared_duration_keeps_full_time_resolution` (thừa 1 và 2.000 mẫu) và `unknown_duration_still_grows_past_the_initial_extent`.
  - Kết quả đo lại: số cột lệch > 3 dB giảm từ **1.012 → 0**/1.280. `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test --locked` đều qua (40 test).

### ✅ Đã sửa B2–B6 (16/11/2026)

| Lỗi | Cách sửa | File |
|---|---|---|
| B2 | `scan: Option<Receiver>` → `scans: Vec<Receiver>`: mỗi thư mục một lượt quét, chạy đồng thời, không lượt nào bị bỏ; bỏ điều kiện chặn mở thư mục khi đang quét | `main.rs` |
| B3 | `request_preview()` đọc `history.json` và giải nén cache trên luồng nền; `poll_preview_loads()` gắn kết quả khi entry vẫn ở trạng thái rảnh (bỏ qua nếu người dùng đã bấm phân tích lại); tab phổ hiện “Đang nạp phổ từ cache…”. “Nạp vào bàn máy” cũng nạp bất đồng bộ theo đúng `key` của bản ghi lịch sử | `main.rs`, `extras.rs` |
| B4 | Tương quan `None`/không hữu hạn hiện **N/A** kèm giải thích, không vẽ kim | `ui/views/rack_metrics.rs` |
| B5 | Thêm `assessment::Severity` (`Clean`, `Attention`, `DecodeProblem`, `Incomplete`) vào `Assessment`; LED lịch sử và khung đánh giá dùng enum này thay vì so chuỗi (gộp luôn ý của B15 về so tiêu đề) | `assessment.rs`, `extras.rs`, `rack_metrics.rs` |
| B6 | Thêm `Entry.experimental`: nút “Dò dấu hiệu nguồn” chỉ bật nhận xét thử nghiệm + kiểm tra sâu **cho file đó**, không ghi vào `settings.json`, không đổi cache key của các file khác | `main.rs` |

Kiểm chứng: `cargo fmt --check`, `cargo clippy --all-targets -D warnings`, `cargo test --locked` (40 test, có thêm assert `Severity`) đều qua. Chưa thử tay trên GUI (kéo thả nhiều thư mục, chọn file đã bị giải phóng preview).

### ✅ 🔴 B2. Kéo thả nhiều thư mục cùng lúc chỉ quét thư mục cuối
`main.rs:1061-1066` gọi `scan_folder` cho từng thư mục; `scan_folder` (`main.rs:297-299`) **ghi đè** `self.scan`, receiver cũ bị drop ⇒ kết quả quét trước bị mất âm thầm. Kéo thư mục khi lượt quét trước chưa xong cũng mất (nhánh toolbar có kiểm `scan.is_none()`, nhánh kéo thả thì không).
Sửa: dùng `Vec<Receiver>`, hoặc một luồng quét nhận hàng đợi đường dẫn.

### ✅ 🔴 B3. I/O nặng trên luồng giao diện khi chọn file
`main.rs:269-279` (`select`): với file đã xong nhưng preview đã bị giải phóng, UI thread **đọc toàn bộ `history.json`** (tối đa 200 report đầy đủ) rồi **giải nén + parse cache gz** nhiều MB. Tương tự `extras.rs:729` khi “Nạp vào bàn máy”. Với hàng đợi lớn (chỉ giữ 4 preview trong RAM), mỗi lần click là một lần giật.
Sửa: đưa việc nạp cache sang luồng nền + trạng thái “đang nạp”; giữ map `path → key` trong bộ nhớ thay vì đọc lại history.

### ✅ 🟠 B4. Đồng hồ tương quan hiển thị +1,0000 khi không xác định
`ui/views/rack_metrics.rs` dùng `deep.correlation.unwrap_or(1.0)` ⇒ file mono hoặc file im lặng hiện “PHASE CORRELATION +1.0000” màu xanh, giống tín hiệu hoàn toàn cùng pha. Nên hiện “N/A” và ẩn kim.

### ✅ 🟠 B5. LED trạng thái trong Lịch sử không bao giờ đúng
`extras.rs:633-645` dò chuỗi `"tốt" | "pass" | "good"` và `"lỗi" | "err"` trong `deep_status`, nhưng các trạng thái thực tế là “Hoàn tất”, “Thất bại / kết quả chưa đầy đủ”, “Đã dừng”… ⇒ luôn màu hổ phách. Nên dựa trên `assessment::assess()` hoặc `report.errors`, không so chuỗi.

### ✅ 🟠 B6. Nút “Dò dấu hiệu nguồn” âm thầm đổi cấu hình toàn cục
`main.rs:1021-1022` đặt `prefs.rules.experimental = true` và `auto_deep = true` vĩnh viễn (được lưu xuống `settings.json`). Mọi file sau đó đều chạy experimental và **đổi cache key** ⇒ mất cache của mọi file đã phân tích. Nên dùng cờ theo từng entry (`Entry.rules_override`).

### ✅ 🟠 B7. Ưu tiên file khác sẽ hủy job đang chạy dù sắp xong
`select()` (`main.rs:286-292`) hủy job hiện tại ngay khi người dùng bấm vào một file chưa xong; job bị hủy làm lại **từ đầu**. Đang ở 95% lượt đo sâu của file 1 giờ mà lỡ bấm nhầm là mất vài phút. Đề xuất: không preempt khi tiến độ > ~70%, hoặc chạy song song job ưu tiên (xem P4).

### ✅ 🟠 B8. Đổi dải màu dB hoặc thang log làm giải mã lại toàn bài
`extras.rs:67`: khi `display != preview.display` (kể cả chỉ đổi `db_min/db_max`) thì `ensure_detail` gọi `detail::render_cached` cho **cả bài** (giải mã + FFT lại). Mỗi vị trí slider còn tạo một mục cache mới (key chứa `display`) ⇒ cache bị lấp đầy và đẩy cache thật ra. Đổi dải dB chỉ cần **tô màu lại** từ `preview.levels` (đã có sẵn trong `Preview`), mất vài ms.

Khi sửa còn phát hiện thêm: cache key của **lượt phân tích chính** (`storage::cache_key`) cũng chứa dải dB, nên chỉ đổi màu là mọi file đều trượt cache và bị phân tích lại.

- ✅ **ĐÃ SỬA (16/11/2026)**:
  1. `Preview::recolored(db_min, db_max)` trong `dsp.rs`: tô lại ảnh từ `levels`, không giải mã, không FFT. `snapshot()` và `recolored()` dùng chung hàm `colorize()`, nên màu khớp từng pixel. Chi phí xấp xỉ một lần `snapshot()` (~8 ms với stereo 1280×256).
  2. `Display::without_colors()` trong `config.rs`: phần cấu hình thật sự cần giải mã lại (FFT, thang log, kích thước, max Hz).
  3. `ensure_detail`:
     - Toàn bài và chỉ đổi dB: tô lại tại chỗ.
     - Đang zoom và chỉ đổi dB: tô lại bản chi tiết hiện có.
     - Signature và cache của bản chi tiết dùng `without_colors()`, nên kéo slider không còn sinh mục cache mới.
     - Kết quả render đến sau được tô theo dải dB hiện tại.
  4. `storage::cache_key` dùng `without_colors()`. Khi trúng cache được lưu với dải màu khác, `worker` tô lại preview trước khi gửi đi, nên PNG xuất từ CLI vẫn đúng màu. PNG xuất từ GUI vẫn render với dải dB hiện tại.
  5. Test `recoloring_matches_a_fresh_render_with_that_color_range`: ảnh tô lại phải trùng **từng pixel** với một lượt phân tích mới dùng dải dB đó.
  - Đổi thang log hoặc kích thước FFT vẫn phải giải mã lại, vì cần chia bin lại. Đây là hành vi đúng.
  - `cargo fmt --check`, `clippy -D warnings`, `cargo test --locked` (41 test) đều qua. Chưa thử tay trên GUI.

### ✅ 🟠 B9. Đồng hồ VU lệch thời gian so với âm thanh đang phát
`playback.rs:117-134` cập nhật mức đỉnh lúc **giải mã** chunk, trong khi player đã xếp hàng tới 4 chunk (~0,3–0,7 s). Kim chạy trước tiếng. Mặt khác đây là đỉnh mẫu, không phải VU (RMS 300 ms) như chú thích “IEC 60268-17”. Nên tính mức ở phía nguồn được phát (wrap `Source` của rodio và đo mẫu khi được kéo ra) và ghi đúng là “PPM/peak”.

### ✅ 🟠 B10. Luồng hàng đợi phụ thuộc vào vòng lặp vẽ UI
Job kế tiếp chỉ được khởi chạy trong `poll()`, mà `poll()` chạy trong `App::ui`. Khi cửa sổ thu nhỏ hoặc bị che, egui/winit có thể ngừng vẽ ⇒ hàng đợi batch đứng; worker cũng có thể bị chặn ở các `tx.send` blocking khi channel `bounded(8)` đầy. *Đã xác nhận qua mã nguồn eframe 0.37: khi cửa sổ ẩn hoặc thu nhỏ, `App::ui` không được gọi.* Sửa: tách bộ điều phối hàng đợi sang luồng riêng, UI chỉ đọc trạng thái.

### ✅ 🟡 B11. Ghi `history.json` theo kiểu đọc–sửa–ghi toàn bộ
`storage.rs:96-108`: mỗi file phân tích xong lại đọc + ghi đè **toàn bộ** lịch sử (pretty JSON, 200 report kèm tới 1.000 finding mỗi report). Nếu GUI và CLI (hoặc hai instance) chạy cùng lúc thì mất bản ghi do không có khóa.

### ✅ 🟡 B12. Cache “LRU” thực chất xóa theo thời điểm ghi
`trim_cache` sắp theo `modified()`; đọc cache không cập nhật thời gian ⇒ file hay mở vẫn bị xóa trước. Thêm nữa, chỉ cần một `remove_file` lỗi (file đang bị đọc trên Windows) là `?` dừng việc dọn và `save_cache` báo lỗi dù cache đã ghi xong.

### ✅ 🟡 B13. Lệch danh sách định dạng
Quét thư mục/CLI chấp nhận `dsf, dff, wv, mka, ape, aif`, nhưng hộp thoại mở file chỉ có 8 đuôi; `Ctrl+O` lại không có bộ lọc. `backend.rs:256` xem lossless gồm `flac/alac/ape/wavpack`, còn `assessment.rs` gồm thêm `tta/tak/shorten/mlp/truehd` ⇒ bit depth của TTA/TAK/TrueHD bị bỏ qua dù được xếp loại Lossless. Nên dùng một nguồn danh sách chung.

### ✅ 🟡 B14. CLI `watch` phân tích file đang được ghi dở
`seen` chỉ so (size, mtime) ⇒ file đang copy được phân tích ngay (lỗi/không đầy đủ) rồi phân tích lại. Nên chờ kích thước ổn định trong 2 lần quét liên tiếp. Ngoài ra `std::fs::metadata(&path)?` ném lỗi làm **dừng cả lượt** nếu một file bị xóa giữa lúc quét; CLI không theo tùy chọn `recursive`.

### ✅ 🟡 B15. Các vấn đề nhỏ khác
- `capture()` giới hạn stdout 2 MB bằng `take`; nếu `ffprobe` in quá 2 MB (file có rất nhiều stream/tag) tiến trình bị nghẽn pipe tới timeout 30 s, thông báo lỗi gây hiểu nhầm.
- `locate()` tìm cả `cwd\tools` và `PATH`; SHA-256 chỉ kiểm khi binary nằm đúng `exe\tools`. Chạy từ một thư mục làm việc không tin cậy có thể nạp `ffmpeg.exe` lạ (rủi ro kiểu DLL/EXE hijack). Nên ưu tiên tuyệt đối thư mục cạnh exe và cảnh báo khi dùng backend ngoài.
- `rack_metrics.rs` so `evaluation.title == "Chưa ghi nhận…"` bằng chuỗi; nên trả về enum mức độ.
- Tên file trong thư viện bị cắt cứng 24 ký tự bất kể độ rộng panel.
- Nhiều chuỗi không qua `t()` (menu “Hướng dẫn sử dụng”, “Kênh”, “Mẫu sát Peak”, combo “Đối chiếu với file”, báo cáo HTML/PNG chỉ có tiếng Việt).
- Mục Lịch sử “Nạp vào bàn máy” bỏ qua giới hạn 1.000 entry và có thể tạo entry trùng đường dẫn.
- Tab Kiểm tra sâu lồng `ScrollArea` dọc trong `ScrollArea` dọc; tới 1.000 finding được vẽ toàn bộ mỗi khung hình.

### ✅ Đã sửa B7, B9–B15 (16/11/2026)

| Lỗi | Cách sửa | File |
|---|---|---|
| B7 | Chỉ ngắt job khi đang ở lượt tạo phổ và dưới 70% (`PREEMPT_BEFORE`). Đã sang lượt đo sâu thì để chạy xong, file vừa chọn chạy ngay sau và có thông báo. `report`/`progress` cũ được reset khi bắt đầu job để không xét nhầm giai đoạn | `main.rs` |
| B9 | Nguồn `Metered` bọc `SamplesBuffer`, đo đỉnh theo khối 20 ms **lúc thiết bị kéo mẫu ra phát**, không còn đo lúc giải mã (trước đây đi trước 0,3–0,7 s). Mono cấp cho cả hai kim. Mặt đồng hồ đổi nhãn “VU” → “PEAK”, chú thích “IEC 60268-17” được sửa cho đúng | `playback.rs`, `ui/widgets/vu_meter.rs` |
| B10 | Cài `App::logic` (eframe vẫn gọi hàm này khi cửa sổ ẩn/thu nhỏ nếu có `request_repaint`). Mọi phần điều phối (`poll`: nhận sự kiện worker, chuyển file kế tiếp, nạp cache, quét thư mục, nghe thử) chạy trong `logic`. Chỉ phần upload texture còn ở `ui` (`upload_textures`) | `main.rs` |
| B11 | `with_history_lock`: khóa độc quyền cấp hệ điều hành trên `history.lock` (`File::lock`) quanh thao tác đọc–sửa–ghi, an toàn giữa các luồng và tiến trình. `history.json` ghi dạng gọn (không pretty) | `storage.rs` |
| B12 | `read_cache` cập nhật mtime khi trúng cache, nên `trim_cache` xóa đúng file ít dùng nhất. File đang bị khóa thì bỏ qua và xóa file kế tiếp thay vì dừng cả lượt. Lỗi dọn cache không còn bị báo thành “Không lưu được cache” | `storage.rs` |
| B13 | `assessment::AUDIO_EXTENSIONS` / `is_audio_file` dùng chung cho cả 3 hộp thoại mở file (có thêm “Tất cả file”), Ctrl+O, quét thư mục và CLI. Bit depth đọc theo `reports_bit_depth()`, cùng cách phân loại với nhãn định dạng (thêm TTA/TAK/TrueHD/MLP; bỏ pcm_alaw/mulaw) | `assessment.rs`, `backend.rs`, `main.rs`, CLI |
| B14 | `watch` chỉ phân tích file khi kích thước + mtime giữ nguyên qua hai lần quét liên tiếp. Lỗi `stat` một file chỉ in cảnh báo, không dừng cả lượt. CLI tôn trọng tùy chọn `recursive` | `bin/vt-audio-check-cli.rs` |
| B15 | Xem danh sách bên dưới | nhiều file |

Chi tiết B15:
- stdout của backend: vẫn đọc tiếp phần vượt giới hạn (nay là 8 MB) để tiến trình con không bị nghẽn, rồi báo lỗi rõ ràng thay vì treo tới timeout 30 s.
- Bản release không còn tìm `tools\` trong thư mục làm việc; chỉ tìm `VT_AUDIO_BACKEND_DIR`, cạnh exe, rồi PATH. Bản debug/test vẫn giữ cách cũ. `scripts/benchmark.ps1` tự đặt `VT_AUDIO_BACKEND_DIR` cho CLI trong `target\release`.
- Đã dịch các nhãn: menu Hướng dẫn/Giới thiệu, phiên bản, thông báo nhiều stream, bảng kênh, nút “Xem trên phổ”, mục thuật ngữ, bố cục kênh/luồng/đối chiếu.
- Tên file trong thư viện được cắt theo độ rộng thẻ thực tế (galley `…`); di chuột vào để xem tên đầy đủ.
- “Nạp vào bàn máy” tôn trọng giới hạn 1.000 file và chọn lại entry lịch sử đã nạp thay vì tạo bản trùng. `add()` ưu tiên entry đang dùng thật hơn entry lịch sử.
- Bỏ `ScrollArea` lồng nhau trong tab Kiểm tra sâu.
- So sánh tiêu đề bằng chuỗi: đã xử lý cùng B5 (`Severity`).

Test mới:
- `meters_follow_consumed_samples_not_queued_ones`, `mono_meter_feeds_both_needles`
- `concurrent_history_writers_do_not_lose_records` (8 luồng × 5 bản ghi)
- `trim_evicts_least_recently_used_bundle`
- `watch_waits_until_a_growing_file_is_stable`, `analyze_takes_every_file_immediately`

`tests/advanced.rs::cache_round_trip…` nay kiểm “cache không bị ghi lại” bằng so nội dung file thay vì so mtime, vì mtime giờ được cập nhật có chủ đích theo LRU.

Kết quả: `cargo fmt --check`, `cargo clippy --all-targets -D warnings` (cả debug và release `--bins`) và `cargo test --locked` (**47 test**) đều qua.

Chưa làm / còn lại:
- Chưa thử tay trên GUI (thu nhỏ cửa sổ khi chạy batch, đồng hồ khi nghe, kéo thả nhiều thư mục) và chưa build lại exe.
- Báo cáo HTML/PNG xuất ra vẫn chỉ có tiếng Việt; muốn song ngữ thì cần làm như một tính năng riêng.
- Tối ưu hiệu năng P1–P9 chưa làm.

> Đã kiểm và **loại trừ**: nghi ngờ log `ebur128` bị cắt mất cảnh báo decoder đầu file. Với `-v info`, framelog verbose không được in ra (log 5 phút chỉ ~1,2 KB), nên giới hạn 64 KB không ảnh hưởng trong trường hợp thường.

---

## 4. Tối ưu hiệu năng / tốc độ

Sắp theo tác động/công sức.

### ✅ P1. Chạy phổ và đo sâu trong **một** lượt giải mã (ước tính −35 đến −40% thời gian mỗi file)
`ebur128` để nguyên mẫu đi qua, nên một tiến trình `ffmpeg -af ebur128=peak=true` có thể nuôi đồng thời `Spectrogram`, `Meter` và `Experimental`. File 5 phút: hiện tại ~1,74 s + ~1,55 s tuần tự ⇒ còn khoảng max(1,48 s giải mã, 1,2 s CPU phổ nếu đưa sang luồng khác) ≈ 1,6–1,9 s.
Để giữ trải nghiệm “phổ hiện trước”: cho STFT và Meter chạy ở hai luồng nhận cùng chunk (channel fan-out), hoặc chạy 2 tiến trình ffmpeg **song song** thay vì nối tiếp. `experimental` cần `average_spectrum` thì lấy sau khi phổ xong (vẫn trong cùng lượt).

### ✅ P2. Bỏ hash SHA-256 444 MB ở mỗi lần khởi động (−350 ms mỗi lần mở app/CLI, −~1 s khi trúng cache)
Cache kết quả kiểm tra xuống đĩa theo (đường dẫn, size, mtime) trong data dir; hoặc chỉ kiểm một lần sau cài đặt; hoặc đổi sang bản FFmpeg tối giản chỉ có demuxer/decoder audio (giảm 222 MB xuống vài chục MB, cũng giảm thời gian nạp lạnh 11–15 s).

### ✅ P3. Tăng tốc `Spectrogram::push` (1,17 s/5 phút ⇒ mục tiêu < 0,4 s)
- `transform()` gọi `log10` cho **mọi bin** (2.049 bin × ~26.000 FFT). Chỉ cần max biên độ trong mỗi `row_bins` rồi mới `log10` một lần cho mỗi hàng (256 thay vì 2.049); nếu cần `average_power` thì cộng bình phương, không cần log.
- Dùng FFT số thực (`realfft`, ~2 lần nhanh hơn complex FFT với input thực).
- `push()` chạy theo **từng frame**: tính `seconds()`, kiểm `resize`, tính `x`, push từng mẫu vào `Vec` rồi `drain(..hop)` (memmove). Chuyển sang xử lý theo khối: deinterleave cả chunk một lần, dùng ring buffer, cập nhật waveform theo đoạn cùng cột `x`.
- Có thể song song hóa theo kênh (rayon) với file nhiều kênh.

### ✅ P4. Hàng đợi song song cho batch
Hiện chỉ 1 worker; mỗi file dùng ~1 lõi CPU + `ffmpeg -threads 2`. Pool `N = số lõi / 2` sẽ nhân thông lượng batch 2–4 lần trên máy 8 lõi. Cần làm B11 (ghi lịch sử có khóa/append) trước.

### ✅ P5. Cache gọn hơn và nhanh hơn
Bundle cache đang là **JSON** chứa cả `pixels` (RGBA) lẫn `levels` (f32) dạng chữ số. `pixels` là dữ liệu dư thừa (tô lại được từ `levels`); số thực dạng text tốn ~10 byte/giá trị. Đổi sang nhị phân (`bincode`/`postcard`) + lượng tử hóa `levels` về `u8` (0,5 dB/bước) hoặc `f16` ⇒ cache nhỏ ~5–10 lần, đọc/ghi nhanh tương ứng, B3 cũng nhẹ đi.

### ✅ P6. Cắt các tiến trình phụ mỗi file
`backend.version()` gọi `ffmpeg -version` **mỗi file** (`worker.rs:73`, `detail.rs:35`, CLI render): cache bằng `OnceLock`. `Backend::discover()` cũng được gọi lại ở worker/detail/playback; giữ một `Arc<Backend>` dùng chung.

### ✅ P7. Giảm chi phí snapshot khi đang tạo phổ
Mỗi 180 ms tạo ảnh RGBA đầy đủ + clone toàn bộ `levels` + `waveform` (8,5 ms/lần với stereo; ×4 với 8 kênh). Đề xuất: bảng tra màu 256 mục thay cho `palette()` nội suy float; chỉ tô lại các cột mới thay đổi; chỉ gửi `levels` khi hoàn tất; dùng `ColorImage::from_rgba_premultiplied` (alpha = 255) để tránh chuyển đổi khi upload texture.

### ✅ P8. Pipe đọc PCM
Trung bình chunk chỉ 14 KB (pipe Windows mặc định), mỗi lần đọc lại cấp phát và **xóa trắng** `vec![0; 64 KiB]` rồi thêm `Vec<f32>` mới. Tái sử dụng bộ đệm (pool qua channel trả về), đọc trực tiếp vào `Vec<f32>`/`bytemuck`. Lợi ích nhỏ (~5–10% lượt giải mã) nhưng dễ làm.

### ✅ P9. Linh tinh phía UI
- `ensure_detail` gọi `fs::metadata` + `serde_json::to_string` mỗi khung hình: chỉ tính lại khi zoom/display đổi.
- Khi đang phát, `request_repaint()` liên tục (60 fps cho cả cửa sổ); giới hạn 30 fps hoặc chỉ repaint vùng đồng hồ.
- Profile release: cân nhắc `codegen-units = 1`, `lto = "fat"`, `panic = "abort"`; với Windows có thể bật `-C target-cpu=x86-64-v3` cho bản build riêng.

### ✅ Đã làm P1–P9 (16/11/2026) — kết quả đo lại

Cùng máy, cùng file thử 5 phút stereo 44,1 kHz FLAC, bản release. Mỗi số đo chạy từ 2 đến 3 lần.

| Hạng mục | Trước | Sau | Thay đổi |
|---|---:|---:|---:|
| **CLI end-to-end `--force`** | 3,5–3,9 s | **1,7–1,8 s** | **−52%** |
| Phổ hoàn tất (từ lúc chạy) | 1,9–2,1 s | 0,95–1,0 s | −50% |
| Đọc metadata (gồm kiểm backend) | 410–465 ms | 70 ms | −84% |
| **CLI khi trúng cache** | ~1,0 s | **85 ms** | **−92%** |
| `Spectrogram::push` 300 s (CPU) | 1.174 ms | 538–558 ms | −53% |
| Giải mã + phổ | 1.742 ms | 663–675 ms | −62% |
| `snapshot()` | 8,5 ms | 2,5 ms | −70% |
| Giải mã PCM thuần qua pipe | 467 ms | 388–390 ms | −17% |
| File cache của bài 5 phút | 759.813 B | 395.635 B | −48% |
| Phổ sai khi file dư 1 mẫu (B1) | 1.012/1.280 cột | 0 | — |

| Mục | Đã làm | File |
|---|---|---|
| P1 | Lượt đo sâu (ebur128 + `Meter` + `Experimental`) chạy **song song** với lượt tạo phổ trên một `thread::scope`, thay vì chạy sau. Tôi không gộp thành một lần giải mã như đề xuất ban đầu, vì test `worker_delivers_preview_before_deep_and_retains_it_when_stopped` ghi lại một quyết định thiết kế: phổ phải hoàn tất trước, và dừng lúc đó thì giữ phổ, bỏ đo sâu. Cách chạy song song giữ nguyên hành vi này mà thời gian tổng gần bằng max(hai lượt). Lượt sâu có cờ hủy riêng: lỗi ở lượt phổ không bị báo nhầm là “người dùng dừng”, còn yêu cầu dừng của người dùng vẫn ngắt cả bộ giải mã đang treo | `worker.rs` |
| P2 | Ghi `backend-verified.json` (đường dẫn, kích thước, mtime tính bằng ns, SHA-256 kỳ vọng) sau khi hash khớp manifest; lần khởi động sau bỏ qua bước hash 444 MB. Manifest đổi hoặc binary đổi thì hash lại. Đây là kiểm tra toàn vẹn gói, không phải chống giả mạo (giống quy tắc cache trong tiến trình có từ trước) | `backend.rs` |
| P3 | (a) Dùng FFT số thực `realfft` 3.5 (thêm dependency, xây trên `rustfft` sẵn có; bỏ `rustfft` khỏi dependency trực tiếp). (b) Tính theo công suất: không còn `sqrt`, và `log10` chạy một lần mỗi hàng ảnh thay vì mỗi bin. Đã cân nhắc rồi **loại bỏ** mẹo gói 2 kênh vào một FFT phức: nó gây rò rỉ khoảng −140 dB giữa các kênh, nằm trong dải hiển thị cho phép (−160 dBFS). Chưa làm phần xử lý theo khối trong `push()`: mục tiêu < 0,4 s **chưa đạt** (hiện 0,55 s) | `dsp.rs`, `Cargo.toml` |
| P4 | GUI: `jobs: Vec<Job>`, chạy song song tối đa `max_jobs()` file (0 = tự động ≈ số luồng CPU / 4, từ 1 đến 4; chỉnh trong Cấu hình → “Số file phân tích song song”). Quy tắc ưu tiên của B7 chọn job rẻ nhất để ngắt khi hết chỗ; thanh trạng thái hiện số file đang chạy. CLI: thêm `--jobs N` (mặc định 1 để dòng thời gian theo file không trộn lẫn); khi xuất file có khóa để hai file cùng tên không giẫm lên nhau | `main.rs`, `config.rs`, `extras.rs`, CLI |
| P5 | Cache nhị phân: magic + header JSON nhỏ + `levels` dạng f32 LE nguyên bản; **bỏ `pixels`** (tô lại khi đọc). Không lượng tử hóa, để giữ dữ liệu đúng từng bit. Kiểm chặt: sai magic, cắt cụt, dư dữ liệu hay có NaN đều bị từ chối. Cache JSON cũ tự bị bỏ qua. Mức giảm thực tế là ~48%, thấp hơn mức “5–10 lần” tôi ước tính ban đầu, vì không lượng tử hóa | `storage.rs`, `dsp.rs` |
| P6 | `Backend::version()` được cache theo (đường dẫn, kích thước, mtime): không còn chạy `ffmpeg -version` cho mỗi file và mỗi lần render chi tiết | `backend.rs` |
| P7 | Bảng màu tra sẵn 4.096 bước (`OnceLock`) thay cho nội suy float từng pixel; cột chưa phân tích được tô hàng loạt. Texture phổ upload bằng `from_rgba_premultiplied` (alpha luôn bằng 255) | `dsp.rs`, `main.rs`, `extras.rs` |
| P8 | Buffer chunk được trả lại cho luồng đọc để tái dùng (không cấp phát và xóa trắng 64 KiB mỗi lần đọc); `Vec<f32>` mẫu cũng tái dùng; giải mã thẳng từ chunk khi không có byte dư | `backend.rs` |
| P9 | `ensure_detail` chỉ `stat` file nguồn tối đa 1 lần/giây. Đồng hồ khi nghe repaint ~30 fps (trước là không giới hạn) và dừng khi kim đã về vị trí nghỉ. Profile release thêm `codegen-units = 1`. **Không** dùng `panic = "abort"`, để worker bị panic vẫn hiện lỗi trên UI thay vì làm sập app | `extras.rs`, `transport_deck.rs`, `Cargo.toml` |

`ANALYSIS_REVISION` → `stft-v6-realfft-power` (phổ tính theo cách mới, nên cache cũ tự hết hiệu lực).

Test mới: `binary_cache_bundle_round_trips_exactly`, `corrupt_or_foreign_cache_files_are_rejected`. Các test hiệu chuẩn có sẵn (mức tone −6,02 dB, tần số, không rò rỉ phổ theo thời gian, không cạnh zero-padding giả) đều vẫn qua với FFT mới. `cargo fmt --check`, `clippy -D warnings` (debug + release) và `cargo test --locked` (**49 test**) đều qua.

Chưa kiểm chứng: chưa thử tay trên GUI (chạy batch song song nhiều file, đổi số job, nghe thử) và chưa build lại `VT Audio Check.exe` / `vt-audio-check-cli.exe` ở thư mục gốc.

### ✅ Đợt bổ sung (16/11/2026): các phần còn dở của P3, B15 và P2

| Mục | Đã làm | Kết quả |
|---|---|---|
| P3 – xử lý theo khối | `Spectrogram::push` gom các frame liên tiếp có cùng cột ảnh, cùng extent và cùng cửa sổ FFT thành một khối: mỗi kênh chỉ cần một lần tách mẫu và một lượt min/max, thay vì kiểm tra lại mọi điều kiện cho từng frame. Độ dài khối được ước lượng bằng cách đảo công thức, rồi hiệu chỉnh bằng chính điều kiện của từng frame, nên kết quả không đổi. Phần nạp cửa sổ FFT bỏ được việc kiểm tra biên từng mẫu. Test `block_processing_is_bit_identical_to_frame_by_frame`: 3 kênh, có mở rộng extent và vượt thời lượng, khối 1/7/1.000/16.384 frame cho kết quả **trùng từng bit** | `push` 300 s: 550 → **~298 ms** (bản gốc 1.174 ms, **−75%**; đạt mục tiêu < 0,4 s). Giải mã + phổ: 670 → ~440 ms, nay gần chạm giới hạn của chính bộ giải mã (~390 ms). Phổ hoàn tất: 0,95–1,0 → **0,65–0,67 s**. Tổng một file: 1,7–1,8 → **1,63 s**, phần còn lại chủ yếu là true-peak của ebur128 (~1,34 s, nằm trong FFmpeg) |
| B15 – FFmpeg ngoài gói | `Backend::is_bundled()` / `external_warning()`. GUI kiểm tra backend trên luồng nền lúc khởi động: dùng FFmpeg ngoài gói thì hiện cảnh báo ở thanh trạng thái và trong Giới thiệu; không tìm thấy backend thì báo ngay, thay vì đợi đến file đầu tiên. CLI: `backend` in `source: bundled/external`, còn `analyze`/`watch` in `warning:` ra stderr | Đã bắt được một trường hợp thật: bản release chạy từ `target\release` âm thầm lấy `…\WindowsApps\ffmpeg.exe` trong PATH |
| B15 – danh sách cảnh báo | Gom cảnh báo theo mã, theo thứ tự xuất hiện. Nhóm có ≤ 5 mục mở sẵn; nhóm lớn hơn đóng lại (egui không vẽ phần thân bị đóng); trong nhóm mở hiện 100 mục mỗi trang, kèm nút “Hiện thêm”. Thông điệp lặp lại chỉ hiện ở tiêu đề nhóm, kèm số lượng (×N) | Với 1.000 cảnh báo, mỗi khung hình chỉ còn vẽ khoảng chục tiêu đề nhóm |
| P2 – FFmpeg tối giản | **Chưa build**: máy không có toolchain C nào (gcc, clang, MSVC, nasm, MSYS2). Đã viết `scripts/build-ffmpeg-audio.sh` (bản nháp, **chưa chạy**) cho MSYS2 MINGW64: build tĩnh FFmpeg 9.0.1 (cùng bản đang đóng gói), `--disable-everything`, chỉ bật demuxer/decoder/parser theo `AUDIO_EXTENSIONS`, bộ lọc `ebur128`/`aresample`/`aformat`/`atrim`, đầu ra `f32le` và giao thức `file`/`pipe`. Tùy chọn `--with-test-encoders` thêm flac/aac/libmp3lame/libvorbis/libopus mà `cargo test` cần để tạo file mẫu. Script in sẵn các bước kiểm tra cần làm sau khi build: giấy phép (LGPL thay cho GPLv3), chạy lại test với bản mới, so LUFS/LRA/true peak, và đóng gói lại với checksum mới | Cần cài MSYS2 và tải mã nguồn FFmpeg, nên chờ quyết định |

`cargo fmt --check`, `clippy -D warnings` (debug + release) và `cargo test --locked` (**50 test**) đều qua.

### ✅ P2 – Đã build FFmpeg tối giản (16/11/2026)

Đã cài MSYS2 (gói winget chính thức `MSYS2.MSYS2` 20260927; winget xác minh hash của bộ cài) cùng toolchain MINGW64 (gcc 16.2, nasm, pkgconf), rồi chạy `scripts/build-ffmpeg-audio.sh` với mã nguồn FFmpeg **n9.0.1**, đúng bản đang đóng gói.

Các lỗi trong script nháp, phát hiện khi chạy thật và đã sửa:
- `configure` của FFmpeg không chạy được với đường dẫn có dấu cách: thư mục build chuyển sang `~/vt-ffmpeg-audio` của MSYS2, rồi copy kết quả về `target/ffmpeg-audio/`.
- `pkgconf` phải là bản `mingw-w64-x86_64-pkgconf`; `configure` còn cần `diffutils`.
- FFmpeg 9 đã bỏ `libpostproc`, nên `--disable-postproc` không còn tồn tại.
- `libmp3lame.a` của MSYS2 cần `libmpg123` khi link tĩnh.
- Tên thành phần không trùng tên định dạng: muxer cho `-f f32le` tên là `pcm_f32le`; `.mka` cần muxer `matroska_audio`.
- **`configure` lặng lẽ bỏ qua tên thành phần không tồn tại.** Script giờ đối chiếu từng thành phần với `config_components.h` và dừng nếu có thành phần chưa bật. Chính bước này đã bắt được hai tên mà tôi đổi nhầm (`shorten` → `shn`, `atrac3p` → `atrac3plus`, đều sai) và đã hoàn tác. `abuffer`/`abuffersink` luôn có sẵn, không có công tắc riêng.

Hai biến thể, cả hai đều link tĩnh và chỉ phụ thuộc DLL hệ thống của Windows (`KERNEL32`, `msvcrt`, `bcrypt`, `SHELL32`):

| | Bản đầy đủ đang đóng gói | **Runtime** `target/ffmpeg-audio/bin` | Test `target/ffmpeg-audio/bin-test` |
|---|---:|---:|---:|
| ffmpeg.exe | 222 MB | **4,4 MB** | 6,8 MB |
| ffprobe.exe | 222 MB | **4,2 MB** | 6,5 MB |
| Giấy phép | GPLv3 | **LGPL-2.1** (thuần FFmpeg) | LGPL-2.1 + libmp3lame (LGPL), libvorbis/libopus (BSD) |
| Encoder | rất nhiều | chỉ `pcm_f32le` | + flac, aac, libmp3lame, libvorbis, libopus, pcm_s16/24/32le |
| Dùng cho | — | **đóng gói phát hành** | chỉ `cargo test` (tạo file mẫu) |

Kiểm chứng:
- **50/50 test qua** khi chạy với bản test (`VT_AUDIO_BACKEND_DIR=…/bin-test`), gồm LUFS/true peak so với thư viện Rust độc lập, LRA theo ca chuẩn EBU, 8 kênh, chọn stream, hủy giữa chừng, giải mã FLAC/MP3/AAC/Vorbis/Opus.
- **So với bản đầy đủ trên 4 file** (FLAC sine 5 phút, FLAC 24-bit nhiễu hồng có mức thay đổi, MP3 192k, AAC 256k): cả bản runtime lẫn bản test cho **64/64 giá trị giống hệt** (LUFS, LRA, true peak, peak/RMS/DC/mẫu gần đỉnh từng kênh, tương quan, băng thông, lưới 16 bit, số cảnh báo), và **4/4 ảnh phổ PNG trùng từng byte**, nghĩa là PCM giải mã ra hoàn toàn như nhau.

Thời gian:
- Kiểm checksum lần đầu sau khi cài (hash 2 binary): 1,78 s → **0,087 s** (đo bằng `sha256sum`).
- Mỗi lần khởi tạo tiến trình (`-version`): 66–68 → **36–38 ms**; app khởi tạo 3 tiến trình cho mỗi file.
- Giải mã thuần: nhanh hơn khoảng 10% (388–434 → 344–394 ms).
- Lượt đo sâu (ebur128) và tổng thời gian khi file đã nằm trong bộ nhớ đệm: **ngang nhau**, chênh lệch nằm trong mức dao động đo.
- Lần chạy "lạnh" (nạp binary từ đĩa ngay sau khi khởi động máy) **chưa đo được**: muốn đo phải xóa bộ nhớ đệm file của hệ điều hành. Lượng dữ liệu phải đọc giảm từ 444 MB xuống 8,6 MB, nên mức 11–15 s ghi nhận trước đây dự kiến giảm mạnh, nhưng đây là ước tính.

### ✅ Đã thay bản tối giản vào `tools/` (16/11/2026)

| Việc | Chi tiết |
|---|---|
| Cất bản đầy đủ | `tools\ffmpeg.exe`, `ffprobe.exe`, `LICENSE-FFmpeg.txt` (GPLv3) và `checksums.json` cũ được **chuyển** (không xóa) sang `tools\backup-full-9.0.1-gyan\` |
| Cài bản runtime | `ffmpeg.exe` (4,4 MB), `ffprobe.exe` (4,2 MB), `LICENSE-FFmpeg.txt` (LGPL-2.1) chép từ `target\ffmpeg-audio\bin` vào `tools\` |
| Bản test | Chuyển sang `tools\test-backend\` (ngoài `target\`, nên `cargo clean` không xóa). Script build giờ ghi bản test thẳng vào đó. `build.ps1` tự đặt `VT_AUDIO_BACKEND_DIR` tới thư mục này khi chạy `cargo test` (trừ khi người chạy đã đặt sẵn), và báo lỗi rõ nếu thiếu |
| `.gitignore` | Thêm `/tools/test-backend/` và `/tools/backup-*/` |
| `checksums.json` ở gốc | Cập nhật hash của hai mục `tools\…` (giữ nguyên hai mục exe), ghi dạng UTF-8 không BOM như file gốc. **Không chạy `package.ps1`**: script này build lại release rồi tạo zip, bộ cài và zip mã nguồn trong `dist\`, và chỉ ghi checksum cho gói chứ không ghi file ở gốc |
| Giấy phép | Viết lại phần FFmpeg trong `THIRD_PARTY_NOTICES.md`: tag và commit nguồn, cấu hình, LGPL-2.1+, cách cung cấp nguồn tương ứng, bản test không phát hành, bản cũ đã cất. `README.md`: cập nhật thứ tự tìm backend, cảnh báo backend ngoài, `backend-verified.json`, test backend và giấy phép |

Lỗi có sẵn phát hiện thêm khi làm việc này:
- **`package.ps1` ghi `checksums.json` của gói phát hành kèm BOM** (`Set-Content -Encoding utf8` của PowerShell 5.1), mà `serde_json` không đọc được BOM. Như vậy app trong gói portable/bộ cài có thể không tìm được backend. Đã sửa ở phía app: `verify_bundled` bỏ BOM trước khi parse. Đã thử với một manifest có BOM: app nhận diện đúng là backend đóng gói; sửa một ký tự trong hash thì app báo đúng lỗi "Checksum ffmpeg.exe khác manifest".

Kiểm chứng sau khi thay: `cargo fmt --check`, `clippy -D warnings`, `cargo test --locked` (**50/50**, chạy với `tools\test-backend` giống `build.ps1`). `vt-audio-check-cli.exe` ở gốc (bản build cũ, cùng mã kiểm backend với GUI) qua được bước kiểm SHA-256 với `tools\` mới, nhận `ffmpeg version n9.0.1`, và cho LUFS/true peak trùng bản đầy đủ.

### ✅ Build lại bản release (16/11/2026)

- `toolchain-version.txt`: `rustc 1.98.1` → `rustc 1.99.1`, bản đang cài trên máy.
- `build.ps1` chạy trọn vẹn: `cargo fmt --check`, `clippy -D warnings`, `cargo test` (**50/50**, tự trỏ vào `tools\test-backend`), build release CRT tĩnh cho `x86_64-pc-windows-msvc` (2 phút 57 giây), rồi chép `VT Audio Check.exe` (10,5 MB) và `vt-audio-check-cli.exe` (2,8 MB) ra thư mục gốc.
- `checksums.json` ở gốc: cập nhật hash của cả 4 binary (UTF-8 không BOM).
- Lưu ý: chạy `build.ps1` với chuyển hướng `*>` bên trong PowerShell 5.1 sẽ làm script dừng ngay ở dòng stderr bình thường đầu tiên của cargo, vì script đặt `$ErrorActionPreference = 'Stop'`. Hãy chạy trực tiếp, hoặc chuyển hướng từ `cmd`.

Kiểm tra bản mới ở gốc:
- CLI `backend`: `source: bundled`, kiểm checksum qua.
- CLI phân tích hai file: `--jobs 2` mất 2,38 s, so với `--jobs 1` là 3,19 s.
- Một file 5 phút: khoảng 2,0–2,4 s ở lần đo này. Bản `target\release` chạy xen kẽ cũng cho 2,0–2,3 s, nên đây là do trạng thái máy lúc đo, không phải do bản build (lượt đo trước được 1,63 s).
- GUI: mở được, cửa sổ phản hồi, khoảng 126 MB RAM khi chưa mở file, đóng sạch với mã thoát 0.

### ✅ Đóng gói lại bằng `package.ps1` (16/11/2026)

| File | Trước (31/10) | Sau | SHA-256 |
|---|---:|---:|---|
| `VT-Audio-Check-0.2.0-Setup.exe` | 120,8 MB | **5,6 MB** | `BA0B3DC4CB7B0B351900C8ACC6B948E1727DC16D598C1558D6C880A19492DE35` |
| `VT-Audio-Check-0.2.0-Windows-x64.zip` | 183,4 MB | **11,6 MB** | `363057535912D17F31B048F6B26D16A06A1D4D1DC902442AC934C6D8384D8933` |
| `VT-Audio-Check-0.2.0-Source.zip` | 6,0 MB | 6,0 MB | `1C05D2ED14144E05FC4CCE45E32BEE83C537CA3A9CB82EC6DED601534BF4D67D` |

Quá trình:
- `dist\` cũ được **chuyển** sang `dist-backup-2026-10-31\` (đã thêm vào `.gitignore`), không xóa. Lý do: `package.ps1` tạo `Source.zip` bằng `7z a` ghi đè lên file cũ (lệnh này chỉ thêm/cập nhật file, không loại file đã bị xóa khỏi dự án), và thư mục `portable\licenses` cũng chỉ được ghi thêm, nên gói mới sẽ lẫn file cũ. Hai file `RELEASE-SHA256.json` và `INSTALLER-OPTIMIZATION.json` trong bản cũ không phải do `package.ps1` sinh ra; chúng vẫn ở thư mục sao lưu, và gói mới không có.
- Lượt đầu dừng ở bước kê khai dependency: `cargo metadata --offline` cần mã nguồn của mọi crate trong lock, kể cả crate chỉ dành cho Linux/macOS (`alsa`…). Đã chạy `cargo fetch --locked` rồi chạy lại. **`package.ps1` vẫn trả mã thoát 0 dù đã dừng vì lỗi**, nên cần đọc log thay vì tin vào mã thoát.
- Rà tài liệu đi kèm gói thì thấy vẫn mô tả bản cũ, và đã sửa: `HUONG_DAN.html` (câu “Bản FFmpeg đi kèm sử dụng GPL” → LGPL 2.1+, nguồn là tag `n9.0.1` cùng script build; file này được nhúng vào GUI qua `include_str!`, nên exe đã được build lại) và `VERIFICATION.md` (toolchain 1.99.1, realfft, FFmpeg tối giản). Sau đó đóng gói lại.
- `checksums.json` ở gốc được cập nhật theo exe build lại, và giờ trùng hoàn toàn với `dist\portable\checksums.json`.

Kiểm tra gói:
- **Portable zip** (giải nén vào một thư mục mới): có `tools\ffmpeg.exe` 4,4 MB, `ffprobe.exe` 4,2 MB, `LICENSE-FFmpeg.txt` (LGPL); không có `test-backend` hay thư mục sao lưu; 291 thư mục giấy phép của dependency, gồm `realfft-3.5.1`. CLI báo `source: bundled`: **manifest của gói có BOM nhưng vẫn qua kiểm checksum**, xác nhận bản sửa BOM ở lượt trước. Chế độ portable ghi dữ liệu vào `data\` cạnh exe. Phân tích ra LUFS −17,9 / −18,0 như các lần đo trước.
- **Bộ cài**: đã liệt kê nội dung bằng 7-Zip (có exe mới, `checksums.json`, FFmpeg và giấy phép mới). **Chưa chạy thử cài đặt**, vì sẽ cài thật vào máy (thư mục chương trình, shortcut, registry).

Còn lại:
- Chưa chạy thử bộ cài, và chưa thử gói trên một máy Windows sạch.
- Chưa thử tay các luồng GUI: batch song song, nghe thử, kéo thả nhiều thư mục, đổi dải màu.

---

## 5. Đề xuất tính năng mới

### Ưu tiên cao (bổ trợ trực tiếp cho mục tiêu “kiểm tra file nhạc”)
1. **Con trỏ phát (playhead) trên phổ** và click-để-nghe tại vị trí bất kỳ; phím tắt Space/←/→.
2. **Đánh dấu vùng clipping/true-peak trên phổ và dạng sóng**: hiện chỉ có tổng số mẫu gần đỉnh; nên lưu các khoảng thời gian (như silence/imbalance đang làm) để nhảy tới.
3. **Short-term / momentary loudness theo thời gian** (đã có framelog của `ebur128`, chỉ cần bật và parse) — vẽ đường LUFS-S dưới phổ; thêm PLR/PSR.
4. **Bảng tổng hợp batch**: lưới sắp xếp/lọc theo LUFS, true peak, codec, sample rate, số finding; xuất CSV đầy đủ cột hơn (LRA, peak từng kênh, bandwidth).
5. **So sánh A/B có đồng bộ thời gian**: căn theo cross-correlation, phổ hiệu (difference spectrogram), chuyển nghe A/B tức thì cùng vị trí, khớp loudness.
6. **Kiểm tra toàn vẹn**: đối chiếu MD5 nhúng của FLAC (`ffmpeg -f md5`/`flac -t`), CRC của WavPack/APE, AccurateRip/CUETools cho bản rip CD.

### Ưu tiên trung bình
7. **Spectrum analyzer tức thời** + spectrogram cuộn khi nghe thử.
8. **Đọc tag và ảnh bìa** (artist/album/ReplayGain có sẵn trong `ffprobe -show_format`), cảnh báo ReplayGain khác với LUFS đo được.
9. **Hồ sơ ngưỡng (preset)**: Streaming (−14 LUFS, −1 dBTP), Broadcast EBU R128 (−23 LUFS), Podcast (−16 LUFS), CD master… với đánh giá Đạt/Không đạt theo từng chuẩn.
10. **Phát hiện thêm**: inter-sample clipping theo vùng, dropout dạng sample lặp (“stuck samples”), pre-echo/khoảng cắt MP3 (tìm encoder delay), dải tần tối đa theo thời gian (không chỉ trung bình), phát hiện “fake stereo” theo dải tần.
11. **Watch folder trong GUI** (CLI đã có) + thông báo Windows khi batch xong.
12. **Lịch sử có tìm kiếm/lọc** và xem lại không cần file nguồn (đã có một phần), xuất lịch sử ra CSV.

### Nâng cao
13. Bảng màu phổ tùy chọn (Inferno/Viridis/thang xám, chế độ cho người mù màu) và trục Mel/Bark.
14. Xuất PDF báo cáo; báo cáo HTML có nhúng ảnh phổ (base64) để gửi một file duy nhất.
15. Kéo thả từ Explorer vào icon / tích hợp menu chuột phải “Kiểm tra bằng VT Audio Check”.
16. Plugin dòng lệnh xuất JSON Lines để tích hợp CI cho studio/label.

---

## 6. Lộ trình gợi ý

| Giai đoạn | Nội dung | Lợi ích |
|---|---|---|
| 1 (nhanh, ít rủi ro) | B1 + test hồi quy, B2, B4, B5, B6, P6, B8 (tô màu lại cục bộ) | Sửa sai số hiển thị phổ, bỏ các thao tác giải mã thừa |
| 2 | P2, P3, P5, B3, B12 | Mở app/cache nhanh hơn, UI không giật |
| 3 | P1, B10, B11, P4 | Thời gian mỗi file −35–40%, batch nhân 2–4 lần |
| 4 | Tính năng 1–6 | Nâng giá trị kiểm định chuyên sâu |

---

## Phụ lục — Cách tái hiện số đo

- File thử: `ffmpeg -f lavfi -i "sine=f=1000:d=300:r=44100" -ac 2 -c:a flac five.flac`
- CLI: `vt-audio-check-cli.exe analyze five.flac --out <thư mục> --force` (đặt `VT_AUDIO_DATA_DIR` sang thư mục tạm).
- Benchmark nội bộ: crate tạm phụ thuộc `vt-audio-check` (path), đo `Spectrogram::push`, `snapshot`, `Meter::push`, `Backend::pcm` (no-op / phổ / deep) và phép thử B1 (N so với N+1 mẫu với `duration = 300 s`).
- Bộ test có sẵn: `cargo test --locked` — tất cả đều qua.
