/**
 * @module modules/develop/lib/motion
 * Cài đặt chuyển động của hệ điều hành, cho những chuyển động chạy bằng JavaScript (CSS đã có quy tắc chung ở
 * `styles.css`).
 */

/** `true` khi người dùng đã tắt hiệu ứng chuyển động trong hệ điều hành. */
export function prefersReducedMotion(): boolean {
  return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}
