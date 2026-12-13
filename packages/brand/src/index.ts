/**
 * @module @photo-auto/brand
 * Thông tin thương hiệu hiển thị cho phía TypeScript, đọc trực tiếp từ `config/brand.json`
 * (ADR-11). Đây là cửa duy nhất để UI lấy tên sản phẩm; không viết tên ở nơi khác.
 * Giá trị đóng băng lúc build (Vite nhúng JSON vào bundle), không đổi khi chạy.
 */
import raw from "../../../config/brand.json" with { type: "json" };

/** Thông tin thương hiệu hiển thị (chỉ lớp hiển thị; định danh ổn định không nằm ở đây). */
export interface Brand {
  /** Tên sản phẩm đầy đủ, dùng cho tiêu đề cửa sổ, màn giới thiệu. */
  readonly productName: string;
  /** Tên ngắn, dùng ở chỗ chật (menu, thông báo). */
  readonly shortName: string;
  /** Khẩu hiệu; chuỗi rỗng nếu chưa có. */
  readonly tagline: string;
  /** URL trang chủ; chuỗi rỗng nếu chưa có. */
  readonly website: string;
  /** Email hỗ trợ; chuỗi rỗng nếu chưa có. */
  readonly supportEmail: string;
}

/** Thông tin thương hiệu hiện tại (bất biến). */
export const brand: Brand = Object.freeze({
  productName: raw.productName,
  shortName: raw.shortName,
  tagline: raw.tagline,
  website: raw.website,
  supportEmail: raw.supportEmail,
});
