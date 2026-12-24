//! Ngưỡng của bước culling, suy từ một tham số "độ nghiêm" (05 §4.3).

/// Chính sách culling. Thanh "độ nghiêm" trên UI là [`Self::strictness`]; mọi ngưỡng giữ/loại là
/// hàm tuyến tính của nó, nên kéo thanh lên thì tập Pick chỉ co lại, tập Reject chỉ nở ra.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CullingPolicy {
    /// Độ nghiêm 0..1 (0 = dễ, 0,5 = mặc định, 1 = khắt khe).
    strictness: f32,
    /// Khoảng cách tối đa giữa hai ảnh liền kề cùng burst (giây).
    pub max_gap_s: i64,
    /// Cosine embedding tối thiểu giữa hai ảnh liền kề cùng burst. Hiệu chỉnh cho
    /// `pa_ai::IMAGE_EMBEDDING` trên 59 cặp cách nhau ≤ 3 s của một job cưới, gán nhãn bằng mắt:
    /// khác khoảnh khắc ≤ 0,85, cùng khoảnh khắc ≥ 0,87.
    pub min_similarity: f32,
    /// Cosine tối thiểu khi ảnh không có thời điểm chụp (chặt hơn vì thiếu bằng chứng thời gian).
    pub min_similarity_untimed: f32,
    /// Số ảnh tối đa của một burst; chuỗi dài hơn bị cắt ở mối nối yếu nhất.
    pub max_burst: usize,
}

impl CullingPolicy {
    /// Độ nghiêm mặc định.
    pub const DEFAULT_STRICTNESS: f32 = 0.5;

    /// Chính sách với độ nghiêm `strictness` (kẹp về 0..1; NaN = mặc định).
    pub fn new(strictness: f32) -> Self {
        Self {
            strictness: if strictness.is_nan() {
                Self::DEFAULT_STRICTNESS
            } else {
                strictness.clamp(0.0, 1.0)
            },
            max_gap_s: 3,
            min_similarity: 0.86,
            min_similarity_untimed: 0.94,
            max_burst: 30,
        }
    }

    /// Độ nghiêm đang dùng (0..1).
    pub fn strictness(&self) -> f32 {
        self.strictness
    }

    /// Điểm tổng tối thiểu để Pick ảnh tốt nhất của một burst.
    pub fn pick_burst(&self) -> f32 {
        0.15 + 0.6 * self.strictness
    }

    /// Điểm tổng tối thiểu để Pick ảnh lẻ.
    pub fn pick_single(&self) -> f32 {
        0.20 + 0.6 * self.strictness
    }

    /// Độ nét toàn ảnh dưới mức này là mờ nặng. Hiệu chỉnh trên 349 ảnh cưới photographer đã chọn:
    /// ảnh giữ thấp nhất 36; cùng ảnh làm mờ Gauss sigma 4 px (preview 2048) cao nhất 8.
    pub fn reject_sharpness(&self) -> f32 {
        4.0 + 20.0 * self.strictness
    }

    /// Tỉ lệ diện tích cháy hoặc đen từ mức này trở lên là hỏng phơi sáng.
    pub fn reject_clip(&self) -> f32 {
        0.8 - 0.4 * self.strictness
    }
}

impl Default for CullingPolicy {
    fn default() -> Self {
        Self::new(Self::DEFAULT_STRICTNESS)
    }
}
