# src/core/hotkeys/

Phím tắt mà người dùng đổi được. Không biết app có những lệnh nào: module khai báo, ở đây tra phím và lưu phần đã đổi. Import qua `@/core/hotkeys`. Phụ thuộc: `zustand`.

| File | Vai trò |
| --- | --- |
| `types.ts` | `Command` (đổi phím được), `FixedShortcut` (cố định), `ShortcutScreen` |
| `keys.ts` | đọc sự kiện bàn phím thành tên phím và tổ hợp; phím không cho gán (`refusal`); `isTyping`, `sliderOwns` |
| `keymap.store.ts` | phím đã đổi (Zustand + `localStorage` `pa.hotkeys.v1`), `pressed()` tra lệnh, `useKeyHints()` ghi phím lên nút |
| `index.ts` | public API |

## Thêm một lệnh có phím tắt

1. Khai báo `Command` ở `modules/<tên>/lib/shortcuts.ts` và đặt vào một nhóm của màn. `id` không đổi tên về sau, vì phím người dùng lưu theo nó.
2. Chỗ bắt phím: `pressed(e, CÁC_LỆNH)` trả tên lệnh. Không so `e.key` với chữ cái.
3. Nút: `title={hint("Hoàn tác", DEVELOP_COMMANDS.undo)}`. Không viết cứng phím trong chữ.

## Quy tắc

- **Cố định:** `Esc`, `Enter`, `Space`, mũi tên, `?`, `F1`, thao tác chuột. Lệnh có thêm phím cố định thì ghi ở `fixed`.
- **Chữ cái theo ký tự, số và ký hiệu theo vị trí phím**, để hàng số vẫn chạy với bố cục tiếng Việt của Windows.
- **Trùng phím** chỉ tính giữa các lệnh cùng chạy được một lúc: cùng màn, hoặc nằm trong `background` của màn.
