pub fn t(key: &str, english: bool) -> &str {
    if !english {
        return key;
    }
    match key {
        "Mở file" => "Open audio",
        "Thêm thư mục" => "Add folder",
        "Cấu hình" => "Settings",
        "Lịch sử" => "History",
        "Xuất kết quả" => "Export",
        "Thư viện kiểm tra" => "Analysis queue",
        "Tìm tên file…" => "Search files…",
        "Chỉ file cần kiểm tra" => "Only files with findings",
        "Tạm dừng hàng đợi kế tiếp" => "Pause upcoming jobs",
        "Mở file khác sẽ ưu tiên tạo phổ cho file đó. Công việc trước được xếp lại vào hàng đợi." => {
            "Opening another file prioritizes its spectrogram. The previous job is requeued."
        }
        "Mở một file nhạc để xem phổ" => "Open an audio file to view its spectrum",
        "Kéo thả WAV, FLAC, MP3, M4A hoặc Ogg vào cửa sổ." => {
            "Drop WAV, FLAC, MP3, M4A or Ogg files into this window."
        }
        "Thông tin và phổ xuất hiện trước. Kiểm tra sâu tự chạy sau đó." => {
            "Metadata and spectrum appear first. Deep analysis follows automatically."
        }
        "Toàn bộ phân tích chạy trên máy của bạn." => {
            "All analysis runs locally on your computer."
        }
        "Chưa kiểm tra sâu" => "Not deep-analysed",
        "Chờ phân tích lại (đã ưu tiên file khác)" => {
            "Waiting to be analysed again (another file went first)"
        }
        "Chưa kiểm tra sâu (đã tắt tự động)" => {
            "Deep analysis not run (automatic run is off)"
        }
        "Thất bại / kết quả chưa đầy đủ" => "Failed / incomplete result",
        "Phổ chi tiết; chưa đo sâu" => "Detail spectrum; not deep-analysed",
        "Phổ nhạc" => "Spectrogram",
        "Dạng sóng" => "Waveform",
        "Kiểm tra sâu" => "Deep analysis",
        "Công cụ / So sánh" => "Tools / Compare",
        "Kênh:" => "Channel:",
        "Tất cả" => "All",
        "Toàn bài" => "Whole track",
        "Tần số log" => "Log frequency",
        "Kéo vùng trên phổ để phóng to thời gian" => "Drag a region to zoom in time",
        "Kiểm tra lại / tạo lại phổ" => "Analyze again / rebuild spectrum",
        "Sẵn sàng" => "Ready",
        "Đang xuất…" => "Exporting…",
        "Đang tạo phổ" => "Building spectrogram",
        "Đang kiểm tra sâu" => "Running deep analysis",
        "Đọc thông tin file" => "Reading metadata",
        "Đang chờ" => "Queued",
        "Hoàn tất" => "Complete",
        "Đã dừng" => "Stopped",
        "Không hoàn tất" => "Incomplete",
        "Dừng kiểm tra sâu" => "Stop deep analysis",
        "Dừng tạo phổ" => "Stop spectrum job",
        "Những điểm cần kiểm tra" => "Findings to review",
        "Log decoder" => "Decoder log",
        "Chưa phát hiện bất thường theo các quy tắc hiện tại." => {
            "No anomalies detected under the current rules."
        }
        "Số đo toàn bài chỉ xuất hiện khi kiểm tra sâu hoàn tất." => {
            "Whole-track measurements are published when deep analysis completes."
        }
        "Đang tạo phổ. Kiểm tra sâu sẽ tự chạy sau đó." => {
            "Building spectrum. Deep analysis will follow automatically."
        }
        "Phổ sẽ được vẽ dần khi đọc file." => {
            "The spectrum is drawn progressively as the audio is decoded."
        }
        "Chưa có dữ liệu dạng sóng." => "Waveform data is not available yet.",
        "Tự kiểm tra sâu sau khi tạo phổ" => {
            "Run deep analysis after building the spectrum"
        }
        "Quét cả thư mục con" => "Include subfolders",
        "Thang tần số log (20 Hz đến Nyquist)" => "Log frequency (20 Hz to Nyquist)",
        "Dải màu thấp dBFS" => "Color scale minimum dBFS",
        "Dải màu cao dBFS" => "Color scale maximum dBFS",
        "Ngưỡng cảnh báo" => "Finding thresholds",
        "Khoảng lặng dBFS" => "Silence threshold dBFS",
        "Khoảng lặng tối thiểu (s)" => "Minimum silence (s)",
        "Chênh L/R (dB)" => "L/R imbalance (dB)",
        "Lệch kênh tối thiểu (s)" => "Minimum imbalance (s)",
        "Mẫu gần đỉnh dBFS" => "Near-full-scale threshold dBFS",
        "DC offset full scale" => "DC offset full scale",
        "Bật nhận xét thử nghiệm (nguồn/click/dropout)" => {
            "Enable experimental source/click/dropout observations"
        }
        "Click residual" => "Click residual",
        "Mặc định" => "Defaults",
        "Rà soát khoảng lặng ngắn" => "Short-silence preset",
        "Cache và kiểm tra thay đổi" => "Cache and file validation",
        "Cache tối đa MB" => "Cache budget MB",
        "Hash toàn nội dung nguồn (chậm hơn khi mở file)" => {
            "Hash the entire source (slower on open)"
        }
        "Dọn cache trên đĩa" => "Clear disk cache",
        "Âm lượng nghe thử" => "Preview volume",
        "Nghe vùng đang xem" => "Play visible region",
        "Nghe 10 giây từ đầu vùng" => "Play first 10 seconds of region",
        "Dừng nghe" => "Stop playback",
        "Nghe tại cảnh báo" => "Preview findings",
        "Đối chiếu với file" => "Compare against",
        "Chọn file trong phiên" => "Choose a file in this session",
        "A — file đang xem" => "A — current file",
        "B — file đối chiếu" => "B — comparison file",
        "Phổ trung bình của vùng đang xem" => "Average spectrum of the visible region",
        "Lịch sử phân tích" => "Analysis history",
        "Xóa danh sách lịch sử" => "Clear history list",
        "Chưa có lịch sử." => "No history yet.",
        "Áp dụng stream và kiểm tra lại" => "Apply stream and analyze again",
        "Chỉ vùng thời gian đang xem (PNG)" => "Visible time region only (PNG)",
        "Ảnh phổ PNG (file đang xem)" => "PNG spectrum (current file)",
        "Báo cáo HTML offline" => "Offline HTML report",
        "Báo cáo JSON (các file đã có kết quả)" => "JSON reports (processed files)",
        "Bảng CSV (các file đã có kết quả)" => "CSV summary (processed files)",
        "Các số đo không chứng nhận nguồn gốc lossless hay chất lượng nghe. Khoảng lặng, lệch kênh có thể là dụng ý nghệ thuật." => {
            "Measurements do not certify lossless provenance or listening quality. Silence and channel imbalance can be intentional."
        }
        "Cấu hình được lưu tự động. Đổi ngưỡng cần Kiểm tra lại để đo lại file đang xem." => {
            "Settings save automatically. Analyze again to apply new thresholds to the current file."
        }
        "Dấu hiệu thử nghiệm có thể xuất hiện ở bản thu hoàn toàn hợp lệ. Không chứng nhận nguồn lossy/upsample." => {
            "Experimental patterns may also occur in valid recordings. They do not certify lossy or upsampled provenance."
        }
        _ => key,
    }
}
pub fn finding(code: &str) -> &str {
    match code {
        "clipping" => {
            "Runs of consecutive near-full-scale samples; suspected clipping, listen to check."
        }
        "intersample_clip" => {
            "Inter-sample clipping: true peak above 0 dBTP here; a DAC or codec may overload."
        }
        "true_peak_region" => "True peak above the configured limit here, but not above 0 dBTP.",
        "stuck_samples" => {
            "Samples held at one value: possibly a dropout or hold fault, or intentional."
        }
        "band_mono" => {
            "One frequency band is almost mono in a stereo file: possibly fake stereo in that band."
        }
        "bandwidth_drop" => {
            "The highest frequency drops here: this part may come from another source or be filtered or compressed harder."
        }
        "encoder_delay" => {
            "Encoder delay declared by the file; players without gapless support may expose a gap at the start or end."
        }
        "replaygain_mismatch" => {
            "The ReplayGain tag disagrees with the measured loudness; it may be outdated or from another master."
        }
        "silence" => "Signal remained below the configured silence threshold.",
        "imbalance" => "L/R energy imbalance exceeded the configured threshold.",
        "near_full_scale" => {
            "Near-full-scale samples were found; this alone does not establish clipping."
        }
        "dc_offset" => "DC offset exceeded the configured threshold.",
        "near_silent_channel" => "A channel has very low average signal energy.",
        "true_peak" => "True peak exceeded 0 dBTP; reconstructed output may exceed full scale.",
        "identical_channels" => {
            "Both channels match within the numerical tolerance; intentional dual mono is possible."
        }
        "negative_correlation" => "Strong negative L/R correlation; review mono compatibility.",
        "click_suspect" => {
            "Experimental: isolated spike; musical transients may cause similar patterns."
        }
        "dropout_suspect" => {
            "Experimental: abrupt short zero segment; dropout or intentional editing is possible."
        }
        "band_limit_observation" => {
            "Experimental: average spectral energy is concentrated below the full available bandwidth; this does not establish lossy provenance."
        }
        "upsample_suspect" => {
            "Experimental: limited bandwidth or a steep spectral edge matching a lower source rate at a high sample rate; upsampling is one possible explanation."
        }
        "quantization_grid" => {
            "Experimental: samples use far fewer significant bits than the declared bit depth (for example 16-bit material padded to 24 bit, even after a gain change)."
        }
        "decoder_warning" => "The decoder reported diagnostics. Review the original log.",
        "duration_mismatch" => "Decoded duration differs from metadata.",
        "loudness_unavailable" => "A finite integrated loudness measurement is unavailable.",
        "unknown_channel_layout" => {
            "Multichannel speaker layout is unknown; integrated loudness and LRA are withheld."
        }
        _ => "Review the original diagnostic details.",
    }
}
