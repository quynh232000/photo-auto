# src/core/gl/

Vẽ ảnh theo recipe, dùng chung cho màn Cảnh và mọi chỗ hiện ảnh đã chỉnh (module [`edited-photo`](../../modules/edited-photo/README.md)). Import qua `@/core/gl`.

| File | Vai trò |
| --- | --- |
| `index.ts` | cửa ra ngoài |
| `tile-renderer.ts` | `TileRenderer`: vẽ hàng chục ảnh bằng **một** ngữ cảnh WebGL dùng chung rồi chép sang canvas của từng ô. Nguồn là ảnh đo của dự án (màu khớp ảnh xuất) hoặc JPEG của máy (ảnh nào cũng có, màu gần đúng) |

Mỗi màn giữ một `TileRenderer` cho mỗi cỡ hình và gọi `dispose()` khi rời màn. Ảnh giữ trên GPU theo LRU, kéo thanh trượt chỉ chạy lại shader. `TileRendererLimits` đặt số ảnh giữ lại và cỡ hình lớn nhất vẽ ra: mặc định 160 ảnh, 512 px; ảnh xem lớn dùng 4 ảnh, 2048 px.

Phụ thuộc: `@photo-auto/gl-pipeline`.
