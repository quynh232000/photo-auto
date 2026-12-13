//! Bộ đọc LUT 3D `.cube`, nội suy tứ diện (tetrahedral) chính xác và nướng LUT 3D 65³
//! cho các bước 7–10 (ADR-03).

use crate::curve::ToneCurveLut;
use crate::error::{ColorError, Result};
use crate::oklch::apply_hsl_and_vibrance;
use crate::recipe::EditRecipe;
use rayon::prelude::*;
use std::path::Path;

/// Kích thước cạnh của LUT hiển thị nướng sẵn cho bước 7–10 (ADR-03).
pub const BAKED_LUT_SIZE: usize = 65;

/// Một bảng LUT 3D dạng khối lập phương kích thước `size³`.
///
/// Thứ tự lưu theo chuẩn `.cube`: R thay đổi nhanh nhất, rồi G, rồi B
/// (`index = (b * size + g) * size + r`).
#[derive(Debug, Clone)]
pub struct Lut3D {
    /// Kích thước mỗi cạnh (2..=65).
    pub size: usize,
    /// Miền giá trị đầu vào tối thiểu cho từng kênh.
    pub domain_min: [f32; 3],
    /// Miền giá trị đầu vào tối đa cho từng kênh.
    pub domain_max: [f32; 3],
    /// Dữ liệu RGB dài `size³`.
    pub data: Vec<[f32; 3]>,
}

impl Lut3D {
    /// Tạo LUT đồng nhất (identity) kích thước `size³`.
    pub fn identity(size: usize) -> Self {
        let denom = (size - 1).max(1) as f32;
        let mut data = Vec::with_capacity(size * size * size);
        for b in 0..size {
            for g in 0..size {
                for r in 0..size {
                    data.push([r as f32 / denom, g as f32 / denom, b as f32 / denom]);
                }
            }
        }
        Self {
            size,
            domain_min: [0.0; 3],
            domain_max: [1.0; 3],
            data,
        }
    }

    /// Đọc LUT 3D từ file `.cube` trên đĩa.
    pub fn from_cube_file(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)?;
        Self::from_cube_str(&text)
    }

    /// Phân tích nội dung chuỗi định dạng Adobe `.cube` (3D LUT).
    pub fn from_cube_str(text: &str) -> Result<Self> {
        let mut size: Option<usize> = None;
        let mut domain_min = [0.0f32; 3];
        let mut domain_max = [1.0f32; 3];
        let mut data: Vec<[f32; 3]> = Vec::new();

        for (line_no, raw_line) in text.lines().enumerate() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() || line.starts_with("TITLE") {
                continue;
            }
            if let Some(rest) = line.strip_prefix("LUT_3D_SIZE") {
                let s: usize = rest.trim().parse().map_err(|_| {
                    ColorError::InvalidCubeLut(format!("dòng {}: LUT_3D_SIZE không hợp lệ", line_no + 1))
                })?;
                if !(2..=129).contains(&s) {
                    return Err(ColorError::InvalidCubeLut(format!(
                        "kích thước LUT_3D_SIZE ngoài phạm vi 2..=129: {s}"
                    )));
                }
                size = Some(s);
                data.reserve(s * s * s);
                continue;
            }
            if let Some(rest) = line.strip_prefix("DOMAIN_MIN") {
                domain_min = parse_triple(rest, line_no + 1)?;
                continue;
            }
            if let Some(rest) = line.strip_prefix("DOMAIN_MAX") {
                domain_max = parse_triple(rest, line_no + 1)?;
                continue;
            }
            if line.starts_with("LUT_1D_SIZE") {
                return Err(ColorError::InvalidCubeLut(
                    "chưa hỗ trợ LUT 1D, chỉ hỗ trợ LUT_3D_SIZE".to_string(),
                ));
            }
            data.push(parse_triple(line, line_no + 1)?);
        }

        let size = size.ok_or_else(|| ColorError::InvalidCubeLut("thiếu LUT_3D_SIZE".to_string()))?;
        let expected = size * size * size;
        if data.len() != expected {
            return Err(ColorError::InvalidCubeLut(format!(
                "cần {expected} mục dữ liệu (size={size}), nhưng có {}",
                data.len()
            )));
        }

        Ok(Self {
            size,
            domain_min,
            domain_max,
            data,
        })
    }

    /// Tra cứu tại toạ độ lưới nguyên `(r, g, b)`.
    #[inline]
    fn at(&self, r: usize, g: usize, b: usize) -> [f32; 3] {
        self.data[(b * self.size + g) * self.size + r]
    }

    /// Nội suy tứ diện (tetrahedral interpolation) chính xác tại `rgb` ∈ `[0, 1]³`.
    ///
    /// Khớp 1-1 với hàm `sampleLutTetrahedral` trong GLSL (`packages/gl-pipeline`).
    #[inline]
    pub fn sample_tetrahedral(&self, rgb: [f32; 3]) -> [f32; 3] {
        let n = (self.size - 1) as f32;
        let nr =
            ((rgb[0] - self.domain_min[0]) / (self.domain_max[0] - self.domain_min[0]).max(1e-6)).clamp(0.0, 1.0) * n;
        let ng =
            ((rgb[1] - self.domain_min[1]) / (self.domain_max[1] - self.domain_min[1]).max(1e-6)).clamp(0.0, 1.0) * n;
        let nb =
            ((rgb[2] - self.domain_min[2]) / (self.domain_max[2] - self.domain_min[2]).max(1e-6)).clamp(0.0, 1.0) * n;

        let r0 = (nr.floor() as usize).min(self.size - 1);
        let g0 = (ng.floor() as usize).min(self.size - 1);
        let b0 = (nb.floor() as usize).min(self.size - 1);
        let r1 = (r0 + 1).min(self.size - 1);
        let g1 = (g0 + 1).min(self.size - 1);
        let b1 = (b0 + 1).min(self.size - 1);

        let fr = nr - r0 as f32;
        let fg = ng - g0 as f32;
        let fb = nb - b0 as f32;

        let c000 = self.at(r0, g0, b0);
        let c111 = self.at(r1, g1, b1);

        let (c1, c2, w0, w1, w2, w3) = if fr >= fg {
            if fg >= fb {
                (self.at(r1, g0, b0), self.at(r1, g1, b0), 1.0 - fr, fr - fg, fg - fb, fb)
            } else if fr >= fb {
                (self.at(r1, g0, b0), self.at(r1, g0, b1), 1.0 - fr, fr - fb, fb - fg, fg)
            } else {
                (self.at(r0, g0, b1), self.at(r1, g0, b1), 1.0 - fb, fb - fr, fr - fg, fg)
            }
        } else if fb > fg {
            (self.at(r0, g0, b1), self.at(r0, g1, b1), 1.0 - fb, fb - fg, fg - fr, fr)
        } else if fb > fr {
            (self.at(r0, g1, b0), self.at(r0, g1, b1), 1.0 - fg, fg - fb, fb - fr, fr)
        } else {
            (self.at(r0, g1, b0), self.at(r1, g1, b0), 1.0 - fg, fg - fr, fr - fb, fb)
        };

        [
            w0 * c000[0] + w1 * c1[0] + w2 * c2[0] + w3 * c111[0],
            w0 * c000[1] + w1 * c1[1] + w2 * c2[1] + w3 * c111[1],
            w0 * c000[2] + w1 * c1[2] + w2 * c2[2] + w3 * c111[2],
        ]
    }
}

/// Đọc 3 số thực trên một dòng của file `.cube`.
fn parse_triple(s: &str, line_no: usize) -> Result<[f32; 3]> {
    let mut it = s.split_whitespace();
    let parse_one = |tok: Option<&str>| -> Result<f32> {
        tok.ok_or_else(|| ColorError::InvalidCubeLut(format!("dòng {line_no}: thiếu giá trị RGB")))?
            .parse::<f32>()
            .map_err(|_| ColorError::InvalidCubeLut(format!("dòng {line_no}: số thực không hợp lệ")))
    };
    Ok([parse_one(it.next())?, parse_one(it.next())?, parse_one(it.next())?])
}

/// Áp trực tiếp các bước 7–10 lên một điểm ảnh ở không gian display Rec.709 gamma 2.4.
pub fn eval_display_steps_7_to_10(
    display_rgb: [f32; 3],
    curve: &ToneCurveLut,
    recipe: &EditRecipe,
    creative_lut: Option<&Lut3D>,
) -> [f32; 3] {
    // Bước 7: Tone Curve trên Rec.709 gamma 2.4.
    let mut c = [
        curve.eval(display_rgb[0]),
        curve.eval(display_rgb[1]),
        curve.eval(display_rgb[2]),
    ];

    // Bước 8 & 9: đổi sang Rec.709 tuyến tính (gamma 2.4) → OkLCh → đổi lại gamma 1/2.4.
    if !recipe.hsl.is_identity() || recipe.basic.vibrance != 0.0 || recipe.basic.saturation != 0.0 {
        let lin = [
            c[0].clamp(0.0, 1.0).powf(2.4),
            c[1].clamp(0.0, 1.0).powf(2.4),
            c[2].clamp(0.0, 1.0).powf(2.4),
        ];
        let out_lin = apply_hsl_and_vibrance(lin, &recipe.hsl, recipe.basic.vibrance, recipe.basic.saturation);
        c = [
            out_lin[0].clamp(0.0, 1.0).powf(1.0 / 2.4),
            out_lin[1].clamp(0.0, 1.0).powf(1.0 / 2.4),
            out_lin[2].clamp(0.0, 1.0).powf(1.0 / 2.4),
        ];
    }

    // Bước 10: Creative 3D LUT (nội suy tứ diện), trộn theo `lut_ref.strength`.
    if let (Some(lut), Some(lref)) = (creative_lut, &recipe.lut_ref) {
        let strength = lref.strength.clamp(0.0, 1.0);
        if strength > 0.0 {
            let mapped = lut.sample_tetrahedral(c);
            c = [
                c[0] * (1.0 - strength) + mapped[0] * strength,
                c[1] * (1.0 - strength) + mapped[1] * strength,
                c[2] * (1.0 - strength) + mapped[2] * strength,
            ];
        }
    }

    [c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0)]
}

/// Nướng các bước 7–10 thành LUT 3D 65³ bằng `rayon` (ADR-03).
pub fn bake_display_lut(recipe: &EditRecipe, creative_lut: Option<&Lut3D>) -> Lut3D {
    let curve = ToneCurveLut::from_curve(&recipe.tone_curve);
    let size = BAKED_LUT_SIZE;
    let denom = (size - 1) as f32;
    let total = size * size * size;

    let data: Vec<[f32; 3]> = (0..total)
        .into_par_iter()
        .map(|idx| {
            let r = idx % size;
            let g = (idx / size) % size;
            let b = idx / (size * size);
            let rgb = [r as f32 / denom, g as f32 / denom, b as f32 / denom];
            eval_display_steps_7_to_10(rgb, &curve, recipe, creative_lut)
        })
        .collect();

    Lut3D {
        size,
        domain_min: [0.0; 3],
        domain_max: [1.0; 3],
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_cube_and_interpolates() {
        let cube = "\
# Sample 2x2x2 identity LUT
TITLE \"Identity\"
LUT_3D_SIZE 2
0.0 0.0 0.0
1.0 0.0 0.0
0.0 1.0 0.0
1.0 1.0 0.0
0.0 0.0 1.0
1.0 0.0 1.0
0.0 1.0 1.0
1.0 1.0 1.0
";
        let lut = Lut3D::from_cube_str(cube).expect("parse ok");
        assert_eq!(lut.size, 2);
        let mid = lut.sample_tetrahedral([0.25, 0.5, 0.75]);
        assert!((mid[0] - 0.25).abs() < 1e-5);
        assert!((mid[1] - 0.50).abs() < 1e-5);
        assert!((mid[2] - 0.75).abs() < 1e-5);
    }

    #[test]
    fn rejects_invalid_cube() {
        assert!(Lut3D::from_cube_str("LUT_3D_SIZE 2\n0 0 0\n").is_err());
    }
}
