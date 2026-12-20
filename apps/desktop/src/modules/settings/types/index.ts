/**
 * @module modules/settings/types
 * Kiểu dữ liệu của module cài đặt. Sau này sinh từ Rust qua `@photo-auto/shared-types`.
 */

/** Thiết lập của dự án đang mở (khớp `ProjectSettings` ở `pa-desktop`). */
export interface ProjectSettings {
  /** Tự ghi sidecar `.pa.json` cạnh ảnh gốc mỗi lần lưu recipe. */
  sidecarAutoWrite: boolean;
}

/** Trạng thái dịch vụ AI (khớp `AiStatus` ở `pa-desktop`). */
export interface AiStatus {
  /** `idle`: chưa dùng trong phiên; `failed`: khởi động lỗi (xem `error`). */
  state: "idle" | "starting" | "ready" | "failed";
  /** Lỗi khởi động. */
  error: string | null;
  /** Thiết bị đang chạy (vd. `DirectML #1`, `CPU`). */
  currentEp: string | null;
  /** Thứ tự thiết bị sẽ thử. */
  plan: string[];
  /** Các GPU của máy. */
  adapters: { name: string; vramMb: number; used: boolean; blocked: boolean }[];
  /** Model đã nạp. */
  models: { model: string; ep: string; fallbackReason: string | null; openMs: number }[];
  /** Các lần tiến trình AI sập trong phiên. */
  crashes: { ep: string; reason: string }[];
  /** Khoá GPU bị chặn (`vendor:device:tên`). */
  blockedAdapters: string[];
  /** Thư mục tìm model, theo thứ tự ưu tiên. */
  modelDirs: string[];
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
