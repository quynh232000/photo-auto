/**
 * @module core/config
 * Cấu hình tĩnh của UI, đóng băng lúc build. Hiện có thông tin thương hiệu (ADR-11): module
 * và route lấy tên sản phẩm từ đây, không import thẳng `config/brand.json`.
 */
export { type Brand, brand } from "@photo-auto/brand";
