# Thay CLIP bằng MobileNetV3 cho embedding ảnh (2026-12-24)

Embedding ảnh dùng để gom ảnh chụp liên tiếp (05 §4.2) và làm mượt cân sáng theo ảnh giống nhau (05 §5). CLIP ViT-B/32 nặng 352 MB và model card của OpenAI ghi triển khai sản phẩm là "out of scope", nên báo cáo Phase 0 đã duyệt việc thay.

**Quyết định:** dùng MobileNetV3-Large (`timm/mobilenetv3_large_100.ra_in1k`, Apache-2.0), lấy vector 960 chiều ngay sau lớp gộp trung bình và bỏ bộ phân loại. File còn **11,9 MB**; cả gói model culling từ ~359 MB xuống ~19 MB.

## So các ứng viên

Bộ đo: một job cưới 349 ảnh đã chọn lọc, một máy Sony ILCE-7M3, có 59 cặp liền kề cách nhau ≤ 3 s. "Tách" là AUC giữa các cặp này và các cặp cách nhau > 15 phút. Thời gian đo trên CPU i5-10300H, 4 luồng, ONNX Runtime Python.

| Model | File | Tách (AUC) | CPU ms/ảnh |
| --- | --- | --- | --- |
| CLIP ViT-B/32 (cũ) | 351,7 MB | 0,962 | – |
| DINOv2-small, token CLS | 88,5 MB (fp16 44,4 MB) | 0,963 | 105 (fp16 118) |
| **MobileNetV3-Large, 960 chiều** | **11,9 MB** | **0,967** | **5** |
| MobileNetV3-Large, 1280 chiều | 21,9 MB | 0,968 | 5 |

AUC các model sát nhau, không đủ để phân thắng bại trên 59 cặp; MobileNetV3 được chọn vì nhỏ và nhanh hơn hẳn mà không kém. 1280 chiều không hơn đáng kể nhưng file gần gấp đôi.

## Ngưỡng gom nhóm

Xem bằng mắt cả 59 cặp (một người gán nhãn, không phải photographer):

- khác khoảnh khắc hoặc khác hẳn bố cục: cosine ≤ 0,85;
- cùng khoảnh khắc: cosine ≥ 0,87.

→ `min_similarity` **0,86**. Ảnh không có giờ chụp dùng **0,94**: trong cửa sổ 20 ảnh, không cặp nào cách nhau > 60 s bị nối (CLIP ở 0,95: 1 cặp). Bộ thử này mọi ảnh đều có giờ chụp, nên ngưỡng này mới suy từ các cặp giả định thiếu giờ.

## Kết quả trong app

Chạy trên bản sao dự án, qua đúng hàng đợi job của app (test `analyze_report`):

| | CLIP | MobileNetV3 |
| --- | --- | --- |
| Nhóm chụp liên tiếp | 29 nhóm, 73 ảnh | **36 nhóm, 87 ảnh** |
| Phân tích trọn ảnh, GTX 1650 Ti, 2 luồng | 15,7 ảnh/s | **18,3 ảnh/s** |
| Phân tích trọn ảnh, chỉ CPU, 2 luồng | 8,5 ảnh/s | **14,4 ảnh/s** |
| Độ lệch sáng da trong cảnh sau khi cân, trung vị (mũi / má) | 0,163 / 0,124 EV | 0,162 / 0,133 EV |

- 29 nhóm cũ giữ nguyên từng ảnh; 7 nhóm mới đều là cặp cùng khoảnh khắc mà CLIP chấm dưới 0,90.
- Tốc độ CLIP lấy từ lần đo 2026-12-20, cùng máy, cùng bộ ảnh. Số CPU của MobileNetV3 đo trên 150 ảnh đầu.
- Cân sáng: hằng số `SIMILARITY_SCALE` 0,12 giữ nguyên, vì khoảng cách trung vị giữa các ảnh gần nhau hầu như không đổi (0,109 so với 0,114).

## Dự án đã có

Kết quả mặt, mắt và độ nét vẫn dùng được. App hiện nút "Cập nhật phân tích" và chỉ tính lại embedding. Trong lúc chưa cập nhật, nhóm và gợi ý cũ vẫn xem được, nút lọc lại bị khoá để không xoá mất chúng.

## Chưa chắc chắn

- Mới có một job, một máy ảnh, một người gán nhãn. Cần đo lại ngưỡng trên job chưa chọn lọc (nhiều burst dài hơn) và máy ảnh khác.
- Trọng số Apache-2.0, nhưng huấn luyện trên ImageNet-1k, bộ dữ liệu có điều khoản dùng cho nghiên cứu. Đây là tình trạng chung của hầu hết model thị giác; nên xác nhận với người tư vấn pháp lý trước khi bán (Phase 5).
