# src/modules/

Các module domain (vertical slice). Mỗi module có bộ thư mục cố định: `api/` (gọi Rust + khoá React Query), `components/` (+ `internal/` riêng tư), `hooks/`, `store/` (Zustand), `lib/`, `types/`, và **một cửa duy nhất** `index.ts`. Không import vào bên trong module khác (Biome chặn `@/modules/*/*`); ghép module ở tầng `app/`.

| Module | Nội dung |
| --- | --- |
| [`library/`](library/README.md) | dự án, nhập ảnh, lưới, lọc, gắn cờ và sao, phân tích AI |
| [`culling/`](culling/README.md) | lọc tự động, duyệt nhóm chụp liên tiếp |
| [`normalize/`](normalize/README.md) | cân phơi sáng và màu theo cảnh |
| [`develop/`](develop/README.md) | chỉnh màu từng ảnh, preset, cắt và xoay |
| [`edited-photo/`](edited-photo/README.md) | một ảnh theo đúng chỉnh sửa của nó, dùng chung cho các màn có ảnh nhỏ và ảnh xem lớn |
| [`skin-batch/`](skin-batch/README.md) | áp mức da cho nhiều ảnh, hoàn tác, chuẩn bị vùng da ở nền |
| [`batch-edit/`](batch-edit/README.md) | áp chỉnh sửa hoặc preset cho nhiều ảnh một lượt, hoàn tác cả lượt |
| [`engine/`](engine/README.md) | nhắc và chuyển dự án cũ sang nền màu mới |
| [`delivery/`](delivery/README.md) | soát bộ ảnh trước khi giao |
| [`export/`](export/README.md) | xuất ảnh hàng loạt và tiến độ |
| [`settings/`](settings/README.md) | cài đặt, thông tin ứng dụng |

Module được import nhau một chiều, chỉ qua `index.ts`: `library` → `culling`, `normalize` → `develop` (chỉ khoá React Query), `develop` và `normalize` → `engine` (dải nhắc, khoá React Query), `develop` và `library` → `skin-batch` (hộp thoại) và `batch-edit` (áp, dán cho nhiều ảnh), `library`, `develop`, `delivery` và `normalize` → `edited-photo` (ảnh theo recipe; riêng `normalize` chỉ dùng khoá React Query), `delivery` → `normalize` (ô vẽ từ ảnh đo). Còn lại ghép ở `app/`.

Dự kiến thêm theo [01-architecture](../../../../docs/design/01-architecture.md): `account`. Chỉ tạo module khi tính năng bắt đầu được làm.
