/**
 * @module modules/engine/api/engine.api
 * Lệnh Rust của module Nền màu: đếm ảnh dùng nền cũ, chuyển cả dự án sang nền mới.
 */
import { command } from "@/core/ipc";
import type { EngineStatus } from "../types";

/**
 * Tình trạng nền màu của dự án đang mở.
 * @throws khi chưa mở dự án nào
 */
export async function getEngineStatus(): Promise<EngineStatus> {
  const [project, status] = await Promise.all([
    command<{ root: string } | null>("project_current"),
    command<{ outdated: number }>("engine_status"),
  ]);
  return { root: project?.root ?? "", outdated: status.outdated };
}

/**
 * Chuyển mọi ảnh và mọi cảnh của dự án sang nền màu mới. Hoặc xong hết, hoặc không đổi gì.
 * @returns số ảnh đã đổi
 */
export const upgradeEngine = () => command<number>("engine_upgrade");
