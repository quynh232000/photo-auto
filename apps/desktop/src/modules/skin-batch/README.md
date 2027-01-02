# modules/skin-batch

Module Da hàng loạt: áp mức Làm mịn và Đều màu cho nhiều ảnh một lần ([05 §6.1](../../../../../docs/design/05-pipeline-spec.md#61-làm-mịn-da)).

- **Từ Chỉnh màu:** mục Da có nút "Áp cho nhiều ảnh…". Mức lấy của ảnh đang mở; chọn áp cho ảnh cùng cảnh, ảnh đã Giữ, hoặc mọi ảnh trừ ảnh đã loại.
- **Từ Thư viện:** chọn ảnh rồi bấm "Chỉnh da" ở thanh thao tác, kéo hai thanh trong hộp thoại.

- **Một người ở mọi ảnh:** mục Da, bật "Từng người", chọn người rồi bấm "Áp cho người này ở mọi ảnh…". Lần đầu trong dự án, app xin phép rồi so khuôn mặt cả bộ ảnh; sau đó hiện lưới khuôn mặt để bỏ mặt nhầm hoặc thêm mặt hơi giống. Lựa chọn được nhớ. Dữ liệu khuôn mặt chỉ nằm trong thư mục dự án và xoá được ngay trong hộp thoại.

Mức mới có hiệu lực ngay và chỉ đổi phần da, mọi chỉnh sửa khác, kể cả mức riêng của từng người, giữ nguyên. Thẻ ở góc dưới phải cho hoàn tác và báo phần chuẩn bị vùng da đang chạy ở nền. Phơi sáng và cân bằng trắng của cả cảnh là việc của mục "Cân theo cảnh".

## Tệp

| Đường dẫn | Vai trò |
| --- | --- |
| `index.ts` | Public API: `SkinBatchDialog`, `PersonSkinDialog`, `SkinBatchDock` |
| `types/index.ts` | Kiểu khớp JSON từ Rust (`skin_batch.rs`, `people.rs`) |
| `api/skin-batch.api.ts` | Lệnh `skin_batch_*` |
| `api/people.api.ts` | Lệnh `people_*`: nhận diện khuôn mặt, tìm và áp cho một người, xoá dữ liệu khuôn mặt |
| `api/skin-batch.keys.ts` | Khoá React Query |
| `lib/plan.ts` | Tính những ảnh sẽ đổi, mức chung của các ảnh, mức gợi ý |
| `hooks/use-skin-batch.ts` | Đọc ảnh có thể áp, áp, hoàn tác, theo dõi các lượt |
| `lib/person.ts` | Tách khuôn mặt sẽ áp và khuôn mặt đoán nhầm theo lựa chọn của người dùng |
| `hooks/use-person.ts` | Tiến độ nhận diện, tìm, áp cho một người |
| `components/dialog-shell.tsx` | Khung chung của hai hộp thoại |
| `components/person-dialog.tsx` | Hộp thoại một người: xin phép, tiến độ, lưới khuôn mặt |
| `components/skin-batch-dialog.tsx` | Hộp thoại chọn nhóm ảnh hoặc chỉnh mức |
| `components/skin-batch-dock.tsx` | Thẻ kết quả: tiến độ, hoàn tác, dừng, thử lại |

## Phụ thuộc

`@/core/ui`, `@/core/ipc`, `@/core/lib` (lưu chỉnh sửa đang dở trước khi áp, báo các màn đọc lại sau đó), `@photo-auto/gl-pipeline` (kiểu). Không import module khác; `develop` và `library` import module này, thẻ kết quả gắn ở `app/layout.tsx`.

## Chạy

`pnpm --filter @photo-auto/desktop tauri:dev`, mở một dự án đã phân tích AI.
