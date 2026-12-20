/**
 * @module modules/settings/types
 * Kiểu dữ liệu của module cài đặt. Sau này sinh từ Rust qua `@photo-auto/shared-types`.
 */

/** Thiết lập của dự án đang mở (khớp `ProjectSettings` ở `pa-desktop`). */
export interface ProjectSettings {
  /** Tự ghi sidecar `.pa.json` cạnh ảnh gốc mỗi lần lưu recipe. */
  sidecarAutoWrite: boolean;
}

/** Thông tin về bản app đang chạy, trả về từ lệnh Rust `app_info`. */
export interface AppInfo {
  /** Phiên bản app (semver, từ `tauri.conf.json`). */
  version: string;
  /** Hệ điều hành: `windows`, `macos`, `linux`. */
  os: string;
  /** Kiến trúc CPU: `x86_64`, `aarch64`. */
  arch: string;
  /** Kiểu build: `debug` hoặc `release`. */
  profile: string;
}
