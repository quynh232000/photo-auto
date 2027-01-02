# src/core/lib/

Tiện ích không phụ thuộc React hay Tauri. Mỗi file có doc header, mỗi hàm xuất ra có JSDoc.

| File | Vai trò |
| --- | --- |
| `back-target.ts` | nơi quay về của một màn mở được từ nhiều nơi (`BackTarget`, `BackState`) |
| `deep-equal.ts` | so sánh dữ liệu JSON theo giá trị, không phụ thuộc thứ tự khoá |
| `recipe-clipboard.ts` | chỉnh sửa đang sao chép, dùng chung giữa Chỉnh màu và Thư viện |
| `recipe-sync.ts` | trước khi ghi recipe của nhiều ảnh thì lưu chỉnh sửa đang dở, ghi xong thì mọi màn đọc lại, kể cả dấu "đã chỉnh" ở Thư viện |
| `selection.ts` | vùng chọn trên danh sách có thứ tự: bấm, `Ctrl` + bấm, `Shift` + bấm |
