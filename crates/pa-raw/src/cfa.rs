//! Mặt phẳng CFA (color filter array) sau `unpack`: mỗi điểm ảnh một giá trị của một kênh
//! màu, đã trừ black level và chia cho (white − black). Đây là đầu vào cho ảnh làm việc
//! (gộp điểm) và demosaic full-size (Phase 2).

/// Kênh màu của một vị trí trên cảm biến.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Channel {
    /// Đỏ.
    R = 0,
    /// Lục (cả G1 và G2 của Bayer).
    G = 1,
    /// Lam.
    B = 2,
}

/// Mẫu lọc màu lặp lại trên cảm biến, gốc tại góc trên-trái của vùng ảnh hữu ích.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CfaPattern {
    /// Bayer 2×2 (RGGB, BGGR, GRBG, GBRG).
    Bayer([[Channel; 2]; 2]),
    /// Fujifilm X-Trans 6×6.
    XTrans([[Channel; 6]; 6]),
}

impl CfaPattern {
    /// Kênh màu tại toạ độ `(y, x)` của vùng ảnh hữu ích.
    #[inline(always)]
    pub fn at(&self, y: usize, x: usize) -> Channel {
        match self {
            Self::Bayer(p) => p[y & 1][x & 1],
            Self::XTrans(p) => p[y % 6][x % 6],
        }
    }

    /// Chu kỳ lặp của mẫu (2 hoặc 6).
    pub fn period(&self) -> usize {
        match self {
            Self::Bayer(_) => 2,
            Self::XTrans(_) => 6,
        }
    }
}

/// Mặt phẳng CFA đã chuẩn hoá, sở hữu dữ liệu (không còn phụ thuộc handle LibRaw).
///
/// Giá trị: 0 = đen, 1 = điểm bão hoà của cảm biến. Giá trị âm do nhiễu đã bị cắt về 0;
/// giá trị > 1 được giữ (dùng cho khôi phục vùng cháy). **Chưa** nhân WB, **chưa** đổi
/// không gian màu: vẫn là camera RGB.
#[derive(Debug, Clone)]
pub struct CfaImage {
    /// Chiều rộng (px).
    pub width: usize,
    /// Chiều cao (px).
    pub height: usize,
    /// `width × height` giá trị, theo hàng.
    pub data: Vec<f32>,
    /// Mẫu lọc màu.
    pub pattern: CfaPattern,
}

impl CfaImage {
    /// Giá trị tại `(y, x)`. Panic nếu ra ngoài ảnh.
    #[inline(always)]
    pub fn get(&self, y: usize, x: usize) -> f32 {
        self.data[y * self.width + x]
    }
}
