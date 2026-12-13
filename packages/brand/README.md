# @photo-auto/brand

Thông tin thương hiệu hiển thị (tên sản phẩm, tên ngắn, tagline, website, email hỗ trợ) cho mọi app/package TypeScript. Đọc trực tiếp `config/brand.json` lúc build (ADR-11), nên đổi tên chỉ cần sửa file đó.

| File           | Vai trò                                 |
| -------------- | --------------------------------------- |
| `src/index.ts` | xuất `brand` (bất biến) và kiểu `Brand` |

**Dùng:** `import { brand } from "@photo-auto/brand";` rồi `brand.productName`.
**Phụ thuộc:** chỉ `config/brand.json`. **Được dùng bởi:** `apps/desktop`.
**Kiểm tra:** `pnpm --filter @photo-auto/brand check-types`.
