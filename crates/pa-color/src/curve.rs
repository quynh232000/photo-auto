//! Đường cong tông màu (bước 7): dạng tham số (4 vùng), rồi spline điểm đơn điệu
//! Fritsch–Carlson chung cho ba kênh, rồi spline riêng của từng kênh. Lấy mẫu thành bảng 1024 điểm
//! để cả Rust và GLSL nội suy tuyến tính giống hệt nhau.

use crate::recipe::{ParametricCurve, ToneCurve};

/// Số điểm mẫu của bảng đường cong 1D.
pub const CURVE_SAMPLES: usize = 1024;

/// Bảng tra cứu đường cong tông màu 1024 điểm trên `[0, 1]`.
#[derive(Debug, Clone)]
pub struct ToneCurveLut {
    samples: [f32; CURVE_SAMPLES],
}

impl ToneCurveLut {
    /// Xây bảng 1024 điểm của phần chung cho ba kênh trong [`ToneCurve`] (áp tham số trước, rồi spline điểm).
    pub fn from_curve(curve: &ToneCurve) -> Self {
        let denom = (CURVE_SAMPLES - 1) as f32;
        Self {
            samples: std::array::from_fn(|i| apply_parametric(i as f32 / denom, curve.parametric)),
        }
        .then(&curve.points_rgb)
    }

    /// Bảng của kênh đỏ, lục, lam: phần chung, rồi đường cong riêng của kênh.
    pub fn channels(curve: &ToneCurve) -> [Self; 3] {
        let shared = Self::from_curve(curve);
        [&curve.points_red, &curve.points_green, &curve.points_blue].map(|own| {
            if own.is_empty() {
                shared.clone()
            } else {
                shared.then(own)
            }
        })
    }

    /// Bảng này, rồi spline đi qua `points`.
    fn then(&self, points: &[[f32; 2]]) -> Self {
        let pts = sanitize_points(points);
        let slopes = fritsch_carlson_slopes(&pts);
        Self {
            samples: self.samples.map(|x| eval_spline(&pts, &slopes, x).clamp(0.0, 1.0)),
        }
    }

    /// Mảng 1024 mẫu (dùng để gửi trực tiếp sang texture 1D của GLSL nếu cần).
    pub fn samples(&self) -> &[f32; CURVE_SAMPLES] {
        &self.samples
    }

    /// Nội suy tuyến tính một giá trị `x` ∈ `[0, 1]`.
    #[inline]
    pub fn eval(&self, x: f32) -> f32 {
        let t = x.clamp(0.0, 1.0) * (CURVE_SAMPLES - 1) as f32;
        let i = (t.floor() as usize).min(CURVE_SAMPLES - 2);
        let frac = t - i as f32;
        self.samples[i] * (1.0 - frac) + self.samples[i + 1] * frac
    }
}

/// Áp 4 thanh trượt tham số (Shadows, Darks, Lights, Highlights) bằng hàm cơ sở mượt
/// triệt tiêu tại 0 và 1 để không cắt điểm đen/trắng.
fn apply_parametric(x: f32, p: ParametricCurve) -> f32 {
    if p.s == 0.0 && p.d == 0.0 && p.l == 0.0 && p.h == 0.0 {
        return x;
    }
    let bump = |center: f32, width: f32| -> f32 {
        let d = (x - center) / width;
        (-d * d).exp() * x * (1.0 - x) * 4.0
    };
    let delta = (p.s / 100.0) * 0.18 * bump(0.18, 0.22)
        + (p.d / 100.0) * 0.18 * bump(0.38, 0.24)
        + (p.l / 100.0) * 0.18 * bump(0.62, 0.24)
        + (p.h / 100.0) * 0.18 * bump(0.82, 0.22);
    (x + delta).clamp(0.0, 1.0)
}

/// Chuẩn hoá danh sách điểm: kẹp `[0, 1]`, sắp tăng dần theo `x`, loại điểm trùng `x`.
pub(crate) fn sanitize_points(raw: &[[f32; 2]]) -> Vec<[f32; 2]> {
    if raw.len() < 2 {
        return vec![[0.0, 0.0], [1.0, 1.0]];
    }
    let mut pts: Vec<[f32; 2]> = raw
        .iter()
        .map(|p| [p[0].clamp(0.0, 1.0), p[1].clamp(0.0, 1.0)])
        .collect();
    pts.sort_by(|a, b| a[0].total_cmp(&b[0]));

    let mut clean: Vec<[f32; 2]> = Vec::with_capacity(pts.len());
    for p in pts {
        if let Some(last) = clean.last_mut()
            && (p[0] - last[0]).abs() < 1e-5
        {
            *last = p;
            continue;
        }
        clean.push(p);
    }
    if clean.len() < 2 {
        return vec![[0.0, 0.0], [1.0, 1.0]];
    }
    clean
}

/// Tính hệ số góc tiếp tuyến đơn điệu theo thuật toán Fritsch–Carlson (1980).
fn fritsch_carlson_slopes(pts: &[[f32; 2]]) -> Vec<f32> {
    let n = pts.len();
    let mut dx = vec![0.0f32; n - 1];
    let mut sec = vec![0.0f32; n - 1];
    for i in 0..(n - 1) {
        dx[i] = (pts[i + 1][0] - pts[i][0]).max(1e-6);
        sec[i] = (pts[i + 1][1] - pts[i][1]) / dx[i];
    }

    let mut m = vec![0.0f32; n];
    m[0] = sec[0];
    m[n - 1] = sec[n - 2];
    for i in 1..(n - 1) {
        if sec[i - 1] * sec[i] <= 0.0 {
            m[i] = 0.0;
        } else {
            let w1 = 2.0 * dx[i] + dx[i - 1];
            let w2 = dx[i] + 2.0 * dx[i - 1];
            m[i] = (w1 + w2) / (w1 / sec[i - 1] + w2 / sec[i]);
        }
    }

    // Giới hạn biên độ tiếp tuyến để bảo đảm không bị vọt (overshoot).
    for i in 0..(n - 1) {
        if sec[i].abs() < 1e-7 {
            m[i] = 0.0;
            m[i + 1] = 0.0;
        } else {
            let a = m[i] / sec[i];
            let b = m[i + 1] / sec[i];
            let r = a * a + b * b;
            if r > 9.0 {
                let tau = 3.0 / r.sqrt();
                m[i] = tau * a * sec[i];
                m[i + 1] = tau * b * sec[i];
            }
        }
    }
    m
}

/// Đánh giá spline Hermite bậc 3 tại `x`.
fn eval_spline(pts: &[[f32; 2]], slopes: &[f32], x: f32) -> f32 {
    if x <= pts[0][0] {
        return pts[0][1];
    }
    let last = pts.len() - 1;
    if x >= pts[last][0] {
        return pts[last][1];
    }
    let mut lo = 0usize;
    let mut hi = last;
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if pts[mid][0] <= x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let h = (pts[hi][0] - pts[lo][0]).max(1e-6);
    let t = (x - pts[lo][0]) / h;
    let t2 = t * t;
    let t3 = t2 * t;
    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;
    h00 * pts[lo][1] + h10 * h * slopes[lo] + h01 * pts[hi][1] + h11 * h * slopes[hi]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_curve_is_identity() {
        let lut = ToneCurveLut::from_curve(&ToneCurve::default());
        for i in 0..=10 {
            let x = i as f32 / 10.0;
            assert!((lut.eval(x) - x).abs() < 1e-4);
        }
    }

    #[test]
    fn s_curve_is_monotone() {
        let curve = ToneCurve {
            points_rgb: vec![[0.0, 0.0], [0.25, 0.18], [0.75, 0.84], [1.0, 1.0]],
            ..ToneCurve::default()
        };
        let lut = ToneCurveLut::from_curve(&curve);
        let mut prev = 0.0f32;
        for &v in lut.samples() {
            assert!(v + 1e-5 >= prev, "đường cong bị đảo tông: {v} < {prev}");
            prev = v;
        }
    }

    /// Đường cong riêng của một kênh áp lên kết quả của đường cong chung, và chỉ đổi kênh đó.
    #[test]
    fn channel_curves_come_after_the_shared_one() {
        let curve = ToneCurve {
            points_rgb: vec![[0.0, 0.2], [1.0, 1.0]],
            points_blue: vec![[0.0, 0.0], [0.2, 0.5], [1.0, 1.0]],
            ..ToneCurve::default()
        };
        let shared = ToneCurveLut::from_curve(&curve);
        let [red, green, blue] = ToneCurveLut::channels(&curve);
        assert_eq!(red.samples(), shared.samples());
        assert_eq!(green.samples(), shared.samples());
        assert!((blue.eval(0.0) - 0.5).abs() < 1e-5, "{}", blue.eval(0.0));
        assert!((blue.eval(1.0) - 1.0).abs() < 1e-5);
    }
}
