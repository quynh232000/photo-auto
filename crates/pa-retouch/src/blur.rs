//! Lọc trung bình cửa sổ vuông trên một mặt phẳng `f32`, bán kính lẻ được, song song.
//!
//! Ngoài mép coi là 0. Mọi nơi dùng đều chia hai kết quả lọc cho nhau (giá trị × trọng số trên trọng số), nên mép
//! không bị tối đi.

use rayon::prelude::*;

/// Số hàng mỗi tác vụ của lượt dọc. Tổng cột được tính lại ở đầu mỗi dải nên sai số không dồn dài.
const BAND: usize = 128;

/// Cửa sổ một trục: `2·whole + 1` điểm trọn, thêm mỗi bên một điểm trọng số `part`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Window {
    whole: usize,
    part: f32,
}

impl Window {
    /// Cửa sổ bán kính `r` (điểm).
    pub(crate) fn radius(r: f32) -> Self {
        let r = r.max(0.0);
        Self {
            whole: r as usize,
            part: r.fract(),
        }
    }

    /// Cửa sổ mà ba lượt liên tiếp gần bằng Gauss độ lệch chuẩn `sigma` (điểm): phương sai mỗi lượt bằng đúng
    /// một phần ba.
    pub(crate) fn third_of_gauss(sigma: f32) -> Self {
        let var = sigma * sigma / 3.0;
        let n = (((12.0 * var + 1.0).sqrt() - 1.0) / 2.0).floor();
        let inner = n * (n + 1.0) * (2.0 * n + 1.0) / 3.0;
        let part = (var * (2.0 * n + 1.0) - inner) / (2.0 * ((n + 1.0) * (n + 1.0) - var));
        Self {
            whole: n as usize,
            part: part.clamp(0.0, 1.0),
        }
    }

    /// Nghịch đảo tổng trọng số của cửa sổ.
    fn norm(self) -> f32 {
        1.0 / (2.0 * self.whole as f32 + 1.0 + 2.0 * self.part)
    }
}

/// Mặt phẳng `width` cột kèm bộ đệm để lọc nhiều lần không phải cấp phát lại.
pub(crate) struct Blur {
    width: usize,
    spare: Vec<f32>,
}

impl Blur {
    /// Bộ lọc cho các mặt phẳng `width × height`.
    pub(crate) fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            spare: vec![0.0; width * height],
        }
    }

    /// Lọc `plane` tại chỗ `passes` lượt.
    pub(crate) fn run(&mut self, plane: &mut [f32], window: Window, passes: usize) {
        for _ in 0..passes {
            let spare = &mut self.spare;
            spare
                .par_chunks_exact_mut(self.width)
                .zip(plane.par_chunks_exact(self.width))
                .for_each(|(out, row)| along_row(row, out, window));
            down_columns(spare, plane, self.width, window);
        }
    }
}

/// Lọc một hàng.
fn along_row(row: &[f32], out: &mut [f32], Window { whole, part }: Window) {
    let norm = f64::from(Window { whole, part }.norm());
    let part = f64::from(part);
    let at = |i: usize| row.get(i).copied().map_or(0.0, f64::from);
    let before = |i: usize, back: usize| if i >= back { f64::from(row[i - back]) } else { 0.0 };
    let mut sum: f64 = (0..=whole).map(at).sum();
    for (i, o) in out.iter_mut().enumerate() {
        let (left, right) = (before(i, whole + 1), at(i + whole + 1));
        *o = ((sum + part * (left + right)) * norm) as f32;
        sum += right - before(i, whole);
    }
}

/// Lọc mọi cột, đi theo hàng để đọc bộ nhớ liên tục.
fn down_columns(src: &[f32], out: &mut [f32], width: usize, window: Window) {
    let Window { whole, part } = window;
    let norm = window.norm();
    let height = src.len() / width;
    let zeros = vec![0.0f32; width];
    let row = |y: isize| {
        if y >= 0 && (y as usize) < height {
            &src[y as usize * width..][..width]
        } else {
            &zeros[..]
        }
    };
    out.par_chunks_mut(width * BAND).enumerate().for_each(|(band, chunk)| {
        let first = (band * BAND) as isize;
        let reach = whole as isize;
        let mut sums = vec![0.0f32; width];
        for y in first - reach..=first + reach {
            for (s, v) in sums.iter_mut().zip(row(y)) {
                *s += v;
            }
        }
        for (i, line) in chunk.chunks_exact_mut(width).enumerate() {
            let y = first + i as isize;
            let (above, below, leaving) = (row(y - reach - 1), row(y + reach + 1), row(y - reach));
            for x in 0..width {
                line[x] = (sums[x] + part * (above[x] + below[x])) * norm;
                sums[x] += below[x] - leaving[x];
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Điểm sáng đơn lẻ sau khi lọc: tổng không đổi, đúng độ rộng, đối xứng qua cả ranh giới dải.
    #[test]
    fn three_passes_match_the_gauss_variance() {
        let (w, h) = (101, 2 * BAND + 45);
        for sigma in [0.4f32, 1.0, 3.3, 8.0] {
            let mut p = vec![0.0; w * h];
            p[BAND * w + 50] = 1.0;
            Blur::new(w, h).run(&mut p, Window::third_of_gauss(sigma), 3);
            let total: f32 = p.iter().sum();
            assert!((total - 1.0).abs() < 1e-3, "{sigma}: {total}");
            let spread = |f: &dyn Fn(usize, usize) -> f32| -> f32 {
                (0..h)
                    .flat_map(|y| (0..w).map(move |x| (x, y)))
                    .map(|(x, y)| p[y * w + x] * f(x, y))
                    .sum()
            };
            let vx = spread(&|x, _| (x as f32 - 50.0).powi(2));
            let vy = spread(&|_, y| (y as f32 - BAND as f32).powi(2));
            for v in [vx, vy] {
                assert!((v.sqrt() / sigma - 1.0).abs() < 0.02, "{sigma}: {}", v.sqrt());
            }
        }
    }

    /// Kết quả trùng với cách tính trực tiếp, kể cả ở mép và với bán kính lớn hơn ảnh.
    #[test]
    fn matches_the_direct_sum() {
        let (w, h) = (13usize, 9usize);
        let src: Vec<f32> = (0..w * h).map(|i| ((i * 7919) % 101) as f32 / 101.0).collect();
        for r in [0.0f32, 0.4, 2.0, 3.7, 20.0] {
            let mut p = src.clone();
            Blur::new(w, h).run(&mut p, Window::radius(r), 1);
            let weight = |d: usize| (r + 1.0 - d as f32).clamp(0.0, 1.0);
            let norm = (2.0 * r + 1.0).powi(2);
            for y in 0..h {
                for x in 0..w {
                    let mut sum = 0.0;
                    for sy in 0..h {
                        for sx in 0..w {
                            sum += src[sy * w + sx] * weight(sy.abs_diff(y)) * weight(sx.abs_diff(x));
                        }
                    }
                    assert!((p[y * w + x] - sum / norm).abs() < 1e-4, "r={r} ({x},{y})");
                }
            }
        }
    }
}
