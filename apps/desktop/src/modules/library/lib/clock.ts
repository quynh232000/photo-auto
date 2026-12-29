/**
 * @module modules/library/lib/clock
 * Hàm thuần cho việc chỉnh lệch giờ máy ảnh: khoá thân máy, đọc và ghi độ lệch dạng `±giờ:phút:giây`.
 */
import type { CameraBody, Photo } from "../types";

/** Khoá thân máy của một ảnh, khớp {@link cameraKey}. */
export const photoCameraKey = (p: Photo) =>
  JSON.stringify([p.cameraMake, p.cameraModel, p.bodySerial ?? ""]);

/** Khoá thân máy, dùng làm khoá tra cứu trên giao diện. */
export const cameraKey = (c: CameraBody) => JSON.stringify([c.make, c.model, c.serial]);

/**
 * Viết độ lệch dạng `+0:05:30`; 0 thì trả `0`.
 * @param seconds độ lệch (giây)
 */
export function formatOffset(seconds: number): string {
  if (seconds === 0) return "0";
  const s = Math.abs(seconds);
  const two = (n: number) => String(n).padStart(2, "0");
  const clock = `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}`;
  return `${seconds < 0 ? "-" : "+"}${clock}`;
}

/**
 * Đọc độ lệch người dùng gõ: `giờ:phút:giây`, `phút:giây` hoặc số giây, có thể có dấu `+` / `-` ở đầu.
 * @returns số giây, hoặc `null` nếu không hiểu
 */
export function parseOffset(text: string): number | null {
  const match = /^([+-]?)(\d{1,6}(?::[0-5]?\d){0,2})$/.exec(text.replace(/\s/g, ""));
  if (!match) return null;
  const total = (match[2] ?? "").split(":").reduce((sum, part) => sum * 60 + Number(part), 0);
  return match[1] === "-" && total > 0 ? -total : total;
}
