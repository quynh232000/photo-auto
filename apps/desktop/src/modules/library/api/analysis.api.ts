/**
 * @module modules/library/api/analysis.api
 * Lệnh Rust cho phân tích AI của dự án (Phase 3): bắt đầu, dừng, tiến độ, kết quả một ảnh.
 */
import { command } from "@/core/ipc";
import type { AnalysisProgress, AnalysisStarted, PhotoAnalysis } from "../types";

/** Xếp hàng phân tích mọi ảnh còn thiếu kết quả (gọi lại an toàn, không chạy trùng). */
export const startAnalysis = () => command<AnalysisStarted>("analysis_start");

/** Dừng phân tích: huỷ ảnh đang chờ, giữ kết quả đã có. */
export const cancelAnalysis = () => command<void>("analysis_cancel");

/** Tiến độ phân tích của dự án đang mở. */
export const getAnalysisProgress = () => command<AnalysisProgress>("analysis_progress");

/**
 * Kết quả phân tích của một ảnh (trường `null` nếu chưa phân tích).
 * @param photoId id ảnh
 */
export const getPhotoAnalysis = (photoId: number) =>
  command<PhotoAnalysis>("analysis_photo", { photoId });
