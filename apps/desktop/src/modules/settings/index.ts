/**
 * @module modules/settings
 * Public API của module cài đặt: cửa duy nhất ra ngoài. Mọi thứ không xuất ở đây là riêng tư.
 */
export { appInfoQuery } from "./api/get-app-info";
export { AiPanel } from "./components/ai-panel";
export { AppInfoPanel } from "./components/app-info-panel";
export { ProjectSettingsPanel } from "./components/project-settings-panel";
export { useAppInfo } from "./hooks/use-app-info";
export type { AiStatus, AppInfo, ProjectSettings } from "./types";
