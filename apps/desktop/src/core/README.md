# src/core/

Lớp kỹ thuật **trung lập domain** dùng chung cho mọi module. **Không được** import từ `modules/` (Biome chặn) và không chứa nghiệp vụ. Chỉ đưa thứ gì vào đây khi từ hai module trở lên cần (Rule of Two). Không bao giờ tạo `core/entities`.

| Thư mục   | Nội dung                                                                                                              |
| --------- | --------------------------------------------------------------------------------------------------------------------- |
| `ipc/`    | `command()` gọi lệnh Rust có kiểu, `IpcError`, `setWindowTitle()`. Sau này thêm `loadFrame(key)` cho ảnh lớn (ADR-09) |
| `ui/`     | component dùng chung: `Page`, `EmptyState`                                                                            |
| `config/` | cấu hình tĩnh lúc build: `brand` (từ `@photo-auto/brand`)                                                             |
| `lib/`    | hàm tiện ích thuần (chưa có)                                                                                          |

Dự kiến thêm theo [01-architecture](../../../../docs/design/01-architecture.md): `gl` (bọc `@photo-auto/gl-pipeline`), `virtual-grid`, `hotkeys`, `i18n`.
