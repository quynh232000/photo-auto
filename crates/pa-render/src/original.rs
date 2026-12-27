//! Chép nguyên file gốc (RAW) sang thư mục xuất, dùng cho [`crate::ExportFormat::Original`].

use crate::error::{RenderError, Result};
use std::fs::{self, File};
use std::path::{Path, PathBuf};

/// Đường dẫn file tạm cạnh `dest`: `<tên đầy đủ>.tmp`. Giữ cả phần mở rộng để `A.ARW` và `A.CR3` chép
/// cùng lúc không tranh một file tạm.
fn tmp_path(dest: &Path) -> PathBuf {
    let mut name = dest.as_os_str().to_owned();
    name.push(".tmp");
    PathBuf::from(name)
}

/// Chép `source` sang `dest`, giữ nguyên từng byte và ngày sửa file. Trả số byte đã chép.
///
/// Ghi vào file tạm rồi đổi tên, nên `dest` luôn là file đủ; lỗi giữa chừng thì xoá file tạm. File đã có
/// ở `dest` bị thay (chính sách trùng tên do [`crate::plan_output_paths`] quyết định trước đó). `source`
/// chỉ được đọc.
///
/// # Errors
/// - [`RenderError::InvalidConfig`] khi `dest` chính là `source`.
/// - [`RenderError::Io`] khi không đọc được file gốc, không ghi được, hoặc hết chỗ.
pub fn copy_original(source: &Path, dest: &Path) -> Result<u64> {
    let mut input = File::open(source)?;
    if dest.exists() && fs::canonicalize(dest)? == fs::canonicalize(source)? {
        return Err(RenderError::InvalidConfig("file đích chính là file gốc".to_string()));
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = tmp_path(dest);
    let written = write_copy(&mut input, &tmp).and_then(|bytes| {
        fs::rename(&tmp, dest)?;
        Ok(bytes)
    });
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    Ok(written?)
}

/// Chép nội dung và ngày sửa của `input` vào file mới `tmp`, đẩy xuống đĩa trước khi trả về.
///
/// Không dùng `fs::copy` vì nó chép cả thuộc tính chỉ đọc (thẻ nhớ khoá), làm lần ghi đè sau bị từ chối.
fn write_copy(input: &mut File, tmp: &Path) -> std::io::Result<u64> {
    let modified = input.metadata()?.modified()?;
    let mut output = File::create(tmp)?;
    let bytes = std::io::copy(input, &mut output)?;
    output.set_modified(modified)?;
    output.sync_all()?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};
    use tempfile::tempdir;

    /// Chép đúng nội dung và ngày sửa, thay file cũ, không để lại file tạm; đường dẫn có dấu.
    #[test]
    fn copies_bytes_and_date() {
        let dir = tempdir().expect("tempdir");
        let source = dir.path().join("Ảnh gốc.ARW");
        fs::write(&source, b"raw bytes").expect("ghi");
        let date = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        File::options()
            .write(true)
            .open(&source)
            .and_then(|f| f.set_modified(date))
            .expect("ngày sửa");
        let out = dir.path().join("Đã lọc");
        let dest = out.join("Ảnh gốc.ARW");
        for _ in 0..2 {
            assert_eq!(copy_original(&source, &dest).expect("chép"), 9);
        }
        assert_eq!(fs::read(&dest).expect("đọc"), b"raw bytes");
        assert_eq!(fs::metadata(&dest).and_then(|m| m.modified()).expect("ngày"), date);
        assert_eq!(fs::read_dir(&out).expect("thư mục").count(), 1);
    }

    /// Không bao giờ ghi lên chính file gốc; file gốc không còn thì không tạo gì ở đích.
    #[test]
    fn refuses_the_source_itself_and_missing_files() {
        let dir = tempdir().expect("tempdir");
        let source = dir.path().join("a.ARW");
        fs::write(&source, b"raw").expect("ghi");
        assert!(matches!(
            copy_original(&source, &source),
            Err(RenderError::InvalidConfig(_))
        ));
        assert_eq!(fs::read(&source).expect("đọc"), b"raw");

        let dest = dir.path().join("b.ARW");
        assert!(copy_original(&dir.path().join("mất.ARW"), &dest).is_err());
        assert!(!dest.exists());
    }
}
