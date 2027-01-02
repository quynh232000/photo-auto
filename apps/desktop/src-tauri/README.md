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
| `src/export.rs`             | lô xuất = nhóm job `export`, mỗi ảnh một job `export.photo` (tối đa 3 ảnh cùng lúc) bằng `pa-render` (kèm LUT sáng tạo, bản đồ da và các vật đã xoá; không dựng được thì ảnh đó báo lỗi chứ không xuất thiếu), hoặc chép nguyên file RAW gốc (không cho chép vào thư mục đang chứa ảnh gốc); tên file lập trước cho cả lô, tuỳ chọn chia thư mục con theo phần lễ; tạm dừng/tiếp tục/huỷ/thử lại ảnh lỗi theo lô; báo cáo đọc từ DB |
| `src/ai.rs`                 | `AiService` (một worker AI cho cả app, khởi động lười, lưu GPU bị chặn) và job `analyze_photo` (tối đa 2 ảnh cùng lúc) ghi mặt/embedding/độ nét vào catalog |
| `src/culling.rs`            | lọc tự động: đọc kết quả phân tích, chạy `pa-culling`, ghi nhóm/điểm và áp cờ đề xuất; nhớ độ nghiêm theo dự án |
| `src/job_groups.rs`         | theo dõi các lượt job cùng loại nhóm (phân tích AI, đo ảnh): số ảnh chờ, số lỗi, huỷ mọi lượt đang chờ |
| `src/body_serial.rs`        | job `read_body_serials`: đọc bổ sung serial thân máy cho dự án cũ khi mở dự án |
| `src/measure.rs`            | job `measure_photo` cho Smart Normalize: mở mỗi RAW một lần, lưu số đo màu vào bảng `analysis` và ảnh đo 512 px; đo da ngay trước khi cân, từ ảnh đo đã lưu |
| `src/proxy.rs`              | định dạng ảnh đo `RGB9E5` (`cache/normalize/<file_hash>.rgb9e5`, ~0,7 MB mỗi ảnh): đọc, ghi, thu nhỏ |
| `src/baseline.rs`           | nền phơi sáng của từng ảnh: đo từ JPEG của máy một lần, lưu vào bảng `analysis`, mọi nơi đọc cùng một số |
| `src/engine.rs`             | đếm ảnh còn dùng engine màu cũ; chuyển cả dự án sang engine mới trong một giao dịch |
| `src/normalize.rs`          | cân theo cảnh (05 §5): chạy `pa-normalize`, ghi cảnh và `recipe.normalize`; chỉnh, khoá, tách, gộp cảnh; đổi mục tiêu; lấy một ảnh làm màu da chuẩn; áp phần chỉnh của một ảnh cho cả cảnh |
| `src/ceremony.rs`           | phần lễ của cảnh (Vu quy, Rước dâu…): danh sách phần theo dự án, đặt phần cho cả cảnh (nhãn lưu theo ảnh), đếm ảnh và báo phần còn ít; tên thư mục của từng phần khi xuất |
| `src/normalize_report.rs`   | chỉ biên dịch khi test: đo độ đều trong cảnh, và độ khớp với ảnh màu da chuẩn, trên một dự án thật (xem dưới) |
| `src/develop.rs`            | tạo & cache đĩa `WorkingImage` (RGBA16F Rec.2020, đã khôi phục vùng cháy) từ `pa-raw` + `pa-color`; dựng mask Highlights / Shadows. Cache tối đa 20 GB và không quá nửa chỗ còn dành được (`fs4` đọc dung lượng trống), đầy thì bỏ ảnh lâu không mở nhất |
| `src/skin.rs`               | làm mịn da: dựng bản đồ da của một ảnh khi cần (tìm da qua AI + `pa-retouch`), lưu `cache/skin/`; preview và bản xuất dùng chung. Test `skin_report` đo và xuất thử trên ảnh thật |
| `src/person.rs`             | mask người của một ảnh cho phần chỉnh từng vùng: dựng khi cần, lưu `cache/person/`; preview và bản xuất dùng chung. Test `person_report` đo và xuất thử trên ảnh thật |
| `src/skin_batch.rs`         | áp mức da cho nhiều ảnh trong một giao dịch, rồi dựng sẵn bản đồ da bằng job `skin_map` (từng ảnh một); hoàn tác, báo cáo từng lượt |
| `src/people.rs`             | tìm mọi ảnh có một người: job `identify_faces` tính vector từng khuôn mặt (chỉ khi người dùng yêu cầu), gom người, nhớ mặt đã xác nhận hay bỏ ra, áp mức da riêng qua `skin_batch`, xoá dữ liệu khuôn mặt. Test `people_report` đo trên một bản sao dự án |
| `src/retouch.rs`            | xoá vật thể và bóp eo: dựng miếng vá của từng phép sửa khi cần (LaMa + `pa-retouch`), lưu `cache/retouch/` (tối đa 4 GB); nạp sẵn ảnh cỡ gốc và model khi mở công cụ. Test `retouch_report` đo và xuất thử trên ảnh thật |
| `src/frame_server.rs`       | máy chủ HTTP loopback có token phiên (ADR-09): khung ảnh `RGBA16F`, ảnh đo `RGB9E5`, bản đồ da `RGBA8` và mask tông `RG32F` của cả hai; `/blob/` cho dữ liệu chỉ tải một lần (các vùng vừa xoá vật thể) |
| `src/delivery.rs`           | soát bộ ảnh trước khi giao: ảnh lệch cảnh, ảnh gần trùng, ảnh khách chọn bị thiếu; dấu "cố ý" |
| `src/delivery_tone.rs`      | tìm ảnh nhảy sáng, nhảy màu: dựng cùng một ảnh theo recipe của nó và theo cách chỉnh chung của cảnh rồi so |
| `src/delivery_report.rs`    | chỉ biên dịch khi test: cài lỗi vào một dự án thật rồi đo tỉ lệ bắt được và báo nhầm (xem dưới) |
| `src/photo_codes.rs`        | tìm ảnh theo danh sách mã khách gửi (`0123, DSC_0789, 120-125`), so theo tên file; mã không chắc để người dùng chọn |
| `src/find_by_image.rs`      | tìm ảnh gốc từ ảnh khách gửi: lấy ứng viên bằng embedding đã lưu, căn khớp và chấm điểm bằng `pa-match`; mở thư mục người dùng thả vào. Test `simulated_client_photos` đo trên ảnh giả lập của `spikes/find-by-image` |
| `src/presets.rs`            | liệt kê (gồm preset có sẵn của `pa-color`), lưu/xoá preset JSON, áp preset hàng loạt theo 05 §3, nhập preset Lightroom `.xmp`           |
| `src/preset_upload.rs`      | gửi bản sao `.xmp` vừa nhập lên server `apps/fileapp` ở nền, mặc định bật, tắt bằng `PA_PRESET_UPLOAD=0` (đổi server: `PA_PRESET_UPLOAD_URL`) |
| `src/sidecar.rs`            | sidecar `.pa.json` (ADR-04): ghi tay, tự ghi khi bật thiết lập dự án, tìm ảnh chưa chỉnh có sidecar và khôi phục (catalog thắng) |
| `src/project_settings.rs`   | `ProjectSettings` gửi UI (tự ghi sidecar…), đọc/ghi bảng `project_setting` của catalog       |
| `src/logging.rs`            | ghi log ra file xoay vòng theo ngày trong thư mục log của app (`PA_LOG` đổi mức), ghi cả panic |
| `src/luts.rs`               | kho LUT `.cube` theo nội dung (`<project>/luts/<sha256>.cube`), tra theo `lut_ref.hash` cho preview và xuất |
| `src/protocol.rs`           | handler giao thức `pa://` phục vụ ảnh cache nhỏ (`thumbs/`, `previews/`, `faces/`) theo ADR-09        |
| `src/commands.rs`           | lệnh cho UI: `app_info`, `pick_folder`, `project_*` (gồm `project_settings_*`), `library_*` (gồm `library_sidecar_candidates`, `library_restore_sidecars`), `develop_*`, `presets_*`, `export_*`, `delivery_*`, `ai_status`, `ai_restart`, `analysis_*`, `culling_*`, `normalize_*`, `ceremony_*`, `engine_status`, `engine_upgrade`, `skin_batch_*`, `people_*` |
| `tauri.conf.json`           | cấu hình Tauri: cửa sổ, CSP, dev URL, icon. **Không** có `productName` (ADR-11)             |
| `tauri.brand.conf.json`     | sinh tự động từ `config/brand.json` (`pnpm brand-config`), gitignore                        |
| `tauri.installer.conf.json` | sinh tự động bởi `pnpm tauri:installer` (resource + NSIS), gitignore                       |
| `capabilities/default.json` | quyền của cửa sổ chính                                                                      |
| `icons/`                    | icon tạm (sinh bằng `pnpm tauri icon`), thay khi có logo                                    |

**Định danh:** `identifier` = `app.photoauto.desktop` là **tạm**. ADR-11 yêu cầu chốt trước bản phát hành đầu, không chứa tên thương mại, sau đó không đổi.
**Đo Smart Normalize trên dự án thật** (đóng app trước; nên chạy trên một bản sao của thư mục dự án, đã cân ít nhất một lần):

```powershell
$env:PA_NORMALIZE_PROJECT = 'D:\dev\target\photo-auto\ban-sao-du-an'
cargo test -p pa-desktop --lib report_on_project -- --ignored --nocapture
cargo test -p pa-desktop --lib reference_on_project -- --ignored --nocapture   # màu da chuẩn, ~1 phút
# soát lỗi trước khi giao: cài lỗi trong bộ nhớ rồi đếm tỉ lệ bắt được, ~1 phút
cargo test -p pa-desktop --lib planted_faults -- --ignored --nocapture
# phân tích phần còn thiếu của một BẢN SAO dự án rồi lọc lại (cần PA_AI_MODELS và pa-ai-worker đã build)
$env:PA_ANALYZE_PROJECT = '<bản sao dự án>'
cargo test -p pa-desktop --lib analyze_report -- --ignored --nocapture
```

**Thêm lệnh mới:** viết hàm trong `src/commands.rs` (hoặc file con theo domain), thêm vào `generate_handler!`, thêm quyền vào capability nếu là lệnh plugin.
