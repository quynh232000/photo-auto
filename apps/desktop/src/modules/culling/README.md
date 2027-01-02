# modules/culling

Module AI Culling (W2): từ ảnh đã phân tích, gom ảnh chụp liên tiếp thành nhóm, chấm điểm, gợi ý giữ/loại và cho người dùng duyệt theo nhóm. Tính toán nằm ở Rust (`pa-culling`); module chỉ gọi lệnh và hiển thị.

- **Gợi ý là cờ thật** của ảnh với `flagSource = "ai"`; người dùng đổi cờ thì thành `"user"` và AI không đè nữa.
- Không tự biết danh sách ảnh: màn hình chứa truyền `onApplied` (làm mới lưới) và `onSetFlag`.

## Tệp

| Đường dẫn | Vai trò |
| --- | --- |
| `index.ts` | Public API |
| `types/index.ts` | Kiểu khớp JSON từ Rust: điểm, lý do, nhóm, tóm tắt |
| `api/culling.keys.ts` | Khoá React Query |
| `api/culling.api.ts` | Lệnh `culling_*` |
| `hooks/use-culling.ts` | Hook điểm theo ảnh, lọc, gỡ cờ AI, ảnh của nhóm |
| `lib/reasons.ts` | Diễn giải điểm và lý do bằng tiếng Việt |
| `components/culling-bar.tsx` | Bước lọc tự động kèm "độ nghiêm" và nút duyệt nhóm |
| `components/flag-badge.tsx` | Huy hiệu giữ/loại, phân biệt người dùng chọn và AI gợi ý |
| `lib/shortcuts.ts` | Lệnh và phím mặc định của màn duyệt nhóm; `FLAG_COMMANDS` (gắn cờ) dùng chung với Thư viện |
| `components/burst-review.tsx` | Màn duyệt một nhóm, có phím tắt |

**Phụ thuộc:** `@/core/ipc`, `@/core/ui`. **Được dùng bởi:** `modules/library`.
