//! Ảnh đo: bản thu nhỏ 512 px của ảnh làm việc (Rec.2020 tuyến tính, chưa áp recipe), lưu ở
//! `<project>/cache/normalize/<tên>.rgb9e5`, tên theo [`crate::develop::cache_name`].
//!
//! Nó thay RAW trong ba việc:
//! - đo da khi kết quả nhận diện mặt tới sau lần đo màu;
//! - đo nền phơi sáng của dự án cũ ([`crate::baseline`]);
//! - vẽ cả lưới ảnh của một cảnh trên GPU theo recipe hiện tại (tải qua `FrameServer`).
//!
//! Điểm ảnh ở dạng **RGB9E5**: ba kênh 9 bit chung một số mũ 5 bit, 4 byte mỗi điểm. Giữ được dải động
//! của RAW (tới 65408, chính xác khoảng 0,2%), nhỏ hơn RGBA16F hai lần (~0,7 MB mỗi ảnh), và WebGL2
//! đọc thẳng không cần giải nén.
//!
//! | Byte | Nội dung |
//! |---|---|
//! | 0–3 | `PAP1` |
//! | 4–7 | số cột, `u32` little-endian |
//! | 8–11 | số hàng, `u32` little-endian |
//! | 12– | mỗi điểm một `u32` little-endian: R bit 0–8, G 9–17, B 18–26, số mũ 27–31 |

use pa_render::LinearImage;
use rayon::prelude::*;
use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Đầu file. Đổi khi cách dựng ảnh đo làm đổi điểm ảnh, để file cũ tự được dựng lại.
const MAGIC: &[u8; 4] = b"PAP1";
/// Số byte trước dữ liệu điểm ảnh.
const HEADER_LEN: usize = 12;
/// Đuôi file.
const EXTENSION: &str = "rgb9e5";
/// Giá trị lớn nhất biểu diễn được: 511/512 × 2¹⁶.
const MAX_VALUE: f32 = 65408.0;

/// Một ảnh đo đã đóng gói.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proxy {
    /// Số cột.
    pub width: u32,
    /// Số hàng.
    pub height: u32,
    /// `width × height` điểm RGB9E5, 4 byte little-endian mỗi điểm.
    pub rgb9e5: Vec<u8>,
}

/// Đường dẫn ảnh đo tên `name` trong thư mục `dir`.
pub fn path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.{EXTENSION}"))
}

/// Tên của mọi ảnh đo **dùng được** trong `dir`. File dở và file do bản cũ ghi không được tính, nên ảnh
/// của chúng sẽ được đo lại. Chỉ đọc phần đầu mỗi file, song song. Thư mục chưa có thì rỗng.
pub fn existing(dir: &Path) -> HashSet<String> {
    let files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    files.par_iter().filter_map(|f| usable_name(f)).collect()
}

/// Tên của ảnh đo trong `file` nếu file còn nguyên vẹn.
fn usable_name(file: &Path) -> Option<String> {
    let name = file.file_name()?.to_str()?.strip_suffix(EXTENSION)?.strip_suffix('.')?;
    let mut opened = File::open(file).ok()?;
    let mut header = [0; HEADER_LEN];
    opened.read_exact(&mut header).ok()?;
    let (_, _, len) = parse_header(&header)?;
    (opened.metadata().ok()?.len() == (HEADER_LEN + len) as u64).then(|| name.to_string())
}

/// Số cột, số hàng và số byte điểm ảnh ghi ở đầu file. `None` khi không phải ảnh đo do bản này ghi.
fn parse_header(bytes: &[u8]) -> Option<(u32, u32, usize)> {
    let word = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let (width, height) = (word(4)?, word(8)?);
    let len = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
    (bytes.starts_with(MAGIC) && len > 0).then_some((width, height, len))
}

/// Đóng gói một điểm ảnh. Kênh âm (ngoài gam màu) và NaN thành 0.
fn encode(rgb: [f32; 3]) -> u32 {
    let clamped = rgb.map(|v| if v > 0.0 { v.min(MAX_VALUE) } else { 0.0 });
    let max = clamped[0].max(clamped[1]).max(clamped[2]);
    // Số mũ nhỏ nhất để kênh lớn nhất vừa 9 bit; f32 đã cho sẵn floor(log2) trong phần mũ.
    let floor_log2 = ((max.to_bits() >> 23) as i32 - 127).max(-16);
    let mut exponent = floor_log2 + 16;
    let mut scale = 2f32.powi(24 - exponent);
    if (max * scale + 0.5).floor() >= 512.0 {
        exponent += 1;
        scale /= 2.0;
    }
    let [r, g, b] = clamped.map(|v| (v * scale + 0.5) as u32);
    r | g << 9 | b << 18 | (exponent as u32) << 27
}

/// Giá trị ba kênh của một điểm đã đóng gói.
fn decode(packed: u32) -> [f32; 3] {
    let scale = 2f32.powi((packed >> 27) as i32 - 24);
    [0, 9, 18].map(|shift| (packed >> shift & 0x1ff) as f32 * scale)
}

impl Proxy {
    /// Đóng gói ảnh đo.
    pub fn pack(img: &LinearImage) -> Self {
        Self {
            width: img.width as u32,
            height: img.height as u32,
            rgb9e5: img.rgb.iter().flat_map(|&p| encode(p).to_le_bytes()).collect(),
        }
    }

    /// Điểm ảnh Rec.2020 tuyến tính, theo hàng.
    pub fn unpack(&self) -> Vec<[f32; 3]> {
        let pixels = self.rgb9e5.as_chunks::<4>().0;
        pixels.iter().map(|&b| decode(u32::from_le_bytes(b))).collect()
    }

    /// Đọc ảnh đo. `None` khi file chưa có, hỏng, hoặc do bản cũ ghi: lúc đó cần đo lại ảnh.
    pub fn read(path: &Path) -> Option<Self> {
        let mut bytes = std::fs::read(path).ok()?;
        let (width, height, len) = parse_header(&bytes)?;
        (bytes.len() == HEADER_LEN + len).then(|| Self {
            width,
            height,
            rgb9e5: bytes.split_off(HEADER_LEN),
        })
    }

    /// Ghi ảnh đo ra `path`, qua file tạm rồi đổi tên nên không bao giờ để lại file dở.
    ///
    /// # Errors
    /// Lỗi I/O (hết chỗ, thư mục không ghi được).
    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        let mut bytes = Vec::with_capacity(HEADER_LEN + self.rgb9e5.len());
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&self.width.to_le_bytes());
        bytes.extend_from_slice(&self.height.to_le_bytes());
        bytes.extend_from_slice(&self.rgb9e5);
        let tmp = path.with_extension(format!("{EXTENSION}.tmp"));
        std::fs::write(&tmp, &bytes)?;
        std::fs::rename(&tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mọi kênh đọc lại sai không quá một nửa bước lượng tử của kênh lớn nhất.
    #[test]
    fn values_survive_packing() {
        let cases = [
            [0.18, 0.18, 0.18],
            [1.0, 0.5, 0.001],
            [0.0, 0.0, 0.0],
            [0.999_9, 0.998, 0.997],
            [40.0, 3.0, 0.2],
            [65_408.0, 1.0, 1.0],
            [1e-5, 2e-5, 3e-6],
        ];
        for rgb in cases {
            let back = decode(encode(rgb));
            let max = rgb.into_iter().fold(0.0f32, f32::max);
            // Dưới 2⁻²⁴ thì hết số mũ, sai số là tuyệt đối.
            let tolerance = (max / 510.0).max(2f32.powi(-24));
            for (a, b) in rgb.iter().zip(back) {
                assert!((a - b).abs() <= tolerance, "{rgb:?} → {back:?}");
            }
        }
    }

    /// Giá trị không biểu diễn được không làm hỏng các kênh khác.
    #[test]
    fn out_of_range_values_are_clamped() {
        assert_eq!(decode(encode([-0.2, 0.5, f32::NAN])), [0.0, 0.5, 0.0]);
        assert_eq!(decode(encode([f32::INFINITY, 0.0, 1e9])), [65_408.0, 0.0, 65_408.0]);
    }

    /// Bố cục bit đúng định dạng `UNSIGNED_INT_5_9_9_9_REV` của WebGL2: 1,0 = 256 × 2^(16 − 24).
    #[test]
    fn layout_matches_webgl() {
        assert_eq!(encode([1.0, 0.0, 0.0]), 256 | 16 << 27);
        assert_eq!(encode([0.0, 1.0, 0.0]), 256 << 9 | 16 << 27);
        assert_eq!(encode([0.0, 0.0, 1.0]), 256 << 18 | 16 << 27);
    }

    fn proxy() -> Proxy {
        Proxy::pack(&LinearImage {
            width: 3,
            height: 2,
            rgb: (0..6).map(|i| [i as f32 * 0.25, 0.5, 2.0]).collect(),
        })
    }

    #[test]
    fn file_round_trip() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = path(dir.path(), "00ff");
        assert!(Proxy::read(&file).is_none());
        proxy().write(&file).expect("ghi");
        let back = Proxy::read(&file).expect("đọc");
        assert_eq!(back, proxy());
        assert_eq!(back.unpack()[5], [1.25, 0.5, 2.0]);
        assert_eq!(existing(dir.path()), ["00ff".to_string()].into());
        assert!(existing(&dir.path().join("không có")).is_empty());
    }

    /// File dở, sai kích thước hoặc sai định dạng được coi như chưa có, để ảnh được đo lại.
    #[test]
    fn damaged_files_are_ignored() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = path(dir.path(), "00ff");
        proxy().write(&file).expect("ghi");
        let good = std::fs::read(&file).expect("đọc");
        let mut other_version = good.clone();
        other_version[3] = b'0';
        for bad in [&good[..good.len() - 1], &good[..5], &other_version, &[]] {
            std::fs::write(&file, bad).expect("ghi");
            assert!(Proxy::read(&file).is_none(), "{} byte", bad.len());
            assert!(existing(dir.path()).is_empty(), "{} byte", bad.len());
        }
    }
}
