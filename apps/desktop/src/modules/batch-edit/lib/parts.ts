/**
 * @module modules/batch-edit/lib/parts
 * Tên, lời giải thích và lựa chọn ban đầu của các phần chỉnh sửa mang được sang ảnh khác. Phần nào gồm những số nào
 * nằm ở `pa-color/src/parts.rs`.
 */
import type { EditPart } from "../types";

/** Một phần, như hiện trong bảng chọn. */
export interface PartInfo {
  /** Phần nào. */
  part: EditPart;
  /** Tên hiện cho người dùng. */
  label: string;
  /** Gồm những gì, hoặc quy tắc riêng của phần đó. */
  hint: string;
}

/** Mọi phần, theo thứ tự hiện trong bảng chọn. */
export const PARTS: readonly PartInfo[] = [
  { part: "exposure", label: "Phơi sáng", hint: "Thanh Phơi sáng" },
  {
    part: "white_balance",
    label: "Cân bằng trắng",
    hint: "Nhiệt độ, Ngả màu. Ấm lên bằng nhau",
  },
  { part: "tone", label: "Tông sáng tối", hint: "Tương phản, các vùng sáng tối, đường cong" },
  { part: "color", label: "Màu sắc", hint: "Độ rực, Bão hoà, Từng màu, Bộ màu" },
  { part: "effects", label: "Hiệu ứng", hint: "Độ trong, Viền ảnh, Hạt phim, Khử nhiễu" },
  { part: "skin", label: "Mức da", hint: "Mức chung của cả ảnh" },
  { part: "areas", label: "Vùng Người, Nền", hint: "Mỗi ảnh tự tìm người của nó" },
  { part: "crop", label: "Khung cắt", hint: "Chỉ cho ảnh cùng chiều, cùng tỉ lệ" },
];

/** Chọn sẵn ở lần dùng đầu: những gì hợp với mọi ảnh. Da, vùng và khung cắt tuỳ từng ảnh nên để người dùng bật. */
export const DEFAULT_PARTS: readonly EditPart[] = [
  "exposure",
  "white_balance",
  "tone",
  "color",
  "effects",
];

/** Liệt kê các phần thành một câu, vd. `Phơi sáng, màu sắc`. */
export function partNames(parts: readonly EditPart[]): string {
  const names = PARTS.filter(({ part }) => parts.includes(part)).map(({ label }) => label);
  return names.map((name, i) => (i === 0 ? name : name.toLowerCase())).join(", ");
}
