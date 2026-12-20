/**
 * @module modules/settings/api/project-settings
 * Đọc/ghi thiết lập của dự án đang mở (lệnh Rust `project_settings_get`, `project_settings_set`;
 * lưu trong bảng `project_setting` của catalog).
 */
import { command } from "@/core/ipc";
import type { ProjectSettings } from "../types";
import { settingsKeys } from "./settings.keys";

/**
 * Lấy thiết lập dự án đang mở.
 * @throws {import("@/core/ipc").IpcError} khi chưa mở dự án hoặc lỗi catalog
 */
export const getProjectSettings = () => command<ProjectSettings>("project_settings_get");

/**
 * Sửa một phần thiết lập dự án (trường không gửi giữ nguyên).
 * @param patch các trường cần đổi
 * @returns thiết lập sau khi ghi
 */
export const setProjectSettings = (patch: Partial<ProjectSettings>) =>
  command<ProjectSettings>("project_settings_set", { patch });

/** Query options cho thiết lập dự án; không thử lại để báo "chưa mở dự án" ngay. */
export const projectSettingsQuery = () => ({
  queryKey: settingsKeys.projectSettings(),
  queryFn: getProjectSettings,
  retry: false,
});
