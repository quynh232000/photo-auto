# modules/settings

Cài đặt ứng dụng: GPU/EP cho AI, thư mục và dung lượng cache, ngôn ngữ, thông tin phiên bản (xem [01-architecture](../../../../../docs/design/01-architecture.md)). Hiện mới có khối **thông tin ứng dụng**, dùng để kiểm tra đường IPC UI → Rust.

| Đường dẫn                          | Vai trò                                                                  |
| ---------------------------------- | ------------------------------------------------------------------------ |
| `index.ts`                         | public API: `AppInfoPanel`, `useAppInfo`, `appInfoQuery`, kiểu `AppInfo` |
| `api/settings.keys.ts`             | khoá React Query (riêng tư)                                              |
| `api/get-app-info.ts`              | gọi lệnh Rust `app_info` qua `core/ipc`; query options                   |
| `hooks/use-app-info.ts`            | hook React Query                                                         |
| `components/app-info-panel.tsx`    | khối thông tin ứng dụng                                                  |
| `components/internal/info-row.tsx` | dòng nhãn–giá trị (riêng tư)                                             |
| `types/index.ts`                   | kiểu `AppInfo`                                                           |
| `store/`, `lib/`                   | chưa dùng (Zustand store và hàm thuần của module)                        |

**Phụ thuộc:** `core/ipc`, `core/config`. Lệnh Rust: `app_info` trong `src-tauri/src/commands.rs`.
**Được dùng bởi:** route `/settings`.
