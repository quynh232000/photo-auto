//! Đổi đường cong dạng điểm của Lightroom sang đường cong của app, cho bộ đọc `.xmp`.
//!
//! Cùng những điểm đó, hai bên vẽ ra hai đường khác nhau:
//! - **Trục:** Lightroom vẽ theo mã sRGB, app theo gamma 2.4. Đổi trục thì một điểm xám đi qua đường cong ra cùng độ
//!   sáng ở hai bên; không đổi thì ảnh kiểu phim mờ bị mất gần nửa phần nâng đen.
//! - **Cách nối điểm:** Adobe nối bằng spline bậc 3 tự nhiên (theo `dng_spline_solver` trong DNG SDK họ công bố), app
//!   bằng spline đơn điệu Fritsch–Carlson. Hơn nữa, đường thẳng trên trục sRGB không còn thẳng trên trục gamma 2.4.
//!
//! Vì vậy, sau khi đổi trục các điểm có sẵn, [`to_app_curve`] thêm điểm vào chỗ lệch nhất cho tới khi hai đường cách
//! nhau không quá một mức sáng. Đường cong phim thường thêm khoảng 4 điểm; chỉ đổi trục thì lệch tới 5–11 mức.

use crate::curve::{CURVE_SAMPLES, ToneCurveLut, sanitize_points};
use crate::delta_e::{linear_to_srgb, srgb_to_linear};
use crate::recipe::ToneCurve;

/// Chỗ lệch được phép giữa hai đường cong, tính theo mã sRGB: một mức trên 255.
const TOLERANCE: f32 = 1.0 / 255.0;
/// Khoảng cách nhỏ nhất theo `x` từ điểm thêm vào tới các điểm khác, để trên đồ thị vẫn bắt và kéo được từng điểm.
const MIN_GAP: f32 = 0.03;
/// Số điểm thêm nhiều nhất cho một đường cong.
const MAX_EXTRA: usize = 8;

/// Các điểm của đường cong app cho ra cùng màu với đường cong Lightroom đi qua `points`.
///
/// Mỗi điểm `[x, y]` của `points` là mã sRGB trong `[0, 1]`; điểm trả về nằm trên trục của app (gamma 2.4, `[0, 1]`),
/// tăng dần theo `x`. Không có điểm nào thì trả rỗng.
pub(crate) fn to_app_curve(points: &[[f32; 2]]) -> Vec<[f32; 2]> {
    if points.is_empty() {
        return Vec::new();
    }
    let spline = NaturalSpline::new(sanitize_points(points));
    let wanted: Vec<[f32; 2]> = (0..CURVE_SAMPLES)
        .map(|i| i as f32 / (CURVE_SAMPLES - 1) as f32)
        .map(|x| [x, spline.eval(to_code(x))])
        .collect();
    let mut curve = ToneCurve {
        points_rgb: spline.points.iter().map(|p| p.map(to_app)).collect(),
        ..ToneCurve::default()
    };
    for _ in 0..MAX_EXTRA {
        let drawn = ToneCurveLut::from_curve(&curve);
        let points = &mut curve.points_rgb;
        let worst = drawn
            .samples()
            .iter()
            .zip(&wanted)
            .filter(|(_, [x, _])| points.iter().all(|p| (p[0] - x).abs() >= MIN_GAP))
            .map(|(drawn, [x, code])| ((to_code(*drawn) - code).abs(), *x, *code))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, x, code)) = worst.filter(|(error, ..)| *error > TOLERANCE) else {
            break;
        };
        points.insert(points.partition_point(|p| p[0] < x), [round(x), to_app(code)]);
    }
    curve.points_rgb
}

/// Mã sRGB sang trục của app.
fn to_app(code: f32) -> f32 {
    round(srgb_to_linear(code).powf(1.0 / 2.4))
}

/// Trục của app sang mã sRGB.
fn to_code(x: f32) -> f32 {
    linear_to_srgb(x.powf(2.4))
}

/// Làm tròn 4 chữ số cho gọn trong file preset.
fn round(v: f32) -> f32 {
    (v * 10_000.0).round() / 10_000.0
}

/// Spline bậc 3 tự nhiên: trơn tới đạo hàm bậc hai, và đạo hàm bậc hai bằng 0 ở hai đầu.
struct NaturalSpline {
    points: Vec<[f32; 2]>,
    /// Đạo hàm bậc hai tại từng điểm.
    bends: Vec<f32>,
}

impl NaturalSpline {
    /// Spline qua `points`: ít nhất hai điểm, tăng dần theo `x`, không trùng `x` (xem [`sanitize_points`]).
    fn new(points: Vec<[f32; 2]>) -> Self {
        // Giải hệ ba đường chéo bằng cách khử xuôi rồi thế ngược (thuật toán Thomas).
        let last = points.len() - 1;
        let mut bends = vec![0.0f32; last + 1];
        let mut upper = vec![0.0f32; last + 1];
        for i in 1..last {
            let [[x0, y0], [x1, y1], [x2, y2]] = [points[i - 1], points[i], points[i + 1]];
            let (before, after) = (x1 - x0, x2 - x1);
            let pivot = 2.0 * (before + after) - before * upper[i - 1];
            upper[i] = after / pivot;
            bends[i] = (6.0 * ((y2 - y1) / after - (y1 - y0) / before) - before * bends[i - 1]) / pivot;
        }
        for i in (1..last).rev() {
            bends[i] -= upper[i] * bends[i + 1];
        }
        Self { points, bends }
    }

    /// Giá trị tại `x`, kẹp `[0, 1]`. Ngoài điểm đầu và điểm cuối thì giữ nguyên giá trị của điểm đó.
    fn eval(&self, x: f32) -> f32 {
        let last = self.points.len() - 1;
        let x = x.clamp(self.points[0][0], self.points[last][0]);
        let i = self.points.partition_point(|p| p[0] <= x).clamp(1, last);
        let ([x0, y0], [x1, y1]) = (self.points[i - 1], self.points[i]);
        let width = x1 - x0;
        let (a, b) = ((x1 - x) / width, (x - x0) / width);
        let bend = (a.powi(3) - a) * self.bends[i - 1] + (b.powi(3) - b) * self.bends[i];
        (a * y0 + b * y1 + bend * width * width / 6.0).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spline tự nhiên qua ba đỉnh (0, 0), (0.5, 1), (1, 0) đi qua 11/16 tại 0.25; hai điểm thì là đường thẳng; ngoài
    /// hai đầu thì giữ nguyên.
    #[test]
    fn natural_spline_matches_known_values() {
        let arch = NaturalSpline::new(vec![[0.0, 0.0], [0.5, 1.0], [1.0, 0.0]]);
        for (x, y) in [(0.0, 0.0), (0.25, 0.6875), (0.5, 1.0), (0.75, 0.6875), (1.0, 0.0)] {
            assert!((arch.eval(x) - y).abs() < 1e-5, "{x}: {}", arch.eval(x));
        }
        let line = NaturalSpline::new(vec![[0.2, 0.1], [0.6, 0.9]]);
        for (x, y) in [(0.0, 0.1), (0.3, 0.3), (0.5, 0.7), (1.0, 0.9)] {
            assert!((line.eval(x) - y).abs() < 1e-5, "{x}: {}", line.eval(x));
        }
    }

    /// Với những đường cong hay gặp trong preset, cả 256 mức xám ra đúng như Lightroom trong khoảng một mức rưỡi, trung
    /// bình dưới một phần ba mức, và các điểm vẫn đủ thưa để kéo được.
    #[test]
    fn every_level_matches_lightroom() {
        let curves: [(&str, &[[f32; 2]]); 7] = [
            ("lam, hai điểm", &[[0.0, 12.0], [255.0, 240.0]]),
            ("phim ấm", &[[0.0, 18.0], [64.0, 62.0], [190.0, 198.0], [255.0, 248.0]]),
            ("phim mờ", &[[0.0, 40.0], [40.0, 48.0], [128.0, 130.0], [255.0, 235.0]]),
            ("đen bệt", &[[0.0, 25.0], [22.0, 25.0], [70.0, 68.0], [255.0, 255.0]]),
            (
                "chữ S mạnh",
                &[[0.0, 0.0], [64.0, 40.0], [128.0, 128.0], [192.0, 215.0], [255.0, 255.0]],
            ),
            (
                "Medium Contrast",
                &[
                    [0.0, 0.0],
                    [32.0, 22.0],
                    [64.0, 56.0],
                    [128.0, 128.0],
                    [192.0, 196.0],
                    [255.0, 255.0],
                ],
            ),
            ("đỏ", &[[0.0, 0.0], [60.0, 48.0], [185.0, 198.0], [255.0, 255.0]]),
        ];
        for (name, raw) in curves {
            let raw: Vec<[f32; 2]> = raw.iter().map(|p| p.map(|v| v / 255.0)).collect();
            let lightroom = NaturalSpline::new(raw.clone());
            let points = to_app_curve(&raw);
            let app = ToneCurveLut::from_curve(&ToneCurve {
                points_rgb: points.clone(),
                ..ToneCurve::default()
            });
            let errors: Vec<f32> = (0..=255)
                .map(|level| level as f32 / 255.0)
                .map(|code| (to_code(app.eval(to_app(code))) - lightroom.eval(code)).abs() * 255.0)
                .collect();
            let worst = errors.iter().copied().fold(0.0, f32::max);
            let mean = errors.iter().sum::<f32>() / errors.len() as f32;
            assert!(
                worst < 1.5 && mean < 0.33,
                "{name}: lệch nhất {worst}, trung bình {mean}"
            );
            assert!(points.len() <= raw.len() + 5, "{name}: {points:?}");
            assert!(
                points.windows(2).all(|p| p[1][0] - p[0][0] >= 0.029),
                "{name}: {points:?}"
            );
        }
    }
}
