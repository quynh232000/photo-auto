# packages/

Package TypeScript dùng chung, scope `@photo-auto/*` (định danh kỹ thuật cố định, không chứa tên thương mại, ADR-11). Mỗi package có `README.md` và một điểm xuất duy nhất `src/index.ts`.

| Package          | Nội dung                                                                        | Trạng thái |
| ---------------- | ------------------------------------------------------------------------------- | ---------- |
| [brand/](brand/) | `@photo-auto/brand`: thông tin thương hiệu đọc từ `config/brand.json`           | có         |
| `shared-types/`  | `@photo-auto/shared-types`: schema EditRecipe, DTO, sinh từ Rust (ts-rs/specta) | Phase 1    |
| [gl-pipeline/](gl-pipeline/) | `@photo-auto/gl-pipeline`: shader GLSL + renderer WebGL2, khớp `pa-color`       | có         |

**Phụ thuộc:** package không import từ `apps/`. Tránh vòng phụ thuộc giữa các package (Biome `noImportCycles`).
