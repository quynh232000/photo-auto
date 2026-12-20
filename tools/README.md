# tools/

Công cụ chạy offline trên máy dev, **không** đóng gói vào app.

| Thư mục          | Nội dung                                                                                                                 | Trạng thái |
| ---------------- | ------------------------------------------------------------------------------------------------------------------------ | ---------- |
| `model-export/`  | Python (uv): chuyển model sang ONNX, so với bản gốc (sai lệch < 1e-3), file ra ổn định từng byte                          | Có (Phase 3) |
| `golden-images/` | bộ ảnh chuẩn + số liệu kỳ vọng cho test tương đương preview/export (ADR-03) và demosaic (ADR-12). Ảnh thật nằm ngoài git | Phase 1    |

Python chỉ được dùng ở đây (ADR-02).
