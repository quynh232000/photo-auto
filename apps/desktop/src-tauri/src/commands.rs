//! Lệnh Tauri (`#[tauri::command]`) mà UI gọi qua `core/ipc`.
//!
//! Quy ước: lệnh chỉ nhận/trả JSON nhỏ; lỗi trả về dạng `String` (UI bọc thành `IpcError`).
//! Ảnh lớn không đi qua lệnh (ADR-09).

use crate::import;
use crate::state::{AppState, OpenProjectInfo};
use pa_catalog::{ColorLabel, Flag, FlagSource, JobCounts, Page, Photo, PhotoFilter, PhotoId, Source, SourceId};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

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

/// Kết quả một trang ảnh kèm tổng số ảnh khớp bộ lọc (cho lưới ảo hoá).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoPage {
    /// Danh sách ảnh trong trang hiện tại.
    pub items: Vec<Photo>,
    /// Tổng số ảnh khớp bộ lọc.
    pub total: i64,
}

/// Thông tin trả về sau khi xếp hàng job nhập một thư mục nguồn.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportQueued {
    /// Định danh thư mục nguồn trong catalog.
    pub source_id: SourceId,
    /// Định danh job nhập nền.
    pub job_id: i64,
}

/// Trả về thông tin bản app. Không lỗi, không I/O.
#[tauri::command]
pub fn app_info(app: AppHandle) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        profile: if cfg!(debug_assertions) { "debug" } else { "release" },
    }
}

/// Mở hộp thoại chọn thư mục gốc của hệ điều hành. Trả `None` nếu người dùng bấm Huỷ.
#[tauri::command]
pub async fn pick_folder(app: AppHandle, title: Option<String>) -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(move || {
        let mut builder = app.dialog().file();
        if let Some(t) = title {
            builder = builder.set_title(t);
        }
        builder.blocking_pick_folder().map(|p| p.to_string())
    })
    .await
    .map_err(|e| e.to_string())
}

/// Lấy thông tin dự án đang mở (`None` nếu chưa mở dự án nào).
#[tauri::command]
pub async fn project_current(state: State<'_, AppState>) -> Result<Option<OpenProjectInfo>, String> {
    state.current_project().await
}

/// Tạo dự án mới tại thư mục `root` với tên `name` và mở ngay.
#[tauri::command]
pub async fn project_create(
    app: AppHandle,
    state: State<'_, AppState>,
    root: String,
    name: String,
) -> Result<OpenProjectInfo, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Tên dự án không được để trống".to_string());
    }
    state.create_project(app, &PathBuf::from(root), trimmed).await
}

/// Mở dự án đã có `catalog.db` tại thư mục `root`.
#[tauri::command]
pub async fn project_open(app: AppHandle, state: State<'_, AppState>, root: String) -> Result<OpenProjectInfo, String> {
    state.open_project(app, &PathBuf::from(root)).await
}

/// Đóng dự án hiện tại.
#[tauri::command]
pub async fn project_close(state: State<'_, AppState>) -> Result<(), String> {
    state.close_project().await;
    Ok(())
}

/// Danh sách thư mục nguồn đã nhập trong dự án hiện tại.
#[tauri::command]
pub async fn project_sources(state: State<'_, AppState>) -> Result<Vec<Source>, String> {
    let catalog = state.catalog().await?;
    catalog.sources().await.map_err(|e| e.to_string())
}

/// Đăng ký thư mục nguồn `path` và xếp job nhập ảnh + sinh thumbnail vào `pa-jobs`.
#[tauri::command]
pub async fn library_import_source(state: State<'_, AppState>, path: String) -> Result<ImportQueued, String> {
    let (catalog, runner) = state.catalog_and_runner().await?;
    let root = PathBuf::from(&path);
    if !root.is_dir() {
        return Err(format!("Không phải thư mục hợp lệ: {path}"));
    }
    let source_id = catalog.add_source(&root).await.map_err(|e| e.to_string())?;
    let enqueued = import::enqueue_import_source(&runner, source_id, &root)
        .await
        .map_err(|e| e.to_string())?;
    Ok(ImportQueued {
        source_id,
        job_id: enqueued.id.0,
    })
}

/// Liệt kê một trang ảnh và tổng số ảnh khớp bộ lọc.
#[tauri::command]
pub async fn library_list_photos(
    state: State<'_, AppState>,
    filter: PhotoFilter,
    page: Page,
) -> Result<PhotoPage, String> {
    let catalog = state.catalog().await?;
    let total = catalog.count_photos(&filter).await.map_err(|e| e.to_string())?;
    let items = catalog.list_photos(&filter, page).await.map_err(|e| e.to_string())?;
    Ok(PhotoPage { items, total })
}

/// Đặt cờ Pick/Reject/None cho danh sách ảnh (nguồn người dùng).
#[tauri::command]
pub async fn library_set_flag(state: State<'_, AppState>, ids: Vec<PhotoId>, flag: Flag) -> Result<u64, String> {
    let catalog = state.catalog().await?;
    catalog
        .set_flag(&ids, flag, FlagSource::User)
        .await
        .map_err(|e| e.to_string())
}

/// Đặt số sao (0–5) cho danh sách ảnh.
#[tauri::command]
pub async fn library_set_rating(state: State<'_, AppState>, ids: Vec<PhotoId>, rating: i64) -> Result<u64, String> {
    let catalog = state.catalog().await?;
    catalog.set_rating(&ids, rating).await.map_err(|e| e.to_string())
}

/// Đặt nhãn màu cho danh sách ảnh.
#[tauri::command]
pub async fn library_set_color_label(
    state: State<'_, AppState>,
    ids: Vec<PhotoId>,
    label: ColorLabel,
) -> Result<u64, String> {
    let catalog = state.catalog().await?;
    catalog.set_color_label(&ids, label).await.map_err(|e| e.to_string())
}

/// Thống kê số job theo trạng thái trong dự án đang mở.
#[tauri::command]
pub async fn jobs_counts(state: State<'_, AppState>) -> Result<JobCounts, String> {
    let catalog = state.catalog().await?;
    catalog.job_counts().await.map_err(|e| e.to_string())
}
