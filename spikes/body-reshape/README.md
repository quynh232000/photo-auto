# Spike: bóp eo (Phase 7)

Trả lời hai câu hỏi trước khi viết tính năng: (1) tự động tìm eo dùng được trên bao nhiêu ảnh cưới thật, (2) bóp cách
nào thì nền không cong. Kết quả: [results/body-reshape-2026-12-25-i5-10300H.md](results/body-reshape-2026-12-25-i5-10300H.md).

| File | Nội dung |
|---|---|
| `analyze.py` | tìm người (RTMO) và mask người trên ảnh xem trước, đếm người đủ điều kiện. **Chỉ đọc, không sửa ảnh** |
| `warp.py` | so các cách bóp eo trên hình nộm vẽ bằng máy, có đáp án đúng để đo |
| `results/` | số đo, không có ảnh |

Cần Python với `numpy`, `onnxruntime`, `Pillow`. Đặt `PYTHONIOENCODING=utf-8` trên Windows.

```powershell
python analyze.py <thư mục ảnh xem trước> <rtmo.onnx> <skin_segmenter.onnx> --count 36
python warp.py D:\dev\models\lama_512.onnx --sheet <ngoài repo>\warp.png
```

`--sheet` của `analyze.py` ghi ra ảnh người thật: để ngoài repo và xoá sau khi xem.

Model pose: RTMO-m body7 640×640 (mmpose, code và trọng số Apache-2.0). Bộ ảnh huấn luyện có điều khoản riêng, cần
xem lại trước khi bán.
