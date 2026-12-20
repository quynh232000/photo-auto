# src/app/shortcuts/

Bảng phím tắt của cả app. Nằm ở tầng `app` vì gom mô tả phím từ nhiều module (module không import nhau).

| File | Vai trò |
| --- | --- |
| `shortcuts-dialog.tsx` | bảng phím tắt và bộ bắt phím `?` / `F1`; khi mở thì chặn mọi phím của màn bên dưới |
| `keyboard-map.tsx` | sơ đồ bàn phím, tô sáng phím có chức năng |
| `shortcuts.store.ts` | trạng thái mở/đóng (Zustand) |

**Thêm hoặc đổi phím tắt:** sửa chỗ xử lý phím trong module **và** mô tả ở `modules/<tên>/lib/shortcuts.ts`.
