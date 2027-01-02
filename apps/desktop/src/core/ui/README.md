# src/core/ui/

Design system của app, trung lập domain. Import qua `@/core/ui`.

| File | Vai trò |
| --- | --- |
| `icon.tsx` | bộ biểu tượng nét mảnh 16×16 (`Icon`) |
| `button.tsx` | `Button` (primary / secondary / ghost / danger) và `IconButton` |
| `segmented.tsx` | nhóm nút chọn một, có số đếm |
| `slider-row.tsx` | hàng thanh trượt: nhãn, giá trị, dải màu; nhấp vào giá trị để gõ số (`Tab` sang thanh kế, `↑`/`↓` từng bước), nhấp đúp để đặt lại; thả chuột thì nhả focus; báo lúc bắt đầu và kết thúc một thao tác. `SliderUnit` / `PERCENT` khi số người dùng thấy khác `value` |
| `tile-size-slider.tsx` | thanh chỉnh cỡ ô của lưới ảnh |
| `use-virtual-grid.ts` | hook lưới ảo hoá: chỉ dựng những hàng đang thấy, cho hàng nghìn ảnh |
| `progress-bar.tsx` | thanh tiến độ mảnh đứng cạnh một dòng chữ |
| `popover.tsx` | bảng nhỏ mở ra phía trên một nút, đóng khi bấm ra ngoài hoặc bấm `Esc` |
| `floating-card.tsx` | một thẻ trong cột thẻ nổi ở góc dưới phải, tự ẩn sau một lúc trừ khi chuột đang ở trên nó; `useCardInset` để màn đang mở báo chỗ đã có panel, cho cột đứng tránh ra |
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
- Nút có phím tắt thì ghi phím trong `title` bằng `useKeyHints()` ([hotkeys](../hotkeys/README.md)), không viết cứng, vì người dùng đổi được phím.
