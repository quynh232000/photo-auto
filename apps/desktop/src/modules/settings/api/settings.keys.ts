/**
 * @module modules/settings/api/settings.keys
 * Bộ sinh khoá React Query của module cài đặt (riêng tư, không xuất ra ngoài module).
 */
export const settingsKeys = {
  /** Gốc của mọi khoá thuộc module. */
  all: ["settings"] as const,
  /** Khoá cho thông tin app. */
  appInfo: () => [...settingsKeys.all, "app-info"] as const,
  /** Khoá cho thiết lập dự án đang mở. */
  projectSettings: () => [...settingsKeys.all, "project"] as const,
  /** Khoá cho trạng thái AI. */
  aiStatus: () => [...settingsKeys.all, "ai-status"] as const,
};
