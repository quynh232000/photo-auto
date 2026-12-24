//! `pa-culling`: từ số đo AI thô ra **nhóm burst, điểm chất lượng và đề xuất Pick/Reject**
//! (02-domain W2; 05 §4.2–4.3).
//!
//! Tính toán thuần và tất định: không đọc catalog, không gọi model. Tầng app đọc kết quả
//! `analysis`, dựng [`PhotoSignals`], gọi [`cull`] rồi ghi kết quả vào catalog.
//!
//! | Module | Nội dung |
//! |---|---|
//! | `policy` | [`CullingPolicy`]: độ nghiêm và các ngưỡng suy ra từ nó |
//! | `burst` | [`group_bursts`]: gom ảnh chụp liên tiếp gần giống nhau |
//! | `score` | [`score`]: điểm tổng 0..1 và các điểm thành phần; [`subject_faces`]: các mặt chủ thể trong vùng nét |
//! | `eyes` | điểm mở mắt trong burst: so mức khép mắt với chính người đó ở các tấm khác |
//! | `suggest` | [`cull`]: chọn ảnh tốt nhất mỗi nhóm, đề xuất giữ/loại kèm lý do |

mod burst;
mod eyes;
mod policy;
mod score;
mod suggest;

pub use burst::group_bursts;
pub use policy::CullingPolicy;
pub use score::{QualityScore, score, subject_faces};
pub use suggest::{Burst, CullingResult, Reason, Suggestion, Verdict, cull};

use pa_ai::{Face, GlobalQuality};

/// Phiên bản thuật toán chấm điểm, lưu cùng kết quả. Tăng khi đổi công thức hoặc ngưỡng.
pub const SCORER_REF: &str = "pa-culling@2";

/// Mọi tín hiệu của một ảnh mà bước culling cần.
#[derive(Debug, Clone)]
pub struct PhotoSignals {
    /// Định danh ảnh (do tầng gọi quy định, trả lại nguyên trong [`Verdict`]).
    pub id: i64,
    /// Khoá thân máy: chỉ gom ảnh cùng khoá (hiện là hãng + dòng máy, catalog chưa lưu serial).
    pub camera: String,
    /// Thời điểm chụp (Unix giây).
    pub capture_time: Option<i64>,
    /// Đường dẫn file: thứ tự chụp trong cùng một giây, và thứ tự cho ảnh thiếu thời điểm.
    pub path: String,
    /// Tỉ lệ rộng/cao của ảnh đã xoay đúng chiều (để đo góc mặt từ toạ độ chuẩn hoá).
    pub aspect: f32,
    /// Embedding ảnh đã chuẩn hoá L2.
    pub embedding: Vec<f32>,
    /// Các khuôn mặt.
    pub faces: Vec<Face>,
    /// Chỉ số chất lượng toàn ảnh.
    pub quality: GlobalQuality,
}

#[cfg(test)]
pub(crate) mod testutil {
    use super::*;

    /// Ảnh mẫu nét tốt, embedding là vector đơn vị lệch `angle` (radian) trong mặt phẳng 2 chiều.
    pub fn photo(id: i64, time: Option<i64>, angle: f32) -> PhotoSignals {
        PhotoSignals {
            id,
            camera: "Sony A7".into(),
            capture_time: time,
            path: format!("D:/ảnh/A7_{id:05}.ARW"),
            aspect: 1.5,
            embedding: vec![angle.cos(), angle.sin()],
            faces: Vec::new(),
            quality: GlobalQuality {
                sharpness: 500.0,
                sharpness_cells: Vec::new(),
                motion_blur: 0.1,
                highlight_clip: 0.0,
                shadow_clip: 0.0,
            },
        }
    }

    /// Mặt nhìn thẳng, cạnh `size` (tỉ lệ khung), độ nét `sharpness`.
    pub fn face(size: f32, sharpness: f32) -> Face {
        Face {
            score: 0.9,
            bbox: [0.4, 0.4, size, size],
            landmarks: [0.42, 0.45, 0.48, 0.45, 0.45, 0.5, 0.43, 0.55, 0.47, 0.55],
            sharpness: Some(sharpness),
            eyes: None,
        }
    }
}
