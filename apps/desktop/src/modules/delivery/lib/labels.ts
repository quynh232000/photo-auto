/**
 * @module modules/delivery/lib/labels
 * Chữ hiển thị của màn Soát lỗi.
 */
import type { DeliveryReport, ToneIssue } from "../types";

const TONE_TEXT: Readonly<Record<ToneIssue, string>> = {
  brighter: "sáng hơn",
  darker: "tối hơn",
  warmer: "ngả vàng hơn",
  cooler: "ngả xanh hơn",
  pinker: "ngả hồng hơn",
  greener: "ngả lục hơn",
  stronger: "màu rực hơn",
  duller: "màu nhạt hơn",
  other_color: "màu khác",
  contrast: "tương phản khác",
};

/** Câu mô tả ảnh lệch, vd. "Sáng hơn, ngả vàng hơn ảnh cùng cảnh". */
export function toneText(issues: readonly ToneIssue[]): string {
  const text = `${issues.map((i) => TONE_TEXT[i]).join(", ")} so với ảnh cùng cảnh`;
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/** Tên file từ đường dẫn. */
export function basename(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/** Số đếm theo cách viết tiếng Việt. */
export function count(n: number): string {
  return n.toLocaleString("vi-VN");
}

/**
 * Những phần chưa soát được và cách để soát được. Rỗng khi mọi ảnh đều đã được soát đủ, để màn không nói
 * "không có lỗi" về những ảnh chưa ai xem.
 */
export function gaps({ checked, toneJudged, compared }: DeliveryReport): string[] {
  const out: string[] = [];
  if (toneJudged < checked) {
    out.push(
      `${count(checked - toneJudged)} ảnh chưa so được sáng và màu: chưa cân ở màn Cảnh, hoặc cảnh có quá ít ảnh hay mỗi ảnh chỉnh một kiểu.`,
    );
  }
  if (compared < checked) {
    out.push(
      `${count(checked - compared)} ảnh chưa Phân tích AI ở Thư viện nên chưa tìm được ảnh gần trùng.`,
    );
  }
  return out;
}
