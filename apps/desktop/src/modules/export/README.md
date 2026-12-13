# modules/export

Module Xuất ảnh hàng loạt (Phase 2): cấu hình `ExportProfile` (JPEG / TIFF 16-bit, chất lượng, giới hạn cạnh dài, mẫu tên file, chính sách trùng tên), chọn tập ảnh (ảnh Pick hoặc toàn bộ dự án), chạy nền qua `pa-jobs` + `pa-render` và theo dõi tiến độ / tạm dừng / huỷ trực tiếp.

## Tệp

| Đường dẫn | Vai trò |
| --- | --- |
| `index.ts` | Public API: chỉ xuất `ExportWorkspace` và các kiểu cấu hình |
| `types/index.ts` | Kiểu `ExportFormat`, `ConflictPolicy`, `ExportProfile`, `ExportBatchReport` |
| `api/export.api.ts` | Hàm gọi lệnh Tauri (`export_*`, `library_list_photos`, `pick_folder`) qua `@/core/ipc` |
| `components/export-workspace.tsx` | Giao diện cấu hình xuất, theo dõi tiến độ và báo cáo lỗi từng ảnh |
