/**
 * @module modules/settings/api/get-app-info
 * Lấy thông tin bản app từ Rust (lệnh `app_info`).
 */
import { command } from "@/core/ipc";
import type { AppInfo } from "../types";
import { settingsKeys } from "./settings.keys";

/**
 * Gọi lệnh `app_info`.
 * @returns thông tin phiên bản, OS, kiến trúc, kiểu build
 * @throws {import("@/core/ipc").IpcError} khi lệnh lỗi
 */
export const getAppInfo = () => command<AppInfo>("app_info");

/** Query options dùng lại được cho hook hoặc prefetch ở route. Dữ liệu không đổi khi app chạy. */
export const appInfoQuery = () => ({
  queryKey: settingsKeys.appInfo(),
  queryFn: getAppInfo,
  staleTime: Number.POSITIVE_INFINITY,
});
