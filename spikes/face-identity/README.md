# Spike: nhận ra cùng một người giữa các ảnh (Phase 6)

Trả lời hai câu hỏi trước khi viết tính năng "chỉnh da cô dâu một lần, mọi ảnh có cô dâu theo cùng": (1) có model nhận
diện khuôn mặt nào được dùng thương mại không, (2) model đó có đủ chính xác trên ảnh cưới thật không. Kết quả:
[results/face-identity-2026-12-26-i5-10300H.md](results/face-identity-2026-12-26-i5-10300H.md).

| File | Nội dung |
|---|---|
| `embed.py` | cắt thẳng từng khuôn mặt theo 5 điểm mốc YuNet, tính vector bằng một hay nhiều model. **Chỉ đọc dự án** |
| `evaluate.py` | đo đúng/sai bằng cặp tự suy ra: hai mặt trong một ảnh là hai người; hai ảnh chụp liền nhau, mặt cùng chỗ là một người |
| `cluster.py` | gom các mặt thành từng người, không bao giờ gộp hai mặt trong cùng một ảnh |
| `assign.py` | đúng cách dùng thật: gom người từ mặt rõ rồi gán mặt nghiêng, mặt nhỏ; ghi tờ xem để đếm lỗi |
| `half.py` | nén model xuống 16-bit |
| `speed.py` | đo tốc độ trên CPU hoặc DirectML, so vector với bản gốc |
| `results/` | số đo, không có ảnh |

Cần Python với `numpy`, `opencv-python`, `onnxruntime`. `half.py` cần thêm `onnx`, `onnxconverter-common`; đo GPU cần
`onnxruntime-directml` thay cho `onnxruntime`. Đặt `PYTHONIOENCODING=utf-8` trên Windows.

```powershell
python embed.py <thư mục dự án> <ngoài repo>\faces.npz auraface=D:\dev\model-src\faceid\auraface.onnx
python evaluate.py <ngoài repo>\faces.npz 80 0.35
python assign.py <ngoài repo>\faces.npz auraface 0.35 0.35 <ngoài repo>\sheet.png
python speed.py <ngoài repo>\faces.npz D:\dev\model-src\faceid\auraface-fp16.onnx auraface cpu
```

**Vector khuôn mặt là dữ liệu sinh trắc của người thật.** File `.npz` và tờ xem phải nằm ngoài repo và xoá sau khi đo.
