//! Theo dõi các lượt job cùng loại nhóm (phân tích AI, đo ảnh cho Smart Normalize): cộng số ảnh
//! đang chờ và lỗi của các lượt gần nhất, và huỷ mọi lượt đang chờ.

use pa_catalog::{Catalog, JobStatus};
use pa_jobs::JobRunner;

/// Số lượt gần nhất được tính.
const MAX_GROUPS: i64 = 50;

/// Trạng thái gộp của các lượt gần nhất.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupsState {
    /// Số job đang chờ hoặc đang chạy.
    pub pending: i64,
    /// Số job lỗi.
    pub failed: i64,
    /// Một lỗi gần nhất (khi `failed > 0`).
    pub error: Option<String>,
}

/// Đọc trạng thái gộp của các lượt có loại nhóm `kind`.
///
/// # Errors
/// Lỗi catalog, dạng chuỗi.
pub async fn state(catalog: &Catalog, kind: &str) -> Result<GroupsState, String> {
    let mut out = GroupsState::default();
    let groups = catalog
        .list_job_groups(kind, MAX_GROUPS)
        .await
        .map_err(|e| e.to_string())?;
    for g in groups {
        let c = catalog.job_group_counts(g.id).await.map_err(|e| e.to_string())?.counts;
        out.pending += c.queued + c.running;
        out.failed += c.failed;
        if c.failed > 0 && out.error.is_none() {
            out.error = catalog
                .list_group_jobs(g.id, &[JobStatus::Failed], 1)
                .await
                .map_err(|e| e.to_string())?
                .pop()
                .and_then(|j| j.error);
        }
    }
    Ok(out)
}

/// Huỷ mọi lượt `kind` đang chờ; job đang chạy dừng ở lần kiểm tra kế tiếp. Kết quả đã ghi được giữ.
///
/// # Errors
/// Lỗi catalog hoặc hàng đợi, dạng chuỗi.
pub async fn cancel(catalog: &Catalog, runner: &JobRunner, kind: &str) -> Result<(), String> {
    let groups = catalog
        .list_job_groups(kind, MAX_GROUPS)
        .await
        .map_err(|e| e.to_string())?;
    for g in groups {
        runner.cancel_group(g.id).await.map_err(|e| e.to_string())?;
    }
    Ok(())
}
