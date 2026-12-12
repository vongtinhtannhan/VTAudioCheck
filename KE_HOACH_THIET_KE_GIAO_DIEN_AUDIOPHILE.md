# KẾ HOẠCH THIẾT KẾ LẠI GIAO DIỆN PHẦN MỀM VT AUDIO CHECK
## PHONG CÁCH: AUDIOPHILE CỔ ĐIỂN & CHUYÊN NGHIỆP (VINTAGE HI-FI MASTERING SUITE)

---

> **Dự án**: VT Audio Check (Offline Windows Audio Inspector & Spectrogram Viewer)  
> **Ngôn ngữ & Nền tảng**: Rust 2024, `eframe` / `egui` 0.37.0 (Glow / OpenGL)  
> **Tác giả phát triển**: Vong Tình Tán Nhân (VPP Đặng Ngoan)  
> **Tài liệu**: Bản kế hoạch nghiên cứu, phân tích và lộ trình chuyển đổi giao diện toàn diện  

---

## 1. TỔNG QUAN VÀ MỤC TIÊU DỰ ÁN

### 1.1. Bối cảnh
**VT Audio Check** là một công cụ phân tích âm thanh chất lượng cao, chạy ngoại tuyến hoàn toàn trên Windows. Phần mềm cung cấp các tính năng kỹ thuật khắt khe:
- Tạo ảnh phổ âm thanh (Spectrogram) với thuật toán FFT kích thước lớn (2048, 4096, 8192), cửa sổ Hann tuần hoàn bù đỉnh biên độ.
- Giải mã và tái dựng phổ chi tiết theo thời gian thực khi phóng to (Zoom re-decode).
- Kiểm tra sâu các thông số mastering: True Peak (dBTP), Integrated LUFS, LRA (Loudness Range), DC Offset, Tương quan pha kênh (Stereo Correlation), phát hiện suy giảm tần số cao (Upsample/Cutoff) và lưới lượng tử bit thực tế (Quantization bit-depth).
- Nghe thử đoạn chọn, đối chiếu hai bản thu trực tiếp.

Tuy nhiên, giao diện hiện tại đang sử dụng các khối giao diện phẳng mặc định của `egui` (flat dark blue-gray, nút bấm chữ nhật đơn giản, bảng màu utilitarian tiêu chuẩn). Điều này khiến ứng dụng mang cảm giác như một công cụ dev/code nội bộ thay vì một thiết bị đo đạc âm thanh cao cấp xứng tầm với người chơi nhạc (Audiophile), kỹ sư mastering phòng thu hay người sưu tầm nhạc số lossless/Hi-Res.

### 1.2. Mục tiêu thiết kế lại
Chuyển hóa toàn bộ giao diện của VT Audio Check thành một **"Phòng Kiểm Âm Kỹ Thuật Số Cao Cấp" (High-End Acoustic Mastering Console)**, hòa quyện giữa:
1. **Tinh thần Cổ điển (Vintage Hi-Fi Heritage)**: Âm hưởng từ các cỗ máy âm thanh analog huyền thoại (McIntosh, Marantz, Accuphase, Revox/Studer, Nagra, Braun/Dieter Rams). Bổ sung các chi tiết cơ khí kim loại phay xước, đồng hồ kim VU analog có đèn nền ấm áp, công tắc gạt toggle switch cơ khí và núm xoay khía rãnh tactile.
2. **Đậm chất Audiophile (Acoustic Obsession)**: Tôn vinh các thông số âm thanh thuần khiết, hiển thị rõ ràng định dạng Master (FLAC 24/96, DSD, PCM 32-bit float), độ sâu bit thực tế, biểu đồ pha Lissajous và mức âm lượng LUFS.
3. **Tính Chuyên nghiệp & Chuẩn xác (Studio Precision & Ergonomics)**: Không biến giao diện thành "đồ chơi mô phỏng rườm rà" (tránh AI design slop / skeuomorphic quá đà gây rối mắt). Mỗi pixel, đường kẻ, font số kỹ thuật và thước đo đều có công năng rõ ràng, phục vụ tối đa cho việc kiểm tra chất lượng âm thanh chuẩn xác và tiện dụng.
4. **Bảo toàn Hiệu năng (Performance Preservation)**: Tận dụng cơ chế render vector 2D thông qua `egui::Painter`, duy trì 60 FPS mượt mà khi di chuột, không ngốn tài nguyên CPU khi ứng dụng ở trạng thái nghỉ (Zero-overhead reactive rendering).

---

## 2. PHÂN TÍCH HIỆN TRẠNG GIAO DIỆN HIỆN TẠI

### 2.1. Đánh giá thành phần hiện hữu
| Thành phần | Trạng thái hiện tại | Hạn chế thị giác & trải nghiệm | Đề xuất Audiophile hóa |
|---|---|---|---|
| **Theme & Màu sắc** | Nền xanh đen phẳng (`#0C131D`), nút xám xanh (`#16202E`), viền 1px mỏng | Cảm giác giống IDE / trình soạn thảo lập trình; khô cứng, thiếu chiều sâu vật liệu cao cấp | Chuyển sang chất liệu **Nhôm phay xước đen huyền vũ (Obsidian Brushed Aluminum)** kết hợp kim loại titan và ánh hổ phách ấm (Amber Glow) |
| **Thanh công cụ (Top Toolbar)** | Một hàng ngang đơn giản: Icon logo 44px, nút mở file phẳng, menu xuất | Thiếu sự trang trọng của bảng điều khiển trung tâm (Faceplate) | Tái thiết kế thành **Bảng kim loại điều khiển chính (Master Faceplate)** với huy hiệu dập nổi, công tắc gạt toggle và nút bấm kim loại có viền vát bezel |
| **Thư viện bên trái (Sidebar)** | Danh sách văn bản dọc, ô tìm kiếm phẳng, nhãn text cơ bản | Giống danh sách tệp của Windows Explorer, khó phân biệt nhanh cấp độ tệp âm thanh | Chuyển thành **Hộc băng đĩa phòng thu (Studio Tape Vault)**, bổ sung huy hiệu kim loại dập nổi (Hi-Res Gold, Master, CD Redbook) và đèn LED ngọc (Jewel LED) đa sắc báo trạng thái |
| **Màn hiển thị phổ (Spectrogram Deck)** | Ảnh texture gắn trực tiếp lên panel trung tâm, trục tọa độ tần số dạng chữ text vẽ thô | Cảm giác như một tấm ảnh bitmap đơn thuần, chưa toát lên vẻ thiết bị đo lường đắt giá | Đóng khung thành **Buồng màn hình quang học (Spectrogram Chamber)** với lưới tọa độ khắc laser (Laser-etched Graticule) như màn hình máy hiện sóng Tektronix/HP |
| **Kiểm tra sâu (Deep Metrics)** | Danh sách thông số dạng text với nhãn xám xếp dọc, khó đọc lướt | Người dùng phải đọc từng dòng chữ để tìm chỉ số clipping, dynamic range hay LRA | Tái cấu trúc thành **Rack thiết bị kiểm âm 19-inch (1U/2U Studio Rack Units)** với đồng hồ số LED 7 đoạn / VFD huỳnh quang và thanh đo động học |
| **Nghe thử (Playback Controls)** | Nút bấm đơn điệu ("Dừng nghe thử", slider âm lượng cơ bản) | Không tạo cảm xúc thao tác âm thanh cơ học | Bổ sung **Cụm Transport Deck cổ điển** kiểu đầu băng cối (Play/Pause/Loop kim loại) và núm vặn volume tròn khía rãnh (Knurled Volume Pot) |
| **Đo lường mức động (Meters)** | Hiện chưa có hiển thị kim đo mức tín hiệu thời gian thực | Thiếu trực quan hóa chuyển động âm thanh - linh hồn của thiết bị Hi-Fi | Bổ sung **Đồng hồ kim đôi Analog VU Meter (L/R)** chuyển động mượt mà theo chuẩn quán tính âm học IEC 60268-17 |

```mermaid
graph TD
    A["Giao diện hiện tại (Flat Generic Dark)"] -->|Hạn chế| B["Thiếu chiều sâu vật liệu"]
    A -->|Hạn chế| C["Thông số đo lường dạng văn bản khô khan"]
    A -->|Hạn chế| D["Không có trực quan hóa mức âm lượng động (VU Meter)"]
    A -->|Hạn chế| E["Thiếu cảm xúc tương tác cơ học"]
    
    F["Giao diện Audiophile Mới"] -->|Giải pháp| G["Vật liệu: Nhôm phay xước, Viền vát kim loại, Đèn sợi đốt"]
    F -->|Giải pháp| H["Buồng phổ Graticule khắc laser + Dải màu Phosphor"]
    F -->|Giải pháp| I["Cặp đồng hồ kim cơ khí VU Meter (Dual Analog Needles)"]
    F -->|Giải pháp| J["Cụm Rack đo lường 19 inch mô phỏng màn VFD/Nixie"]
    F -->|Giải pháp| K["Bàn điều khiển Transport Deck cơ khí kiểu Studer/Revox"]
```

---

## 3. NGÔN NGỮ THIẾT KẾ: "ANALOG PRECISION & HIGH-END ACOUSTIC CONSOLE"

### 3.1. Triết lý Thiết kế
Giao diện mới theo đuổi trường phái **"Kỹ thuật Chính xác Cổ điển" (Classic Engineering Precision)**:
- **Tôn trọng vật liệu thực**: Khung nhôm đen mờ anodized, gờ vát cạnh bóng nhẹ (chamfered highlight), mặt kính tinh thể chống lóa.
- **Ánh sáng ấm cúng**: Ánh sáng phát ra từ đèn nền đồng hồ đo mang sắc vàng hổ phách (Vintage Amber 2700K) hoặc xanh ngọc tuyết (McIntosh Oceanic Teal 480nm), mô phỏng đèn sợi đốt chân không và đèn huỳnh quang VFD cổ điển.
- **Xúc giác cơ khí (Mechanical Tactility)**: Các công tắc gạt toggle switch có độ nảy rõ ràng, núm xoay có rãnh chống trượt, đèn LED dạng thấu kính lồi viền kim loại (Jewel Bezel).
- **Tuyệt đối không gây cản trở nghiệp vụ**: Mọi yếu tố đồ họa đều phục vụ việc đọc số liệu nhanh, chính xác, không che khuất biểu đồ và không làm chậm quá trình dựng phổ của FFT.

### 3.2. Hệ thống Bảng màu (Audiophile Color Palette)

#### Bảng màu A: "Obsidian & Vintage Amber" (Mặc định - Đậm chất Hi-Fi thập niên 70-80)
| Tên mã | Màu Hex | Ứng dụng | Cảm xúc thị giác |
|---|---|---|---|
| **Chassis Obsidian** | `#0B0D11` | Nền khung máy chính, viền sâu | Đen sâu thẳm, chống lóa mắt khi soi phổ |
| **Faceplate Charcoal** | `#141820` | Bề mặt mặt máy nhôm phay xước | Kim loại cao cấp, có chiều sâu vật lý |
| **Card / Rack Surface** | `#1B212D` | Bề mặt các hộp module, rack đo lường | Khối thiết bị tách bạch, nổi khối cơ học |
| **Bezel Highlight** | `#323C50` | Gờ viền phản chiếu ánh sáng trên kim loại | Đường vát viền sắc nét, sang trọng |
| **Vintage Amber (Primary)** | `#FFB03B` | Kim VU Meter, đèn nền đồng hồ, nút kích hoạt | Ánh sáng đèn sợi đốt ấm áp, cổ điển |
| **Champagne Gold** | `#E5C378` | Nhãn thương hiệu, mốc âm lượng, chữ nổi bật | Đẳng cấp Hi-End của Accuphase / Marantz |
| **Phosphor Cyan** | `#38D9D9` | Lưới tọa độ laser trên phổ, đèn VFD phụ | Thước đo phòng thí nghiệm âm học chính xác |
| **Signal Ruby** | `#FF4B4B` | Đèn báo Clipping, cảnh báo lỗi, vùng +3dB VU | Cảnh báo dứt khoát, chuẩn xác của phòng thu |
| **Pure Needle Cream** | `#FFF6E5` | Kim đồng hồ, vạch chia chính xác | Độ tương phản cao, dễ đọc trong tối |

#### Bảng màu B: "Studio Titanium & McIntosh Cyan" (Tùy chọn dành cho Studio Mastering hiện đại)
- Nền khung: `#0A1016` (Xanh đen phòng tối)
- Mặt nhôm: `#121C26` (Titanium xanh thẫm)
- Màu tín hiệu chính: `#2ED8E5` (Xanh băng tuyết huyền thoại của McIntosh)
- Đèn đo đỉnh: `#FF5C5C` (Đỏ LED studio)

### 3.3. Typography & Hệ thống Chữ số
1. **Tiêu đề & Nhãn thương hiệu**: Phông chữ Sans-Serif cân đối hình học với kerning rộng (vd: *Eurostile*, *Microgramma* hoặc *Inter Display SemiBold Tracked*), mô phỏng chữ in dập trên mặt nhôm của thiết bị âm thanh Nhật Bản và Thụy Sĩ.
2. **Số đo thông số & Đồng hồ đo**: Phông Monospace kỹ thuật cao (*JetBrains Mono* / *Fira Code* / *DIN 1451 Mittelschrift*), đảm bảo các con số đo dB, Hz, ms, LUFS đứng thẳng hàng, không bị nhảy giật vị trí khi số liệu biến động.
3. **Thước đo Graticule**: Font mảnh (Light Condensed Monospace) kích thước 10-11px, màu xanh phosphor nhạt tạo cảm giác khắc trực tiếp lên mặt kính quang học.

---

## 4. CHI TIẾT TÁI THIẾT KẾ CÁC KHU VỰC CHỨC NĂNG

### 4.1. Thanh Đỉnh Máy: Bảng Điều Khiển Trung Tâm (Master Faceplate)
- **Huy hiệu Máy (Embossed Brand Badge)**: 
  - Logo VT Audio Check dạng kim loại dập nổi (Metallic Crest) với viền vàng champagne, bên cạnh là dòng chữ:
    `VT AUDIO CHECK // PRECISION ACOUSTIC ANALYZER // MOD. 0.2.0`
  - Đèn chỉ báo nguồn **Power Jewel LED** màu xanh/vàng ấm với ánh sáng hào quang dịu (ambient halo glow).
- **Cụm Nút Thao Tác Cơ Khí (Tactile Action Knobs & Switches)**:
  - Nút **Mở File (Open Reel)**: Nút nhôm phay xước bo tròn với viền bezel vát kim loại, kích hoạt hiệu ứng lõm xuống nhẹ khi click. Phím tắt `Ctrl+O`.
  - Công tắc gạt kim loại **Auto Deep Inspect (Kiểm tra sâu tự động)**: Thiết kế dạng cần gạt cơ khí (Metal Toggle Switch) có 2 trạng thái ON/OFF rõ ràng với đèn LED phụ báo trạng thái sẵn sàng.
  - Bộ nút điều hướng **Lịch sử (Vault Archive)**, **Cấu hình (Calibration)**, **Xuất Báo Cáo (Master Printout)** bố trí với khoảng cách chuẩn xác của giàn nút bấm studio.
- **Bộ hiển thị Master Clock**: Đồng hồ đếm thời gian hoặc nhịp xung hệ thống theo dõi luồng giải mã chạy ngầm.

### 4.2. Khay Thư Viện Tệp: "Studio Media Vault"
- **Thiết kế dạng khay đựng Master Tape / CD Box**:
  - Mỗi tệp trong danh sách được hiển thị như một "băng đĩa master" có thẻ tên nhôm mờ.
  - Hiển thị rõ định dạng bằng **Huy hiệu Định dạng Âm thanh (Audio Format Badges)**:
    - `FLAC 24/96` / `WAV 32F` (Huy hiệu vàng Champagne)
    - `CD 16/44.1` (Huy hiệu bạc Titanium)
    - `MP3 / AAC` (Huy hiệu xám trầm)
    - `DSD / DXD` (Huy hiệu tím thạch anh)
  - **Đèn LED Trạng thái (Inspection Status LED)**:
    - 🟢 *Xanh ngọc*: File chuẩn Lossless, không có phát hiện bất thường.
    - 🟡 *Hổ phách*: Có cảnh báo (DC Offset, Clipping tiềm ẩn, lệch pha, nghi vấn upsample).
    - 🔴 *Đỏ Ruby*: File lỗi decoder, hỏng checksum hoặc méo tiếng nặng.
- **Bộ lọc & Thước tìm kiếm**: Ô tìm kiếm mô phỏng thước đo cassette với thanh gạt chỉ mục mượt mà.

### 4.3. Buồng Màn Hình Quang Học: "Master Spectrogram Chamber"
Màn hiển thị phổ là "trái tim" của ứng dụng. Giao diện mới sẽ lồng bức ảnh phổ vào một khoang hiển thị quang học chuyên nghiệp:
- **Khung viền Buồng Kính (Chamber Bezel)**:
  - Khung kim loại thụt lề (inset bezel) với ốc vít lục giác (hex socket screws) ở 4 góc.
  - Mặt kính hiển thị có hiệu ứng phản quang viền mờ và đổ bóng nội bộ (inner shadow), tạo cảm giác bức ảnh phổ nằm sâu dưới lớp kính bảo vệ chống lóa.
- **Lưới Tọa Độ Khắc Laser (Laser-Etched Graticule)**:
  - Các đường kẻ ngang biểu diễn tần số chính: `20 Hz`, `100 Hz`, `1 kHz`, `5 kHz`, `10 kHz`, `15 kHz`, `20 kHz`, `22.05 kHz` (ngưỡng cắt CD Redbook kinh điển), `48 kHz`, `96 kHz`.
  - Vạch chia theo mốc dB với màu Phosphor Cyan bán trong suốt (alpha 25-35%), không làm mờ thông tin phổ nhưng hỗ trợ mắt người nhận diện ngay các điểm cắt dải tần bất thường.
- **Bộ Preset Dải Màu Phổ Đậm Chất Cổ Điển**:
  1. *Obsidian Heatmap (Mặc định)*: Nền tím thẫm -> Đỏ gạch -> Vàng cam -> Trắng sáng.
  2. *Vintage Phosphor (Màn hiện sóng oscilloscope cổ)*: Nền xanh đen sâu -> Xanh phosphor ngọc lục bảo -> Trắng ngà.
  3. *Vacuum Amber (Đèn điện tử chân không)*: Nền nâu đen -> Đỏ cam than hồng -> Vàng hổ phách chói lọi.
  4. *Ice Crystal (High-End Digital)*: Nền đen tuyền -> Xanh cobalt -> Xanh ngọc tuyết -> Trắng băng.
- **Thanh Chọn Vùng Phóng To (Precision Timeline Caliper)**:
  - Vùng chọn phóng to không chỉ là ô chữ nhật mờ mà hiển thị như một "thước kẹp cơ khí" (vernier caliper) với hai vạch mốc kim loại chỉ rõ giây bắt đầu và kết thúc với độ chính xác phần nghìn giây (`ms`).

```
+-----------------------------------------------------------------------------------------+
| [O] ==================== SPECTROGRAM OPTICAL CHAMBER ===================== [O]          |
| | 24kHz +-------------------------------------------------------------+ |  True Peak    |
| |       |  .::;;;:::...        *Lưới khắc laser tần số*               | |  [ -0.12 dBTP]|
| | 20kHz |---|---|---|---|---|---|---|---|---|---|---|---|---|---|---| | |  RMS Level    |
| |       |                                                             | |  [ -14.2 dBFS]|
| | 10kHz |  (Dải màu phổ âm học hiển thị năng lượng từng tần số)       | |  LUFS Int     |
| |       |                                                             | |  [ -16.5 LUFS]|
| |  1kHz |                                                             | |  LRA          |
| |       |                                                             | |  [   7.8 LU  ]|
| |  20Hz +-------------------------------------------------------------+ |  Phase Corr   |
| |       00:00        01:00        02:00        03:00        04:00 (Time)|  [ +0.94 +++] |
| [O] ====================================================================== [O]          |
+-----------------------------------------------------------------------------------------+
```

### 4.4. Cụm Đồng Hồ Kim Cơ Khí Đôi: "Dual Analog VU Meter Console"
Đây là điểm nhấn mang tính biểu tượng nhất của phong cách Audiophile Cổ điển.
- **Thiết kế Đồng hồ VU Analog (Stereo Left / Right)**:
  - Cặp đồng hồ hình bán nguyệt kinh điển kiểu McIntosh hoặc Nagra.
  - Mặt đồng hồ: Màu vàng kem ấm (Warm Ivory/Amber) với đèn rọi nền 2 góc trên.
  - Thang đo cong: Từ `-20 VU`, `-10`, `-7`, `-5`, `-3`, `-1`, `0 VU` (mốc chuẩn 100%), lên đến `+1`, `+2`, `+3 VU` (vùng đỏ cảnh báo quá tải).
  - Kim cơ khí (Needle): Thon nhọn màu đen than, chân kim gắn trục xoay tròn mạ đồng bóng.
  - **Quán tính kim đo (Ballistic Physics)**:
    - Tích hợp công thức mô phỏng quán tính vật lý chuẩn IEC 60268-17: thời gian kim vọt lên (rise time 300ms đạt 99%), thời gian rơi xuống (fall time) kèm độ nảy nhẹ (overshoot 1-1.5%), tạo cảm giác chiếc kim chuyển động bằng cuộn dây động cơ thực thụ khi phát nhạc hoặc quét qua vùng chọn.
- **Đèn Cảnh Báo Đỉnh Tức Thời (Ultra-Fast Peak LED)**:
  - Một bóng LED đỏ Ruby siêu nhạy đặt góc trên mỗi đồng hồ, sáng rực ngay tức thì khi phát hiện mẫu âm chạm trần `0 dBFS` hoặc có `True Peak Intersample Clip`.

```
        /-----------------------\             /-----------------------\
       /   -10  -5   -1  0  +1   \           /   -10  -5   -1  0  +1   \
      /  -20           \      +3  \         /  -20           \      +3  \
     |    |   |   |   | \ |   |    |       |    |   |   |   | \ |   |    |
     |                   \ [PEAK*] |       |                   \ [PEAK*] |
      \        LEFT       \       /         \       RIGHT       \       /
       \__________________(_)____/           \__________________(_)____/
            STEREO ANALOG VU METER                STEREO ANALOG VU METER
```

### 4.5. Bàn Điều Khiển Nghe Thử: "Precision Reel-To-Reel Transport Deck"
- Bố trí trực tiếp dưới màn hiển thị phổ:
  - Nút **PLAY / STOP / LOOP** bằng phím kim loại lớn hình chữ nhật (tactile mechanical keypads) với đèn LED báo rực bên trong phím.
  - **Núm Vặn Âm Lượng Master (Master Attenuator Dial)**: Núm vặn tròn lớn có rãnh khía kim loại (knurled knob) xoay mượt mà, viền khắc số từ `-inf dB` đến `0.0 dB`.
  - Màn hình số **Timecode Nixie / VFD**: Hiển thị vị trí phát `00:02:45.318` bằng sắc màu hổ phách huỳnh quang chân thực.

### 4.6. Giàn Đo Lường Chuyên Sâu: "19-inch Mastering Analysis Rack"
Tab **Kiểm tra sâu** được biến đổi thành một hệ thống thiết bị gắn tủ Rack 19 inch chuyên nghiệp với các Module chức năng riêng biệt:
1. **Module 1: Loudness & Dynamics Processor**
   - Màn VFD hiển thị số đo Integrated LUFS, Short-term Max, Momentary Max, và dải động LRA.
   - Thang đo Dynamic Range (DR) trực quan từ DR4 (nén đặc / loudness war) đến DR14+ (audiophile dynamic master).
2. **Module 2: Peak & Headroom Monitor**
   - Đồng hồ đo True Peak (dBTP) đạt chuẩn ITU-R BS.1770-4.
   - Bộ đếm mẫu gần đỉnh (Sample clip count) và khoảng cách headroom an toàn tới 0 dBFS.
3. **Module 3: Phase & Stereo Imaging (Goniometer / Lissajous Scope)**
   - Màn hình oscilloscope hình tròn nhỏ hiển thị đồ thị pha XY (Lissajous pattern) bằng tia phosphor xanh lá, cho phép audiophile kiểm tra ngay tức thì độ mở không gian âm hình stereo và hiện tượng triệt tiêu pha mono.
   - Thang đo tương quan pha (Stereo Correlation Bar) từ `-1.0` (ngược pha hoàn toàn) qua `0.0` (độc lập) đến `+1.0` (mono hoàn hảo).
4. **Module 4: Signal Forensics & Audio Heritage Unit**
   - Bộ giám sát DC Offset với đồng hồ cân bằng điểm 0 cực nhạy.
   - Thiết bị phát hiện độ sâu bit thực tế: Máy đo lượng tử phát hiện file khai báo 24-bit nhưng thực chất chỉ có dữ liệu 16-bit padded with zeros.
   - Cảnh báo suy giảm tần số cao (High-Frequency Cutoff Detector): Phát hiện file giả Hi-Res (upsampled từ MP3 128k hoặc 320k lên FLAC 24-bit/96kHz) với biểu đồ bậc thang trực quan.

### 4.7. Thanh Đáy Màn Huỳnh Quang Chân Không: "VFD Status Annunciator"
- Thay thế thanh trạng thái đơn điệu cũ bằng bảng đèn huỳnh quang **Vacuum Fluorescent Display (VFD)**:
  - Chữ màu xanh lục lam phát sáng mờ với lưới chấm điểm huỳnh quang cổ điển.
  - Hiển thị tiến trình đọc file dạng thanh đèn LED tầng (10-segment bargraph).
  - Báo cáo rõ tài nguyên: Bộ nhớ đệm phổ RAM (`3/4 slots in use`), Cache dung lượng đĩa, tốc độ giải mã FFT (`120x realtime`).
  - Dòng thông báo trạng thái có hiệu ứng trượt nhẹ (smooth marquee) khi có cảnh báo.

---

## 5. BẢN THIẾT KẾ BỐ CỤC KHÔNG GIAN (WIREFRAME & LAYOUT ARCHITECTURE)

```
+----------------------------------------------------------------------------------------------------+
|  [LOGO] VT AUDIO CHECK  | MÔ HÌNH: ANALOG PRECISION MASTERING CONSOLE |  [AUTO-DEEP: (o) ON ]     |
|  [ [O] MỞ FILE ] [ [+] THƯ MỤC ] [ LỊCH SỬ ] [ CẤU HÌNH ] [ XUẤT KẾT QUẢ v ]       [ TRỢ GIÚP v ]  |
+------------------------------------+---------------------------------------------------------------+
| THƯ VIỆN BĂNG ĐĨA (VAULT)          | TỆP: Symphony_No9_Adagio_Master_24-96.flac                   |
| 12 / 12 file đã phân tích          | [ FLAC ] [ 24-bit ] [ 96000 Hz ] [ STEREO ] [ 184.2 MB ]      |
| [ Tìm kiếm file...             ]   +---------------------------------------------------------------+
| [x] Chỉ file có cảnh báo           | [ PHỔ QUANG HỌC ]  [ RACK KIỂM TRA SÂU ]  [ ĐỐI CHIẾU SO SÁNH ]   |
|------------------------------------|---------------------------------------------------------------+
| [*] Symphony_No9_Adagio.flac       | +-----------------------------------------------------------+ |
|     [HI-RES 24/96] [PASS: CLEAN]   | | [O] ====== SPECTROGRAM OPTICAL CHAMBER ====== [O]         | |
| [*] Track_02_Master_Take1.wav      | | 48k |~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~| | LUFS  | |
|     [PCM 32F] [WARN: CLIPPING]     | | 20k |===========================================| | -14.2 | |
| [ ] Vinyl_Rip_SideA.flac           | | 10k |:::::::::::::::::::::::::::::::::::::::::::| |       | |
|     [24/192] [WARN: DC OFFSET]     | |  1k |...........................................| | PEAK  | |
| [ ] Streaming_Release.mp3          | | 20h +-------------------------------------------+ | +0.42*| |
|     [MP3 320k] [CUTOFF: 20kHz]     | | [O] ===================================== [O]         | |
| [ ] Jazz_Trio_Live.flac            | +-----------------------------------------------------------+ |
|     [16/44.1] [PASS: REDBOOK]      | BÀN ĐIỀU KHIỂN & ĐỒNG HỒ KIM STEREO VU METER                  |
|                                    | +---------------------------+   +---------------------------+ |
|                                    | |   LEFT VU       [PEAK*]   |   |   RIGHT VU      [PEAK*]   | |
|                                    | |     -10   -3  0  +2       |   |     -10   -3  0  +2       | |
|                                    | |       \                   |   |        \                  | |
|                                    | |________(_)________________|   |_________(_)_______________| |
|                                    | [ |> PLAY ] [ [ ] STOP ] [ (O) LOOP ]   VÙNG: [ 00:32 - 01:15 ] |
|                                    | NÚM VOLUME: ( ( -6.0 dB ) )             TIMECODE: 00:00:45.120  |
+------------------------------------+---------------------------------------------------------------+
| VFD ANNUNCIATOR: [READY] >> BỘ NHỚ PHỔ: 2/4 SLOTS >> FFmpeg 7.1 VERIFIED >> LATENCY: 0.8ms        |
+----------------------------------------------------------------------------------------------------+
```

---

## 6. ĐẶC TẢ KỸ THUẬT TRIỂN KHAI TRÊN RUST & EFRAME/EGUI

### 6.1. Kiến trúc Mã nguồn Mới (Module Breakdown)
Để giữ mã nguồn sạch sẽ, dễ bảo trì và mở rộng, toàn bộ phần giao diện sẽ được tổ chức lại thành các module chuyên biệt:

```
src/
├── ui/
│   ├── mod.rs                  # Export toàn bộ hệ thống UI
│   ├── theme.rs                # Hệ thống Design Tokens: Palette màu, Font, Stroke, Khoảng cách
│   ├── materials.rs            # Hàm vẽ chất liệu kim loại: Brushed aluminum, Screws, Bezels
│   ├── widgets/
│   │   ├── mod.rs
│   │   ├── vu_meter.rs         # Widget Đồng hồ kim Analog VU Meter (Physics ballistics)
│   │   ├── toggle_switch.rs    # Widget Công tắc gạt cơ khí Vintage Toggle
│   │   ├── knurled_knob.rs     # Widget Núm vặn âm lượng tròn có khía kim loại
│   │   ├── jewel_led.rs        # Widget Đèn LED thấu kính lồi viền kim loại
│   │   ├── format_badge.rs     # Widget Huy hiệu định dạng dập nổi (Hi-Res/FLAC/DSD)
│   │   └── vfd_display.rs      # Widget Bảng chữ huỳnh quang VFD
│   ├── views/
│   │   ├── mod.rs
│   │   ├── faceplate.rs        # Render Thanh Đỉnh máy (Top Toolbar)
│   │   ├── tape_vault.rs       # Render Khay Thư viện Tệp bên trái (Sidebar)
│   │   ├── optical_chamber.rs  # Render Buồng Phổ Quang Học và Graticule Laser
│   │   ├── transport_deck.rs   # Render Cụm điều khiển nghe thử & Đồng hồ VU
│   │   ├── rack_metrics.rs     # Render Giàn máy đo chuyên sâu 19-inch
│   │   └── status_annunciator.rs # Render Thanh Đáy huỳnh quang VFD
│   └── app.rs                  # Cấu trúc App struct và luồng eframe::App loop
```

### 6.2. Kỹ thuật Custom Painting với `egui::Painter`

#### 1. Vẽ Mặt Kim Loại Phay Xước (Brushed Hairline Anodized Aluminum)
Sử dụng đa lớp path với gradient tuyến tính để tạo cảm giác phản quang của tấm nhôm xước:
```rust
pub fn paint_brushed_chassis(painter: &egui::Painter, rect: egui::Rect, base_color: egui::Color32) {
    // 1. Nền tối kim loại
    painter.rect_filled(rect, 4.0, base_color);
    
    // 2. Viền vát Bezel (Top highlight 1px sáng hơn, Bottom shadow 1px tối hơn)
    painter.line_segment(
        [rect.left_top(), rect.right_top()],
        egui::Stroke::new(1.0, egui::Color32::from_rgba_unmultiplied(255, 255, 255, 30)),
    );
    painter.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        egui::Stroke::new(1.0, egui::Color32::from_black_alpha(80)),
    );
}
```

#### 2. Vẽ Đồng Hồ Kim VU Meter với Quán Tính Cơ Học
```rust
pub struct VuMeterState {
    pub current_angle: f32, // Góc kim hiện tại (radian)
    pub target_angle: f32,  // Góc kim mục tiêu từ dB
    pub velocity: f32,      // Vận tốc kim (dùng cho công thức lò xo/quán tính)
}

impl VuMeterState {
    pub fn update(&mut self, target_db: f32, dt: f32) {
        // Ánh xạ dB (-20dB -> +3dB) sang dải góc (-0.8 rad -> +0.8 rad)
        let normalized = ((target_db + 20.0) / 23.0).clamp(0.0, 1.15);
        let target = -0.8 + normalized * 1.6;
        
        // Mô phỏng bộ giảm chấn cơ học (IEC 60268-17 damped spring)
        let spring_constant = 120.0;
        let damping = 14.0;
        let force = (target - self.current_angle) * spring_constant;
        self.velocity += (force - self.velocity * damping) * dt;
        self.current_angle += self.velocity * dt;
    }
}
```

#### 3. Vẽ Lưới Tọa Độ Laser (Optical Chamber Graticule)
```rust
pub fn paint_graticule(painter: &egui::Painter, rect: egui::Rect, freq_display: &FrequencyDisplay, rate: u32) {
    let graticule_color = egui::Color32::from_rgba_unmultiplied(56, 217, 217, 45); // Phosphor cyan nhạt
    
    // Vẽ các vạch tần số chuẩn phòng thí nghiệm
    let key_freqs = [100.0, 1000.0, 5000.0, 10000.0, 20000.0, 22050.0];
    for freq in key_freqs {
        let y_norm = freq_display.y_for_hz(freq, rate);
        let y = rect.bottom() - y_norm * rect.height();
        painter.line_segment(
            [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
            egui::Stroke::new(0.8, graticule_color),
        );
    }
}
```

---

## 7. KẾ HOẠCH TRIỂN KHAI VÀ LỘ TRÌNH THỰC HIỆN (PHASED ROADMAP)

Quá trình nâng cấp giao diện được chia thành **5 giai đoạn chiến lược** nhằm đảm bảo tính ổn định tối đa của hệ thống đo lường hiện hữu:

```mermaid
gantt
    title LỘ TRÌNH CHUYỂN ĐỔI GIAO DIỆN AUDIOPHILE CHO VT AUDIO CHECK
    dateFormat  YYYY-MM-DD
    section Giai đoạn 1
    Thiết lập Design System & Audiophile Theme     :2026-11-01, 3d
    section Giai đoạn 2
    Xây dựng Thư viện Widget Analog & Kim loại    :2026-11-04, 5d
    section Giai đoạn 3
    Tái thiết kế Buồng Phổ & Graticule Laser      :2026-11-09, 4d
    section Giai đoạn 4
    Đồng hồ VU Meter & Cụm Transport Deck         :2026-11-13, 5d
    section Giai đoạn 5
    Module Rack 19 inch & VFD Status Polish       :2026-11-18, 4d
```

### Giai đoạn 1: Thiết lập Hệ thống Nền tảng (Design System & Theme Engine)
- [ ] Xây dựng struct `AudiophileTheme` với bảng màu chuẩn (Obsidian, Amber, Champagne, Phosphor Cyan).
- [ ] Cấu hình bộ Font Definitions chuyên dụng trong `cc.egui_ctx.set_fonts()`:
  - Font Sans cho nhãn: Inter / Segoe UI.
  - Font Monospace cho số liệu: JetBrains Mono / Fira Code.
- [ ] Tạo module `materials.rs` với các hàm vẽ khung nhôm phay xước, gờ vát Bezel, và ốc tán lục giác.

### Giai đoạn 2: Phát triển Thư viện Custom Widgets Cơ khí (Analog Widgets)
- [ ] **Widget Huy hiệu Định dạng (Format Badge)**: Tự động trích xuất metadata (FLAC 24/96, WAV 32F, Lossy) thành các huy hiệu kim loại dập nổi.
- [ ] **Widget Công tắc gạt (Vintage Toggle Switch)**: Thay thế checkbox mặc định cho các tùy chọn quan trọng (Auto Deep Check, Tần số Log).
- [ ] **Widget Đèn LED Thấu Kính (Jewel LED)**: Hiển thị trạng thái phân tích (Clean, Notice, Clipping, Corrupted).
- [ ] **Widget Núm vặn khía rãnh (Knurled Knob)**: Dành cho điều chỉnh Volume nghe thử và độ phóng đại FFT.

### Giai đoạn 3: Nâng cấp Buồng Màn Hình Quang Học (Master Spectrogram Chamber)
- [ ] Đóng khung hiển thị ảnh phổ bằng viền kim loại âm bản (Inset Bezel) kèm bóng viền.
- [ ] Khắc hệ tọa độ laser `Laser Graticule` với các mốc tần số phòng thu chuẩn xác (20Hz, 1kHz, 20kHz, 22.05kHz, Nyquist).
- [ ] Thêm thước kẹp thời gian cơ học (Vernier Caliper Timeline) cho chức năng zoom chọn vùng.
- [ ] Bổ sung các preset màu phổ mới vào cấu hình: *Vintage Amber*, *Phosphor Green*, *Obsidian Heatmap*.

### Giai đoạn 4: Cụm Đồng Hồ Kim Stereo VU Meter & Bàn Điều Khiển Transport Deck
- [ ] Triển khai thuật toán cơ học lò xo giảm chấn (Ballistics Damping) cho kim VU Meter theo chuẩn IEC 60268-17.
- [ ] Kết nối dữ liệu âm thanh thời gian thực từ luồng phát lại `rodio` trong `src/playback.rs` tới hai kênh L/R của VU Meter.
- [ ] Đèn báo đỉnh chớp tức thời (Peak Ruby LED) khi âm lượng tiệm cận 0 dBFS.
- [ ] Tích hợp phím bấm cơ kim loại Transport (Play, Stop, Loop) và màn Timecode VFD cổ điển.

### Giai đoạn 5: Hoàn thiện Giàn Đo Chuyên Sâu 19-inch & Tối ưu Hiệu năng
- [ ] Thiết kế lại Tab "Kiểm tra sâu" thành 4 module Rack 19-inch (Loudness, Peak, Phase Lissajous, Bit Forensics).
- [ ] Chuyển đổi thanh trạng thái đáy thành màn huỳnh quang chân không VFD Annunciator.
- [ ] Tinh chỉnh hiệu năng render: Chỉ repaint VU Meter khi đang phát âm thanh hoặc có thao tác kéo chuột; giữ mức tiêu thụ CPU 0% khi đứng yên.
- [ ] Kiểm thử hiển thị trên các độ phân giải màn hình Windows khác nhau (1080p, 2K, 4K với các mức DPI Scaling 100%, 125%, 150%, 200%).

---

## 8. TIÊU CHÍ ĐÁNH GIÁ CHẤT LƯỢNG (DEFINITION OF SUCCESS)

1. **Về Thẩm mỹ Thị giác (Aesthetics)**:
   - Giao diện toát lên đẳng cấp của một thiết bị âm thanh đắt giá từ cái nhìn đầu tiên.
   - Không bị người dùng đánh giá là "AI slop" hay mô phỏng rẻ tiền nhờ tỉ lệ chi tiết tinh tế, đường nét sắc sảo và vật liệu nhôm phay chân thực.
2. **Về Công năng Nghiệp vụ (Functionality & Usability)**:
   - Toàn bộ tính năng phân tích phổ FFT, zoom giải mã lại, kiểm tra sâu, nghe thử và so sánh 2 file hoạt động hoàn hảo 100%, không bị ảnh hưởng bởi lớp giao diện mới.
   - Các kỹ sư âm thanh và audiophile có thể nhận diện nhanh chóng các thông số tới hạn (True Peak, LUFS, Clipping, LRA, Phase) chỉ qua một cái nhìn lướt vào hệ thống đồng hồ và đèn báo.
3. **Về Hiệu năng Kỹ thuật (Technical Performance)**:
   - Tốc độ khởi động phần mềm dưới 0.3 giây.
   - Tốc độ khung hình duy trì 60 FPS ổn định trên phần cứng thông thường.
   - Dung lượng bộ nhớ RAM không tăng đáng kể so với bản cũ.

---

*Tài liệu được lập và phê duyệt bởi Vong Tình Tán Nhân — Dự án VT Audio Check.*
