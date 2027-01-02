/**
 * @module modules/develop/lib/xmp-report
 * Lời báo về preset Lightroom vừa nhập: được bao nhiêu, file nào không đọc được, phần nào app chưa làm được.
 */
import type { XmpGap, XmpImport } from "../types";

/** Tên từng phần đúng như trong Lightroom, để người dùng nhận ra. */
const GAP_NAMES: Record<XmpGap, string> = {
  profile: "Profile",
  calibration: "Calibration",
  dehaze: "Dehaze",
  texture: "Texture",
  point_color: "Point Color",
  masking: "Masking",
  old_process: "thanh sáng tối của Lightroom trước 2012",
  other: "phần khác",
};

/** Tên các phần app chưa làm được, nối bằng dấu phẩy. */
export const gapNames = (gaps: readonly XmpGap[]) => gaps.map((gap) => GAP_NAMES[gap]).join(", ");

/** Câu báo kết quả một lượt nhập. */
export function xmpReport({ added, updated, unchanged, failed, gaps }: XmpImport): string {
  const done = [
    added > 0 ? `nhập ${added} preset${updated > 0 ? " mới" : ""}` : "",
    updated > 0 ? `cập nhật ${updated} preset` : "",
  ].filter(Boolean);
  const parts = [
    done.length > 0 ? `Đã ${done.join(", ")}` : "",
    unchanged > 0 ? `${unchanged} preset đã có sẵn` : "",
    failed.length > 0
      ? `${failed.length} file không phải preset Lightroom: ${failed.slice(0, 2).join(", ")}${failed.length > 2 ? "…" : ""}`
      : "",
    gaps.length > 0
      ? `Chưa đọc được ${gaps.map(([gap, count]) => `${GAP_NAMES[gap]} (${count} preset)`).join(", ")}`
      : "",
  ].filter(Boolean);
  return parts.length > 0 ? parts.join(". ") : "Không thấy file .xmp nào trong thư mục này";
}
