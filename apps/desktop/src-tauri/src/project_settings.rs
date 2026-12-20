//! Thiết lập theo dự án gửi cho UI, lưu trong bảng `project_setting` của catalog (mỗi trường
//! một khoá). Thêm thiết lập mới: thêm trường vào [`ProjectSettings`] và [`ProjectSettingsPatch`],
//! đọc/ghi theo khoá riêng; không cần migration.

use crate::sidecar::SETTING_AUTO_WRITE;
use pa_catalog::Catalog;
use serde::{Deserialize, Serialize};

/// Toàn bộ thiết lập dự án (giá trị mặc định khi chưa đặt).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSettings {
    /// Tự ghi sidecar `.pa.json` cạnh ảnh gốc mỗi lần lưu recipe (mặc định tắt, ADR-04).
    pub sidecar_auto_write: bool,
}

/// Thay đổi một phần thiết lập: trường `None` giữ nguyên.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ProjectSettingsPatch {
    /// Xem [`ProjectSettings::sidecar_auto_write`].
    pub sidecar_auto_write: Option<bool>,
}

/// Đọc thiết lập của dự án đang mở.
///
/// # Errors
/// Lỗi catalog (kể cả giá trị đã lưu sai kiểu).
pub async fn load(catalog: &Catalog) -> Result<ProjectSettings, String> {
    let get = |key| async move { catalog.setting::<bool>(key).await.map_err(|e| e.to_string()) };
    Ok(ProjectSettings {
        sidecar_auto_write: get(SETTING_AUTO_WRITE).await?.unwrap_or(false),
    })
}

/// Ghi các trường có trong `patch`, trả thiết lập sau khi ghi.
///
/// # Errors
/// Lỗi catalog.
pub async fn apply(catalog: &Catalog, patch: ProjectSettingsPatch) -> Result<ProjectSettings, String> {
    if let Some(v) = patch.sidecar_auto_write {
        catalog
            .set_setting(SETTING_AUTO_WRITE, &v)
            .await
            .map_err(|e| e.to_string())?;
    }
    load(catalog).await
}
