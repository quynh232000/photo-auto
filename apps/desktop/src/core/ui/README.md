# src/core/ui/

Design system của app, trung lập domain. Import qua `@/core/ui`.

| File | Vai trò |
| --- | --- |
| `icon.tsx` | bộ biểu tượng nét mảnh 16×16 (`Icon`) |
| `button.tsx` | `Button` (primary / secondary / ghost / danger) và `IconButton` |
| `segmented.tsx` | nhóm nút chọn một, có số đếm |
| `kbd.tsx` | mũ phím |
| `panel-card.tsx` | khối nội dung có tiêu đề (trang Cài đặt) |
| `empty-state.tsx` | trạng thái trống kèm việc nên làm tiếp |
| `page.tsx` | khung trang có tiêu đề |

## Quy tắc giao diện

Token nằm ở [`styles.css`](../../styles.css).

- **Nền xám trung tính tuyệt đối** (`well` < `canvas` < `panel` < `bar` < `raised`): không ám màu, để không làm lệch cảm nhận màu ảnh. Phân lớp bằng độ sáng, hạn chế viền.
- **Một màu nhấn `lamp`** (hổ phách) cho việc nên làm tiếp theo, vùng đang chọn và sao. Mỗi màn chỉ có một nút `primary`.
- Lục/đỏ chỉ dùng cho giữ/loại và lỗi. Huy hiệu nền đặc là người dùng đã chọn, viền rỗng là AI gợi ý.
- Chữ Be Vietnam Pro, nhỏ nhất 11 px. Số thay đổi liên tục dùng `tabular-nums`.
- Nút có phím tắt thì ghi phím trong `title`, và khai báo trong `lib/shortcuts.ts` của module.
