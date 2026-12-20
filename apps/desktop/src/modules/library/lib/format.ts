/**
 * @module modules/library/lib/format
 * Hàm định dạng phụ trợ cho lưới ảnh và thanh EXIF (tên file, tốc độ màn trập, khẩu độ, màu nhãn).
 */
import type { ColorLabel } from "../types";

/**
 * Lấy tên file cuối cùng từ đường dẫn Windows hoặc POSIX.
 * @param path đường dẫn đầy đủ
 */
export function basename(path: string): string {
  const idx = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return idx >= 0 ? path.slice(idx + 1) : path;
}

/**
 * Định dạng tốc độ màn trập (giây) theo chuẩn máy ảnh (vd. `1/250s`, `0.5s`, `2s`).
 * @param shutterS thời gian phơi sáng (giây)
 */
export function formatShutter(shutterS: number | null): string | null {
  if (!shutterS || shutterS <= 0) return null;
  if (shutterS >= 1) {
    return `${Number(shutterS.toFixed(1))}s`;
  }
  const denom = Math.round(1 / shutterS);
  return `1/${denom}s`;
}

/** Bảng nhãn màu hiển thị (nhãn tiếng Việt + lớp Tailwind nền chấm màu). */
export const COLOR_LABELS: ReadonlyArray<{
  value: ColorLabel;
  label: string;
  dotClass: string;
  barClass: string;
  shortcut: string;
}> = [
  { value: "red", label: "Đỏ", dotClass: "bg-red-500", barClass: "bg-red-500", shortcut: "6" },
  {
    value: "yellow",
    label: "Vàng",
    dotClass: "bg-amber-400",
    barClass: "bg-amber-400",
    shortcut: "7",
  },
  {
    value: "green",
    label: "Lục",
    dotClass: "bg-emerald-500",
    barClass: "bg-emerald-500",
    shortcut: "8",
  },
  { value: "blue", label: "Lam", dotClass: "bg-blue-500", barClass: "bg-blue-500", shortcut: "9" },
  {
    value: "purple",
    label: "Tím",
    dotClass: "bg-purple-500",
    barClass: "bg-purple-500",
    shortcut: "",
  },
];

/** Tra lớp màu của một `ColorLabel` (`null` nếu là `none`). */
export function colorLabelBarClass(label: ColorLabel): string | null {
  return COLOR_LABELS.find((c) => c.value === label)?.barClass ?? null;
}
