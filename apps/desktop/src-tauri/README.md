# apps/desktop/src-tauri/

Rust shell của app desktop (crate `pa-desktop`, thuộc Cargo workspace gốc). Chỉ khởi tạo Tauri và nối UI với các crate `pa-*`; không chứa nghiệp vụ.

| Đường dẫn                   | Vai trò                                                                                     |
| --------------------------- | ------------------------------------------------------------------------------------------- |
| `Cargo.toml`                | crate `pa-desktop` (lib `pa_desktop_lib` + binary), kế thừa lint workspace (`missing_docs`) |
| `build.rs`                  | `tauri_build::build()`                                                                      |
| `src/main.rs`               | điểm vào, ẩn console ở bản release (Windows)                                                |
| `src/lib.rs`                | `run()`: dựng `tauri::Builder`, đăng ký lệnh                                                |
| `src/commands.rs`           | lệnh cho UI: `app_info`                                                                     |
| `tauri.conf.json`           | cấu hình Tauri: cửa sổ, CSP, dev URL, icon. **Không** có `productName` (ADR-11)             |
| `tauri.brand.conf.json`     | sinh tự động từ `config/brand.json` (`pnpm brand-config`), gitignore                        |
| `capabilities/default.json` | quyền của cửa sổ chính                                                                      |
| `icons/`                    | icon tạm (sinh bằng `pnpm tauri icon`), thay khi có logo                                    |

**Định danh:** `identifier` = `app.photoauto.desktop` là **tạm**. ADR-11 yêu cầu chốt trước bản phát hành đầu, không chứa tên thương mại, sau đó không đổi.
**Thêm lệnh mới:** viết hàm trong `src/commands.rs` (hoặc file con theo domain), thêm vào `generate_handler!`, thêm quyền vào capability nếu là lệnh plugin.
