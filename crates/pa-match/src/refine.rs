//! Chỉnh tinh phép biến đổi affine bằng ECC (Evangelidis & Psarakis, 2008): tăng dần tương quan giữa hai ảnh, không
//! phụ thuộc độ sáng và tương phản.

use crate::affine::Affine;
use crate::plane::Plane;

/// Số vòng lặp tối đa.
const MAX_ROUNDS: usize = 40;
/// Dừng khi tương quan đổi ít hơn mức này.
const MIN_GAIN: f64 = 1e-4;
/// Lấy 1 điểm trên mỗi STRIDE×STRIDE điểm: ảnh đã làm mờ nên bớt điểm không làm lệch kết quả, mà nhanh hơn 4 lần.
const STRIDE: usize = 2;
/// Số điểm chung tối thiểu (phần của mẫu) để còn tin phép biến đổi.
const MIN_OVERLAP: f64 = 0.3;

/// Giải hệ 6×6 đối xứng cho hai vế phải bằng khử Gauss chọn trụ; `None` khi suy biến.
fn solve(mut m: [[f64; 6]; 6], mut rhs: [[f64; 6]; 2]) -> Option<[[f64; 6]; 2]> {
    for c in 0..6 {
        let pivot = (c..6).max_by(|&a, &b| m[a][c].abs().total_cmp(&m[b][c].abs()))?;
        if m[pivot][c].abs() < 1e-9 {
            return None;
        }
        m.swap(c, pivot);
        rhs.iter_mut().for_each(|r| r.swap(c, pivot));
        for row in c + 1..6 {
            let k = m[row][c] / m[c][c];
            let top = m[c];
            m[row].iter_mut().zip(top).for_each(|(v, t)| *v -= k * t);
            rhs.iter_mut().for_each(|r| r[row] -= k * r[c]);
        }
    }
    for c in (0..6).rev() {
        for r in &mut rhs {
            let known: f64 = (c + 1..6).map(|j| m[c][j] * r[j]).sum();
            r[c] = (r[c] - known) / m[c][c];
        }
    }
    Some(rhs)
}

/// Tổng cần cho một vòng ECC, trên các điểm chung của hai ảnh.
#[derive(Default)]
struct Sums {
    n: f64,
    /// Tổng của mẫu, của ảnh, và của 6 đạo hàm.
    t: f64,
    i: f64,
    j: [f64; 6],
    tt: f64,
    ii: f64,
    ti: f64,
    tj: [f64; 6],
    ij: [f64; 6],
    jj: [[f64; 6]; 6],
}

/// Đạo hàm theo x và y (sai phân giữa); mép là 0.
fn gradients(p: &Plane) -> (Plane, Plane) {
    let (mut gx, mut gy) = (vec![0f32; p.data.len()], vec![0f32; p.data.len()]);
    for y in 1..p.h.saturating_sub(1) {
        for x in 1..p.w.saturating_sub(1) {
            let i = y * p.w + x;
            gx[i] = (p.data[i + 1] - p.data[i - 1]) * 0.5;
            gy[i] = (p.data[i + p.w] - p.data[i - p.w]) * 0.5;
        }
    }
    let plane = |data| Plane { w: p.w, h: p.h, data };
    (plane(gx), plane(gy))
}

/// Tìm phép biến đổi (toạ độ `template` → toạ độ `image`) cho tương quan cao nhất, bắt đầu từ `start`.
///
/// Trả `None` khi không hội tụ (ảnh không khớp, vùng chung quá nhỏ); khi đó nên dùng lại `start`.
pub(crate) fn ecc(template: &Plane, image: &Plane, start: &Affine) -> Option<Affine> {
    let (template, image) = (template.blur(1.1), image.blur(1.1));
    let (gx, gy) = gradients(&image);
    let mut map = *start;
    let mut last = f64::MIN;
    let min_points = MIN_OVERLAP * template.data.len() as f64 / (STRIDE * STRIDE) as f64;
    for _ in 0..MAX_ROUNDS {
        let mut s = Sums::default();
        for y in (0..template.h).step_by(STRIDE) {
            for x in (0..template.w).step_by(STRIDE) {
                let (sx, sy) = map.apply(x as f64, y as f64);
                let (sx, sy) = (sx as f32, sy as f32);
                let Some(i) = image.sample(sx, sy) else { continue };
                let (Some(dx), Some(dy)) = (gx.sample(sx, sy), gy.sample(sx, sy)) else {
                    continue;
                };
                let (t, i) = (f64::from(template.data[y * template.w + x]), f64::from(i));
                let (dx, dy) = (f64::from(dx), f64::from(dy));
                let (fx, fy) = (x as f64, y as f64);
                let j = [dx * fx, dx * fy, dx, dy * fx, dy * fy, dy];
                s.n += 1.0;
                s.t += t;
                s.i += i;
                s.tt += t * t;
                s.ii += i * i;
                s.ti += t * i;
                for a in 0..6 {
                    s.j[a] += j[a];
                    s.tj[a] += t * j[a];
                    s.ij[a] += i * j[a];
                    for b in a..6 {
                        s.jj[a][b] += j[a] * j[b];
                    }
                }
            }
        }
        if s.n < min_points {
            return None;
        }
        // Trừ trung bình của mẫu và của ảnh.
        let (mt, mi) = (s.t / s.n, s.i / s.n);
        let (tt, ii, ti) = (s.tt - s.t * mt, s.ii - s.i * mi, s.ti - s.t * mi);
        let tj: [f64; 6] = std::array::from_fn(|a| s.tj[a] - mt * s.j[a]);
        let ij: [f64; 6] = std::array::from_fn(|a| s.ij[a] - mi * s.j[a]);
        let rho = ti / (tt * ii).sqrt();
        if !rho.is_finite() {
            return None;
        }
        if (rho - last).abs() < MIN_GAIN {
            break;
        }
        last = rho;
        let jj: [[f64; 6]; 6] = std::array::from_fn(|a| std::array::from_fn(|b| s.jj[a.min(b)][a.max(b)]));
        let [ht, hi] = solve(jj, [tj, ij])?;
        let prod = |a: &[f64; 6], b: &[f64; 6]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
        let bottom = ti - prod(&tj, &hi);
        if bottom <= 0.0 {
            return None;
        }
        let lambda = (ii - prod(&ij, &hi)) / bottom;
        for a in 0..6 {
            map.0[a] += lambda * ht[a] - hi[a];
        }
    }
    (last > 0.0).then_some(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovers_a_small_misalignment() {
        let wave = |x: f64, y: f64| ((x * 0.21).sin() + (y * 0.17 + x * 0.05).cos() + (x * y * 0.002).sin()) as f32;
        let image = Plane {
            w: 200,
            h: 150,
            data: (0..200 * 150)
                .map(|i| wave((i % 200) as f64, (i / 200) as f64))
                .collect(),
        };
        let truth = Affine([1.02, 0.03, 22.0, -0.02, 0.99, 17.0]);
        // Mẫu đổi sáng và tương phản.
        let mut template = image.warp(&truth, 120, 100);
        template.data.iter_mut().for_each(|v| *v = *v * 0.5 + 3.0);
        let found = ecc(&template, &image, &Affine::scale_shift(1.0, 23.5, 15.5)).expect("hội tụ");
        for (x, y) in [(0.0, 0.0), (119.0, 0.0), (60.0, 99.0)] {
            let ((a, b), (c, d)) = (truth.apply(x, y), found.apply(x, y));
            assert!((a - c).hypot(b - d) < 0.25, "lệch {} px", (a - c).hypot(b - d));
        }
    }
}
