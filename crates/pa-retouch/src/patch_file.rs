//! Miếng vá trong cache của dự án. Mỗi lần xoá vật thể một file: 4 byte nhận dạng rồi các miếng vá nối nhau
//! ([`Patch::write`]).

use pa_color::Patch;
use std::io;
use std::path::Path;

/// Nhận dạng file; đổi khi đổi định dạng.
const MAGIC: &[u8; 4] = b"PAP1";

/// Đọc các miếng vá đã lưu; `None` khi chưa có hoặc file hỏng (dựng lại là xong).
pub fn read_patches(path: &Path) -> Option<Vec<Patch>> {
    let bytes = std::fs::read(path).ok()?;
    let mut rest = bytes.strip_prefix(MAGIC)?;
    let mut patches = Vec::new();
    while !rest.is_empty() {
        patches.push(Patch::read(&mut rest)?);
    }
    Some(patches)
}

/// Ghi các miếng vá (nguyên tử: `.tmp` rồi đổi tên), tạo thư mục nếu chưa có.
///
/// # Errors
/// Lỗi I/O khi tạo thư mục, ghi hoặc đổi tên file.
pub fn write_patches(path: &Path, patches: &[Patch]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut bytes = MAGIC.to_vec();
    for patch in patches {
        patch.write(&mut bytes);
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use half::f16;

    #[test]
    fn roundtrip_and_broken_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("miếng vá").join("ab12.patch");
        assert!(read_patches(&path).is_none());
        let patch = Patch::new([8, 8], [1, 2], [3, 2], vec![[f16::ONE; 4]; 6]).expect("vá");
        write_patches(&path, &[patch.clone(), patch.clone()]).expect("ghi");
        assert_eq!(read_patches(&path), Some(vec![patch.clone(), patch]));
        write_patches(&path, &[]).expect("ghi đè");
        assert_eq!(read_patches(&path), Some(Vec::new()));
        std::fs::write(&path, b"PAP1hong").expect("ghi");
        assert!(read_patches(&path).is_none());
    }
}
