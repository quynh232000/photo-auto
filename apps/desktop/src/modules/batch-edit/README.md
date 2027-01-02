# modules/batch-edit

Module Áp hàng loạt: mang chỉnh sửa của một ảnh, hoặc một preset, sang nhiều ảnh trong một lượt và hoàn tác cả lượt ([05 §3.1](../../../../../docs/design/05-pipeline-spec.md#31-mang-chỉnh-sửa-sang-ảnh-khác)).

- **Từ Chỉnh màu:** chọn một nhóm ảnh ở dải ảnh rồi bấm "Áp cho n ảnh còn lại". Dán chỉnh sửa cho ảnh đang mở cũng theo lựa chọn phần mang theo ở đây.
- **Từ Thư viện:** chọn ảnh rồi bấm "Dán chỉnh sửa" hoặc chọn một preset.
- **Phần mang theo** (Phơi sáng, Cân bằng trắng, Tông sáng tối, Màu sắc, Hiệu ứng, Mức da, Vùng Người và Nền, Khung cắt) là một lựa chọn chung cho mọi chỗ dán, được nhớ giữa các lần mở app. Chọn sẵn năm phần đầu.
- **Thẻ kết quả** ở góc dưới phải nói đã mang gì cho bao nhiêu ảnh, và hoàn tác cả lượt. Thẻ chỉ hiện lượt mới nhất của phiên đang mở, rồi tự ẩn. Hoàn tác chỉ trả lại những phần đã mang theo; ảnh đã được chỉnh lại đúng phần đó thì giữ nguyên.

Chỉnh cùng lúc cả nhóm (kéo một thanh trượt là mọi ảnh đổi theo) là việc của `modules/develop`.

## Tệp

| Đường dẫn | Vai trò |
| --- | --- |
| `index.ts` | Public API: `useApplyEdits`, `useApplyPreset`, `usePartsStore`, `PARTS`, `partNames`, `unchangedText`, `PartsMenu`, `BatchEditDock` |
| `types/index.ts` | Kiểu khớp JSON từ Rust (`batch_edit.rs`) |
| `api/batch-edit.api.ts` | Lệnh `batch_edit_*`, `presets_apply` |
| `api/batch-edit.keys.ts` | Khoá React Query |
| `lib/parts.ts` | Tên, lời giải thích, lựa chọn ban đầu của các phần |
| `lib/messages.ts` | Câu báo kết quả áp và hoàn tác, dùng chung cho thẻ và các màn |
| `store/parts.store.ts` | Zustand: các phần đang chọn, lưu ở `localStorage` |
| `hooks/use-batch-edit.ts` | Áp, hoàn tác, đọc các lượt; lưu chỉnh sửa đang dở trước khi ghi và báo các màn đọc lại sau đó |
| `components/parts-menu.tsx` | Bảng chọn phần mang theo |
| `components/batch-edit-dock.tsx` | Thẻ kết quả, nút hoàn tác |

## Phụ thuộc

`@/core/ui`, `@/core/ipc`, `@/core/lib`. Không import module khác; `develop` và `library` import module này, thẻ kết quả gắn ở `app/layout.tsx`.

## Chạy

`pnpm --filter @photo-auto/desktop tauri:dev`, mở một dự án có ảnh.
