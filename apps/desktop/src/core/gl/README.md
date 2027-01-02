# src/core/gl/

Vẽ ảnh nhỏ theo recipe, dùng chung cho màn Cảnh và dải ảnh của màn Chỉnh màu. Import qua `@/core/gl`.

| File | Vai trò |
| --- | --- |
| `index.ts` | cửa ra ngoài |
| `tile-renderer.ts` | `TileRenderer`: vẽ hàng chục ảnh nhỏ bằng **một** ngữ cảnh WebGL dùng chung rồi chép sang canvas của từng ô. Nguồn là ảnh đo của dự án (màu khớp ảnh xuất) hoặc JPEG của máy (ảnh nào cũng có, màu gần đúng) |

Mỗi màn giữ một `TileRenderer` và gọi `dispose()` khi rời màn. Ảnh giữ trên GPU theo LRU, kéo thanh trượt chỉ chạy lại shader.

Phụ thuộc: `@photo-auto/gl-pipeline`.
