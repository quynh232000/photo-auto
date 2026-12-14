# modules/export

Module Xuất ảnh hàng loạt (Phase 2). Bố cục theo hộp thoại Export của các app chỉnh ảnh: cột trái là preset xuất (dựng sẵn + của người dùng), cột phải là các mục cấu hình (Ảnh xuất · Vị trí lưu · Đặt tên file · Định dạng · Kích thước), chân có tóm tắt và nút Xuất. Lượt xuất chạy nền qua `pa-jobs` + `pa-render`; tiến độ hiện ở khung nổi góc dưới phải trên mọi màn.

Có ba cách mở:
- **Hộp thoại** từ Develop (nút "Xuất…" hoặc `Ctrl+Shift+E`), chọn sẵn "Ảnh đang chỉnh". Lớp `app` nối nút này với `openExportDialog`, nên Develop không import module này.
- **Trang** `/export` từ thanh điều hướng (cùng form).
- `openExportDialog(context)` từ bất cứ màn nào khác.

Cấu hình đang soạn và preset người dùng được nhớ trong `localStorage` (`pa.export.settings.v1`, `pa.export.presets.v1`).

## Tệp

| Đường dẫn | Vai trò |
| --- | --- |
| `index.ts` | Public API: `ExportWorkspace`, `ExportDialog`, `ExportProgressDock`, `openExportDialog`, các kiểu cấu hình |
| `types/index.ts` | Kiểu `ExportFormat`, `ConflictPolicy`, `ExportProfile`, `ExportBatchReport` (khớp JSON `pa-render`/`pa-desktop`) |
| `api/export.api.ts` | Lệnh Tauri: `export_*`, `library_list_photos` (Pick / có sao / tất cả), `pick_folder`, `reveal_folder` |
| `api/export.keys.ts` | Khoá React Query của module |
| `api/use-export-report.ts` | Hook theo dõi báo cáo lượt xuất, làm mới theo sự kiện `jobs:event` |
| `store/export.store.ts` | Zustand: hộp thoại mở/đóng + ngữ cảnh, cấu hình đang soạn, preset dựng sẵn/người dùng, `toExportProfile`, `resolveDestDir` |
| `components/export-form.tsx` | Form chính (preset + các mục cấu hình + tên file ví dụ + chân tóm tắt), dùng chung cho hộp thoại và trang |
| `components/export-dialog.tsx` | Modal bọc form; `Esc`/bấm nền để đóng, chặn phím tắt của màn bên dưới khi đang mở |
| `components/export-progress-dock.tsx` | Khung tiến độ nổi: tạm dừng/tiếp tục, huỷ, thời gian còn lại, xem lỗi, mở thư mục, thu nhỏ |
| `components/export-workspace.tsx` | Trang `/export` đặt form trong khung giữa trang |

## Phụ thuộc

`@/core/ipc` (lệnh và sự kiện Tauri), React Query, Zustand. Lệnh Rust ở `apps/desktop/src-tauri/src/commands.rs` (`export_start_batch`, `export_pause`, `export_resume`, `export_cancel`, `export_report`, `pick_folder`, `reveal_folder`).
