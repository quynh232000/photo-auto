/**
 * @module modules/settings/api/ai-status
 * Đọc trạng thái và khởi động lại dịch vụ AI (lệnh Rust `ai_status`, `ai_restart`).
 */
import { command } from "@/core/ipc";
import type { AiStatus } from "../types";
import { settingsKeys } from "./settings.keys";

/** Trạng thái AI hiện tại (không khởi động AI). */
export const getAiStatus = () => command<AiStatus>("ai_status");

/** Tắt tiến trình AI, bỏ chặn GPU; lần phân tích sau khởi động lại từ đầu. */
export const restartAi = () => command<void>("ai_restart");

/** Chu kỳ làm mới trạng thái khi trang đang mở (ms). */
const REFRESH_MS = 3000;

/** Query options cho trạng thái AI. */
export const aiStatusQuery = () => ({
  queryKey: settingsKeys.aiStatus(),
  queryFn: getAiStatus,
  refetchInterval: REFRESH_MS,
});
