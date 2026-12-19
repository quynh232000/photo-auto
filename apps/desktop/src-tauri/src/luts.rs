//! Kho LUT sáng tạo `.cube` của dự án, đánh địa chỉ theo nội dung (`<project>/luts/<sha256>.cube`).
//!
//! `EditRecipe.lut_ref.hash` mang dạng `sha256:<64 hex>` (05-pipeline-spec §3). Khi người dùng chọn
//! một file `.cube`, file được kiểm tra bằng `pa-color`, băm SHA-256 và chép vào kho (ghi nguyên tử
//! `.tmp` → rename, bỏ qua nếu đã có). Preview (Develop) và xuất (`export.photo`) đều tra LUT theo
//! hash nên kết quả không phụ thuộc file gốc còn tồn tại hay bị sửa sau này.

use pa_color::Lut3D;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Tiền tố của hash LUT trong recipe.
pub const LUT_HASH_PREFIX: &str = "sha256:";

/// Thư mục kho LUT của dự án.
fn luts_dir(project_root: &Path) -> PathBuf {
    project_root.join("luts")
}

/// Lấy phần hex từ `sha256:<hex>`; `None` nếu sai định dạng (chặn luôn path traversal).
fn hex_of(hash: &str) -> Option<&str> {
    let hex = hash.strip_prefix(LUT_HASH_PREFIX)?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))).then_some(hex)
}

/// Đường dẫn file của một LUT trong kho theo hash `sha256:<hex>`.
fn lut_path(project_root: &Path, hash: &str) -> Result<PathBuf, String> {
    let hex = hex_of(hash).ok_or_else(|| format!("Mã LUT không hợp lệ: \"{hash}\" (cần chọn lại file .cube)"))?;
    Ok(luts_dir(project_root).join(format!("{hex}.cube")))
}

/// Tính hash `sha256:<hex>` cho nội dung file `.cube`.
fn hash_bytes(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(LUT_HASH_PREFIX.len() + 64);
    out.push_str(LUT_HASH_PREFIX);
    for b in digest.iter() {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// Nhập một file `.cube` vào kho LUT của dự án.
///
/// - `project_root`: thư mục dự án đang mở.
/// - `src`: file `.cube` người dùng chọn (chỉ đọc).
///
/// Trả `(hash, lut)`: hash dạng `sha256:<hex>` để ghi vào `lut_ref.hash`, và LUT đã phân tích.
///
/// # Errors
/// Không đọc được file, `.cube` không hợp lệ (lỗi của `pa-color`), hoặc không ghi được vào kho.
pub fn import_cube(project_root: &Path, src: &Path) -> Result<(String, Lut3D), String> {
    let bytes = std::fs::read(src).map_err(|e| format!("Không đọc được {}: {e}", src.display()))?;
    let text = std::str::from_utf8(&bytes).map_err(|_| format!("{}: file .cube không phải UTF-8", src.display()))?;
    let lut = Lut3D::from_cube_str(text).map_err(|e| format!("{}: {e}", src.display()))?;

    let hash = hash_bytes(&bytes);
    let dest = lut_path(project_root, &hash)?;
    if !dest.is_file() {
        let dir = luts_dir(project_root);
        std::fs::create_dir_all(&dir).map_err(|e| format!("Không tạo được {}: {e}", dir.display()))?;
        let tmp = dest.with_extension("cube.tmp");
        std::fs::write(&tmp, &bytes).map_err(|e| format!("Không ghi được {}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, &dest).map_err(|e| format!("Không ghi được {}: {e}", dest.display()))?;
    }
    Ok((hash, lut))
}

/// Đọc một LUT trong kho theo hash `sha256:<hex>`.
///
/// # Errors
/// Hash sai định dạng (vd. recipe cũ dạng `local:<tên>`), LUT không có trong kho của dự án, hoặc
/// file trong kho hỏng.
pub fn load_lut(project_root: &Path, hash: &str) -> Result<Lut3D, String> {
    let path = lut_path(project_root, hash)?;
    if !path.is_file() {
        return Err(format!("LUT {hash} không có trong dự án (cần chọn lại file .cube)"));
    }
    Lut3D::from_cube_file(&path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Cache LUT đã đọc, dùng chung cho các job xuất: mỗi hash chỉ đọc và phân tích một lần.
///
/// Kho đánh địa chỉ theo nội dung nên một hash luôn ứng với cùng một LUT, cache không bao giờ
/// cũ. Chỉ cache LUT đọc được: lỗi (LUT chưa có) không cache, để người dùng chọn lại file `.cube`
/// là lượt xuất sau dùng được ngay. Giữ tối đa [`LutCache::CAPACITY`] LUT (LUT 65³ ≈ 3,3 MB).
#[derive(Debug, Default)]
pub struct LutCache {
    entries: HashMap<String, Arc<Lut3D>>,
}

impl LutCache {
    /// Số LUT giữ tối đa; vượt thì xoá hết rồi đọc lại khi cần (lô xuất thường dùng 1–2 LUT).
    pub const CAPACITY: usize = 16;

    /// Lấy LUT theo hash, đọc từ kho của `project_root` nếu chưa có trong cache.
    ///
    /// # Errors
    /// Như [`load_lut`].
    pub fn get(&mut self, project_root: &Path, hash: &str) -> Result<Arc<Lut3D>, String> {
        if let Some(lut) = self.entries.get(hash) {
            return Ok(Arc::clone(lut));
        }
        let lut = Arc::new(load_lut(project_root, hash)?);
        if self.entries.len() >= Self::CAPACITY {
            self.entries.clear();
        }
        self.entries.insert(hash.to_string(), Arc::clone(&lut));
        Ok(lut)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDENTITY_2: &str = "TITLE \"id\"\nLUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n";

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pa-luts-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn import_then_load_roundtrip_with_unicode_path() {
        let root = temp_dir("roundtrip");
        let src_dir = root.join("LUT cưới Đà Lạt");
        std::fs::create_dir_all(&src_dir).unwrap();
        let src = src_dir.join("ấm áp.cube");
        std::fs::write(&src, IDENTITY_2).unwrap();

        let project = root.join("dự án");
        let (hash, lut) = import_cube(&project, &src).unwrap();
        assert!(hex_of(&hash).is_some(), "{hash}");
        assert_eq!(lut.size, 2);
        // Nhập lại cùng nội dung: cùng hash, không lỗi.
        assert_eq!(import_cube(&project, &src).unwrap().0, hash);

        // Xoá file gốc: kho vẫn đọc được.
        std::fs::remove_file(&src).unwrap();
        let loaded = load_lut(&project, &hash).unwrap();
        assert_eq!(loaded.data, lut.data);

        let mut cache = LutCache::default();
        assert!(Arc::ptr_eq(
            &cache.get(&project, &hash).unwrap(),
            &cache.get(&project, &hash).unwrap()
        ));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rejects_legacy_and_malicious_hashes() {
        let root = temp_dir("reject");
        assert!(load_lut(&root, "local:Warm").is_err());
        assert!(load_lut(&root, "sha256:../../etc/passwd").is_err());
        assert!(load_lut(&root, &format!("sha256:{}", "A".repeat(64))).is_err());
        let missing = format!("sha256:{}", "0".repeat(64));
        assert!(load_lut(&root, &missing).unwrap_err().contains("không có trong dự án"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn invalid_cube_is_not_stored() {
        let root = temp_dir("invalid");
        let src = root.join("bad.cube");
        std::fs::write(&src, "LUT_3D_SIZE 2\n0 0 0\n").unwrap();
        assert!(import_cube(&root, &src).is_err());
        assert!(!luts_dir(&root).exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
