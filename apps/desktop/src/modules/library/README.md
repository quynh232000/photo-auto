# modules/library

Module Thư viện ảnh (W1): tạo/mở dự án, nhập thư mục RAW/JPEG chạy nền, duyệt lưới ảnh ảo hoá, lọc theo cờ/sao/nhãn màu/thư mục nguồn, xem lớn (Loupe) và phím tắt chuẩn photographer.

Sau mỗi lần nhập xong (job `import_source` kết thúc `done`), nếu có ảnh chưa chỉnh mà cạnh file gốc có sidecar `.pa.json`, dải nhắc dưới thanh công cụ hỏi **Khôi phục** / **Bỏ qua** (ADR-04: ảnh đã có recipe không bị đè). Mở dự án không tự hỏi, để không nhắc lại những ảnh đã bỏ qua.

## Tệp

| Đường dẫn | Vai trò |
| --- | --- |
| `index.ts` | Public API: chỉ xuất `LibraryWorkspace` và các kiểu domain |
| `types/index.ts` | Kiểu dữ liệu khớp JSON camelCase từ `pa-catalog`, `pa-jobs`, `pa-desktop` |
| `api/library.keys.ts` | Khoá React Query cho dự án, thư mục nguồn, lưới ảnh, ứng viên sidecar, thống kê job |
| `api/library.api.ts` | Hàm gọi lệnh Tauri qua `@/core/ipc` |
| `store/library.store.ts` | State UI cục bộ (Zustand): bộ lọc, vùng chọn, ảnh đang xem lớn, cỡ ô, tiến độ nhập, số lần nhập xong và trạng thái bỏ qua lời nhắc sidecar |
| `hooks/use-library.ts` | Hook React Query + lắng nghe event `jobs:event` để cập nhật tiến độ và lưới ảnh, ghi nhận job nhập xong; `useSidecarCandidates`, `useRestoreSidecars` |
| `hooks/use-library-shortcuts.ts` | Phím tắt (`P`/`X`/`U`, `0`–`5`, `6`–`9`, `Shift+0`, mũi tên, `Space`/`Enter`, `Esc`) |
| `lib/format.ts` | Định dạng tên file, tốc độ màn trập, bảng màu nhãn |
| `components/library-workspace.tsx` | Component gốc ghép toàn bộ màn hình Thư viện |
| `components/project-welcome.tsx` | Màn chào tạo dự án mới hoặc mở dự án có sẵn |
| `components/library-toolbar.tsx` | Thanh công cụ: nút nhập thư mục, tiến độ job, bộ lọc, cỡ ô lưới |
| `components/photo-grid.tsx` | Lưới ảnh ảo hoá 60 fps hiển thị thumbnail qua `pa://` |
| `components/sidecar-restore-banner.tsx` | Dải nhắc khôi phục recipe từ `.pa.json` sau khi nhập |
| `components/photo-loupe.tsx` | Màn xem lớn preview 2048 px kèm thanh EXIF và nút gắn cờ/sao/nhãn |

## Phụ thuộc

- Chỉ import từ `@/core/ipc` và `@/core/ui` (không phụ thuộc module domain khác).
- Nối với Rust core qua lệnh `project_*`, `library_*`, `jobs_counts`, `pick_folder`, sự kiện `jobs:event` và giao thức `pa://`.
