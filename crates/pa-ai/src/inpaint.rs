//! Vào/ra của LaMa, model dựng lại vùng ảnh bị che (05-pipeline-spec §6.2).
//!
//! Đầu vào: ảnh `1×3×512×512` RGB 0..=1 và mask `1×1×512×512` (1 = cần dựng lại). Đầu ra `1×3×512×512` ở thang
//! **0..=255**.

use crate::models::INPAINTER;
use crate::protocol::{Tensor, TensorData};

/// Cạnh ảnh vuông của model (điểm).
pub const INPAINT_EDGE: usize = INPAINTER.input_edge as usize;

/// Hai tensor đầu vào: ảnh, mask.
///
/// # Panics
/// Khi `rgb` hoặc `hole` không đủ `INPAINT_EDGE²` điểm.
pub(crate) fn inpaint_input(rgb: &[[f32; 3]], hole: &[bool]) -> (Tensor, Tensor) {
    let n = INPAINT_EDGE * INPAINT_EDGE;
    assert!(
        rgb.len() == n && hole.len() == n,
        "ảnh phải là {INPAINT_EDGE}×{INPAINT_EDGE}"
    );
    let edge = INPAINT_EDGE as i64;
    let mut planes = Vec::with_capacity(n * 3);
    for c in 0..3 {
        planes.extend(rgb.iter().map(|p| p[c].clamp(0.0, 1.0)));
    }
    let mask = hole.iter().map(|&h| f32::from(u8::from(h))).collect();
    (
        Tensor::f32(vec![1, 3, edge, edge], planes),
        Tensor::f32(vec![1, 1, edge, edge], mask),
    )
}

/// Ảnh 0..=1 theo hàng từ đầu ra của model.
///
/// # Errors
/// Mô tả lỗi khi tensor sai kiểu, sai cỡ, hoặc có giá trị không hữu hạn (driver đồ hoạ lỗi).
pub(crate) fn decode_inpaint(tensor: &Tensor) -> Result<Vec<[f32; 3]>, String> {
    let n = INPAINT_EDGE * INPAINT_EDGE;
    let TensorData::F32(v) = &tensor.data else {
        return Err(format!("{} không trả về f32", INPAINTER.name));
    };
    if v.len() != n * 3 {
        return Err(format!("{} trả về {} số, cần {}", INPAINTER.name, v.len(), n * 3));
    }
    if v.iter().any(|x| !x.is_finite()) {
        return Err(format!("{} trả về giá trị hỏng", INPAINTER.name));
    }
    Ok((0..n)
        .map(|i| std::array::from_fn(|c| (v[c * n + i] / 255.0).clamp(0.0, 1.0)))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planes_and_scale() {
        let n = INPAINT_EDGE * INPAINT_EDGE;
        let mut rgb = vec![[0.0, 0.5, 1.0]; n];
        rgb[1] = [0.25, 2.0, -1.0];
        let mut hole = vec![false; n];
        hole[7] = true;
        let (image, mask) = inpaint_input(&rgb, &hole);
        let (TensorData::F32(p), TensorData::F32(m)) = (&image.data, &mask.data) else {
            panic!("phải là f32");
        };
        assert_eq!((p[1], p[n + 1], p[2 * n + 1]), (0.25, 1.0, 0.0));
        assert_eq!((m[6], m[7]), (0.0, 1.0));
        let scaled = Tensor::f32(image.shape.clone(), p.iter().map(|v| v * 255.0).collect());
        let back = decode_inpaint(&scaled).expect("đúng cỡ");
        assert!((back[0][1] - 0.5).abs() < 1e-6 && (back[1][0] - 0.25).abs() < 1e-6);
    }

    #[test]
    fn broken_outputs_are_reported() {
        assert!(decode_inpaint(&Tensor::f32(vec![1], vec![0.0])).is_err());
        let n = INPAINT_EDGE * INPAINT_EDGE * 3;
        assert!(decode_inpaint(&Tensor::f32(vec![n as i64], vec![f32::NAN; n])).is_err());
    }
}
