# src/core/lib/

Tiện ích thuần, không phụ thuộc React hay Tauri. Mỗi file có doc header, mỗi hàm xuất ra có JSDoc.

| File | Vai trò |
| --- | --- |
| `back-target.ts` | nơi quay về của một màn mở được từ nhiều nơi (`BackTarget`, `BackState`) |
| `deep-equal.ts` | so sánh dữ liệu JSON theo giá trị, không phụ thuộc thứ tự khoá |
| `recipe-clipboard.ts` | recipe đang sao chép, dùng chung giữa Chỉnh màu và Thư viện |
| `selection.ts` | vùng chọn trên danh sách có thứ tự: bấm, `Ctrl` + bấm, `Shift` + bấm |
| `shortcuts.ts` | kiểu mô tả phím tắt; module khai báo, `app/shortcuts` hiển thị; `isTyping` cho biết phím đang gõ vào ô nhập chữ |
