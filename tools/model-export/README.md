# tools/model-export

Chuyển model sang ONNX cho registry của `pa-ai` ([05 §8](../../docs/design/05-pipeline-spec.md)). Chạy **offline** trên máy dev, không đóng gói vào app; Python chỉ được dùng ở đây (ADR-02).

## File

| File | Vai trò |
| --- | --- |
| `pyproject.toml`, `uv.lock` | môi trường uv: TensorFlow CPU 2.18 (đọc TFLite), tf2onnx, onnx < 1.18 (bản mới va `ml_dtypes` của TF 2.18), onnxruntime |
| `tflite_to_onnx.py` | `.tflite` → `.onnx`: chuyển, chuẩn hoá đồ thị để file ra trùng từng byte (SHA-256 ổn định cho registry), so TFLite với ONNX Runtime trên 8 đầu vào ngẫu nhiên (lệch phải < 1e-3) |
| `trim_embedding.py` | cắt MobileNetV3-Large ONNX tới lớp gộp trung bình (bỏ bộ phân loại, cố định đầu vào 1×3×224×224), kiểm SHA-256 của nguồn và so với đồ thị gốc (lệch phải < 1e-3) |
| `to_fp16.py` | nén trọng số xuống 16-bit, đầu vào và đầu ra giữ 32-bit; môi trường riêng khai báo ở đầu file |
| `fix_lama.py` | LaMa ONNX có sẵn → bản chạy được trên DirectML: đổi phép nhân ma trận 5 chiều và Einsum về 4 chiều, cố định lô 1, gộp hằng số; so với bản gốc |

## Chạy

```powershell
$env:UV_PROJECT_ENVIRONMENT = 'D:\dev\cache\model-export-venv'   # venv ngoài repo, trên D:
cd tools/model-export
uv sync
# face_landmarker.task là file zip: giải nén lấy face_landmarks_detector.tflite, face_blendshapes.tflite
uv run tflite_to_onnx.py D:\dev\model-src\flm\face_landmarks_detector.tflite D:\dev\models\face_landmarker_v2.onnx
uv run tflite_to_onnx.py D:\dev\model-src\flm\face_blendshapes.tflite D:\dev\models\face_blendshapes_v2.onnx
# nguồn: storage.googleapis.com/mediapipe-models/image_segmenter/selfie_multiclass_256x256/float32/latest
uv run tflite_to_onnx.py D:\dev\model-src\skin\selfie_multiclass_256x256.tflite D:\dev\models\skin_segmenter.onnx
# nguồn: huggingface.co/onnx-community/mobilenetv3_large_100.ra_in1k, revision ded3e24c, onnx/model.onnx
uv run trim_embedding.py D:\dev\model-src\embed\mnv3l.onnx D:\dev\models\mobilenetv3_large_embed.onnx
# nguồn: huggingface.co/Carve/LaMa-ONNX, revision c3c0c9e4, lama_fp32.onnx
uv run fix_lama.py D:\dev\model-src\inpaint\lama_fp32.onnx D:\dev\models\lama_512.onnx
# nguồn: huggingface.co/fal/AuraFace-v1, glintr100.onnx (SHA-256 a7933ea5…); chỉ lấy file này, các file khác của gói là của InsightFace
uv run --script to_fp16.py D:\dev\model-src\faceid\auraface.onnx D:\dev\models\auraface_fp16.onnx
```

Chép SHA-256 và kích thước in ra vào `crates/pa-ai/src/models.rs`. File `.onnx` và `.tflite` không bao giờ commit.

## Model đã chuyển

| Model | Nguồn | License | Lệch bản gốc |
| --- | --- | --- | --- |
| `face_landmarker_v2.onnx` | MediaPipe `face_landmarker.task` (float16/latest, SHA-256 `64184e22…`), `face_landmarks_detector.tflite` | Apache-2.0 | 9,8e-4 px (khung 256) |
| `face_blendshapes_v2.onnx` | cùng gói, `face_blendshapes.tflite` | Apache-2.0 | 1,4e-6 |
| `mobilenetv3_large_embed.onnx` | `timm/mobilenetv3_large_100.ra_in1k` (ImageNet-1k), bản ONNX của onnx-community; trọng số đã đối chiếu với safetensors của timm | Apache-2.0 | 0 |
| `skin_segmenter.onnx` | MediaPipe `selfie_multiclass_256x256.tflite` (float32/latest, SHA-256 `c6748b12…`), 6 lớp: nền, tóc, da cơ thể, da mặt, áo, khác | Apache-2.0 | 3,3e-5 |
| `auraface_fp16.onnx` | AuraFace-v1 (fal), `glintr100.onnx`; tác giả không công bố tên bộ ảnh huấn luyện, cần hỏi lại trước khi bán | Apache-2.0 | cosine với bản gốc ≥ 0,9999 ([spike](../../spikes/face-identity/README.md)) |
| `lama_512.onnx` | Big-LaMa (`advimman/lama`), bản ONNX của Carve (SHA-256 `1faef530…`) | Apache-2.0; huấn luyện trên Places2 | 1,6e-3 (thang 0..255) |
