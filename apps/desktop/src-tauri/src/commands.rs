//! Lệnh Tauri (`#[tauri::command]`) mà UI gọi qua `core/ipc`.
//!
//! Quy ước: lệnh chỉ nhận/trả JSON nhỏ; lỗi trả về dạng `String` (UI bọc thành `IpcError`).
//! Ảnh lớn không đi qua lệnh (ADR-09).

use serde::Serialize;

/// Thông tin về bản app đang chạy (khớp kiểu `AppInfo` ở `modules/settings/types`).
#[derive(Debug, Serialize)]
pub struct AppInfo {
    /// Phiên bản app (semver, từ `tauri.conf.json`).
    pub version: String,
    /// Hệ điều hành: `windows`, `macos`, `linux`.
    pub os: &'static str,
    /// Kiến trúc CPU: `x86_64`, `aarch64`.
    pub arch: &'static str,
    /// Kiểu build: `debug` hoặc `release`.
    pub profile: &'static str,
}

/// Trả về thông tin bản app. Không lỗi, không I/O.
#[tauri::command]
pub fn app_info(app: tauri::AppHandle) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        profile: if cfg!(debug_assertions) { "debug" } else { "release" },
    }
}
