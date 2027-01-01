# modules/export

Module Xuất ảnh hàng loạt (Phase 2). Bố cục theo hộp thoại Export của các app chỉnh ảnh: cột trái là preset xuất (dựng sẵn + của người dùng), cột phải là các mục cấu hình (Ảnh xuất · Vị trí lưu · Đặt tên file · Định dạng · Kích thước · Làm nét đầu ra · Thông tin ảnh), chân có tóm tắt và nút Xuất. Lượt xuất chạy nền qua `pa-jobs` + `pa-render`; tiến độ hiện ở khung nổi góc dưới phải trên mọi màn.

Có ba cách mở:
- **Hộp thoại** từ Develop (nút "Xuất…" hoặc `Ctrl+Shift+E`), chọn sẵn "Ảnh đang chỉnh". Lớp `app` nối nút này với `openExportDialog`, nên Develop không import module này.
- **Trang** `/export` từ thanh điều hướng (cùng form).
- `openExportDialog(context)` từ bất cứ màn nào khác.

Mỗi lần bấm Xuất tạo một **lô** trong hàng đợi (nhóm job `export`, mỗi ảnh một job, tối đa 3 ảnh cùng lúc). Có thể xếp nhiều lô liên tiếp. Lô lưu trong `catalog.db`: tắt app giữa chừng thì lần mở sau chạy tiếp từ ảnh còn dở, lô đang tạm dừng vẫn tạm dừng. Khung tiến độ có một thẻ cho mỗi lô: tạm dừng/tiếp tục, huỷ, xem lỗi, thử lại ảnh lỗi.

Cấu hình đang soạn và preset người dùng được nhớ trong `localStorage` (`pa.export.settings.v1`, `pa.export.presets.v1`).

File xuất luôn nhúng profile ICC sRGB. Mục **Thông tin ảnh** chọn có ghi máy ảnh, ống kính, thông số và giờ chụp (EXIF) hay không, và nhập tác giả, bản quyền (EXIF + XMP, giữ dấu tiếng Việt). Ba trường này là thiết lập chung của người dùng, không thuộc preset (`NON_PRESET_KEYS`), nên đổi preset không làm mất. Tên phần mềm (EXIF `Software`) do Rust điền từ `package_info` khi xếp lô.

Mục **Làm nét đầu ra** chọn nơi xem (Tắt / Màn hình / Giấy bóng / Giấy mờ) và mức (Nhẹ / Chuẩn / Cao), gửi xuống Rust thành `sharpenOutput` (05 §2). Đây là trường của preset: "Xem online" và "Mạng xã hội" bật Màn hình · Chuẩn, hai preset còn lại tắt. Preset người dùng lưu trước khi có mục này được coi là tắt.

Định dạng **File gốc (RAW)** (preset dựng sẵn "File RAW gốc") chép nguyên file gốc của nhóm ảnh đang chọn, ví dụ "Ảnh giữ" sau khi AI lọc. Không áp chỉnh sửa nào nên form ẩn Kích thước, Làm nét và Thông tin ảnh; mẫu tên và cách xử lý trùng tên vẫn dùng. JPEG chụp kèm RAW không được chép theo. Rust từ chối thư mục đang chứa ảnh gốc của dự án.

**Chia thư mục theo phần lễ** (mục Vị trí lưu, mặc định tắt): mỗi phần đặt ở màn Cảnh thành một thư mục con, vd. `Nhà gái - Vu quy`; ảnh chưa đặt vào `Chưa đặt phần lễ`. Form hiện trước các thư mục và số ảnh. `{seq}` đánh số liên tục cả lô, không bắt đầu lại ở mỗi thư mục. Đây là thiết lập chung, không thuộc preset. Với file gốc, Rust kiểm từng thư mục con chứ không chỉ thư mục đích.

## Tệp

| Đường dẫn | Vai trò |
| --- | --- |
| `index.ts` | Public API: `ExportWorkspace`, `ExportDialog`, `ExportProgressDock`, `openExportDialog`, các kiểu cấu hình |
| `types/index.ts` | Kiểu `ExportFormat`, `ConflictPolicy`, `OutputSharpen`, `ExportProfile`, `ExportMetadataOptions`, `ExportBatchReport` (khớp JSON `pa-render`/`pa-desktop`) |
| `api/export.api.ts` | Lệnh Tauri: `export_*`, `library_list_photos` (Pick / có sao / bộ sưu tập / tất cả), `library_collections`, `pick_folder`, `reveal_folder` |
| `api/export.keys.ts` | Khoá React Query của module |
| `api/use-export-batches.ts` | Hook theo dõi các lô xuất (đọc từ `catalog.db`), làm mới theo sự kiện `jobs:event` (gộp 250 ms) |
| `store/export.store.ts` | Zustand: hộp thoại mở/đóng + ngữ cảnh, cấu hình đang soạn (gồm metadata, làm nét), preset dựng sẵn/người dùng, `SHARPEN_MEDIUM_LABELS`, `toExportProfile`, `describeOutput`, `resolveDestDir` |
| `components/export-form.tsx` | Form chính (preset + các mục cấu hình + tên file ví dụ + chân tóm tắt), dùng chung cho hộp thoại và trang |
| `components/ceremony-folders.tsx` | Xem trước các thư mục con khi chia theo phần lễ, nhắc khi còn ảnh chưa đặt |
| `components/export-dialog.tsx` | Modal bọc form; `Esc`/bấm nền để đóng, chặn phím tắt của màn bên dưới khi đang mở |
| `components/export-progress-dock.tsx` | Khung tiến độ nổi, một thẻ cho mỗi lô: tạm dừng/tiếp tục, huỷ, thời gian còn lại, xem lỗi, thử lại ảnh lỗi, mở thư mục, thu nhỏ |
| `components/export-workspace.tsx` | Trang `/export` đặt form trong khung giữa trang |

## Phụ thuộc

`@/core/ipc` (lệnh và sự kiện Tauri), React Query, Zustand. Lệnh Rust ở `apps/desktop/src-tauri/src/commands.rs` (`export_start_batch`, `export_ceremony_folders`, `export_pause`, `export_resume`, `export_cancel`, `export_retry_failed`, `export_batches`, `export_clear_finished`, `pick_folder`, `reveal_folder`).
