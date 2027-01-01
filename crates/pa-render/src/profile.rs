//! Cấu hình xuất file (`ExportProfile`), mẫu đặt tên và xử lý trùng tên an toàn.

use crate::error::{RenderError, Result};
use crate::metadata::MetadataOptions;
use crate::sharpen::OutputSharpen;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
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
    /// Chép nguyên file gốc (RAW), không render ([`crate::copy_original`]). Chỉ mẫu tên và chính sách
    /// trùng tên có tác dụng; các mục còn lại của [`ExportProfile`] bị bỏ qua.
    Original,
}

impl Default for ExportFormat {
    fn default() -> Self {
        Self::Jpeg { quality: 92 }
    }
}

impl ExportFormat {
    /// Phần mở rộng của file render; `None` với [`Self::Original`] (giữ phần mở rộng của file gốc).
    pub fn extension(self) -> Option<&'static str> {
        match self {
            Self::Jpeg { .. } => Some("jpg"),
            Self::Tiff16 => Some("tif"),
            Self::Original => None,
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
    /// Làm nét đầu ra sau resize; `None` = tắt. Thiếu trong JSON cũ (job đã xếp) cũng là tắt.
    pub sharpen_output: Option<OutputSharpen>,
    /// Mẫu tên file (hỗ trợ `{name}` = tên gốc không đuôi, `{seq}` = số thứ tự 4 chữ số).
    pub name_template: String,
    /// Cách xử lý trùng tên file.
    pub conflict: ConflictPolicy,
    /// Metadata ghi vào file (EXIF/XMP). Profile ICC sRGB luôn được nhúng.
    pub metadata: MetadataOptions,
}

impl Default for ExportProfile {
    fn default() -> Self {
        Self {
            format: ExportFormat::default(),
            max_long_edge: None,
            sharpen_output: None,
            name_template: "{name}".to_string(),
            conflict: ConflictPolicy::Rename,
            metadata: MetadataOptions::default(),
        }
    }
}

/// Kết quả lập kế hoạch tên file cho một ảnh trong lô ([`plan_output_paths`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "path", rename_all = "camelCase")]
pub enum PlannedOutput {
    /// Ghi vào đường dẫn này (ghi nguyên tử, thay file cũ nếu có).
    Write(PathBuf),
    /// Bỏ qua vì file đã tồn tại và chính sách là [`ConflictPolicy::Skip`].
    Skip(PathBuf),
}

/// Một ảnh cần lập tên file đích ([`plan_output_paths`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputSource<'a> {
    /// Đường dẫn ảnh gốc, cho `{name}` và phần mở rộng khi chép file gốc.
    pub path: &'a Path,
    /// Số thứ tự trong lô, từ 1, cho `{seq}`.
    pub seq: usize,
    /// Thư mục con của thư mục đích; `None` = ghi thẳng vào thư mục đích. Tên phải đã qua [`folder_name`].
    pub folder: Option<&'a str>,
}

/// Ký tự cấm trong tên file và thư mục của Windows.
fn is_forbidden(c: char) -> bool {
    matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control()
}

/// Đổi `name` thành tên thư mục hợp lệ trên Windows và macOS, vd. `Nhà thờ / Chùa` → `Nhà thờ - Chùa`.
///
/// Ký tự cấm thành `-`, bỏ dấu chấm và khoảng trắng ở hai đầu, tên thiết bị của Windows (`CON`, `NUL`…) được thêm
/// `_`. Trả `None` khi không còn gì để đặt tên.
pub fn folder_name(name: &str) -> Option<String> {
    let safe: String = name.chars().map(|c| if is_forbidden(c) { '-' } else { c }).collect();
    let safe = safe.trim_matches(|c: char| c == '.' || c.is_whitespace());
    let device = safe.split('.').next().unwrap_or_default().trim_end().to_uppercase();
    let numbered = |prefix: &str| {
        let digit = device.strip_prefix(prefix);
        digit.is_some_and(|d| d.len() == 1 && d.chars().all(|c| c.is_ascii_digit()))
    };
    let reserved = matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT");
    match (safe.is_empty(), reserved) {
        (true, _) => None,
        (false, true) => Some(format!("_{safe}")),
        (false, false) => Some(safe.to_string()),
    }
}

/// Tên file đích `<stem>.<ext>`; bỏ dấu chấm khi `ext` rỗng (file gốc không có phần mở rộng).
fn file_name(stem: &str, ext: &str) -> String {
    if ext.is_empty() {
        stem.to_string()
    } else {
        format!("{stem}.{ext}")
    }
}

/// Ghép mẫu tên `profile.name_template` cho một ảnh, loại ký tự cấm trong tên file.
fn render_stem(source_path: &Path, seq: usize, profile: &ExportProfile) -> Result<String> {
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
        .map(|c| if is_forbidden(c) { '_' } else { c })
        .collect();
    if safe_stem.trim().is_empty() {
        return Err(RenderError::InvalidConfig(
            "Tên file sau khi ghép mẫu bị rỗng".to_string(),
        ));
    }
    Ok(safe_stem)
}

/// Lập tên file đích cho **cả lô** một lần, trước khi xếp job (các job chạy song song chỉ ghi
/// đúng đường dẫn đã lập, nên không tranh nhau tên và chạy lại sau crash không sinh `_1`).
///
/// - `dest_dir`: thư mục đích.
/// - `sources`: các ảnh theo thứ tự xuất, mỗi ảnh có thể vào một thư mục con riêng.
/// - `profile`: định dạng, mẫu tên, chính sách trùng tên.
///
/// Chính sách trùng tên chỉ áp với file **đã có trên đĩa**. Hai ảnh trong cùng lô ra trùng tên
/// (vd. `IMG_0001` từ hai thẻ nhớ) thì ảnh sau luôn được thêm hậu tố `_1`, `_2`… để không ảnh
/// nào bị mất. So sánh tên không phân biệt hoa thường (Windows, macOS mặc định). Hai thư mục con khác nhau thì
/// không tranh tên nhau.
///
/// # Errors
/// Mẫu tên ra rỗng, hoặc quá 9999 file trùng một tên.
pub fn plan_output_paths(
    dest_dir: &Path,
    sources: &[OutputSource<'_>],
    profile: &ExportProfile,
) -> Result<Vec<PlannedOutput>> {
    let mut reserved: HashSet<String> = HashSet::with_capacity(sources.len());
    let mut out = Vec::with_capacity(sources.len());
    for &OutputSource {
        path: source,
        seq,
        folder,
    } in sources
    {
        let dest_dir = folder.map_or_else(|| dest_dir.to_path_buf(), |f| dest_dir.join(f));
        let stem = render_stem(source, seq, profile)?;
        let source_ext = || source.extension().and_then(|e| e.to_str()).unwrap_or_default();
        let ext = profile.format.extension().unwrap_or_else(source_ext);
        let base = dest_dir.join(file_name(&stem, ext));
        let base_key = base.to_string_lossy().to_lowercase();
        let in_batch = reserved.contains(&base_key);
        if !in_batch {
            let exists = base.exists();
            if exists && profile.conflict == ConflictPolicy::Skip {
                out.push(PlannedOutput::Skip(base));
                continue;
            }
            if !exists || profile.conflict == ConflictPolicy::Overwrite {
                reserved.insert(base_key);
                out.push(PlannedOutput::Write(base));
                continue;
            }
        }
        let mut chosen = None;
        for n in 1..=9999 {
            let candidate = dest_dir.join(file_name(&format!("{stem}_{n}"), ext));
            let key = candidate.to_string_lossy().to_lowercase();
            if !reserved.contains(&key) && !candidate.exists() {
                reserved.insert(key);
                chosen = Some(candidate);
                break;
            }
        }
        let Some(path) = chosen else {
            return Err(RenderError::InvalidConfig(format!(
                "Quá nhiều file trùng tên cho {}",
                file_name(&stem, ext)
            )));
        };
        out.push(PlannedOutput::Write(path));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    /// Các ảnh ghi thẳng vào thư mục đích, đánh số từ `first`.
    fn flat<'a>(paths: &[&'a Path], first: usize) -> Vec<OutputSource<'a>> {
        let source = |(i, path): (usize, &&'a Path)| OutputSource {
            path,
            seq: first + i,
            folder: None,
        };
        paths.iter().enumerate().map(source).collect()
    }

    #[test]
    fn plans_template_conflicts_and_in_batch_duplicates() {
        let dir = tempdir().expect("tempdir");
        let a = Path::new("D:/Thẻ 1/IMG_0001.ARW");
        let b = Path::new("D:/Thẻ 2/img_0001.ARW");
        let c = Path::new("D:/Thẻ 2/IMG_0002.ARW");
        std::fs::write(dir.path().join("IMG_0002.jpg"), b"x").expect("write");

        let plan = |conflict| {
            let profile = ExportProfile {
                conflict,
                ..ExportProfile::default()
            };
            plan_output_paths(dir.path(), &flat(&[a, b, c], 1), &profile).expect("plan")
        };
        let name = |o: &PlannedOutput| match o {
            PlannedOutput::Write(p) => format!("w:{}", p.file_name().unwrap().to_string_lossy()),
            PlannedOutput::Skip(p) => format!("s:{}", p.file_name().unwrap().to_string_lossy()),
        };

        // Trùng trong lô (khác hoa thường) luôn thêm hậu tố, kể cả khi chọn ghi đè.
        let r: Vec<_> = plan(ConflictPolicy::Rename).iter().map(name).collect();
        assert_eq!(r, ["w:IMG_0001.jpg", "w:img_0001_1.jpg", "w:IMG_0002_1.jpg"]);
        let o: Vec<_> = plan(ConflictPolicy::Overwrite).iter().map(name).collect();
        assert_eq!(o, ["w:IMG_0001.jpg", "w:img_0001_1.jpg", "w:IMG_0002.jpg"]);
        let s: Vec<_> = plan(ConflictPolicy::Skip).iter().map(name).collect();
        assert_eq!(s, ["w:IMG_0001.jpg", "w:img_0001_1.jpg", "s:IMG_0002.jpg"]);

        let tpl = ExportProfile {
            name_template: "Cưới_{seq}".to_string(),
            ..ExportProfile::default()
        };
        let p = plan_output_paths(dir.path(), &flat(&[a], 7), &tpl).expect("plan");
        assert_eq!(name(&p[0]), "w:Cưới_0007.jpg");
    }

    /// Chép file gốc: mỗi file giữ phần mở rộng của mình, hai file khác đuôi không coi là trùng tên.
    #[test]
    fn originals_keep_their_own_extension() {
        let dir = tempdir().expect("tempdir");
        let sources = [
            Path::new("D:/Thẻ 1/IMG_0001.ARW"),
            Path::new("D:/Thẻ 2/IMG_0001.arw"),
            Path::new("D:/Thẻ 2/IMG_0001.CR3"),
        ];
        let profile = ExportProfile {
            format: ExportFormat::Original,
            ..ExportProfile::default()
        };
        let planned = plan_output_paths(dir.path(), &flat(&sources, 1), &profile).expect("plan");
        let expected =
            ["IMG_0001.ARW", "IMG_0001_1.arw", "IMG_0001.CR3"].map(|n| PlannedOutput::Write(dir.path().join(n)));
        assert_eq!(planned, expected);
    }

    /// Hai ảnh trùng tên ở hai thư mục con giữ nguyên tên; cùng thư mục con thì vẫn thêm hậu tố.
    #[test]
    fn folders_do_not_compete_for_names() {
        let dir = tempdir().expect("tempdir");
        let path = Path::new("D:/Thẻ 1/IMG_0001.ARW");
        let sources =
            [Some("Vu quy"), Some("Tiệc"), Some("Vu quy"), None].map(|folder| OutputSource { path, seq: 1, folder });
        let planned = plan_output_paths(dir.path(), &sources, &ExportProfile::default()).expect("plan");
        let expected = [
            "Vu quy/IMG_0001.jpg",
            "Tiệc/IMG_0001.jpg",
            "Vu quy/IMG_0001_1.jpg",
            "IMG_0001.jpg",
        ]
        .map(|n| PlannedOutput::Write(dir.path().join(n)));
        assert_eq!(planned, expected);
    }

    #[test]
    fn folder_names_are_valid_on_windows() {
        let name = |s: &str| folder_name(s);
        assert_eq!(
            name("Lễ đường - Nhà thờ / Chùa").as_deref(),
            Some("Lễ đường - Nhà thờ - Chùa")
        );
        assert_eq!(name(" Tiệc... ").as_deref(), Some("Tiệc"));
        assert_eq!(name("..\\..").as_deref(), Some("-"));
        assert_eq!(name("Con").as_deref(), Some("_Con"));
        assert_eq!(name("com1.x").as_deref(), Some("_com1.x"));
        assert_eq!(name("Con gái").as_deref(), Some("Con gái"));
        assert_eq!(name(" .. "), None);
    }
}
