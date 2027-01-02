# src/app/shortcuts/

Bảng phím tắt của cả app: xem, tìm và đổi phím. Nằm ở tầng `app` vì gom lệnh từ nhiều module (module không import nhau). Phụ thuộc: `@/core/hotkeys` (tra và lưu phím), `*_SHORTCUTS` của các module.

| File | Vai trò |
| --- | --- |
| `shortcuts-dialog.tsx` | bảng phím tắt và bộ bắt phím `?` / `F1`; khi mở thì chặn mọi phím của màn bên dưới |
| `key-editor.tsx` | đổi phím của một lệnh: gỡ, thêm, lấy phím từ lệnh khác, về mặc định |
| `screens.ts` | danh sách màn, màn đang đứng, và tìm lệnh đang giữ một tổ hợp |
| `keyboard-map.tsx` | sơ đồ bàn phím, tô sáng phím có chức năng |
| `shortcuts.store.ts` | trạng thái mở/đóng và chế độ đổi phím (Zustand) |

**Đổi phím:** phím mới dùng được ngay và được nhớ trên máy. Phím đang có lệnh khác dùng thì bảng hỏi trước khi chuyển; lệnh kia mất phím đó. Chỉ tính trùng giữa các lệnh cùng chạy được một lúc, nên `R` ở Cảnh và ở Chỉnh màu không đụng nhau.

**Thêm lệnh hoặc đổi phím mặc định:** sửa `modules/<tên>/lib/shortcuts.ts`, xem [core/hotkeys](../../core/hotkeys/README.md).
