//! Trạng thái dùng chung của app desktop: dự án đang mở (`Catalog` + `JobRunner`).
//!
//! Chỉ một dự án mở tại một thời điểm. Khi mở dự án khác hoặc đóng app, `JobRunner` cũ
//! được dừng gọn gàng và kết nối SQLite được đóng trước khi thay thế.

use crate::export::{ExportBatchReport, SharedExportReport};
use crate::frame_server::FrameServer;
use crate::import;
use pa_catalog::{Catalog, CatalogPaths, Project};
use pa_jobs::JobRunner;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock as StdRwLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use tokio::sync::{OnceCell, RwLock};

/// Tên sự kiện Tauri phát về UI mỗi khi có cập nhật từ hàng đợi job.
pub const JOB_EVENT_NAME: &str = "jobs:event";

/// Thông tin dự án đang mở trả về cho UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenProjectInfo {
    /// Đường dẫn tuyệt đối của thư mục dự án.
    pub root: String,
    /// Tên dự án.
    pub name: String,
    /// Thời điểm tạo (Unix ms).
    pub created_at: i64,
}

/// Phiên làm việc của một dự án đang mở.
pub struct ActiveProject {
    /// Catalog SQLite (rẻ để clone).
    pub catalog: Catalog,
    /// Hàng đợi job nền đang chạy.
    pub runner: JobRunner,
    /// Thư mục gốc dự án.
    pub root: PathBuf,
    /// Task chuyển tiếp sự kiện job sang Tauri UI.
    event_task: tokio::task::JoinHandle<()>,
}

/// Trạng thái toàn cục do Tauri quản lý (`tauri::State<AppState>`).
pub struct AppState {
    active: RwLock<Option<ActiveProject>>,
    /// Bản sao đồng bộ đường dẫn cache để handler giao thức `pa://` đọc không cần lock async.
    cache_paths: Arc<StdRwLock<Option<CatalogPaths>>>,
    /// Máy chủ HTTP loopback phục vụ ảnh làm việc RGBA16F (khởi tạo lười khi mở Develop đầu tiên).
    frame_server: OnceCell<FrameServer>,
    /// Báo cáo tiến độ/kết quả lượt xuất gần nhất.
    export_report: SharedExportReport,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    /// Khởi tạo trạng thái rỗng (chưa mở dự án nào).
    pub fn new() -> Self {
        Self {
            active: RwLock::new(None),
            cache_paths: Arc::new(StdRwLock::new(None)),
            frame_server: OnceCell::new(),
            export_report: Arc::new(StdRwLock::new(None)),
        }
    }

    /// Lấy bản sao báo cáo lượt xuất gần nhất (nếu có).
    pub fn export_report(&self) -> Option<ExportBatchReport> {
        self.export_report.read().ok().and_then(|g| g.clone())
    }

    /// Lấy (hoặc khởi động lần đầu) [`FrameServer`] loopback.
    pub async fn frame_server(&self) -> Result<&FrameServer, String> {
        self.frame_server.get_or_try_init(FrameServer::start).await
    }

    /// Lấy bản sao đường dẫn cache của dự án đang mở (dùng cho giao thức `pa://`).
    pub fn cache_paths(&self) -> Option<CatalogPaths> {
        self.cache_paths.read().ok().and_then(|g| g.clone())
    }

    /// Lấy bản clone của `Catalog` đang mở; lỗi nếu chưa mở dự án.
    pub async fn catalog(&self) -> Result<Catalog, String> {
        let guard = self.active.read().await;
        guard
            .as_ref()
            .map(|p| p.catalog.clone())
            .ok_or_else(|| "Chưa mở dự án nào".to_string())
    }

    /// Lấy bản clone của `(Catalog, JobRunner)` đang mở; lỗi nếu chưa mở dự án.
    pub async fn catalog_and_runner(&self) -> Result<(Catalog, JobRunner), String> {
        let guard = self.active.read().await;
        guard
            .as_ref()
            .map(|p| (p.catalog.clone(), p.runner.clone()))
            .ok_or_else(|| "Chưa mở dự án nào".to_string())
    }

    /// Thông tin dự án đang mở (nếu có).
    pub async fn current_project(&self) -> Result<Option<OpenProjectInfo>, String> {
        let (catalog, root) = {
            let guard = self.active.read().await;
            match guard.as_ref() {
                Some(p) => (p.catalog.clone(), p.root.clone()),
                None => return Ok(None),
            }
        };
        let project = catalog.project().await.map_err(|e| e.to_string())?;
        Ok(Some(to_open_info(&root, &project)))
    }

    /// Tạo dự án mới tại `root` và kích hoạt làm dự án hiện tại.
    pub async fn create_project(&self, app: AppHandle, root: &Path, name: &str) -> Result<OpenProjectInfo, String> {
        let catalog = Catalog::create(root, name).await.map_err(|e| e.to_string())?;
        self.activate(app, catalog, root.to_path_buf()).await
    }

    /// Mở dự án có sẵn tại `root` và kích hoạt làm dự án hiện tại.
    pub async fn open_project(&self, app: AppHandle, root: &Path) -> Result<OpenProjectInfo, String> {
        let catalog = Catalog::open(root).await.map_err(|e| e.to_string())?;
        self.activate(app, catalog, root.to_path_buf()).await
    }

    /// Đóng dự án hiện tại (dừng runner và đóng pool SQLite).
    pub async fn close_project(&self) {
        let prev = {
            let mut guard = self.active.write().await;
            guard.take()
        };
        if let Ok(mut paths) = self.cache_paths.write() {
            *paths = None;
        }
        if let Some(srv) = self.frame_server.get() {
            srv.clear();
        }
        if let Ok(mut rep) = self.export_report.write() {
            *rep = None;
        }
        if let Some(p) = prev {
            p.event_task.abort();
            p.runner.shutdown(Duration::from_secs(5)).await;
            p.catalog.close().await;
        }
    }

    /// Đóng dự án cũ (nếu có), khởi động `JobRunner` mới và nối event về UI.
    async fn activate(&self, app: AppHandle, catalog: Catalog, root: PathBuf) -> Result<OpenProjectInfo, String> {
        self.close_project().await;

        let runner = import::start_runner(catalog.clone(), Arc::clone(&self.export_report))
            .await
            .map_err(|e| e.to_string())?;
        let mut rx = runner.subscribe();
        let event_task = tokio::spawn(async move {
            loop {
                match rx.recv().await {
                    Ok(ev) => {
                        let _ = app.emit(JOB_EVENT_NAME, &ev);
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        });

        let project = catalog.project().await.map_err(|e| e.to_string())?;
        let paths = catalog.paths().clone();

        {
            let mut guard = self.active.write().await;
            *guard = Some(ActiveProject {
                catalog,
                runner,
                root: root.clone(),
                event_task,
            });
        }
        if let Ok(mut p) = self.cache_paths.write() {
            *p = Some(paths);
        }

        Ok(to_open_info(&root, &project))
    }
}

/// Chuyển [`Project`] + đường dẫn thành [`OpenProjectInfo`] cho UI.
fn to_open_info(root: &Path, project: &Project) -> OpenProjectInfo {
    OpenProjectInfo {
        root: root.to_string_lossy().into_owned(),
        name: project.name.clone(),
        created_at: project.created_at,
    }
}
