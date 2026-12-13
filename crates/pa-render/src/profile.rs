//! Cấu hình xuất file (`ExportProfile`), mẫu đặt tên và xử lý trùng tên an toàn.

use crate::error::{RenderError, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Định dạng file xuất đầu ra.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ExportFormat {
    /// JPEG 8-bit sRGB với chất lượng `quality` (1..=100).
    Jpeg {
        /// Chất lượng nén JPEG (khuyến nghị 85–95).
        quality: u8,
    },
    /// TIFF 16-bit không mất dữ liệu (sRGB 16-bit).
    Tiff16,
}

impl Default for ExportFormat {
    fn default() -> Self {
        Self::Jpeg { quality: 92 }
    }
}

impl ExportFormat {
    /// Phần mở rộng file tương ứng.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Jpeg { .. } => "jpg",
            Self::Tiff16 => "tif",
        }
    }
}

/// Chính sách xử lý khi file đích đã tồn tại (mặc định không bao giờ ghi đè ngầm).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConflictPolicy {
    /// Tự thêm hậu tố `_1`, `_2`… để giữ cả hai file.
    #[default]
    Rename,
    /// Bỏ qua ảnh này, không ghi đè.
    Skip,
    /// Chỉ ghi đè khi người dùng chủ động chọn.
    Overwrite,
}

/// Cấu hình một lượt xuất hàng loạt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExportProfile {
    /// Định dạng đầu ra (JPEG hoặc TIFF 16-bit).
    pub format: ExportFormat,
    /// Giới hạn cạnh dài tối đa (px); `None` = giữ nguyên độ phân giải gốc.
    pub max_long_edge: Option<u32>,
    /// Mẫu tên file (hỗ trợ `{name}` = tên gốc không đuôi, `{seq}` = số thứ tự 4 chữ số).
    pub name_template: String,
    /// Cách xử lý trùng tên file.
    pub conflict: ConflictPolicy,
}

impl Default for ExportProfile {
    fn default() -> Self {
        Self {
            format: ExportFormat::default(),
            max_long_edge: None,
            name_template: "{name}".to_string(),
            conflict: ConflictPolicy::Rename,
        }
    }
}

/// Tính đường dẫn file xuất cuối cùng trong `dest_dir` theo `profile`.
///
/// Trả `Ok(None)` nếu file đã tồn tại và `conflict == ConflictPolicy::Skip`.
pub fn resolve_output_path(
    dest_dir: &Path,
    source_path: &Path,
    seq: usize,
    profile: &ExportProfile,
) -> Result<Option<PathBuf>> {
    let orig_stem = source_path.file_stem().and_then(|s| s.to_str()).unwrap_or("photo");
    let template = if profile.name_template.trim().is_empty() {
        "{name}"
    } else {
        profile.name_template.trim()
    };
    let rendered = template
        .replace("{name}", orig_stem)
        .replace("{seq}", &format!("{seq:04}"));

    // Loại các ký tự cấm trong tên file Windows/POSIX.
    let safe_stem: String = rendered
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            _ => c,
        })
        .collect();
    if safe_stem.is_empty() {
        return Err(RenderError::InvalidConfig(
            "Tên file sau khi ghép mẫu bị rỗng".to_string(),
        ));
    }

    let ext = profile.format.extension();
    let base = dest_dir.join(format!("{safe_stem}.{ext}"));
    if !base.exists() || profile.conflict == ConflictPolicy::Overwrite {
        return Ok(Some(base));
    }
    if profile.conflict == ConflictPolicy::Skip {
        return Ok(None);
    }

    for n in 1..=9999 {
        let candidate = dest_dir.join(format!("{safe_stem}_{n}.{ext}"));
        if !candidate.exists() {
            return Ok(Some(candidate));
        }
    }
    Err(RenderError::InvalidConfig(format!(
        "Quá nhiều file trùng tên cho {safe_stem}.{ext}"
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn resolves_template_and_rename_conflict() {
        let dir = tempdir().expect("tempdir");
        let src = Path::new("D:/RAW/IMG_0001.ARW");
        let profile = ExportProfile {
            name_template: "{name}_{seq}".to_string(),
            conflict: ConflictPolicy::Rename,
            ..ExportProfile::default()
        };
        let p1 = resolve_output_path(dir.path(), src, 1, &profile)
            .expect("ok")
            .expect("some");
        assert!(p1.ends_with("IMG_0001_0001.jpg"));
        std::fs::write(&p1, b"x").expect("write");

        let p2 = resolve_output_path(dir.path(), src, 1, &profile)
            .expect("ok")
            .expect("some");
        assert!(p2.ends_with("IMG_0001_0001_1.jpg"));
    }
}
