/**
 * @module modules/culling
 * Public API của module Culling (W2): lọc tự động, điểm theo ảnh, màn duyệt nhóm.
 */
export { cullingKeys } from "./api/culling.keys";
export { BurstReview, type BurstReviewProps } from "./components/burst-review";
export { CullingBar, type CullingBarProps } from "./components/culling-bar";
export { FlagBadge, type FlagBadgeProps } from "./components/flag-badge";
export { useCullingOverview, useScoreMap } from "./hooks/use-culling";
export { explainParts, explainSuggestion, scorePoints } from "./lib/reasons";
export { BURST_SHORTCUTS, FLAG_COMMANDS } from "./lib/shortcuts";
export type { PhotoScore } from "./types";
