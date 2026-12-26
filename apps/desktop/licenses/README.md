# apps/desktop/licenses/

Văn bản giấy phép của thành phần bên thứ ba **không** tự mang theo file giấy phép trong Cargo, pnpm hay vcpkg. `scripts/third-party-notices.mjs` ghép chúng với giấy phép của crate Rust, gói JS và thư viện vcpkg thành `THIRD-PARTY-NOTICES.txt` trong bộ cài.

| File | Dùng cho | Nguồn |
| --- | --- | --- |
| `apache-2.0.txt` | model MediaPipe, MobileNetV3 (timm), LaMa | apache.org |
| `yunet-LICENSE.txt` | model YuNet (MIT) | `opencv/opencv_zoo`, `models/face_detection_yunet` |
| `onnxruntime-LICENSE.txt`, `onnxruntime-ThirdPartyNotices.txt` | ONNX Runtime 1.31.0, link tĩnh trong `pa-ai-worker` | tag `v1.31.0` của `microsoft/onnxruntime` |
| `directml-LICENSE.txt` | `DirectML.dll` 1.15.4; mục 1a cho phép phân phối kèm ứng dụng Windows | gói NuGet `Microsoft.AI.DirectML` 1.15.4 |

Nâng phiên bản `ort` thì lấy lại các file của ONNX Runtime và DirectML cho đúng phiên bản.
