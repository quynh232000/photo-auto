/**
 * @module modules/culling/lib/reasons
 * Diễn giải điểm và lý do đề xuất bằng tiếng Việt.
 */
import type { CullingReason, PhotoScore } from "../types";

const REASON_LABELS: Record<CullingReason, string> = {
  best_in_burst: "tốt nhất nhóm",
  better_in_burst: "nhóm có ảnh tốt hơn",
  eyes_closed: "nhắm mắt so với tấm khác",
  good_single: "ảnh lẻ đạt chất lượng",
  low_score: "điểm thấp",
  blurry: "mờ nặng",
  overexposed: "cháy sáng",
  underexposed: "quá tối",
};

const SUGGESTION_LABELS = { none: "Không gợi ý", pick: "Gợi ý giữ", reject: "Gợi ý loại" } as const;

/** Điểm tổng trên thang 100. */
export const scorePoints = (score: PhotoScore) => Math.round(score.overall * 100);

/** Câu ngắn giải thích đề xuất, vd. "Gợi ý giữ: tốt nhất nhóm". */
export function explainSuggestion(score: PhotoScore): string {
  const reasons = score.detail.reasons.map((r) => REASON_LABELS[r]).join(", ");
  return `${SUGGESTION_LABELS[score.suggestion]}: ${reasons}`;
}

/** Các điểm thành phần trên thang 100, dùng cho tooltip. */
export function explainParts(score: PhotoScore): string {
  const p = score.detail.parts;
  const pct = (v: number) => Math.round(v * 100);
  return [
    `Nét ${p.sharpnessFromFace ? "trên mặt" : "toàn ảnh"} ${pct(p.sharpness)}`,
    `không rung ${pct(p.steadiness)}`,
    `phơi sáng ${pct(p.exposure)}`,
    p.frontalness === null ? null : `mặt nhìn thẳng ${pct(p.frontalness)}`,
    p.eyesOpen === null ? null : `mở mắt (so với tấm khác cùng nhóm) ${pct(p.eyesOpen)}`,
  ]
    .filter(Boolean)
    .join(" · ");
}
