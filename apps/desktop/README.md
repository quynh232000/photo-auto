# apps/desktop

App desktop (Tauri v2): UI React chạy trong webview + Rust shell nối với các crate `pa-*`. Tên hiển thị lấy từ `config/brand.json` (ADR-11), không viết cứng.

## Cấu trúc

| Đường dẫn                                       | Vai trò                                                                  |
| ----------------------------------------------- | ------------------------------------------------------------------------ |
| `src/main.tsx`                                  | điểm vào UI, gắn `<App />`                                               |
| `src/styles.css`                                | CSS toàn cục (Tailwind v4, nền tối)                                      |
| [src/app/](src/app/)                            | định tuyến + ghép module (không gọi Rust, không nghiệp vụ)               |
| [src/modules/](src/modules/)                    | module domain, mỗi module một cửa `index.ts`                             |
| [src/core/](src/core/)                          | lớp kỹ thuật trung lập: `ipc`, `ui`, `config`, `lib`                     |
| [src-tauri/](src-tauri/)                        | Rust shell (crate `pa-desktop` trong Cargo workspace)                    |
| [scripts/](scripts/)                            | sinh cấu hình Tauri từ brand, build bộ cài Windows                       |
| [licenses/](licenses/)                          | văn bản giấy phép kèm bộ cài                                             |
| `index.html`, `vite.config.ts`, `tsconfig.json` | Vite (cổng 1420, alias `@/*` → `src/*`), TS kế thừa `tsconfig.base.json` |

Chiều phụ thuộc một chiều: `app → modules → core`. Biome chặn import vào bên trong module (`@/modules/*/*`), chặn `core` import `modules`, và chặn vòng import.

**State:** dữ liệu từ Rust → React Query (khoá theo `api/*.keys.ts` của module); state UI → Zustand trong `store/` của module.

## Chạy

```powershell
# một lần: mise install; pnpm install (ở gốc repo)
$env:CARGO_TARGET_DIR = 'D:\dev\target\photo-auto'   # build Rust ra ổ D:
pnpm --filter @photo-auto/desktop tauri:dev            # chạy dev (Vite + Rust, hot reload UI)
pnpm --filter @photo-auto/desktop tauri:build --no-bundle   # build release → <target>\release\pa-desktop.exe
pnpm --filter @photo-auto/desktop tauri:installer      # bộ cài Windows (docs/guides/windows-installer.md)
pnpm --filter @photo-auto/desktop dev                  # chỉ UI trong trình duyệt (lệnh Rust sẽ lỗi)
```

Kiểm tra: `pnpm check:types`, `pnpm lint`, `pnpm check:rust` ở gốc repo.

## Ghi chú

- `bundle.active` tắt ở `tauri.conf.json`; chỉ `tauri:installer` bật nó, qua cấu hình sinh tự động. Ký số để Phase 5.
- Đo trên máy dev (2026-12-13, i5-10300H): bản release 8,7 MB, mở cửa sổ ~22 MB working set.
