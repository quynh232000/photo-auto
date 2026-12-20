# modules/settings

Cài đặt ứng dụng: GPU/EP cho AI, thư mục và dung lượng cache, ngôn ngữ, thông tin phiên bản (xem [01-architecture](../../../../../docs/design/01-architecture.md)). Hiện có khối **Dự án** (thiết lập riêng của dự án đang mở, lưu trong catalog: tự ghi sidecar `.pa.json`), khối **AI** (thiết bị đang chạy, GPU, model, lần sập, khởi động lại) và khối **thông tin ứng dụng**.

| Đường dẫn                          | Vai trò                                                                  |
| ---------------------------------- | ------------------------------------------------------------------------ |
| `index.ts`                         | public API: `AiPanel`, `AppInfoPanel`, `ProjectSettingsPanel`, `useAppInfo`, `appInfoQuery`, kiểu `AppInfo`, `ProjectSettings` |
| `api/settings.keys.ts`             | khoá React Query (riêng tư)                                              |
| `api/get-app-info.ts`              | gọi lệnh Rust `app_info` qua `core/ipc`; query options                   |
| `api/project-settings.ts`          | lệnh `project_settings_get` / `project_settings_set`; query options |
| `hooks/use-project-settings.ts`    | hook đọc/sửa thiết lập dự án |
| `components/project-settings-panel.tsx` | khối Dự án: công tắc tự ghi `.pa.json` |
| `api/ai-status.ts`                 | lệnh `ai_status` / `ai_restart`; query options (làm mới mỗi 3 s) |
| `hooks/use-ai-status.ts`           | hook đọc trạng thái và khởi động lại AI |
| `components/ai-panel.tsx`          | khối AI |
| `hooks/use-app-info.ts`            | hook React Query                                                         |
| `components/app-info-panel.tsx`    | khối thông tin ứng dụng                                                  |
| `components/internal/info-row.tsx` | dòng nhãn–giá trị (riêng tư)                                             |
| `types/index.ts`                   | kiểu `AiStatus`, `AppInfo`, `ProjectSettings` |
| `store/`, `lib/`                   | chưa dùng (Zustand store và hàm thuần của module) |

**Phụ thuộc:** `core/ipc`, `core/config`. Lệnh Rust: `app_info`, `project_settings_get`, `project_settings_set`, `ai_status`, `ai_restart` trong `src-tauri/src/commands.rs`.
**Được dùng bởi:** route `/settings`.
