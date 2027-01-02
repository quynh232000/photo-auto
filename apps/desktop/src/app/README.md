# src/app/

Tầng **định tuyến và ghép module**: không gọi Rust trực tiếp, không chứa nghiệp vụ. Trang chỉ import public API (`index.ts`) của module và component từ `core/ui`.

| File                        | Vai trò                                                                     |
| --------------------------- | --------------------------------------------------------------------------- |
| `app.tsx`                   | gốc cây React: `Providers` + `RouterProvider`                               |
| `providers.tsx`             | React Query client: không tự thử lại, kết quả về cùng lúc thì dựng giao diện một lượt |
| `router.tsx`                | bảng route (hash router)                                                    |
| `layout.tsx`                | khung cửa sổ: thanh điều hướng hẹp bên trái + `<Outlet />`; gắn hộp thoại Xuất, bảng phím tắt và cột thẻ nổi (áp chỉnh sửa hàng loạt, chỉnh da hàng loạt, tiến độ xuất); đặt tiêu đề cửa sổ theo brand |
| `routes/library-page.tsx`   | `/library` = module `library`, nối nút Xuất với hộp thoại Xuất                                               |
| `routes/normalize-page.tsx` | `/normalize` = module `normalize` (mục "Cảnh" trên thanh điều hướng) |
| `routes/develop-page.tsx`   | `/develop/:photoId` = module `develop`, nối nút Xuất với hộp thoại Xuất |
| `routes/delivery-page.tsx`  | `/delivery` = module `delivery` (mục "Soát lỗi"), nối nút Xuất với hộp thoại Xuất |
| `routes/export-page.tsx`    | `/export` = module `export` |
| `routes/settings-page.tsx`  | `/settings` = module `settings` + lối vào bảng phím tắt                                             |
| `routes/not-found-page.tsx` | đường dẫn không tồn tại                                                     |
| `shortcuts/` | bảng phím tắt của cả app (`?` / `F1`): xem, tìm và đổi phím |

Màn mở được từ nhiều nơi (`/develop/:photoId`) nhận nơi quay về qua state của React Router, xem `core/lib/back-target`. Glue chỉ dùng cho một route đặt ở `routes/_components/`.
