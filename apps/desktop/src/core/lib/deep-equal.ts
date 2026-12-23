/**
 * @module core/lib/deep-equal
 * So sánh dữ liệu JSON theo giá trị, không phụ thuộc thứ tự khoá.
 *
 * Cần vì recipe đọc lại từ catalog có khoá xếp theo bảng chữ cái, khác thứ tự lúc tạo ở UI, nên so
 * bằng `JSON.stringify` luôn báo khác nhau dù giá trị như nhau.
 */

/**
 * `true` nếu hai giá trị JSON (số, chuỗi, boolean, `null`, mảng, object thuần) bằng nhau.
 * Không dùng cho `Map`, `Set`, `Date` hay typed array.
 */
export function deepEqual(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  const left = a as Record<string, unknown>;
  const right = b as Record<string, unknown>;
  const keys = Object.keys(left);
  return (
    keys.length === Object.keys(right).length &&
    keys.every((k) => Object.hasOwn(right, k) && deepEqual(left[k], right[k]))
  );
}
