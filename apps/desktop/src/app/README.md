# src/app/

Tầng **định tuyến và ghép module**: không gọi Rust trực tiếp, không chứa nghiệp vụ. Trang chỉ import public API (`index.ts`) của module và component từ `core/ui`.

| File                        | Vai trò                                                                     |
| --------------------------- | --------------------------------------------------------------------------- |
| `app.tsx`                   | gốc cây React: `Providers` + `RouterProvider`                               |
| `providers.tsx`             | React Query client (không tự thử lại)                                       |
| `router.tsx`                | bảng route (hash router)                                                    |
| `layout.tsx`                | khung cửa sổ: điều hướng trái + `<Outlet />`; đặt tiêu đề cửa sổ theo brand |
| `routes/library-page.tsx`   | `/library` (trạng thái trống)                                               |
| `routes/settings-page.tsx`  | `/settings` = module `settings`                                             |
| `routes/not-found-page.tsx` | đường dẫn không tồn tại                                                     |

Ghép module theo route (01-architecture): `/library` = library + jobs, `/cull/:projectId` = culling + library, `/develop/:photoId` = develop + presets + normalize + library, `/export` = export + jobs. Glue chỉ dùng cho một route đặt ở `routes/_components/`.
