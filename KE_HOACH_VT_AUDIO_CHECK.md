# VT Audio Check — Ý tưởng sản phẩm và kế hoạch phát triển

Ngày lập: 30/10/2026.  
Trạng thái: kế hoạch tổng thể theo định hướng Rust; đã triển khai chức năng bản 0.2.0, xem mục 19 và README.md để biết phần đã có và giới hạn.  
Nền tảng mục tiêu: Windows 11 x64; xem xét Windows ARM64 sau khi bản x64 ổn định.

## 1. Ý tưởng hoàn chỉnh

**VT Audio Check là ứng dụng Windows chạy offline giúp kiểm tra tình trạng kỹ thuật của file nhạc, quan sát phổ âm thanh và xuất kết quả để quản lý thư viện nhạc.**

Người dùng mở file hoặc kéo thả vào ứng dụng: thông tin cơ bản xuất hiện trước, phổ nhạc được vẽ dần ngay trên màn hình chính. Khi phổ tổng quan hoàn tất, ứng dụng tự bắt đầu kiểm tra sâu ở nền và bổ sung số đo, cảnh báo. Không cần chọn chế độ hay bấm thêm nút để bắt đầu luồng mặc định. Điểm khác biệt nên tập trung vào việc xem phổ sớm, trình bày kết quả dễ hiểu bằng tiếng Việt và xử lý thuận tiện nhiều file.

Ba câu hỏi sản phẩm cần trả lời:

1. File có đọc và giải mã đầy đủ được không? Có bất thường kỹ thuật nào cần kiểm tra?
2. Âm lượng, mức đỉnh, khoảng lặng và đặc điểm tín hiệu của file như thế nào?
3. Phổ âm thanh cho thấy điều gì, ở đoạn nào, và có thể lưu thành ảnh để đối chiếu không?

Ứng dụng không tự sửa hay ghi đè file nguồn. “Phân tích chất lượng” được hiểu là đo thông số và tìm dấu hiệu bất thường; không đồng nghĩa chấm điểm cảm nhận âm nhạc hoặc chứng minh lịch sử mã hóa của file.

## 2. Người dùng và tình huống sử dụng

| Nhóm | Nhu cầu | Kết quả mong muốn |
|---|---|---|
| Người sưu tầm nhạc | Kiểm tra album vừa nhận hoặc tải về | Danh sách file lỗi, thông số và ảnh phổ |
| Người quản lý thư viện | Rà soát hàng trăm hoặc hàng nghìn file | Hàng đợi, bộ lọc cảnh báo, báo cáo CSV |
| Người làm nội dung, DJ | Xem âm lượng, khoảng lặng và đỉnh tín hiệu | Chỉ số có đơn vị, vị trí cần nghe lại |
| Người có kiến thức âm thanh | Phân tích phổ chi tiết | Tùy chỉnh FFT, thang tần số, vùng thời gian |

Ưu tiên ban đầu: người sưu tầm và quản lý thư viện. Không mở rộng thành DAW hoặc trình phát nhạc đầy đủ.

## 3. Giả định để lập kế hoạch

- Hoạt động hoàn toàn trên máy; không yêu cầu tài khoản hay tải nhạc lên máy chủ.
- Giao diện tiếng Việt trước, tổ chức chuỗi văn bản để bổ sung tiếng Anh sau.
- Bản đầu hỗ trợ WAV PCM, FLAC, MP3, AAC trong M4A và Ogg Vorbis/Opus; phải xác nhận bằng bộ mẫu và bản decoder được đóng gói.
- Mono và stereo là phạm vi phân tích đầy đủ ban đầu. File nhiều kênh được nhận diện và báo giới hạn, không tự downmix rồi kết luận thay cho tín hiệu gốc.
- Với file có nhiều audio stream: liệt kê stream, mặc định chọn stream đầu và hiển thị lựa chọn trong báo cáo.
- Một lập trình viên có kinh nghiệm Rust và ứng dụng desktop làm toàn thời gian, có người dùng thử cung cấp phản hồi. Nếu phải học Rust trong dự án, cần ước lượng lại lịch sau giai đoạn khảo sát.
- Thời gian bên dưới là ước lượng lập kế hoạch, không phải cam kết hiệu năng hoặc ngày phát hành.

## 4. Phạm vi phát hành

### 4.1. Bản đầu — MVP

| Mã | Tính năng | Yêu cầu cụ thể |
|---|---|---|
| F01 | Nhập dữ liệu | Kéo thả, chọn nhiều file, chọn thư mục; bật/tắt quét thư mục con |
| F02 | Đọc thông tin | Container, codec, thời lượng, sample rate, kênh, bitrate, bit depth khi có ý nghĩa và được cung cấp |
| F03 | Kiểm tra giải mã | Đọc toàn bộ stream đã chọn; lưu lỗi, mức hoàn thành và vị trí nếu decoder cung cấp |
| F04 | Đo tín hiệu | Sample peak, true peak, RMS, integrated loudness, LRA, DC offset theo kênh |
| F05 | Cảnh báo cơ bản | Khoảng lặng dài, kênh gần im lặng, lệch mức L/R và dấu hiệu chạm đỉnh |
| F06 | Dạng sóng | Hiển thị biên độ theo thời gian, tổng quan toàn bài và vùng chọn |
| F07 | Ảnh phổ | Spectrogram theo thời gian; xem riêng L/R, chọn thang tần số và dải màu |
| F08 | Xuất kết quả | PNG ảnh phổ; CSV tổng hợp; JSON chi tiết có phiên bản cấu trúc |
| F09 | Hàng đợi | Tiến độ từng file và tổng thể; hủy, thử lại, tiếp tục các file còn lại khi một file lỗi |
| F10 | Giải thích | Mỗi cảnh báo có số đo, quy tắc, phạm vi kiểm tra và giới hạn suy luận |
| F11 | Mở là xem phổ | Tự đọc metadata, vẽ phổ tăng dần, sau đó tự kiểm tra sâu; có thể dừng kiểm tra sâu và giữ phổ đã có |

Không hiển thị bit depth của PCM đã giải mã như thể đó là độ sâu bit gốc của MP3/AAC. Trường không xác định phải là “Không xác định”, không thay bằng 0.

### 4.2. Bản 1.1

- Nghe thử và nhảy đến vùng có cảnh báo; chọn thiết bị phát sau nếu cần.
- Đường phổ trung bình và phổ của vùng chọn: tần số trên trục ngang, mức trên trục dọc.
- So sánh hai file cạnh nhau với cùng thông số hiển thị, không mặc định hai bản là cùng master.
- Lưu lịch sử và cache phân tích; xem lại kết quả khi file gốc không còn, có ghi rõ trạng thái.
- Hồ sơ ngưỡng do người dùng đặt; xuất báo cáo HTML có chú giải.
- Phát hiện kênh trùng và tương quan kênh; đưa ra dấu hiệu để kiểm tra, không tự kết luận lỗi pha.

### 4.3. Giai đoạn nghiên cứu nâng cao

- Dấu hiệu cắt dải tần hoặc nghi chuyển đổi từ nguồn lossy.
- Dấu hiệu upsample và nghi độ sâu bit hữu dụng thấp hơn metadata, chỉ trong điều kiện đã kiểm chứng.
- Phát hiện click/pop, dropout và bất thường cục bộ.
- Phân tích đa kênh và định dạng chuyên biệt như DSD/APE sau khi xác định nhu cầu.

### 4.4. Ngoài phạm vi ban đầu

- Chuyển đổi định dạng, normalize, khử nhiễu, chỉnh sửa tag hoặc sửa file.
- Chấm điểm “nghe hay” từ 0–100; chứng nhận “lossless thật 100%”.
- Nhận diện bài hát trực tuyến, đồng bộ đám mây, streaming hoặc plugin VST.
- AI dự đoán chất lượng khi chưa có dữ liệu chuẩn và phép đánh giá đáng tin cậy.

## 5. Định nghĩa kết quả và cách cảnh báo

### 5.1. Phân biệt các lớp thông tin

| Lớp | Ví dụ | Cách trình bày |
|---|---|---|
| Metadata | FLAC, 44,1 kHz, 2 kênh | Thông tin khai báo/đọc từ stream |
| Phép đo | Integrated loudness, sample peak | Giá trị, đơn vị, phương pháp và phạm vi |
| Lỗi quan sát | Decoder báo lỗi khi đọc | “Có lỗi giải mã” kèm thông tin thực tế |
| Quy tắc cảnh báo | Khoảng lặng vượt ngưỡng | “Cần kiểm tra” kèm ngưỡng đang dùng |
| Suy luận nguồn | Phổ có vùng suy giảm cao tần | “Dấu hiệu nghi vấn”; không xác nhận lịch sử mã hóa |

Không tìm thấy lỗi không có nghĩa file hoàn hảo. Decoder có thể che giấu một số lỗi hoặc vẫn giải mã được dữ liệu không đầy đủ.

### 5.2. Trạng thái của một file

Tách **trạng thái xử lý** khỏi **kết quả phân tích**:

- Xử lý: Đang chờ → Đọc thông tin → Đang tạo phổ → Chờ kiểm tra sâu → Đang kiểm tra sâu → Hoàn tất. Mỗi bước có thể kết thúc với Hoàn tất một phần / Thất bại / Đã hủy tùy kết quả.
- Kết quả: Chưa phát hiện bất thường theo cấu hình / Có điểm cần kiểm tra / Có lỗi giải mã / Chưa đủ dữ liệu.

File chỉ được kiểm tra metadata phải có nhãn “Chưa phân tích tín hiệu”. File đã hủy không được gắn nhãn “Không có lỗi”.

Lưu trạng thái tạo phổ và kiểm tra sâu độc lập. Ví dụ: “Phổ: hoàn tất · Kiểm tra sâu: đã dừng”. Lỗi decoder gặp khi tạo phổ phải hiện ngay, không đợi đến bước kiểm tra sâu. Phổ hoàn chỉnh chỉ xác nhận đã tạo đủ dữ liệu hiển thị theo cấu hình, không đồng nghĩa đã hoàn thành mọi phép kiểm tra.

### 5.3. Các chỉ số cần có

| Chỉ số | Mục đích | Giới hạn cần ghi rõ |
|---|---|---|
| Sample peak, dBFS | Đỉnh mẫu số | Chạm 0 dBFS chưa đủ chứng minh méo clipping |
| True peak, dBTP | Ước lượng đỉnh giữa các mẫu | Phụ thuộc phương pháp đo; không thay cho nghe thử |
| RMS, dBFS | Mức năng lượng trung bình | Không đồng nhất với loudness cảm nhận |
| Integrated loudness, LUFS | Mức loudness toàn bài | Chỉ kết luận toàn bài khi phân tích toàn bộ |
| LRA, LU | Độ biến thiên loudness theo phương pháp đo | Không phải chỉ số DR truyền thống hay điểm chất lượng |
| DC offset | Độ lệch giá trị trung bình khỏi 0 | Báo theo kênh và ngưỡng đã cấu hình |
| Khoảng lặng | Tìm đoạn có mức tín hiệu thấp kéo dài | Có thể là dụng ý nghệ thuật |
| Chênh RMS L/R | Tìm lệch mức hai kênh | Panning hoặc phối khí có thể tạo lệch hợp lệ |

Đề xuất khởi đầu cho detector, cần hiệu chỉnh bằng mẫu:

- Khoảng lặng: dưới −60 dBFS, kéo dài ít nhất 2 giây; tách đầu/cuối bài và giữa bài.
- Lệch L/R: chênh RMS trên 6 dB kéo dài ít nhất 5 giây, chỉ xét cửa sổ có tín hiệu đủ lớn. Đây là cảnh báo kiểm tra, không phải lỗi chắc chắn.
- Chạm đỉnh: thống kê mẫu gần full scale và chuỗi liên tiếp, ví dụ ngưỡng −0,1 dBFS; không dùng số mẫu này làm bằng chứng tuyệt đối của clipping.
- True peak trên 0 dBTP: cảnh báo nguy cơ vượt full scale khi tái tạo, không khẳng định chắc chắn nghe thấy méo.
- Loudness: mặc định báo số đo, không áp một mức LUFS duy nhất để đánh trượt mọi thể loại nhạc.

Quy tắc phải được lưu cùng phiên bản và cấu hình trong JSON. Tín hiệu im lặng hoàn toàn hoặc file quá ngắn phải xử lý giá trị không hữu hạn/không đủ dữ liệu rõ ràng.

### 5.4. Giới hạn suy luận lossless

FLAC có thể chứa tín hiệu từng qua mã hóa lossy. Ngược lại, bản thu lossless hợp lệ có thể thiếu cao tần do thiết bị, nguồn thu hoặc xử lý master. Sample rate cao và bit depth lớn cũng không đảm bảo nguồn gốc tốt hơn.

Vì vậy không dùng quy tắc “cắt ở 16 kHz = MP3 giả FLAC”. Detector nâng cao phải xem nhiều vùng có âm thanh, ghi mức nhất quán và đánh giá trên các nguồn thu đa dạng. Dùng nhãn như “Có dấu hiệu giới hạn dải tần — cần đối chiếu nguồn”. Không hiển thị phần trăm chắc chắn nếu chưa hiệu chuẩn thống kê.

## 6. Thiết kế ảnh phổ nhạc

Trong tài liệu này, “ảnh phổ nhạc” ưu tiên nghĩa **spectrogram**: trục ngang là thời gian, trục dọc là tần số, màu biểu diễn mức tín hiệu. Đây là sản phẩm xuất ảnh chính của MVP.

### 6.1. Cấu hình đề xuất

- STFT với cửa sổ Hann; FFT mặc định 4096 mẫu, overlap 75%.
- Preset FFT: 2048, 4096, 8192; giải thích sự đánh đổi giữa độ phân giải thời gian và tần số.
- Ở 44,1 kHz, FFT 4096 cho khoảng cách bin xấp xỉ 10,77 Hz và cửa sổ khoảng 92,9 ms. Hop 1024 tương đương khoảng 23,2 ms; đây không phải độ chính xác thời gian tuyệt đối.
- Thang tần số tuyến tính mặc định để quan sát vùng cao tần; tùy chọn log từ 20 Hz. Giới hạn trên không vượt Nyquist của tín hiệu đang phân tích.
- Dải hiển thị mặc định −100 đến 0 dB tương đối full scale, có colorbar. Phải công bố quy ước chuẩn hóa FFT/cửa sổ trước khi dùng nhãn dBFS chính xác.
- Không tự chuẩn hóa độ sáng riêng từng ảnh khi so sánh; mọi thay đổi gain hiển thị phải được ghi lại.
- Xem riêng từng kênh; nếu chọn gộp kênh, ghi rõ phép gộp năng lượng. Không cộng L+R đơn giản gây triệt tiêu pha rồi dùng để kết luận.

### 6.2. Điều hướng và xuất ảnh

- Tổng quan toàn bài; phóng to theo thời gian và tần số; di chuột xem tọa độ.
- Kéo chọn vùng để xem chi tiết. Ảnh tổng quan dùng dữ liệu đã gộp cột; cảnh báo rằng chi tiết ngắn có thể không hiện rõ ở mức thu nhỏ.
- Xuất PNG toàn bài hoặc vùng chọn, độ rộng gợi ý 1920/3840 pixel; giới hạn kích thước để tránh tràn bộ nhớ.
- Ảnh có tên file, stream/kênh, thời lượng hoặc vùng chọn, sample rate, FFT/window/overlap, thang tần số, dải màu và phiên bản ứng dụng.
- Cho phép ẩn đường dẫn đầy đủ khi chia sẻ; mặc định chỉ ghi tên file.
- Khi phổ đang tạo, tô riêng vùng chưa xử lý; không vẽ vùng chưa biết như khoảng im lặng. Giữ trục thời gian toàn bài khi có thời lượng đáng tin cậy; nếu chưa biết thời lượng, mở rộng trục theo dữ liệu và ghi rõ trạng thái.
- Cho phép xuất ảnh khi bước tạo phổ hoàn tất dù kiểm tra sâu còn chạy. Nếu xuất sớm hơn, ảnh phải ghi “Chưa hoàn tất” và phạm vi đã xử lý; không nội suy dữ liệu để giả thành phổ toàn bài.

Ảnh đẹp để trình bày và ảnh để đo cần cùng dựa trên dữ liệu phân tích; thay đổi palette không được thay đổi số đo.

## 7. Luồng sử dụng và bố cục

### 7.1. Luồng chính

1. Mở file bằng nút “Mở file”, kéo thả hoặc truyền đường dẫn khi khởi chạy ứng dụng. Nhấp đúp file trong Explorer chỉ áp dụng khi người dùng chủ động chọn ứng dụng/liên kết định dạng; không tự chiếm liên kết file nhạc.
2. Hiển thị ngay khung phổ và các trường cơ bản: tên file, dung lượng, codec, thời lượng, sample rate, số kênh, bitrate và bit depth nếu xác định được. Trường đang đọc có trạng thái chờ riêng.
3. Giải mã và tạo phổ tăng dần; mặc định mở tab Phổ, thông tin cơ bản nằm phía trên. Hiện “Đang tạo phổ — 35%” cùng vùng dữ liệu đã có, không đợi cả bài xong mới hiển thị.
4. Khi phổ tổng quan hoàn tất, giữ nguyên ảnh và tự chuyển sang “Đang kiểm tra sâu”. Các phép đo và cảnh báo được cập nhật ở nền; chỉ đánh dấu kết quả toàn bài khi phép đo tương ứng hoàn tất.
5. Người dùng vẫn phóng to, chuyển tab và xuất phổ đã hoàn tất trong lúc kiểm tra sâu chạy. Có nút “Dừng kiểm tra sâu” và “Kiểm tra lại”; tùy chọn tắt tự kiểm tra sâu dành cho người chỉ muốn xem phổ.
6. Chọn cảnh báo để định vị vùng tương ứng trên đồ thị; nghe thử bổ sung ở bản 1.1.
7. Khi kiểm tra sâu kết thúc, hiện tóm tắt kết quả và cho xuất báo cáo đầy đủ.

Luồng mặc định: **Mở file → Thông tin cơ bản + phổ vẽ dần → Phổ tổng quan hoàn tất → Tự kiểm tra sâu → Kết quả đầy đủ.**

Không hiển thị LUFS, true peak hoặc kết luận chất lượng giả khi chưa đo xong. Nếu có số đo tạm, gắn nhãn “Tạm thời” và phạm vi đã đo. Nếu người dùng tắt tự kiểm tra sâu, hiện “Chưa kiểm tra sâu” cùng nút bắt đầu.

Với nhiều file, ưu tiên tạo phổ cho file đang được xem trước khi chạy kiểm tra sâu hoặc tạo phổ cho file khác. Không tạo phổ đồng thời cho toàn bộ thư mục. Đổi file đang chọn chỉ cập nhật ưu tiên, không tự hủy công việc người dùng đã yêu cầu; dừng/hủy phải giải phóng tài nguyên và không để kết quả file cũ xuất hiện trên file mới.

### 7.2. Bố cục đề xuất

```text
+-------------------------------------------------------------------+
| VT Audio Check   Mở file   Thêm thư mục   Kiểm tra lại   Xuất        |
+---------------------+---------------------------------------------+
| Danh sách file      | Tên file · Codec · Thời lượng · Hz · Bit · Kênh |
| Tìm kiếm / bộ lọc   | Phổ (mặc định) | Tổng quan | Sóng | Cảnh báo   |
| Tên / trạng thái    | Đồ thị theo thời gian                       |
| Codec / thời lượng  |                                             |
|                     | Chỉ số + giải thích + vị trí cần kiểm tra     |
+---------------------+---------------------------------------------+
| Đang kiểm tra sâu: 64%    Dừng kiểm tra sâu    Cấu hình             |
+-------------------------------------------------------------------+
```

Giao diện nền tối phù hợp xem phổ; chữ và cảnh báo phải có độ tương phản đủ. Trạng thái dùng cả chữ/biểu tượng, không chỉ màu. Có điều hướng bàn phím, hỗ trợ DPI 125–200% và tên file tiếng Việt.

## 8. Lựa chọn công nghệ

| Phương án | Điểm phù hợp | Đánh đổi |
|---|---|---|
| **Rust + egui/eframe + tiến trình FFmpeg, đề xuất chọn** | Mã ứng dụng và giao diện dùng Rust; phù hợp công cụ tương tác với đồ thị và ảnh phổ | Giao diện tự vẽ; cần thử kỹ DPI, nhập liệu tiếng Việt, bàn phím và accessibility |
| Rust backend + Tauri + giao diện web | Phù hợp nếu ưu tiên thiết kế UI bằng HTML/CSS và đội ngũ quen web | Thêm lớp frontend/IPC và WebView2 trên Windows; cần tính đóng gói offline |
| Rust với framework GUI khác | Có thể phù hợp yêu cầu giao diện chuyên biệt | Chỉ khảo sát thêm nếu egui không đạt tiêu chí; tránh kéo dài việc chọn framework |

Đây là đánh giá thiết kế theo nhu cầu dự án, không phải benchmark giữa các framework.

Định hướng mới: **Rust cho mã ứng dụng; egui/eframe là GUI được đề xuất để thử nghiệm ở giai đoạn 0**. egui hỗ trợ ứng dụng native, hiển thị texture và cơ chế yêu cầu vẽ lại từ công việc nền. UI nhận tiến độ/kết quả từ worker, không chạy DSP trong vòng vẽ. Đây không phải bộ control Windows nguyên bản; cần nghiệm thu hành vi sử dụng trên Windows. [egui/eframe](https://github.com/emilk/egui)

Tauri là phương án thay thế nếu ưu tiên giao diện web. Backend dùng Rust, phần hiển thị chạy trong webview; lựa chọn frontend cụ thể được chốt riêng. Nếu chọn phương án này, chỉ truyền tiến độ, kết quả và tile ảnh cần xem qua ranh giới backend/UI; tránh chuyển toàn bộ PCM thành JSON. Phải kiểm tra WebView2 trên máy đích và chọn cách cung cấp runtime để cài offline. [Tauri architecture](https://v2.tauri.app/concept/architecture/), [Windows installer](https://v2.tauri.app/distribute/windows-installer/)

FFprobe đọc metadata thành dữ liệu có cấu trúc; FFmpeg làm decoder và cung cấp bộ lọc đo. Các filter `ebur128`, `astats`, `silencedetect` là điểm khởi đầu để khảo sát; khả năng cụ thể phụ thuộc build được đóng gói. [FFprobe](https://www.ffmpeg.org/ffprobe.html), [FFmpeg filters](https://ffmpeg.org/ffmpeg-filters.html)

Đề xuất **RustFFT** cho FFT. Thư viện cung cấp planner và tối ưu SIMD theo CPU được hỗ trợ; đầu ra không tự chuẩn hóa. Ứng dụng phải tự xác định chuẩn biên độ, bù cửa sổ Hann và xử lý phổ một phía, kiểm chứng bằng tone có mức biết trước. Tái sử dụng plan và buffer thay vì cấp phát theo từng frame. [RustFFT](https://docs.rs/rustfft/latest/rustfft/)

Renderer spectrogram dùng tile texture; xuất PNG từ dữ liệu ảnh và lớp trục/chú giải riêng, không chụp màn hình UI. Việc chọn thư viện mã hóa ảnh và vẽ chữ phải qua thử nghiệm font tiếng Việt, độ đúng, license và kích thước ảnh. Khóa Rust toolchain, phiên bản crate và Cargo.lock sau khảo sát; không tự động chạy theo bản mới nhất.

### 8.1. Phạm vi dùng Rust và FFmpeg

- Rust đảm nhiệm UI, hàng đợi, đọc PCM theo khối, waveform, STFT, quy tắc cảnh báo và báo cáo.
- FFmpeg/ffprobe vẫn là dependency bên ngoài cho decoder và phép đo đã có. “Viết bằng Rust” không đồng nghĩa toàn bộ chuỗi xử lý không có thành phần C/C++.
- MVP gọi backend qua tiến trình riêng để giảm công việc tích hợp FFI. Cần đọc pipe, hủy tiến trình và giới hạn tài nguyên đúng cách.
- Mặc định thiết kế hai bước: lượt đầu ưu tiên metadata và phổ tăng dần; lượt sau bắt đầu đo sâu khi phổ tổng quan đã hoàn tất. Giai đoạn 0 kiểm chứng chi phí hai lượt đọc và khả năng tái sử dụng dữ liệu; chỉ gộp xử lý nếu vẫn giữ đúng thứ tự hiển thị và không làm chậm việc có phổ đầu tiên.
- Nếu muốn loại bỏ FFmpeg hoàn toàn, phải lập phạm vi riêng cho codec, metadata, lỗi giải mã, loudness và true peak. Chưa đưa việc thay decoder vào MVP.
- Rust không tự đảm bảo phân tích nhanh hơn C# hay kết luận chính xác hơn; hiệu năng phụ thuộc decoder, FFT, cấp phát, truyền dữ liệu và cách vẽ. Độ đúng phụ thuộc phương pháp đo và kiểm thử.

## 9. Kiến trúc đề xuất

```mermaid
flowchart TD
    UI[egui/eframe và trạng thái UI] --> Jobs[Điều phối hàng đợi Rust]
    Jobs --> Probe[Metadata bằng ffprobe]
    Jobs --> Preview[Tạo phổ trước rồi lên lịch kiểm tra sâu]
    Preview --> Decode[Giải mã streaming bằng FFmpeg]
    Decode --> Measure[Đo loudness và tín hiệu]
    Decode --> DSP[Waveform và STFT]
    Measure --> Result[Kết quả phân tích có phiên bản]
    DSP --> Result
    Probe --> Result
    Result --> Rules[Áp quy tắc cảnh báo]
    Rules --> UI
    Result --> Export[Xuất PNG CSV JSON]
    Result --> Cache[Cache và lịch sử ở bản 1.1]
```

### 9.1. Trách nhiệm các thành phần

| Thành phần | Trách nhiệm | Hợp đồng chính |
|---|---|---|
| Desktop | Hiển thị, nhận thao tác, trạng thái tiến độ | Không tự chạy thuật toán trong View |
| Application | Hàng đợi, hủy, timeout, điều phối | Một công việc tương ứng file + stream + cấu hình |
| Audio backend | Probe, giải mã, thu log và tiến độ | Metadata chuẩn hóa; PCM từng khối; lỗi có cấu trúc |
| Analysis | Đo tín hiệu và STFT | Đầu vào có sample rate/kênh/định dạng mẫu rõ ràng |
| Rules | Sinh cảnh báo từ số đo | Giữ riêng số đo và diễn giải |
| Reporting | PNG/CSV/JSON | Ghi phiên bản, cấu hình, phạm vi và trạng thái đầy đủ |
| Storage, bản 1.1 | Lịch sử và cache | Không dùng dữ liệu cũ khi file hoặc thuật toán đã đổi |

Tổ chức đề xuất theo Cargo workspace: `desktop` cho UI, `audio-backend` cho ffprobe/FFmpeg, `analysis-core` cho DSP và quy tắc, `reporting` cho xuất dữ liệu/ảnh. Core không phụ thuộc GUI để có thể kiểm thử và bổ sung CLI sau. Đây là cấu trúc dự kiến, chưa tạo crate trong bước lập kế hoạch.

Worker giao tiếp với UI qua channel có dung lượng giới hạn để tránh dữ liệu tích tụ; tiến độ được gộp và cập nhật theo nhịp hợp lý. Mỗi job sở hữu trạng thái DSP và buffer; tránh một mutex chung cho cả pipeline. Ưu tiên mã Rust an toàn; mọi đoạn unsafe/FFI nếu phát sinh phải được cô lập và có lý do cụ thể.

### 9.2. Nguyên tắc xử lý

- Đọc PCM theo khối, giữ trạng thái qua ranh giới khối; không nạp toàn bài vào RAM.
- Không resample hoặc normalize tín hiệu phân tích mặc định. Chuyển kiểu mẫu phục vụ tính toán phải giữ thông tin nguồn.
- Ưu tiên thời gian có phổ đầu tiên. Bản đầu cho phép hai lượt giải mã: lượt tạo phổ và lượt kiểm tra sâu, tránh giữ toàn bộ PCM hoặc file PCM tạm lớn chỉ để tiết kiệm lần đọc. Tái sử dụng tile phổ và waveform; không tính lại STFT khi kiểm tra sâu nếu cấu hình không đổi. Đo tổng thời gian và I/O trước khi tối ưu gộp lượt.
- Bắt đầu với tối đa 2 file phân tích song song; cho phép giảm theo RAM/CPU. Giới hạn cả số tiến trình và số luồng nội bộ.
- Công việc nặng chạy ngoài UI thread. Đọc stdout/stderr đồng thời; không để pipe đầy làm treo tiến trình.
- Bấm hủy phải dừng cả tiến trình con và giải phóng file tạm; dữ liệu còn lại mang nhãn chưa hoàn chỉnh.
- File dài dùng ảnh phổ theo tile và nhiều mức chi tiết; có ngân sách cache và giới hạn dung lượng.
- Khi file thay đổi trong lúc phân tích: bỏ kết quả hiện tại và thông báo phân tích lại.
- Chỉ nhận file cục bộ trong MVP; không cho decoder tự truy cập URL bên ngoài từ đầu vào.
- Truyền đường dẫn qua danh sách đối số của tiến trình, không ghép thành lệnh shell. Thử tên có dấu, khoảng trắng và ký tự đặc biệt.

### 9.3. Dữ liệu báo cáo

JSON tối thiểu gồm: `schemaVersion`, phiên bản ứng dụng/backend/thuật toán, định danh file, stream, metadata, cấu hình, phạm vi thời gian, trạng thái hoàn thành, số đo theo kênh/toàn bài, danh sách cảnh báo, lỗi giải mã và thời điểm chạy.

Mỗi cảnh báo gồm mã ổn định, mức độ, mô tả tiếng Việt, vùng thời gian nếu có, số đo, ngưỡng và phiên bản quy tắc. Giá trị không hợp lệ ghi `null` kèm lý do; không ghi NaN/Infinity thành số JSON.

Cache bản 1.1 dùng đường dẫn chuẩn hóa + kích thước + thời điểm sửa + stream + cấu hình + phiên bản thuật toán. Đây chỉ là nhận diện thay đổi nhanh; tùy chọn hash nội dung khi cần độ chắc chắn cao hơn. Không tuyên bố so khớp theo đường dẫn là xác nhận file giống nhau.

## 10. Mục tiêu phi chức năng và tiêu chí nghiệm thu

Các mục tiêu hiệu năng là giả thuyết cần benchmark ở giai đoạn đầu, trên máy Windows 11, CPU khoảng 4 nhân/8 luồng, RAM 16 GB và SSD. Ghi cụ thể phần cứng, bản build và bộ mẫu khi đo.

| Hạng mục | Mục tiêu nghiệm thu |
|---|---|
| Ngoại tuyến | Toàn bộ luồng nhập → phân tích → xuất chạy khi ngắt mạng |
| Bảo toàn nguồn | Byte nội dung file nguồn không đổi sau phân tích/xuất, kiểm tra bằng hash |
| Độ đúng phép đo | So với dữ liệu tổng hợp biết trước và bộ tham chiếu; sai số theo bảng bên dưới |
| Phản hồi UI | Có trạng thái ngay khi nhận công việc; kéo cửa sổ và hủy vẫn phản hồi lúc phân tích |
| Thông tin đầu tiên | Mục tiêu metadata trong 1 giây, tile phổ đầu tiên trong 2 giây trên bộ file stereo cục bộ đã thống nhất; đo cả lần mở chưa có cache, chốt sau benchmark |
| Thứ tự xử lý | Không cần bấm bắt đầu; có phổ trước khi chạy đo sâu. Theo dõi riêng thời gian metadata, tile đầu tiên, phổ hoàn tất và kiểm tra sâu hoàn tất |
| Giữ phổ | Dừng kiểm tra sâu vẫn xem/xuất được phổ đã hoàn tất; đổi file không nhận nhầm kết quả từ job cũ |
| Hiệu năng | Mục tiêu file stereo 5 phút, 44,1/48 kHz phân tích đầy đủ trong 60 giây; chốt lại sau benchmark |
| Bộ nhớ | Mục tiêu dưới 1 GB ở cấu hình mặc định, 2 job; file 2 giờ không làm RAM tăng tuyến tính theo thời lượng |
| Hủy | Mục tiêu ngừng công việc và tiến trình con trong 3 giây với file cục bộ |
| Hàng loạt | Thử 1.000 file; một file hỏng không dừng cả hàng đợi; thống kê tổng số khớp các trạng thái |
| Xuất ảnh | PNG mở được, đúng kích thước, có trục/đơn vị và cấu hình; không vượt Nyquist |
| Triển khai | Chạy trên máy sạch không cài môi trường phát triển; báo rõ nếu backend thiếu hoặc không tương thích |

Sai số mục tiêu ban đầu, phải xác nhận lại với phương pháp và bộ tham chiếu đã chọn:

- Tone tổng hợp: peak/RMS sai số không quá 0,1 dB khi cùng quy ước; DC offset sai số tuyệt đối không quá 0,0001 theo full scale chuẩn hóa.
- Integrated loudness: chênh không quá 0,2 LU so với bộ tham chiếu độc lập, cùng phạm vi và cấu hình kênh/gating.
- True peak: mục tiêu chênh không quá 0,3 dB với mẫu tham chiếu; khóa phương pháp oversampling và phiên bản backend.
- Tone trên spectrogram: đỉnh nằm trong một bin FFT so với tần số mong đợi khi dùng mẫu phù hợp; kiểm tra nhiều sample rate.
- Khoảng lặng tổng hợp: sai số biên mục tiêu dưới 100 ms, với cách đo và frame size được công bố.

So kết quả với cùng FFmpeg giúp kiểm tra tích hợp, nhưng chưa chứng minh phép đo độc lập. Phải kết hợp mẫu có giá trị biết trước hoặc bộ tham chiếu khác.

## 11. Bộ mẫu và kế hoạch kiểm thử

### 11.1. Mẫu tổng hợp

- Sine 1 kHz ở nhiều biên độ; chirp/sweep; impulse; nhiễu trắng/hồng.
- Im lặng toàn bài, khoảng lặng đầu/cuối/giữa; đoạn âm rất nhỏ.
- DC offset biết trước; một kênh im lặng; L/R cùng tín hiệu hoặc đảo dấu.
- Hard clipping và đỉnh gần full scale chưa clipping; mẫu có inter-sample peak.
- File cực ngắn; mono/stereo; 44,1/48/96/192 kHz; PCM 16/24 bit và float.

### 11.2. Mẫu thực tế và tình huống lỗi

- Các thể loại acoustic, cổ điển, điện tử, bản thu cũ và bản master giới hạn dải tần tự nhiên.
- Mẫu có nguồn gốc rõ: lossless, lossy và lossy giải mã rồi đóng gói lossless để nghiên cứu. Không suy rộng từ một encoder hoặc một bitrate.
- File bị cắt cụt, header lỗi, phần mở rộng sai, không có audio stream và stream không được hỗ trợ.
- Đường dẫn tiếng Việt, tên trùng ở thư mục khác, file chỉ đọc, file bị xóa/di chuyển và ổ đĩa ngắt kết nối.
- Hết dung lượng xuất, không có quyền ghi, ứng dụng đóng khi đang xử lý và backend treo.
- CSV có tên file bắt đầu bằng ký tự công thức bảng tính phải được xử lý để tránh bị diễn giải thành công thức khi mở.

Chỉ dùng nhạc có quyền sử dụng trong bộ mẫu chia sẻ. Khi lấy mẫu từ người dùng, giữ riêng nguồn gốc và quyền chia sẻ; không đưa nhạc cá nhân vào kho công khai.

### 11.3. Kiểm tra theo lớp

- Unit test: DSP có giá trị biết trước, quy tắc cảnh báo, xử lý trường metadata thiếu.
- Integration test: decoder, parser log/metadata, hủy, lỗi, xuất báo cáo và luồng PCM qua ranh giới khối.
- UI smoke test: mở file → metadata và phổ vẽ dần → tự kiểm tra sâu → xuất ảnh/báo cáo; DPI và bàn phím. Thử dừng sâu vẫn giữ phổ, tắt tự kiểm tra sâu, đổi file nhanh và mở bằng đường dẫn khởi chạy.
- Stress test: hàng loạt, file dài, giới hạn cache, đóng ứng dụng giữa chừng.
- Regression test: cùng mẫu và cấu hình không thay số đo ngoài dung sai sau nâng cấp dependency.

## 12. Lộ trình triển khai dự kiến

Tổng ước lượng MVP: **8–10 tuần làm việc**, gồm các giai đoạn khoảng 8 tuần và 0–2 tuần dự phòng. Nếu phải viết lại bộ đo hoặc đổi renderer sau thử nghiệm, cần ước lượng lại thay vì ép lịch.

Ước lượng này áp dụng cho người đã quen Rust và GUI desktop. Với người mới Rust, nên dành thêm khoảng 2–4 tuần làm quen/thử nghiệm và cập nhật lịch theo kết quả thực tế. Chuyển ngôn ngữ không làm giảm phạm vi kiểm thử độ đúng của phân tích âm thanh.

| Giai đoạn | Thời lượng | Công việc | Sản phẩm và điều kiện hoàn thành |
|---|---|---|---|
| 0. Xác nhận và khảo sát | 3–5 ngày | Chốt nhu cầu; thử mở → metadata/phổ tăng dần → đo sâu; STFT và renderer; benchmark hai lượt đọc; kiểm tra gói FFmpeg | Biên bản chọn SDK/backend/FFT/renderer; sample phổ đúng; đo thời gian tile đầu và tổng thời gian |
| 1. Nền tảng ứng dụng | 1 tuần | Cargo workspace, egui/eframe, nhập file/thư mục, metadata, hàng đợi, lỗi và hủy | Thêm/quét/hủy hoạt động; UI phản hồi; backend không treo khi log nhiều |
| 2. Dạng sóng và phổ trước | 2 tuần | Mở file hiện metadata và phổ tăng dần; vùng chọn, L/R, FFT, tile/cache, xuất PNG | Có phổ sớm; đồ thị đúng; file dài không nạp toàn PCM; ảnh có chú giải |
| 3. Tự kiểm tra sâu | 2 tuần | Nối tiếp bước tạo phổ; full decode, số đo, khoảng lặng, chạm đỉnh, lệch kênh, dừng/kiểm tra lại | Tự chạy sau phổ; dừng sâu giữ phổ; số đo khớp dung sai; phân biệt kết quả tạm/đầy đủ |
| 4. Hàng loạt và báo cáo | 1 tuần | CSV/JSON, lọc danh sách, thử lại, giới hạn tài nguyên và xử lý lỗi xuất | Chạy bộ 1.000 file; schema báo cáo ổn định; không sửa nguồn |
| 5. Ổn định và đóng gói | 1 tuần | Sửa lỗi, DPI, máy sạch, hướng dẫn, kiểm tra dependency và giấy phép | Gói dùng thử offline, kết quả nghiệm thu và danh sách giới hạn |
| Dự phòng | 0–2 tuần | Khác biệt codec/build, lỗi parser, điều chỉnh hiệu năng | Chỉ dùng cho vấn đề đã ghi nhận; không tự thêm tính năng |

Quan hệ phụ thuộc: giai đoạn 0 quyết định khả thi; giai đoạn 1 có trước các luồng UI; DSP và phổ ở giai đoạn 2 có trước luồng kiểm tra sâu ở giai đoạn 3, dùng chung hợp đồng PCM; báo cáo cần mô hình kết quả ổn định. Chạy kiểm thử theo từng giai đoạn, không dồn cuối dự án.

### Các mốc có thể dùng thử

- **M1 — Công cụ xem phổ:** sau giai đoạn 2, mở file hiện thông tin và phổ tăng dần, xuất được ảnh; chưa có kiểm tra sâu hoàn chỉnh.
- **M2 — Alpha:** sau giai đoạn 3, hoàn thành luồng mở file xem phổ trước và tự kiểm tra sâu sau.
- **M3 — Beta:** sau giai đoạn 4, dùng thử thư viện thực tế và báo cáo hàng loạt.
- **M4 — MVP phát hành:** sau giai đoạn 5 và khi tiêu chí nghiệm thu được đáp ứng.

Bản 1.1 dự kiến thêm 3–4 tuần sau khi có phản hồi beta. Các detector nghi nguồn lossy là hạng mục nghiên cứu riêng, không cam kết ngày phát hành trước khi đánh giá độ chính xác.

## 13. Backlog triển khai theo ưu tiên

### P0 — Bắt buộc để đáp ứng mục tiêu

- [x] Chốt ma trận định dạng/stream và tập mẫu nghiệm thu.
- [x] Khóa phiên bản SDK, decoder, FFT/renderer sau khảo sát.
- [x] Nhập file và thư mục; metadata; phân biệt trạng thái phổ và kiểm tra sâu.
- [x] Luồng mặc định mở file → metadata/phổ tăng dần → tự kiểm tra sâu; mở từ đối số đường dẫn; nút dừng sâu giữ phổ và ưu tiên file đang xem.
- [x] Hàng đợi có hủy, timeout, tiến độ và lỗi từng file.
- [x] Giải mã toàn bộ; đo và kiểm thử các chỉ số MVP.
- [x] Quy tắc cảnh báo có giải thích, ngưỡng và vị trí khi xác định được.
- [x] Dạng sóng, spectrogram, chọn kênh và vùng thời gian.
- [x] Xuất PNG/CSV/JSON; chống ghi đè ngoài ý muốn và xử lý tên trùng.
- [ ] Đạt kiểm thử bảo toàn nguồn, file dài, hàng loạt và máy sạch.
- [ ] Hoàn thành tài liệu sử dụng, danh sách dependency và kiểm tra giấy phép gói phát hành.

### P1 — Sau MVP

- [x] Nghe thử vùng cảnh báo.
- [x] Cache/lịch sử và hồ sơ ngưỡng.
- [x] So sánh hai file cùng cấu hình; phổ trung bình.
- [x] Báo cáo HTML và bổ sung tiếng Anh.

### P2 — Chỉ triển khai khi có bằng chứng nhu cầu

- [ ] Detector nghi nguồn lossy/upsample, đánh giá riêng false positive và false negative.
- [ ] Click/pop, dropout, độ sâu bit hữu dụng và đa kênh.
- [ ] Theo dõi thư mục tự động, CLI hoặc tích hợp công cụ khác.

## 14. Rủi ro và phương án xử lý

| Rủi ro | Ảnh hưởng | Hướng xử lý |
|---|---|---|
| Người dùng hiểu cảnh báo là chứng nhận nguồn nhạc | Đánh giá nhầm bản thu | Tách số đo và suy luận; có giải thích, không dùng nhãn xác nhận lossless |
| Khác biệt parser/backend giữa phiên bản | Số đo thiếu hoặc sai | Khóa build; parser có fixture; kết quả thiếu phải có lý do |
| File dài hoặc sample rate cao | RAM/CPU lớn, UI chậm | Streaming, giới hạn job, tile, ngân sách cache và benchmark sớm |
| Tín hiệu hợp lệ kích hoạt quy tắc | Cảnh báo quá nhiều | Ngưỡng cấu hình, bộ mẫu đa dạng; tắt detector chưa đủ tin cậy |
| Phổ sai chuẩn hóa hoặc trộn kênh | Người dùng suy luận sai | Mẫu tone chuẩn; công bố quy ước; kiểm thử L/R đảo dấu |
| Phân phối dependency không phù hợp | Không đủ điều kiện phát hành | Kiểm tra license và cấu hình đúng build trước khi đóng gói |
| Phạm vi tăng thành trình sửa nhạc | Trễ mục tiêu cốt lõi | Giữ sửa/chuyển đổi/AI ngoài MVP; đưa yêu cầu mới vào backlog |

Giấy phép FFmpeg phụ thuộc thành phần và tùy chọn build; không mặc định mọi bản tải về đều có cùng điều kiện. Lưu nguồn binary, phiên bản, cấu hình build, hash, thông báo bản quyền và tài liệu nguồn tương ứng theo nghĩa vụ áp dụng. Gọi qua tiến trình riêng không tự loại bỏ nghĩa vụ phân phối. [FFmpeg License and Legal Considerations](https://ffmpeg.org/legal.html)

## 15. Đóng gói và bàn giao

- Với egui/eframe: ưu tiên executable Rust release x64 kèm backend, tài nguyên và dependency runtime cần thiết đã được kiểm chứng trên máy sạch; không yêu cầu người dùng cài Rust hay .NET. Gói portable cho beta, installer sau khi cách lưu cấu hình ổn định. Nếu chuyển sang Tauri, bổ sung kiểm tra và cung cấp WebView2 cho cài đặt offline.
- Backend được quản lý cùng ứng dụng, xác minh phiên bản/hash; không phụ thuộc FFmpeg ngẫu nhiên trong PATH.
- Cấu hình/cache/log lưu trong vùng dữ liệu người dùng phù hợp, có giới hạn và nút dọn cache. Không ghi vào thư mục nhạc.
- Log không chứa toàn bộ đường dẫn cá nhân trong báo cáo chia sẻ mặc định; người dùng chủ động chọn gửi log khi cần hỗ trợ.
- Có số phiên bản ứng dụng, báo cáo, thuật toán và backend để truy lại kết quả.
- Cập nhật tự động và ký số được lập kế hoạch riêng khi chốt kênh phát hành và ngân sách; không cần cho thử nghiệm nội bộ.

Bàn giao MVP gồm: mã nguồn, hướng dẫn build, gói chạy thử, mẫu tổng hợp, báo cáo kiểm thử/benchmark, hướng dẫn đọc phổ, danh sách giới hạn và thông báo dependency.

## 16. Các quyết định cần xác nhận trước khi lập trình

Các giả định trên đủ để lập kế hoạch này. Trước khi triển khai cần chốt:

1. Ưu tiên chính có đúng là thư viện nhạc cá nhân, với yêu cầu xuất ảnh phổ và rà soát file hàng loạt không?
2. Chỉ Windows 11 x64 hay cần Windows 10/ARM64? Nếu mở rộng phải kiểm tra tương thích và chính sách hỗ trợ riêng.
3. Có cần nghe thử ngay trong MVP không? Nếu có, cần điều chỉnh phạm vi hoặc lịch. Luồng xem phổ trước, tự kiểm tra sâu sau đã được người dùng yêu cầu và được coi là yêu cầu mặc định.
4. Định dạng nào thực tế chiếm phần lớn thư viện, có APE/DSD hoặc audio đa kênh không?
5. Phát hành nội bộ, miễn phí công khai hay thương mại? Quyết định này ảnh hưởng đóng gói, ký số và lựa chọn dependency.

Đề xuất bắt đầu bằng giai đoạn 0: chứng minh giải mã streaming, độ đúng số đo và xuất một ảnh phổ có trục/chú giải, sau đó khóa công nghệ trước khi xây giao diện đầy đủ.

## 17. Nguồn tham khảo kỹ thuật

Đã đối chiếu tài liệu vào ngày 30/10/2026; phiên bản dependency triển khai vẫn cần được khóa và kiểm chứng bằng thực nghiệm.

- [egui/eframe](https://github.com/emilk/egui): GUI Rust native, texture và cập nhật từ worker; tra cứu qua Context7, ID `/emilk/egui`.
- [Tauri architecture](https://v2.tauri.app/concept/architecture/) và [Windows installer](https://v2.tauri.app/distribute/windows-installer/): phương án Rust backend với frontend web, đóng gói WebView2; tra cứu qua Context7, ID `/tauri-apps/tauri-docs`.
- [RustFFT documentation](https://docs.rs/rustfft/latest/rustfft/): FFT, planner và quy tắc normalization; tra cứu qua Context7, ID `/ejmahler/rustfft`.
- [FFprobe documentation](https://www.ffmpeg.org/ffprobe.html): thông tin stream/container và đầu ra có cấu trúc.
- [FFmpeg filters](https://ffmpeg.org/ffmpeg-filters.html): bộ lọc đo và phân tích âm thanh; tra cứu bổ sung qua Context7, ID `/websites/ffmpeg_ffmpeg-all`.
- [FFmpeg license](https://ffmpeg.org/legal.html): điều kiện cần kiểm tra khi phân phối backend.

Các ngưỡng cảnh báo, lựa chọn kiến trúc, lịch trình và mục tiêu hiệu năng trong tài liệu là đề xuất của dự án, không phải thông số được đảm bảo bởi các nguồn tham khảo.

## 18. Tiến độ triển khai thực tế — alpha 0.1.0

Đã có mã Rust và bản build Windows release. Luồng mở file → metadata/phổ tăng dần → tự kiểm tra sâu đã triển khai. Tham khảo README.md để chạy và xem giới hạn cụ thể; không coi alpha là đã hoàn tất mọi tiêu chí nghiệm thu của MVP.

Đã thực hiện:

- Giao diện egui/eframe, mở nhiều file/thư mục, hàng đợi, lọc và ưu tiên file mới được mở.
- FFprobe metadata, FFmpeg giải mã theo khối và đo EBU R128; không ghi lên nguồn.
- STFT RustFFT, phổ stereo, dạng sóng, chọn FFT/kênh, zoom thời gian trên ảnh tổng quan.
- Số đo và các quy tắc cảnh báo cơ bản; dừng sâu vẫn giữ phổ, xử lý lỗi và timeout backend.
- PNG toàn bài có trục/chú giải; CSV/JSON; cấu trúc báo cáo có phiên bản và thời điểm chạy.
- 6 unit test và 5 integration test trên backend thực; có kiểm tra WAV/FLAC/MP3/AAC/Vorbis/Opus, hủy, thứ tự xử lý, xuất dữ liệu và bảo toàn nguồn. Kiểm tra định dạng mã và Clippy không có warning tại lần xác minh.

Các điều chỉnh so với thiết kế dài hạn:

- Dùng các module core/UI trong một Cargo package, chưa chia nhiều crate.
- Một công việc chạy tại một thời điểm; khi ưu tiên file mới, công việc trước được hủy và xếp lại để chạy lại, chưa tiếp tục từ checkpoint.
- Giữ tối đa 4 phổ trong RAM; chưa có cache tile trên đĩa hoặc lịch sử qua phiên.
- Phổ tổng quan 1280 × 256 pixel/kênh; zoom chi tiết bằng giải mã lại, log frequency, xuất vùng chọn/4K và ngưỡng tùy chỉnh còn trong backlog.
- Chưa hoàn tất nghiệm thu máy sạch, DPI, benchmark tiêu chí mục 10, stress 1.000 file, installer/ký số hoặc bộ giấy phép để phân phối công khai backend.

Bước kế tiếp: nghiệm thu bản alpha và tối ưu thời gian có phổ đầu tiên; hoàn thiện phổ nhiều mức chi tiết và các hạng mục còn lại trước khi gọi là MVP phát hành.


## 19. Triển khai bản 0.2.0 — trạng thái hiện tại

Đã bổ sung các nhóm chức năng còn lại: zoom bằng giải mã vùng chọn, thang log/dải màu, xuất vùng/4K, chọn stream, cấu hình lưu qua phiên và ngưỡng tùy chỉnh; cache/hash/lịch sử; nghe vùng cảnh báo; đối chiếu hai file bằng cùng thang; phổ trung bình; HTML và nhãn UI VI/EN; CLI phân tích/render/watch; hỗ trợ tối đa 8 kênh. Mã nguồn chia thành module theo trách nhiệm thay vì tách nhiều crate khi chưa cần.

Các detector nguồn/click/dropout/lưới lượng tử đã có dưới dạng nhận xét thử nghiệm, mặc định tắt. Có test thể hiện cả tín hiệu lossless hợp lệ cũng có thể sinh dấu hiệu giới hạn dải tần; chưa có độ chính xác thống kê được hiệu chuẩn trên một corpus đại diện. Không đổi các nhận xét này thành chứng nhận chất lượng.

Đã kiểm chứng bằng 25 test và một phép thử mở thiết bị âm thanh thật ở âm lượng 0. Bài 1.000 file kết thúc với 999 báo cáo hợp lệ và 1 lỗi cố ý ở giữa danh sách; bài file 2 giờ hoàn tất. Chi tiết thời gian, RAM quan sát và SHA của binary dùng trong từng lần đo ở VERIFICATION.md và test-output/bench-results.

Đã sửa lỗi cột STFT kéo năng lượng lịch sử sang cột sau; có regression test bằng tín hiệu đổi tần số và đổi revision cache để không tái dùng ảnh cũ. Cũng đã thêm buffer đọc/ghi JSON/Gzip sau khi benchmark phát hiện điểm nghẽn cache.

Bản đóng gói Windows x64 dùng CRT tĩnh, có CLI, manifest SHA-256, inventory/notice dependency, ZIP portable, source ZIP và script NSIS installer theo người dùng. Build script kiểm tra Rust 1.98.1 và Cargo.lock; không tự sửa toolchain toàn hệ thống.

Các điều kiện phát hành chưa thể coi là đã hoàn thành:

- Thử thực tế trên Windows sạch/VM, driver khác và DPI hệ điều hành 125–200%.
- Các thao tác GUI chưa được kiểm tra hết: người dùng đã dừng Computer Use bằng Escape, vì vậy không tiếp tục điều khiển cửa sổ trong lượt triển khai đó.
- Ký số cần chứng thư của chủ sản phẩm; hiện binary/installer chưa ký.
- Gói backend local dùng GPL/version3 và nhiều thư viện bổ sung; inventory/notice đã có nhưng bộ corresponding-source để phân phối công khai còn cần hoàn thiện.
- Hiệu chuẩn heuristic nguồn trên nhạc thực có nguồn gốc rõ, DSD/APE theo mẫu đối chứng và độ chính xác click/dropout trên corpus đa dạng.

Những mục này được giữ là việc nghiệm thu/phát hành còn lại, không đánh dấu hoàn tất chỉ vì đã tạo executable hoặc chạy qua unit test.
