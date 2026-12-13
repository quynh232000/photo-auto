//! Bộ recipe thử (tập con của schema EditRecipe ở 05 §3) và cách quy đổi sang `Params`.
//!
//! 13 recipe phủ từng bước riêng lẻ (exposure, WB, contrast, curve, HSL, vibrance, LUT),
//! một preset cưới tổng hợp và một recipe cực đoan để thử vùng sáng và gam màu.

use crate::color::{self, Params};
use serde::Serialize;

#[derive(Clone, Serialize)]
/// Một recipe thử, đơn vị như trên giao diện.
pub struct Recipe {
    /// Tên hiển thị trong báo cáo.
    pub name: &'static str,
    /// Exposure (EV).
    pub ev: f64,
    /// Nhiệt độ màu (K); 6500 = không đổi.
    pub temp: f64,
    /// Tint; 0 = không đổi.
    pub tint: f64,
    /// `basic.contrast`, −100..100.
    pub contrast: f32,
    /// Điểm điều khiển tone curve [x, y]; `None` = không dùng.
    pub curve: Option<Vec<[f32; 2]>>,
    /// Các dải HSL được chỉnh: (chỉ số dải 0..7, h, s, l), đơn vị như thanh trượt UI (−100..100).
    pub hsl: Vec<(usize, f32, f32, f32)>,
    /// Vibrance −100..100.
    pub vibrance: f32,
    /// Saturation −100..100.
    pub saturation: f32,
    /// Mức trộn creative LUT 0..1.
    pub lut: f32,
}

impl Default for Recipe {
    fn default() -> Self {
        Recipe {
            name: "",
            ev: 0.0,
            temp: 6500.0,
            tint: 0.0,
            contrast: 0.0,
            curve: None,
            hsl: vec![],
            vibrance: 0.0,
            saturation: 0.0,
            lut: 0.0,
        }
    }
}

/// Đường S tăng tương phản vừa phải.
fn s_curve() -> Vec<[f32; 2]> {
    vec![[0.0, 0.0], [0.25, 0.18], [0.5, 0.5], [0.75, 0.83], [1.0, 1.0]]
}

/// Danh sách 13 recipe dùng cho bài đo (thứ tự cố định, báo cáo dựa vào thứ tự này).
pub fn all() -> Vec<Recipe> {
    let r = Recipe::default;
    vec![
        Recipe { name: "identity", ..r() },
        Recipe { name: "exposure +1", ev: 1.0, ..r() },
        Recipe { name: "exposure -1, contrast +30", ev: -1.0, contrast: 30.0, ..r() },
        Recipe { name: "WB 3800 K tint +15", temp: 3800.0, tint: 15.0, ..r() },
        Recipe { name: "WB 9000 K tint -15", temp: 9000.0, tint: -15.0, ..r() },
        Recipe { name: "contrast +60", contrast: 60.0, ..r() },
        Recipe { name: "S-curve", curve: Some(s_curve()), ..r() },
        Recipe { name: "faded curve", curve: Some(vec![[0.0, 0.08], [0.5, 0.52], [1.0, 0.95]]), ..r() },
        Recipe {
            name: "HSL (cam, lam, lục)",
            hsl: vec![(1, -10.0, -30.0, 20.0), (5, 30.0, 40.0, 0.0), (3, 0.0, -60.0, -10.0)],
            ..r()
        },
        Recipe { name: "vibrance +50, saturation -20", vibrance: 50.0, saturation: -20.0, ..r() },
        Recipe { name: "LUT 100%", lut: 1.0, ..r() },
        Recipe {
            name: "tổng hợp (preset cưới)",
            ev: 0.4,
            temp: 5200.0,
            tint: 5.0,
            contrast: 20.0,
            curve: Some(s_curve()),
            hsl: vec![(1, -5.0, -15.0, 10.0), (5, 10.0, -20.0, 0.0)],
            vibrance: 25.0,
            saturation: 0.0,
            lut: 0.7,
            ..r()
        },
        Recipe {
            name: "cực đoan (+2.5 EV, sat +60, LUT)",
            ev: 2.5,
            contrast: -50.0,
            saturation: 60.0,
            lut: 1.0,
            ..r()
        },
    ]
}

impl Recipe {
    /// Quy đổi từ đơn vị UI sang tham số tính toán (v0):
    /// ±100 hue → ±30°, ±100 s → chroma ×(1 ± 1), ±100 l → ±0,15 L; contrast ±100 → k = 1 ± 0,5.
    pub fn params(&self) -> Params {
        let mut hsl = [[0f32; 3]; 8];
        for &(b, h, s, l) in &self.hsl {
            // v0 UI → math: ±100 → ±30° hue, ×(1 ± 1) chroma, ±0.15 OkLab L
            hsl[b] = [h * 0.3, s / 100.0, l / 100.0 * 0.15];
        }
        Params {
            m_in: color::input_matrix(self.temp, self.tint, self.ev),
            contrast: 1.0 + self.contrast / 200.0,
            use_curve: self.curve.is_some(),
            curve: color::bake_curve(self.curve.as_deref().unwrap_or(&[[0.0, 0.0], [1.0, 1.0]])),
            use_hsl: !self.hsl.is_empty(),
            hsl,
            saturation: self.saturation / 100.0,
            vibrance: self.vibrance / 100.0,
            lut_strength: self.lut,
        }
    }
}
