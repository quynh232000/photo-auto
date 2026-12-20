# src/modules/

Các module domain (vertical slice). Mỗi module có bộ thư mục cố định: `api/` (gọi Rust + khoá React Query), `components/` (+ `internal/` riêng tư), `hooks/`, `store/` (Zustand), `lib/`, `types/`, và **một cửa duy nhất** `index.ts`. Không import vào bên trong module khác (Biome chặn `@/modules/*/*`); ghép module ở tầng `app/`.

| Module      | Nội dung                    | Trạng thái            |
| ----------- | --------------------------- | --------------------- |
| `settings/` | cài đặt, thông tin ứng dụng | có khối thông tin app |
| `culling/`  | lọc tự động, duyệt nhóm chụp liên tiếp | đã có, chưa có mắt nhắm |

Dự kiến theo [01-architecture](../../../../docs/design/01-architecture.md): `library`, `culling`, `develop`, `presets`, `normalize`, `export`, `jobs`, `account`. Chỉ tạo module khi tính năng bắt đầu được làm.
