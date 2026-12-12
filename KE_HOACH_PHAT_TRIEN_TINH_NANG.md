# Kế hoạch phát triển tính năng — VT Audio Check

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Bổ sung 17 tính năng còn thiếu: quản lý nhiều file, phân tích chuyên sâu hơn cho người chơi nhạc, và hoàn thiện để phát hành 1.0.

**Architecture:** Giữ cấu trúc hiện tại. Mọi logic tính toán đặt ở module mới trong thư viện (`src/*.rs`, khai báo trong `lib.rs`) để test được không cần GUI; phần GUI (`main.rs`, `extras.rs`, `features.rs`, `ui/`) chỉ gọi vào. Trường dữ liệu mới luôn có `#[serde(default)]` để cache, lịch sử, cấu hình cũ vẫn đọc được.

**Tech Stack:** Rust 2024 (rustc 1.99.1), eframe/egui 0.37.0, rodio 0.23 (cpal 0.18), FFmpeg 9.0.1 tối giản.

**Spec:** Phân tích tính năng còn thiếu (10/12/2026). Bối cảnh: `README.md`.

## Global Constraints

- Phân tích chạy hoàn toàn trên máy. Ngoại lệ duy nhất: kiểm tra bản mới (Task 16), **mặc định tắt**.
- Không bao giờ sửa, đổi tên hay xóa file nhạc của người dùng.
- Ngoài phạm vi: chuyển đổi định dạng, normalize, chỉnh sửa âm thanh, nhận diện bài hát, cloud sync.
- Mọi chuỗi giao diện mới có đủ tiếng Việt và tiếng Anh (`t()` trong `i18n.rs` hoặc `if en { .. } else { .. }`).
- Giới hạn phiên giữ nguyên: `MAX_ENTRIES = 1000`.
- Không đọc đĩa hoặc chạy FFmpeg trên luồng giao diện.
- Đổi cách đo hoặc thêm số đo vào `DeepResult` thì phải đổi `ANALYSIS_REVISION` trong `config.rs`.
- Cột CSV mới chỉ thêm vào **cuối**, không đổi thứ tự cột cũ.
- Mỗi task kết thúc bằng ba lệnh sau đều qua, rồi mới commit:

```powershell
$env:VT_AUDIO_BACKEND_DIR = "$PWD\tools\test-backend"; $env:VT_AUDIO_DATA_DIR = "$PWD\target\test-profile"
```

```powershell
cargo fmt --check; cargo clippy --all-targets --locked -- -D warnings; cargo test --locked
```

## Review Focus

1. Gỡ file đang được phân tích, đang so sánh A/B hoặc đang chạy kiểm tra toàn vẹn: không crash, kết quả không gắn nhầm sang file khác (Task 4).
2. Đường dẫn có dấu cách, dấu phẩy, tiếng Việt, tiền tố `\\?\`: "Mở thư mục chứa" vẫn chọn đúng file (Task 5).
3. `settings.json`, cache, lịch sử của bản 0.2.1: đọc được, không mất cấu hình (Task 7, 8).
4. File CUE có BOM, không phải UTF-8, hoặc trỏ `FILE` ra ngoài thư mục: đọc được hoặc báo lỗi rõ, không mở file ngoài thư mục (Task 10).
5. File im lặng hoặc quá ngắn: DR hiện "–", không kéo lệch số trung bình của album (Task 8, 9).

---

## Tổng quan

| GĐ | Phiên bản | Task | Nội dung | Công sức |
|---|---|---|---|---|
| 0 | — | 0 | Đưa dự án vào git | Nhỏ |
| 1 | 0.3.0 | 1 | Cột kết luận thật/giả trong CSV | Nhỏ |
| 1 | 0.3.0 | 2 | Cột "Nguồn" trong Bảng tổng hợp | Nhỏ |
| 1 | 0.3.0 | 3 | Lọc danh sách theo kết luận | Nhỏ |
| 1 | 0.3.0 | 4 | Gỡ file / xóa danh sách | Vừa |
| 1 | 0.3.0 | 5 | Menu chuột phải | Nhỏ |
| 1 | 0.3.0 | 6 | Phím ↑/↓ chuyển file, Delete gỡ file | Nhỏ |
| 2 | 0.4.0 | 7 | Hồ sơ chuẩn tự tạo | Vừa |
| 2 | 0.4.0 | 8 | Điểm DR | Vừa |
| 2 | 0.4.0 | 9 | Kiểm tra theo album | Lớn |
| 2 | 0.4.0 | 10 | File CUE | Lớn |
| 2 | 0.4.0 | 11 | Tìm bài trùng | Vừa |
| 2 | 0.4.0 | 12 | Dò lossless giả chính xác hơn | Lớn, **rủi ro cao** |
| 3 | 1.0.0 | 13 | Báo cáo tiếng Anh | Vừa |
| 3 | 1.0.0 | 14 | Chọn thiết bị phát | Nhỏ |
| 3 | 1.0.0 | 15 | Chép ảnh phổ vào clipboard | Nhỏ |
| 3 | 1.0.0 | 16 | Báo có bản mới | Vừa |
| 3 | 1.0.0 | 17 | Ký số, thử máy sạch, phát hành | Vừa |

**Phụ thuộc:** 1 → 2 → 3 → 4 → 5 → 6. Task 9 cần 8. Task 11 cần 1. Các task còn lại độc lập.

**Cần bạn chuẩn bị:**

| Task | Cần gì |
|---|---|
| 12 | Ít nhất 30 bài lossless **thật** thuộc nhiều thể loại (rip CD của chính bạn) |
| 16 | Một địa chỉ web đặt file `version.json` (ví dụ trên vppdangngoan.shop) |
| 17 | Chứng chỉ ký mã (mua, có phí hằng năm) và một máy Windows sạch hoặc máy ảo |

---

# Giai đoạn 0

### Task 0: Đưa dự án vào git

**Files:** Create: `.git/` (qua `git init`). `.gitignore` đã có sẵn.

- [ ] **Step 1:** `git init`
- [ ] **Step 2:** `git add -A` rồi `git status`. Kết quả phải **không** có `.exe`, `target/`, `dist/`, `tools/test-backend/`, `tools/backup-*/`. Nếu có thư mục lớn lọt vào (`dist-backup-*`, `tools/build/`), bổ sung `.gitignore`.
- [ ] **Step 3:** Chạy ba lệnh kiểm tra ở Global Constraints. Expected: tất cả qua. Đây là mốc gốc; nếu có lỗi, sửa trước khi làm tiếp.
- [ ] **Step 4:** `git commit -m "chore: baseline 0.2.1"`

---

# Giai đoạn 1 — Làm việc với nhiều file (0.3.0)

### Task 1: Cột kết luận thật/giả trong CSV

**Files:**
- Modify: `src/assessment.rs` (cạnh `VerdictLevel`)
- Modify: `src/report.rs` (`CSV_EXTRA_HEADER`, `csv_extra`)
- Test: `tests/features.rs`

**Interfaces:**
- Produces: `pub fn verdict_level(report: &Report) -> Option<VerdictLevel>` — `None` khi `report.deep` là `None`, ngược lại là `source_verdict(report, false).level`.
- Produces: `VerdictLevel::code(self) -> &'static str` — cùng chuỗi snake_case như serde (`likely_fake`, `fake_hi_res`…).

- [ ] **Step 1: Viết test**

```rust
#[test]
fn csv_ends_with_the_source_verdict_columns() {
    use vt_audio_check::model::{DeepResult, Metadata, Report};
    let meta = Metadata { path: "a.mp3".into(), codec: "mp3".into(), sample_rate: 44100, channels: 2, ..Default::default() };
    let mut done = Report::new(meta.clone(), 4096, "t".into());
    done.deep = Some(DeepResult::default());
    let pending = Report::new(meta, 4096, "t".into());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("r.csv");
    vt_audio_check::report::csv(&path, &[&done, &pending]).unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    let lines: Vec<_> = text.lines().collect();
    assert!(lines[0].ends_with("analyzed_at_unix,source_verdict,source_verdict_label"));
    assert!(lines[1].ends_with("\"lossy\",\"File nén lossy\""));
    assert!(lines[2].ends_with("\"\",\"\""));
}
```

- [ ] **Step 2:** `cargo test --locked csv_ends_with` → FAIL (thiếu cột).
- [ ] **Step 3:** Viết `verdict_level`, `code`; thêm hai giá trị vào cuối `csv_extra`: `code()` và `badge(false)`, rỗng khi `None`.
- [ ] **Step 4:** Chạy lại → PASS.
- [ ] **Step 5:** Commit `feat: add source verdict columns to CSV`

### Task 2: Cột "Nguồn" trong Bảng tổng hợp

**Files:** Modify: `src/assessment.rs`, `src/features.rs` (`Row`, `COLUMNS`, `table_rows`, `table_ui`)

**Interfaces:**
- Consumes: `verdict_level` (Task 1).
- Produces: `VerdictLevel::rank(self) -> u8`: `LikelyGenuine` 0, `Lossy` 1, `Unknown` 2, `Suspicious` 3, `FakeHiRes` 4, `LikelyFake` 5.

- [ ] **Step 1:** Test trong `assessment.rs`: `rank()` của sáu mức tăng đúng thứ tự trên.
- [ ] **Step 2:** Chạy → FAIL.
- [ ] **Step 3:** Viết `rank`. Thêm `Row.source: Option<VerdictLevel>`, cột thứ 12 `("Nguồn", "Source", 110.)`, sắp xếp theo `rank` (`None` xếp thấp nhất). Chữ là `badge(en)`, màu lấy từ `verdict_color` (`src/ui/views/source_verdict.rs`).
- [ ] **Step 4:** Chạy test → PASS. Mở app với `fixtures/source-detection`, mở Bảng tổng hợp, bấm cột "Nguồn": file "Lossless giả" lên đầu khi sắp giảm dần.
- [ ] **Step 5:** Commit `feat: show source verdict in batch table`

### Task 3: Lọc danh sách theo kết luận

**Files:**
- Create: `src/library.rs`; Modify: `src/lib.rs`
- Modify: `src/main.rs` (`Entry`, `App.only_warnings`, `sidebar`), `src/extras.rs` (chỗ gán `report` khi nạp lịch sử), `src/ui/views/tape_vault.rs`

**Interfaces:**
- Produces:

```rust
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListFilter { #[default] All, Warnings, Verdict(VerdictLevel) }
pub fn matches(filter: ListFilter, query: &str, name: &str, warnings: bool, verdict: Option<VerdictLevel>) -> bool;
```

- Produces: `Entry.verdict: Option<VerdictLevel>`, cập nhật ở **mọi** chỗ gán `entry.report` (tính một lần, không tính lại mỗi khung hình).

- [ ] **Step 1: Viết test** trong `library.rs`

```rust
#[test]
fn filter_combines_name_query_and_category() {
    use VerdictLevel::*;
    let f = ListFilter::Verdict(LikelyFake);
    assert!(matches(f, "", "a.flac", false, Some(LikelyFake)));
    assert!(!matches(f, "", "a.flac", true, Some(LikelyGenuine)));
    assert!(!matches(f, "", "a.flac", false, None));
    assert!(matches(ListFilter::All, "BÀI", "bài hát.flac", false, None));
    assert!(!matches(ListFilter::Warnings, "", "a.flac", false, None));
}
```

- [ ] **Step 2:** Chạy → FAIL.
- [ ] **Step 3:** Viết `matches` (so tên không phân biệt hoa thường). Thay công tắc "Chỉ file cần kiểm tra" bằng ComboBox: Tất cả / Cần kiểm tra / từng `badge(en)`.
- [ ] **Step 4:** Chạy → PASS. Thử tay: chọn "Lossless giả" trên thư mục fixtures chỉ còn các file giả.
- [ ] **Step 5:** Commit `feat: filter file list by source verdict`

### Task 4: Gỡ file khỏi danh sách

**Files:** Modify: `src/library.rs`, `src/main.rs`, `src/features.rs`, `src/extras.rs`, `src/ui/views/tape_vault.rs`

**Interfaces:**
- Produces: `pub fn remap_index(index: usize, removed: &std::collections::BTreeSet<usize>) -> Option<usize>`
- Produces: `App::remove_entries(&mut self, removed: BTreeSet<usize>)`
- Produces: `enum VaultAction { Select(usize), Remove(usize), ClearAll }` — `render_tape_vault` trả `Option<VaultAction>` thay cho callback `on_select`.

- [ ] **Step 1: Viết test**

```rust
#[test]
fn indices_shift_past_removed_entries() {
    let removed = std::collections::BTreeSet::from([1, 3]);
    assert_eq!(remap_index(0, &removed), Some(0));
    assert_eq!(remap_index(1, &removed), None);
    assert_eq!(remap_index(2, &removed), Some(1));
    assert_eq!(remap_index(4, &removed), Some(2));
}
```

- [ ] **Step 2:** Chạy → FAIL.
- [ ] **Step 3:** Viết `remap_index`.
- [ ] **Step 4:** Viết `remove_entries`. Mọi trường giữ chỉ số entry phải được ánh xạ lại hoặc hủy: `selected`, `compare`, `jobs[].index`, `detail_job.index`, `preview_loads[].0`, `integrity_job.0`, `detail_stat`. Job của file bị gỡ: đặt `cancel`, bỏ khỏi `jobs`. Sau đó cập nhật `prefs.recent_files`, dừng phát, và chọn file kế tiếp bằng `select()`. Danh sách rỗng thì `selected = 0` và **không** gọi `select()`.
- [ ] **Step 5:** Thêm nút ✕ khi rê chuột lên thẻ file và nút "Xóa danh sách" (hỏi xác nhận, ghi rõ "File trên ổ đĩa không bị xóa").
- [ ] **Step 6:** Test PASS. Thử tay: (a) thêm 10 file, gỡ file đang phân tích; (b) gỡ file đứng trước file đang chọn; (c) gỡ file B đang so sánh; (d) xóa cả danh sách khi đang nghe.
- [ ] **Step 7:** Commit `feat: remove files from the queue`

### Task 5: Menu chuột phải

**Files:** Modify: `src/shell.rs`, `src/main.rs`, `src/ui/views/tape_vault.rs`

**Interfaces:**
- Consumes: `VaultAction` (Task 4), thêm `Reveal(usize)`, `CopyPath(usize)`, `Reanalyze(usize)`.
- Produces: `pub fn display_path(path: &Path) -> String` (bỏ tiền tố `\\?\`; `\\?\UNC\` thành `\\`), `pub fn reveal(path: &Path) -> Result<()>`.

- [ ] **Step 1: Viết test**

```rust
#[test]
fn verbatim_prefixes_are_removed_for_explorer() {
    use std::path::Path;
    assert_eq!(display_path(Path::new(r"\\?\D:\Nhạc, hay\bài 1.flac")), r"D:\Nhạc, hay\bài 1.flac");
    assert_eq!(display_path(Path::new(r"\\?\UNC\nas\music\a.flac")), r"\\nas\music\a.flac");
    assert_eq!(display_path(Path::new(r"D:\a.flac")), r"D:\a.flac");
}
```

- [ ] **Step 2:** Chạy → FAIL.
- [ ] **Step 3:** Viết `display_path`; `reveal` gọi `explorer.exe` với `raw_arg` dạng `/select,"<display_path>"`.
- [ ] **Step 4:** Gắn `response.context_menu` trên thẻ file: Mở thư mục chứa · Chép đường dẫn (`ctx.copy_text`) · Phân tích lại (`done = false`, `force = true`) · Gỡ khỏi danh sách. File lịch sử không còn trên đĩa thì làm mờ hai mục đầu và "Phân tích lại".
- [ ] **Step 5:** Test PASS; thử tay với file có dấu cách và tên tiếng Việt.
- [ ] **Step 6:** Commit `feat: context menu on file list`

### Task 6: Phím ↑/↓ và Delete

**Files:** Modify: `src/library.rs`, `src/features.rs` (`handle_keys`), `src/main.rs`

**Interfaces:**
- Consumes: `matches` (Task 3), `remove_entries` (Task 4).
- Produces: `pub fn step_selection(visible: &[usize], current: usize, delta: isize) -> Option<usize>`; `App::visible_entries(&self) -> Vec<usize>` (dùng chung cho `sidebar` và phím).

- [ ] **Step 1: Viết test**

```rust
#[test]
fn arrow_keys_walk_only_visible_rows_and_stop_at_ends() {
    let v = [2, 5, 9];
    assert_eq!(step_selection(&v, 5, 1), Some(9));
    assert_eq!(step_selection(&v, 9, 1), Some(9));
    assert_eq!(step_selection(&v, 2, -1), Some(2));
    assert_eq!(step_selection(&v, 4, 1), Some(2));
    assert_eq!(step_selection(&[], 0, 1), None);
}
```

- [ ] **Step 2:** Chạy → FAIL.
- [ ] **Step 3:** Viết hàm. Trong `handle_keys`, xử lý ↑/↓/Delete **trước** điều kiện `self.tab == 1` để phím chạy ở mọi tab; vẫn bỏ qua khi đang gõ chữ. Danh sách phải tự cuộn tới thẻ được chọn.
- [ ] **Step 4:** Test PASS; thử tay.
- [ ] **Step 5:** Commit `feat: keyboard navigation in file list`. Nâng `Cargo.toml` lên `0.3.0`, cập nhật bảng chức năng trong `README.md`, chạy `./build.ps1`.

---

# Giai đoạn 2 — Phân tích chuyên sâu (0.4.0)

### Task 7: Hồ sơ chuẩn tự tạo

**Files:** Modify: `src/profiles.rs`, `src/config.rs`, `src/report.rs` (vòng lặp `PROFILES`), `src/extras.rs` (tab Ngưỡng), CLI

**Interfaces:**
- Produces: `#[derive(Clone, Serialize, Deserialize, PartialEq)] pub struct CustomProfile { pub id: String, pub name: String, pub target_lufs: Option<(f64, f64)>, pub max_true_peak: f64, pub no_clipping: bool }`
- Produces: `Settings.custom_profiles: Vec<CustomProfile>` (`#[serde(default)]`, tối đa 16)
- Produces: `profiles::set_custom(list: &[CustomProfile])`, `profiles::all() -> Vec<&'static Profile>`; `profiles::find(id)` giữ nguyên chữ ký và tìm cả hồ sơ tự tạo.

Cách làm: `set_custom` chuyển mỗi mục thành `Profile` bằng `Box::leak` và giữ trong `RwLock`; không đổi gì nếu danh sách giống lần trước. Nhờ vậy mọi chữ ký dùng `&'static Profile` không phải sửa.

- [ ] **Step 1:** Test: (a) `Settings` với một hồ sơ `custom-1` và `profile = "custom-1"`, sau `sanitize()` vẫn là `custom-1`; (b) `profile = "custom-9"` không tồn tại thì về `streaming`; (c) JSON `{}` đọc ra `custom_profiles` rỗng; (d) `evaluate` với hồ sơ −18 ± 1 cho `pass = Some(false)` khi LUFS = −14.
- [ ] **Step 2:** Chạy → FAIL.
- [ ] **Step 3:** Viết phần lõi. `sanitize` gọi `set_custom` trước khi kiểm `profile`; kẹp target −40..0, dung sai 0,1..5, true peak −9..0; tên rỗng đặt "Hồ sơ N".
- [ ] **Step 4:** Test PASS.
- [ ] **Step 5:** Giao diện: nút Thêm / Sửa / Xóa hồ sơ trong Cấu hình. Combo chọn hồ sơ và bảng HTML dùng `profiles::all()`.
- [ ] **Step 6:** Commit `feat: user-defined delivery profiles`

### Task 8: Điểm DR

**Files:**
- Create: `src/dr.rs`; Modify: `src/lib.rs`, `src/model.rs`, `src/worker.rs`, `src/config.rs`, `src/report.rs`, `src/features.rs`, `src/ui/views/rack_metrics.rs`, `src/assessment.rs` (`TERMS`)

**Interfaces:**
- Produces: `pub struct DrResult { pub score: u32, pub per_channel: Vec<f64> }` (Serialize, Deserialize, Clone, Debug)
- Produces: `DrMeter::new(rate: u32, channels: usize)`, `push(&mut self, pcm: &[f32])` (mẫu xen kênh), `finish(self) -> Option<DrResult>`
- Produces: `DeepResult.dr: Option<DrResult>` (`#[serde(default)]`)

Thuật toán (theo cách tính DR14), mỗi kênh:
1. Chia khối 3 giây; bỏ khối cuối nếu thiếu.
2. Mỗi khối: `rms = sqrt(2 · trung bình x²)`, `peak = max |x|`.
3. `rms20` = căn trung bình bình phương của 20% khối có rms lớn nhất (ít nhất 1 khối).
4. `peak2` = đỉnh khối lớn **thứ hai**.
5. `DR = 20·log10(peak2 / rms20)`.

`score` = trung bình các kênh, làm tròn, không âm. Trả `None` khi có dưới 2 khối hoặc mọi kênh có `rms20 < 1e-6`.

- [ ] **Step 1: Viết test**

```rust
fn tone(amp: f32, seconds: usize) -> Vec<f32> {
    (0..44100 * seconds).map(|i| amp * (i as f32 * 2. * std::f32::consts::PI * 1000. / 44100.).sin()).collect()
}
fn score(pcm: &[f32]) -> Option<u32> {
    let mut m = DrMeter::new(44100, 1);
    for chunk in pcm.chunks(997) { m.push(chunk) }
    m.finish().map(|r| r.score)
}
#[test]
fn steady_sine_has_no_dynamic_range() { assert_eq!(score(&tone(0.5, 12)), Some(0)); }
#[test]
fn two_full_scale_spikes_over_a_quiet_sine_give_20() {
    let mut pcm = tone(0.1, 12);
    pcm[10] = 1.0;
    pcm[44100 * 3 + 10] = 1.0;
    assert_eq!(score(&pcm), Some(20));
}
#[test]
fn silence_or_too_short_has_no_score() {
    assert_eq!(score(&vec![0.; 44100 * 12]), None);
    assert_eq!(score(&tone(0.5, 5)), None);
}
```

- [ ] **Step 2:** Chạy → FAIL.
- [ ] **Step 3:** Viết `dr.rs`.
- [ ] **Step 4:** Test PASS.
- [ ] **Step 5:** Gắn `DrMeter` vào lượt đo sâu trong `worker.rs` (cạnh `meter.push`), nối `/ dr-v1` vào `ANALYSIS_REVISION`. Test: `DeepResult` JSON không có trường `dr` vẫn đọc được.
- [ ] **Step 6:** Hiển thị "DR12" ở rack đo, cột "DR" trong bảng, cột `dr_score` cuối CSV (cập nhật test của Task 1), dòng trong HTML, mục giải thích trong `TERMS`. Ghi chú: có thể lệch ±1 so với công cụ DR khác.
- [ ] **Step 7:** Commit `feat: DR dynamic range score`

### Task 9: Kiểm tra theo album

**Files:**
- Create: `src/album.rs`, `src/album_view.rs` (module của bin); Modify: `src/lib.rs`, `src/main.rs`, `src/model.rs`, `src/tags.rs`, `src/config.rs`

**Interfaces:**
- Consumes: `DeepResult.dr` (Task 8), `verdict_level` (Task 1).
- Produces: `Tags.track: Option<u32>`, `Tags.disc: Option<u32>` (`#[serde(default)]`; đọc được dạng `"3"` và `"3/12"`)
- Produces:

```rust
pub struct AlbumSummary {
    pub title: String, pub folder: PathBuf, pub members: Vec<usize>,
    pub loudness_lufs: Option<f64>, pub loudness_spread_lu: Option<f64>, pub dr: Option<u32>,
    pub sample_rates: Vec<u32>, pub bit_depths: Vec<u32>,
    pub missing_tracks: Vec<(u32, u32)>, // (đĩa, số bài)
    pub verdicts: Vec<(VerdictLevel, usize)>,
}
pub fn summarize(reports: &[&Report]) -> Vec<AlbumSummary>;
```

Quy tắc: nhóm theo (thư mục cha, tag album không phân biệt hoa thường; tag rỗng thì dùng tên thư mục). Loudness album = `10·log10(Σ tᵢ·10^(Lᵢ/10) / Σ tᵢ)`, ghi nhãn **"ước tính"**. DR album = trung bình DR các bài có điểm, làm tròn. Thiếu bài = lỗ hổng trong dãy `1..=max` của từng đĩa.

- [ ] **Step 1:** Test: (a) hai bài 100 s, −10 và −20 LUFS → loudness −12,6 ± 0,05, spread 10; (b) bài số 1, 2, 4 → `missing_tracks == [(1, 3)]`; (c) một bài không có LUFS/DR không làm đổi trung bình; (d) cùng tag album ở hai thư mục → hai nhóm; (e) `parse` tag `track = "3/12"` → `Some(3)`.
- [ ] **Step 2:** Chạy → FAIL.
- [ ] **Step 3:** Viết `album.rs` và phần đọc tag; đổi `ANALYSIS_REVISION`.
- [ ] **Step 4:** Test PASS.
- [ ] **Step 5:** Cửa sổ "Album" trên thanh công cụ: mỗi album một thẻ, tô cảnh báo khi lệch sample rate/bit depth, thiếu bài, hoặc có file không phải "Lossless thật". Bấm vào album thì chọn bài đầu. Nút xuất CSV.
- [ ] **Step 6:** Commit `feat: album level checks`

### Task 10: File CUE

**Files:**
- Create: `src/cue.rs`, `tests/cue.rs`; Modify: `src/lib.rs`, `src/extras.rs` (tab Công cụ), CLI

**Interfaces:**
- Produces:

```rust
pub struct CueTrack { pub number: u32, pub title: String, pub performer: String, pub start: f64, pub end: Option<f64> }
pub struct CueSheet { pub title: String, pub performer: String, pub audio_file: String, pub tracks: Vec<CueTrack> }
pub fn parse(bytes: &[u8]) -> anyhow::Result<CueSheet>;
pub fn resolve_audio(cue_path: &Path, sheet: &CueSheet) -> anyhow::Result<PathBuf>;
pub struct TrackResult { pub number: u32, pub title: String, pub deep: DeepResult }
pub fn measure(backend: &Backend, meta: &Metadata, sheet: &CueSheet, rules: &Rules, cancel: &Cancel) -> anyhow::Result<Vec<TrackResult>>;
```

Quy tắc: thời gian `INDEX 01 mm:ss:ff` với 75 frame/giây; `end` của bài = `start` bài sau. Bỏ BOM, giải mã `from_utf8_lossy`. `resolve_audio` chỉ nhận tên file nằm cùng thư mục (từ chối đường dẫn tuyệt đối, `..`, dấu phân cách). Bản đầu chỉ hỗ trợ **một** `FILE` mỗi CUE; nhiều hơn thì báo lỗi rõ.

- [ ] **Step 1:** Test parse: CUE hai bài với `INDEX 01 03:25:37` → `start == 205.0 + 37.0/75.0`; có BOM và byte không phải UTF-8 trong tiêu đề vẫn đọc được; không có `TRACK` → `Err`.
- [ ] **Step 2:** Test an toàn: `FILE "..\\x.flac"` và `FILE "C:\\x.flac"` → `resolve_audio` trả `Err`.
- [ ] **Step 3:** Chạy → FAIL. Viết `parse`, `resolve_audio` → PASS.
- [ ] **Step 4:** Test tích hợp trong `tests/cue.rs`: tạo WAV 20 s (10 s biên độ 0,5 rồi 10 s biên độ 0,05), CUE hai bài; `measure` trả hai kết quả có LUFS lệch nhau 20 ± 1 LU.
- [ ] **Step 5:** Viết `measure` bằng `Backend::pcm_decode` với `region` và `deep: true`, dùng `Meter` + `DrMeter` → PASS.
- [ ] **Step 6:** GUI: khi file đang chọn có `.cue` cùng tên, tab Công cụ hiện nút "Phân tích từng bài (CUE)" chạy ở luồng nền, kết quả là bảng. CLI: `cue "album.cue" --out <thư mục>` xuất CSV.
- [ ] **Step 7:** Commit `feat: per-track analysis from CUE sheets`

### Task 11: Tìm bài trùng

**Files:** Create: `src/duplicates.rs`, `src/duplicates_view.rs`; Modify: `src/lib.rs`, `src/main.rs`

**Interfaces:**
- Consumes: `verdict_level`, `VerdictLevel::rank`.
- Produces: `pub struct DuplicateGroup { pub members: Vec<usize>, pub best: usize }`, `pub fn find(reports: &[&Report]) -> Vec<DuplicateGroup>`

Quy tắc: coi là **có thể trùng** khi (nghệ sĩ, tên bài) đã chuẩn hóa giống nhau, hoặc không có tag thì tên file đã bỏ số thứ tự đầu giống nhau; **và** thời lượng lệch ≤ 2 s. Chọn `best` theo thứ tự: codec lossless trước lossy → `rank` thấp hơn → bit depth cao hơn → sample rate cao hơn → bitrate cao hơn.

- [ ] **Step 1:** Test: (a) FLAC thật và MP3 cùng bài → một nhóm, `best` là FLAC; (b) FLAC "Lossless giả" 24/96 và FLAC thật 16/44 → `best` là bản thật; (c) cùng tên, lệch 30 s (bản live) → không gộp; (d) `01 - Song.flac` và `Song.mp3` không tag → gộp.
- [ ] **Step 2:** Chạy → FAIL. **Step 3:** Viết `find` → PASS.
- [ ] **Step 4:** Cửa sổ "Bài trùng": từng nhóm, đánh dấu "Nên giữ", có Mở thư mục chứa (Task 5). **Không** có nút xóa file.
- [ ] **Step 5:** Commit `feat: find likely duplicate tracks`

### Task 12: Dò lossless giả chính xác hơn (nghiên cứu)

Hiện MP3 320 kb/s chuyển sang FLAC bị báo là thật, vì vết cắt ~20,2 kHz giống bộ lọc của đầu thu CD. Hướng thử: MP3 làm dải 16–20 kHz **tắt bật liên tục theo thời gian**, còn bộ lọc CD thì không. Task này **có thể kết luận là không làm được**; khi đó giữ nguyên hành vi cũ.

**Files:** Create: `scripts/make-real-corpus.ps1`, `scripts/score-corpus.ps1`; Modify: `src/experimental.rs`, `src/model.rs`, `src/assessment.rs`, `src/config.rs`, `fixtures/source-detection/manifest.json`

**Interfaces:**
- Produces: `SourceObservations.hf_hole_fraction: Option<f64>` (`#[serde(default)]`): tỉ lệ khung FFT mà năng lượng 16–20 kHz thấp hơn phân vị 90 của chính dải đó trên 30 dB, chỉ tính khung có tín hiệu ở 2–8 kHz.

- [ ] **Step 1:** `make-real-corpus.ps1 -Source <thư mục lossless thật> -Out <thư mục>`: mỗi bài tạo bản FLAC gốc, bản qua MP3 320, MP3 256, AAC 256. Dùng `tools\test-backend`. Nhạc đặt ngoài git.
- [ ] **Step 2:** Thêm phép đo `hf_hole_fraction`, **chưa** dùng vào kết luận.
- [ ] **Step 3:** `score-corpus.ps1`: chạy CLI `analyze --jsonl`, in phân bố chỉ số cho từng loại và đề xuất ngưỡng. Chỉnh ngưỡng trên một nửa số bài, đánh giá trên nửa còn lại.
- [ ] **Step 4: Cổng quyết định.** Chỉ làm tiếp nếu trên nửa đánh giá (≥ 15 bài gốc khác nhau): báo nhầm bản thật **≤ 2%** và bắt được **≥ 60%** bản MP3 320. Không đạt: ghi số liệu vào `VERIFICATION.md`, dừng, commit riêng phép đo.
- [ ] **Step 5:** Đạt: thêm test trong `assessment.rs` (chỉ số vượt ngưỡng → `lossy_origin = SignsDetected`; thiếu chỉ số → không đổi), rồi đưa vào `source_assessment` với mức tối đa là **"Nghi ngờ"**, không phải "Lossless giả".
- [ ] **Step 6:** Cập nhật manifest, đổi `ANALYSIS_REVISION`, sửa câu giới hạn trong `README.md`.
- [ ] **Step 7:** Commit `feat: detect high-bitrate lossy transcodes`. Nâng phiên bản `0.4.0`.

---

# Giai đoạn 3 — Hoàn thiện phát hành (1.0.0)

### Task 13: Báo cáo tiếng Anh

**Files:** Modify: `src/report.rs`, `src/assessment.rs`, `src/profiles.rs`, `src/i18n.rs`, nơi gọi trong `main.rs`/`features.rs`, CLI

**Interfaces:**
- Produces: `HtmlOptions.english: bool`; `render_png_image`, `png`, `png_bytes`, `pdf_pages`, `pdf` thêm tham số `english: bool`; CLI thêm `--lang vi|en` (mặc định `vi`).
- CSV và JSON giữ nguyên để không phá công cụ đang đọc chúng.

- [ ] **Step 1:** Test: xuất HTML `english: true` cho một report có `deep`, tên file ASCII; nội dung không chứa ký tự nào trong `"ăâđêôơưạảấầếềệộớờợụủứừựỳ"`, và có `<html lang=en`.
- [ ] **Step 2:** Chạy → FAIL.
- [ ] **Step 3:** Dịch toàn bộ chuỗi tĩnh; thông báo cảnh báo dùng `i18n::finding(code)`; `deep_status` dùng `t()`; hàm nào trong `assessment` chỉ trả tiếng Việt thì thêm tham số `en`.
- [ ] **Step 4:** Test PASS. Xuất thử PNG và PDF tiếng Anh, mở xem.
- [ ] **Step 5:** Commit `feat: English HTML, PNG and PDF reports`

### Task 14: Chọn thiết bị phát

**Files:** Modify: `src/playback.rs`, `src/config.rs`, `src/extras.rs` (tab Giao diện), `src/features.rs`

**Interfaces:**
- Produces: `pub struct OutputDevice { pub id: String, pub name: String }`, `pub fn output_devices() -> Vec<OutputDevice>`
- Produces: `Settings.output_device: Option<String>` (`None` = mặc định Windows); `Playback::start_with_gain` thêm tham số `device: Option<String>`.

API: `rodio::cpal::default_host()`, trait `rodio::cpal::traits::HostTrait` (`output_devices`), `device.id()?.to_string()`, `device.description()?.name()`, `DeviceSinkBuilder::from_device(device)?.open_stream()`.

- [ ] **Step 1:** Tách `fn pick<'a>(wanted: Option<&str>, devices: &'a [OutputDevice]) -> Option<&'a OutputDevice>` và test: id khớp → thiết bị đó; id không còn (rút USB DAC) → `None` (dùng mặc định).
- [ ] **Step 2:** Chạy → FAIL. **Step 3:** Viết → PASS.
- [ ] **Step 4:** ComboBox trong Cấu hình; danh sách lấy ở luồng nền khi mở cửa sổ. Thiết bị đã chọn biến mất thì phát bằng mặc định và báo trên thanh trạng thái.
- [ ] **Step 5:** `cargo run --example playback_smoke` → thoát thành công. Commit `feat: choose audio output device`

### Task 15: Chép ảnh phổ vào clipboard

**Files:** Modify: `src/main.rs` (menu Xuất kết quả)

**Interfaces:** Consumes: `report::render_png_image`; API `egui::Context::copy_image(ColorImage)`.

- [ ] **Step 1:** Thêm mục "Chép ảnh phổ". Render ảnh có chú thích ở luồng nền (cùng cách với xuất PNG, theo vùng và kênh đang xem), rồi `copy_image`.
- [ ] **Step 2:** Thử tay: dán vào Paint, ảnh đúng màu, đủ chú thích. Mục bị làm mờ khi chưa có phổ.
- [ ] **Step 3:** Commit `feat: copy spectrogram to clipboard`

### Task 16: Báo có bản mới

**Cần trước:** địa chỉ đặt `version.json`, nội dung `{"version":"1.0.0","url":"https://..."}`.

**Files:** Create: `src/update.rs`; Modify: `Cargo.toml` (thêm `ureq`), `src/config.rs`, `src/extras.rs`, `src/main.rs`, `README.md`, `HUONG_DAN.html`

**Interfaces:**
- Produces: `pub struct Release { pub version: String, pub url: String }`, `pub fn parse(json: &str) -> Option<Release>`, `pub fn is_newer(current: &str, candidate: &str) -> bool`, `pub fn fetch(address: &str) -> anyhow::Result<Release>` (timeout 5 s, đọc tối đa 4 KB)
- Produces: `Settings.check_updates: bool`, mặc định `false`.

- [ ] **Step 1:** Test: `is_newer("0.4.0","0.10.0")` đúng; `("1.0.0","1.0.0")` sai; chuỗi rác sai; `parse` từ chối `url` không bắt đầu bằng `https://`.
- [ ] **Step 2:** Chạy → FAIL. **Step 3:** Viết → PASS.
- [ ] **Step 4:** Công tắc trong Cấu hình, ghi rõ "Gửi một yêu cầu tới <địa chỉ>; không gửi dữ liệu về file của bạn". Chỉ báo và mở trình duyệt, **không** tự tải hay tự cài. Lỗi mạng thì im lặng.
- [ ] **Step 5:** Cập nhật `THIRD_PARTY_NOTICES.md` và câu "chạy ngoại tuyến" trong tài liệu. Commit `feat: optional update check`

### Task 17: Ký số, thử máy sạch, phát hành 1.0

**Cần trước:** chứng chỉ ký mã; máy sạch hoặc máy ảo (Windows Home không có Windows Sandbox).

**Files:** Modify: `package.ps1`, `Cargo.toml`, `installer.nsi`, `build.ps1`, `README.md`, `VERIFICATION.md`

- [ ] **Step 1:** `package.ps1` thêm `-CertThumbprint`: ký hai exe **trước** khi tính `checksums.json`, ký bộ cài sau khi NSIS tạo xong (`signtool sign /fd SHA256 /tr <máy chủ thời gian> /td SHA256`). Không truyền tham số thì hoạt động như cũ.
- [ ] **Step 2:** `Get-AuthenticodeSignature` trên ba file → `Status: Valid`.
- [ ] **Step 3:** Trên máy sạch: cài → mở → phân tích một file → nghe thử → xuất HTML → menu chuột phải → gỡ cài đặt (dữ liệu người dùng còn lại). Thử DPI 100%, 150%, 200%.
- [ ] **Step 4:** Thử tay mọi tính năng mới của Task 1–16, ghi kết quả vào `VERIFICATION.md`.
- [ ] **Step 5:** Rà giấy phép FFmpeg (LGPL: kèm nguồn tương ứng). Nâng `1.0.0` ở mọi nơi còn ghi số phiên bản, chạy `./package.ps1`, đọc log để chắc không lỗi (script có thể trả mã 0 khi đã dừng vì lỗi).
- [ ] **Step 6:** Commit `release: 1.0.0`, `git tag v1.0.0`
