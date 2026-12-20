# apps/desktop/src-tauri/

Rust shell của app desktop (crate `pa-desktop`, thuộc Cargo workspace gốc). Chỉ khởi tạo Tauri và nối UI với các crate `pa-*`; không chứa nghiệp vụ.

| Đường dẫn                   | Vai trò                                                                                     |
| --------------------------- | ------------------------------------------------------------------------------------------- |
| `Cargo.toml`                | crate `pa-desktop` (lib `pa_desktop_lib` + binary), kế thừa lint workspace (`missing_docs`) |
| `build.rs`                  | `tauri_build::build()`                                                                      |
| `src/main.rs`               | điểm vào, ẩn console ở bản release (Windows)                                                |
| `src/lib.rs`                | `run()`: dựng `tauri::Builder`, đăng ký `AppState`, `pa://`, lệnh và đóng dự án khi thoát   |
| `src/state.rs`              | `AppState`: quản lý dự án đang mở (`Catalog` + `JobRunner`) và phát event `jobs:event`      |
| `src/import.rs`             | job nhập thư mục nguồn (`import_source`): quét RAW/JPEG, đọc EXIF, sinh thumb/preview cache |
| `src/export.rs`             | lô xuất = nhóm job `export`, mỗi ảnh một job `export.photo` (tối đa 3 ảnh cùng lúc) bằng `pa-render` (kèm LUT sáng tạo); tên file lập trước cho cả lô; tạm dừng/tiếp tục/huỷ/thử lại ảnh lỗi theo lô; báo cáo đọc từ DB |
| `src/ai.rs`                 | `AiService` (một worker AI cho cả app, khởi động lười, lưu GPU bị chặn) và job `analyze_photo` (tối đa 2 ảnh cùng lúc) ghi mặt/embedding/độ nét vào catalog |
| `src/culling.rs`            | lọc tự động: đọc kết quả phân tích, chạy `pa-culling`, ghi nhóm/điểm và áp cờ đề xuất; nhớ độ nghiêm theo dự án |
| `src/develop.rs`            | tạo & cache đĩa `WorkingImage` (RGBA16F Rec.2020) từ `pa-raw` + `pa-color`                  |
| `src/frame_server.rs`       | máy chủ HTTP loopback có token phiên phục vụ khung ảnh `RGBA16F` (ADR-09)                   |
| `src/presets.rs`            | lưu/xoá preset JSON, áp preset hàng loạt theo 05 §3, nhập preset Lightroom `.xmp`           |
| `src/sidecar.rs`            | sidecar `.pa.json` (ADR-04): ghi tay, tự ghi khi bật thiết lập dự án, tìm ảnh chưa chỉnh có sidecar và khôi phục (catalog thắng) |
| `src/project_settings.rs`   | `ProjectSettings` gửi UI (tự ghi sidecar…), đọc/ghi bảng `project_setting` của catalog       |
| `src/luts.rs`               | kho LUT `.cube` theo nội dung (`<project>/luts/<sha256>.cube`), tra theo `lut_ref.hash` cho preview và xuất |
| `src/protocol.rs`           | handler giao thức `pa://` phục vụ ảnh cache nhỏ (`thumbs/`, `previews/`) theo ADR-09        |
| `src/commands.rs`           | lệnh cho UI: `app_info`, `pick_folder`, `project_*` (gồm `project_settings_*`), `library_*` (gồm `library_sidecar_candidates`, `library_restore_sidecars`), `develop_*`, `presets_*`, `export_*`, `ai_status`, `ai_restart`, `analysis_*`, `culling_*` |
| `tauri.conf.json`           | cấu hình Tauri: cửa sổ, CSP, dev URL, icon. **Không** có `productName` (ADR-11)             |
| `tauri.brand.conf.json`     | sinh tự động từ `config/brand.json` (`pnpm brand-config`), gitignore                        |
| `capabilities/default.json` | quyền của cửa sổ chính                                                                      |
| `icons/`                    | icon tạm (sinh bằng `pnpm tauri icon`), thay khi có logo                                    |

**Định danh:** `identifier` = `app.photoauto.desktop` là **tạm**. ADR-11 yêu cầu chốt trước bản phát hành đầu, không chứa tên thương mại, sau đó không đổi.
**Thêm lệnh mới:** viết hàm trong `src/commands.rs` (hoặc file con theo domain), thêm vào `generate_handler!`, thêm quyền vào capability nếu là lệnh plugin.
