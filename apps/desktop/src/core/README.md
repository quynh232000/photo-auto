# src/core/

Lớp kỹ thuật **trung lập domain** dùng chung cho mọi module. **Không được** import từ `modules/` (Biome chặn) và không chứa nghiệp vụ. Chỉ đưa thứ gì vào đây khi từ hai module trở lên cần (Rule of Two). Không bao giờ tạo `core/entities`.

| Thư mục   | Nội dung                                                                                                              |
| --------- | --------------------------------------------------------------------------------------------------------------------- |
| `ipc/`    | `command()` gọi lệnh Rust có kiểu, `IpcError`, `setWindowTitle()`. Sau này thêm `loadFrame(key)` cho ảnh lớn (ADR-09) |
| `ui/`     | component dùng chung: nút, biểu tượng, nhóm chọn một, mũ phím, khung trang… (xem [ui/README.md](ui/README.md))                                                                            |
| `config/` | cấu hình tĩnh lúc build: `brand` (từ `@photo-auto/brand`)                                                             |
| `lib/`    | recipe đang sao chép, kiểu mô tả phím tắt                                                                                          |

Dự kiến thêm theo [01-architecture](../../../../docs/design/01-architecture.md): `gl` (bọc `@photo-auto/gl-pipeline`), `virtual-grid`, `hotkeys`, `i18n`.
