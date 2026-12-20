/**
 * @module modules/culling/api/culling.api
 * Lệnh Rust `culling_*`: lọc tự động, gỡ gợi ý, đọc điểm và nhóm.
 */
import { command } from "@/core/ipc";
import type { BurstPhoto, CullingOverview, CullingSummary } from "../types";

/**
 * Gom nhóm, chấm điểm và áp đề xuất Pick/Reject cho mọi ảnh đã phân tích.
 * @param strictness độ nghiêm 0..1
 */
export const runCulling = (strictness: number) =>
  command<CullingSummary>("culling_run", { strictness });

/** Gỡ mọi cờ do AI đặt; trả số ảnh bị gỡ. */
export const clearCulling = () => command<number>("culling_clear");

/** Điểm, đề xuất và nhóm của mọi ảnh đã chấm. */
export const getCullingOverview = () => command<CullingOverview>("culling_overview");

/**
 * Ảnh của một nhóm theo thứ tự chụp.
 * @param burstId id nhóm
 */
export const getBurst = (burstId: number) =>
  command<{ photos: BurstPhoto[] }>("culling_burst", { burstId });
