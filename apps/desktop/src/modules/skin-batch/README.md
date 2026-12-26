# modules/skin-batch

Module Da hàng loạt: áp mức Làm mịn và Đều màu cho nhiều ảnh một lần ([05 §6.1](../../../../../docs/design/05-pipeline-spec.md#61-làm-mịn-da)).

- **Từ Chỉnh màu:** mục Da có nút "Áp cho nhiều ảnh…". Mức lấy của ảnh đang mở; chọn áp cho ảnh cùng cảnh, ảnh đã Giữ, hoặc mọi ảnh trừ ảnh đã loại.
- **Từ Thư viện:** chọn ảnh rồi bấm "Chỉnh da" ở thanh thao tác, kéo hai thanh trong hộp thoại.

Mức mới có hiệu lực ngay và chỉ đổi phần da, mọi chỉnh sửa khác, kể cả mức riêng của từng người, giữ nguyên. Thẻ ở góc dưới phải cho hoàn tác và báo phần chuẩn bị vùng da đang chạy ở nền. Phơi sáng và cân bằng trắng của cả cảnh là việc của mục "Cân theo cảnh".

## Tệp

| Đường dẫn | Vai trò |
| --- | --- |
| `index.ts` | Public API: `SkinBatchDialog`, `SkinBatchDock` |
| `types/index.ts` | Kiểu khớp JSON từ Rust (`skin_batch.rs`) |
| `api/skin-batch.api.ts` | Lệnh `skin_batch_*` |
| `api/skin-batch.keys.ts` | Khoá React Query |
| `lib/plan.ts` | Tính những ảnh sẽ đổi, mức chung của các ảnh, mức gợi ý |
| `hooks/use-skin-batch.ts` | Đọc ảnh có thể áp, áp, hoàn tác, theo dõi các lượt; làm mới dữ liệu phụ thuộc recipe ở module khác |
| `components/skin-batch-dialog.tsx` | Hộp thoại chọn nhóm ảnh hoặc chỉnh mức |
| `components/skin-batch-dock.tsx` | Thẻ kết quả: tiến độ, hoàn tác, dừng, thử lại |

## Phụ thuộc

`@/core/ui`, `@/core/ipc`, `@photo-auto/gl-pipeline` (kiểu). Không import module khác; `develop` và `library` import module này, thẻ kết quả gắn ở `app/layout.tsx`.

## Chạy

`pnpm --filter @photo-auto/desktop tauri:dev`, mở một dự án đã phân tích AI.
