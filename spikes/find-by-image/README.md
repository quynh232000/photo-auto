# Spike: tìm ảnh gốc từ ảnh khách gửi

Trả lời trước khi viết tính năng "thả ảnh khách gửi vào, app tìm ra file RAW" ([06 §3](../../docs/design/06-feature-ideas.md#3-tìm-ảnh-gốc-từ-ảnh-khách-gửi)): (1) embedding hiện tại (MobileNetV3) có đưa được ảnh đúng vào danh sách ứng viên không, (2) căn khớp có chọn đúng giữa các tấm gần giống không, (3) có nhận ra được khi ảnh **không** có trong thư viện không, (4) có cách nào không cần SIFT để dễ viết bằng Rust không. Kết quả: [results/find-by-image-2027-01-01-i5-10300H.md](results/find-by-image-2027-01-01-i5-10300H.md).

| File | Nội dung |
|---|---|
| `prepare.py` | đọc dự án (**chỉ đọc**), lấy embedding đã lưu, dựng lại từng ảnh từ RAW bằng bộ màu khác |
| `measure.py` | giả lập 11 kiểu ảnh khách gửi, lấy ứng viên bằng embedding, căn khớp bằng SIFT và bằng dò lưới + ECC |
| `report.py` | hạng theo embedding, tỉ lệ đúng từng kiểu, ngưỡng chọn ở nửa đầu buổi chụp và đo ở nửa sau |
| `thresholds.py` | bảng đánh đổi theo ngưỡng cố định |
| `dump.py` | ghi ảnh khách gửi giả lập ra file và chép phần dự án cần, để đo bản Rust trong app |
| `results/` | số đo, không có ảnh |

Cần Python với `numpy`, `opencv-python`, `onnxruntime`, `pillow`; `prepare.py` cần thêm `rawpy`. Đặt `PYTHONIOENCODING=utf-8` trên Windows.

```powershell
uv run --no-project --with rawpy --with numpy --with opencv-python python prepare.py <dự án> <thư mục ngoài repo>
python measure.py <thư mục ngoài repo> D:\dev\models\mobilenetv3_large_embed.onnx --step 1 --k 0 --out ranks.json   # ~2 phút
python measure.py <thư mục ngoài repo> D:\dev\models\mobilenetv3_large_embed.onnx --step 4 --k 16 --out rows.json   # ~10 phút
python report.py <thư mục ngoài repo> ranks.json rows.json
python thresholds.py <thư mục ngoài repo> rows.json
```

Đo bản Rust trong app (~2 giây mỗi ảnh; `PA_MATCH_STEP` không chia hết cho 11 để có đủ các kiểu):

```powershell
python dump.py <dự án> <thư mục ngoài repo>
$env:PA_MATCH_DATA = '<thư mục ngoài repo>'; $env:PA_MATCH_STEP = '10'
$env:PA_AI_MODELS = 'D:\dev\models'; $env:PA_AI_WORKER = 'D:\dev\target\photo-auto\debug\pa-ai-worker.exe'
cargo test -p pa-desktop --lib simulated_client -- --ignored --nocapture
```

**Thư mục làm việc chứa ảnh của người thật.** Phải nằm ngoài repo và xoá sau khi đo.
