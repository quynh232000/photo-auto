//! Metadata đọc ngay sau khi mở file (không cần `unpack`): máy ảnh, ống kính, thông số chụp,
//! hướng ảnh, kích thước cảm biến và thông tin màu của máy.

/// Hướng hiển thị của ảnh, quy đổi từ `sizes.flip` của LibRaw (tương đương EXIF Orientation).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Orientation {
    /// Giữ nguyên (EXIF 1).
    #[default]
    Normal,
    /// Xoay 180° (EXIF 3).
    Rotate180,
    /// Xoay 90° theo chiều kim đồng hồ khi hiển thị (EXIF 6).
    Rotate90Cw,
    /// Xoay 90° ngược chiều kim đồng hồ khi hiển thị (EXIF 8).
    Rotate90Ccw,
}

impl Orientation {
    /// Đổi từ giá trị `flip` của LibRaw (0, 3, 5, 6). Giá trị lạ coi như `Normal`.
    pub fn from_libraw_flip(flip: i32) -> Self {
        match flip {
            3 => Self::Rotate180,
            5 => Self::Rotate90Ccw,
            6 => Self::Rotate90Cw,
            _ => Self::Normal,
        }
    }

    /// Mã EXIF Orientation tương ứng (1, 3, 6, 8).
    pub fn exif(self) -> u8 {
        match self {
            Self::Normal => 1,
            Self::Rotate180 => 3,
            Self::Rotate90Cw => 6,
            Self::Rotate90Ccw => 8,
        }
    }

    /// Ảnh hiển thị có đổi chiều rộng/cao so với dữ liệu cảm biến không.
    pub fn swaps_axes(self) -> bool {
        matches!(self, Self::Rotate90Cw | Self::Rotate90Ccw)
    }
}

/// Thông tin chụp và máy ảnh của một file RAW.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RawMetadata {
    /// Hãng máy (đã chuẩn hoá bởi LibRaw, vd. `Sony`, `Fujifilm`).
    pub make: String,
    /// Dòng máy (vd. `ILCE-7M3`).
    pub model: String,
    /// Số serial thân máy; rỗng nếu file không ghi. Phân biệt hai thân máy cùng dòng trong một job.
    pub body_serial: String,
    /// Tên ống kính; rỗng nếu file không ghi.
    pub lens: String,
    /// Chiều rộng vùng ảnh hữu ích của cảm biến (px, trước khi xoay theo `orientation`).
    pub width: u32,
    /// Chiều cao vùng ảnh hữu ích của cảm biến (px, trước khi xoay).
    pub height: u32,
    /// Hướng hiển thị.
    pub orientation: Orientation,
    /// ISO; 0 nếu không có.
    pub iso: f32,
    /// Tốc độ màn trập (giây); 0 nếu không có.
    pub shutter_s: f32,
    /// Khẩu độ (số f); 0 nếu không có.
    pub aperture: f32,
    /// Tiêu cự (mm); 0 nếu không có.
    pub focal_mm: f32,
    /// Thời điểm chụp (Unix giây, theo giờ máy ảnh); `None` nếu không có.
    pub captured_at: Option<i64>,
}

/// Thông tin màu của máy ảnh cho file này. Dùng bởi `pa-color` (bước 1 WB, ma trận màu).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraColor {
    /// Hệ số WB lúc chụp (as-shot) cho R, G, B, đã chuẩn hoá G = 1. Lùi về `daylight_wb` nếu
    /// file không ghi.
    pub as_shot_wb: [f32; 3],
    /// Hệ số WB ánh sáng ban ngày (D65) của máy, chuẩn hoá G = 1.
    pub daylight_wb: [f32; 3],
    /// Ma trận camera RGB (đã WB) → sRGB tuyến tính D65 (`rgb_cam` của LibRaw), hàng × cột.
    pub cam_to_srgb: [[f32; 3]; 3],
}

/// Chuẩn hoá 4 hệ số của LibRaw (R, G, B, G2) về `[R/G, 1, B/G]`. Trả `None` nếu không hợp lệ.
pub(crate) fn normalize_mul(m: [f32; 4]) -> Option<[f32; 3]> {
    (m[0] > 0.0 && m[1] > 0.0 && m[2] > 0.0).then(|| [m[0] / m[1], 1.0, m[2] / m[1]])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flip_maps_to_exif() {
        assert_eq!(Orientation::from_libraw_flip(0).exif(), 1);
        assert_eq!(Orientation::from_libraw_flip(3).exif(), 3);
        assert_eq!(Orientation::from_libraw_flip(5).exif(), 8);
        assert_eq!(Orientation::from_libraw_flip(6).exif(), 6);
        assert!(Orientation::Rotate90Cw.swaps_axes());
    }

    #[test]
    fn normalize_rejects_missing() {
        assert_eq!(normalize_mul([2.0, 1.0, 1.5, 1.0]), Some([2.0, 1.0, 1.5]));
        assert_eq!(normalize_mul([0.0, 1.0, 1.5, 1.0]), None);
    }
}
