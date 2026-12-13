/**
 * @module modules/settings
 * Public API của module cài đặt: cửa duy nhất ra ngoài. Mọi thứ không xuất ở đây là riêng tư.
 */
export { appInfoQuery } from "./api/get-app-info";
export { AppInfoPanel } from "./components/app-info-panel";
export { useAppInfo } from "./hooks/use-app-info";
export type { AppInfo } from "./types";
