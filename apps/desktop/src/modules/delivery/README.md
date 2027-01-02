# modules/delivery

Module Soát lỗi trước khi giao: màn **Soát lỗi** (`/delivery`). Đọc bộ ảnh sắp giao, chỉ ra ảnh đáng nghi kèm lý do; không tự sửa gì. Phép kiểm nằm ở Rust: [`delivery.rs`](../../../src-tauri/src/delivery.rs), [`delivery_tone.rs`](../../../src-tauri/src/delivery_tone.rs).

- **Bộ ảnh:** ảnh giữ, ảnh có sao, hoặc một bộ sưu tập, cùng cách chia với màn Xuất. Nút *Xuất bộ này* mở hộp thoại Xuất chọn sẵn đúng bộ đó.
- **Lệch sáng, lệch màu:** ảnh lệch vẽ cạnh một ảnh cùng cảnh, cả hai theo recipe hiện tại. *Mở để sửa* sang Chỉnh màu, `Esc` quay lại thì màn tự soát lại.
- **Ảnh trong các thẻ** hiện theo đúng chỉnh sửa của chúng ([`edited-photo`](../edited-photo/README.md)). Riêng cặp ảnh lệch sáng, lệch màu vẽ từ ảnh đo, vì chỗ lệch nhỏ cũng phải thấy.
- **Ảnh gần trùng:** *Không giao* bỏ cờ giữ của ảnh (hoặc đưa ảnh khỏi bộ sưu tập), có Hoàn tác. Bộ "Có sao" không có nút này vì sẽ phải xoá số sao.
- **Khách chọn nhưng bị thiếu:** ảnh trong bộ sưu tập nhưng không có trong bộ giao. Không xét khi đang soát riêng một bộ sưu tập.
- **Cố ý:** app nhớ và không báo lại; *Báo lại tất cả* bỏ mọi dấu của dự án.
- Ảnh chưa cân theo cảnh hoặc chưa Phân tích AI được nói rõ là chưa soát, không tính là "không có lỗi".

## Tệp

| Đường dẫn | Vai trò |
| --- | --- |
| `index.ts` | Public API: `DeliveryWorkspace`, `DeliveryTarget` |
| `types/index.ts` | Kiểu khớp JSON từ Rust, và bộ ảnh sắp giao |
| `api/delivery.api.ts` | Lệnh `delivery_*`, đặt cờ, thêm/bỏ ảnh của bộ sưu tập |
| `api/delivery.keys.ts` | Khoá React Query |
| `hooks/use-delivery.ts` | Đọc kết quả; các thao tác ghi, xong thì soát lại |
| `store/delivery.store.ts` | Bộ ảnh đang chọn, giữ khi rời màn |
| `lib/labels.ts` | Chữ hiển thị, phần chưa soát được |
| `components/delivery-workspace.tsx` | Component gốc: chọn bộ ảnh, tóm tắt, các nhóm mục, hoàn tác |
| `components/finding-card.tsx` | Thẻ của một mục |

## Phụ thuộc

`@/core/ui`, `@/core/ipc`, `@/core/lib/back-target`; `@/modules/edited-photo`; `@/modules/normalize` (chỉ ô vẽ từ ảnh đo). Nối với hộp thoại Xuất ở `app/routes/delivery-page.tsx`.
