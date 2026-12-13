# config/

Cấu hình dùng chung toàn repo, đọc lúc build.

| File         | Nội dung                                                                                                                                                                                                             |
| ------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `brand.json` | **Nguồn duy nhất** của thông tin thương hiệu hiển thị: `productName`, `shortName`, tagline, website, email hỗ trợ (ADR-11). Crate `pa-brand`, package `@photo-auto/brand` và `tauri.conf.json` được sinh từ file này |

Đổi tên thương mại: chỉ sửa `brand.json` rồi build lại. `pnpm check:brand` (pre-commit + CI) chặn tên bị viết cứng ở chỗ khác. Định danh ổn định (bundle id, thư mục dữ liệu, `.pa.json`, `pa-*`) **không** nằm ở đây và không đổi sau bản phát hành đầu.
