# apps/

Các ứng dụng chạy được (runnable units, xem [01-architecture](../docs/design/01-architecture.md)). Mỗi app là một package trong workspace pnpm, có `README.md` riêng.

| App          | Nội dung                                                                                                              | Trạng thái |
| ------------ | --------------------------------------------------------------------------------------------------------------------- | ---------- |
| `desktop/`   | Tauri v2: `src/` (React UI, cấu trúc `app/` → `modules/` → `core/`) + `src-tauri/` (Rust shell, gọi các crate `pa-*`) | Phase 1    |
| `cloud-api/` | NestJS: license, preset, update manifest                                                                              | Phase 5    |
| `admin-web/` | quản trị license tối giản                                                                                             | TBD        |

**Phụ thuộc:** app được phép dùng `packages/*` và `crates/*`; không app nào import app khác. Không lấy code từ `spikes/`.
