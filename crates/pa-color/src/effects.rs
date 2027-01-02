//! Hiệu ứng cả ảnh (05-pipeline-spec §2.2): khử nhiễu ([`Denoise`]) và hạt phim ([`Grain`]). Hai hiệu ứng còn lại của
//! [`crate::Effects`] đi nhờ bước có sẵn: Độ trong dùng mask của bước 4 (module `zones`), viền tối cộng vào phần sáng của
//! chỉnh từng vùng (module `local`).
//!
//! Preview tính lại y hệt bằng `gl-pipeline/src/effects.ts` và `EFFECTS_GLSL`: đổi một bên là phải đổi bên kia.

use crate::recipe::EditRecipe;
use half::f16;
use rayon::prelude::*;

/// Ảnh có cạnh dài chừng này thì các điểm lấy mẫu cách nhau một điểm ảnh; ảnh lớn gấp đôi cách hai điểm. Nhờ vậy ảnh làm
/// việc nửa cỡ và ảnh xuất đủ cỡ lọc gần cùng một vùng của ảnh.
const STEP_EDGE: f32 = 3400.0;
/// Chênh lệch sáng (trong miền căn bậc hai) còn coi là nhiễu khi thanh trượt ở 100. Ở mức `s` (0..1) là `s·√s` lần
/// số này: nửa đầu của thanh chỉnh nhẹ tay cho ảnh ISO vừa, nửa sau dành cho ISO rất cao.
const LUMA_RANGE: f32 = 0.16;
/// Chênh lệch màu được coi là nhiễu rộng hơn chênh lệch sáng chừng này lần: đốm màu khó chịu hơn hạt sáng, và mất chi tiết
/// màu ít ai thấy.
const COLOR_RANGE: f32 = 2.5;
/// Ngưỡng tăng thêm chừng này phần cho mỗi bậc khoảng cách: ảnh đủ cỡ nhiễu hơn ảnh đã gộp điểm.
const STEP_RANGE: f32 = 0.4;
/// Bán kính ô vuông các điểm dùng cho cả sáng và màu.
const NEAR: i32 = 2;
/// Các điểm ở xa hơn, chỉ dùng để lọc màu (một góc phần tư, phần còn lại lấy đối xứng).
const FAR: [[i32; 2]; 4] = [[6, 0], [4, 4], [6, 3], [3, 6]];
/// Trọng số của các điểm ở xa.
const FAR_WEIGHT: f32 = 0.35;
/// Khoảng cách lớn nhất tới điểm lấy mẫu (bậc).
const REACH: usize = 6;
/// Số hàng mỗi tác vụ song song.
const BAND: usize = 64;

/// Số ô hạt phim dọc theo cạnh dài của ảnh.
const GRAIN_CELLS: f32 = 2000.0;
/// Biên độ hạt phim ở mức 100 (theo giá trị sRGB 0..1).
const GRAIN_AMOUNT: f32 = 0.11;

/// Một điểm lấy mẫu của phép khử nhiễu: lệch bao nhiêu bậc, và trọng số theo khoảng cách.
#[derive(Debug, Clone, Copy)]
struct Tap {
    at: [i32; 2],
    weight: f32,
    /// Dùng cho cả phần sáng, không chỉ phần màu.
    near: bool,
}

/// Các điểm lấy mẫu, không gồm điểm giữa.
fn taps() -> Vec<Tap> {
    let mut all = Vec::new();
    for y in -NEAR..=NEAR {
        for x in -NEAR..=NEAR {
            if (x, y) != (0, 0) {
                let weight = (-((x * x + y * y) as f32) / 6.0).exp();
                all.push(Tap {
                    at: [x, y],
                    weight,
                    near: true,
                });
            }
        }
    }
    for [x, y] in FAR {
        // Xoay 90° ba lần.
        for at in [[x, y], [-y, x], [-x, -y], [y, -x]] {
            all.push(Tap {
                at,
                weight: FAR_WEIGHT,
                near: false,
            });
        }
    }
    all
}

/// Khử nhiễu giữ biên, chạy **đầu tiên**, trước mọi phép chỉnh màu, trên Rec.2020 tuyến tính.
///
/// Trong miền căn bậc hai, nhiễu hạt ánh sáng gần như đều nhau ở mọi độ sáng, nên một ngưỡng dùng được cho cả ảnh. Mỗi điểm
/// là trung bình của các điểm quanh nó có giá trị gần giống; phần màu lọc rộng và mạnh hơn phần sáng.
#[derive(Debug, Clone)]
pub struct Denoise {
    taps: Vec<Tap>,
    /// Khoảng cách giữa các điểm lấy mẫu (px).
    step: usize,
    /// Nghịch đảo bình phương ngưỡng của phần sáng và phần màu.
    inverse: [f32; 2],
}

/// Điểm ảnh ở dạng dùng để lọc: độ sáng và hai hiệu màu, trong miền căn bậc hai có dấu.
type Planes = [Vec<f32>; 3];

impl Denoise {
    /// `None` khi recipe không khử nhiễu.
    ///
    /// `long_edge`: cạnh dài của ảnh sẽ lọc (px), đã đủ cỡ hay đang thu nhỏ.
    pub fn new(recipe: &EditRecipe, long_edge: usize) -> Option<Self> {
        let strength = (recipe.effects.denoise / 100.0).min(1.0);
        if strength.is_nan() || strength <= 0.0 {
            return None;
        }
        let step = (long_edge as f32 / STEP_EDGE).round().max(1.0);
        let luma = strength * strength.sqrt() * LUMA_RANGE * (1.0 + STEP_RANGE * (step - 1.0));
        let color = luma * COLOR_RANGE;
        Some(Self {
            taps: taps(),
            step: step as usize,
            inverse: [1.0 / (luma * luma), 1.0 / (color * color)],
        })
    }

    /// Lọc cả ảnh `width × height`. Song song theo dải; thêm 6 byte bộ nhớ mỗi điểm cho kết quả.
    ///
    /// `fetch(x, y)`: điểm ảnh Rec.2020 tuyến tính, chỉ được gọi với toạ độ trong ảnh.
    pub fn run(&self, width: usize, height: usize, fetch: impl Fn(usize, usize) -> [f32; 3] + Sync) -> Denoised {
        let mut texels = vec![[f16::ZERO; 3]; width * height];
        if width > 0 {
            texels.par_chunks_mut(width * BAND).enumerate().for_each(|(i, out)| {
                self.run_band(width, height, i * BAND, out, &fetch);
            });
        }
        Denoised { width, texels }
    }

    /// Lọc các hàng bắt đầu từ `top` vào `out`.
    fn run_band(
        &self,
        width: usize,
        height: usize,
        top: usize,
        out: &mut [[f16; 3]],
        fetch: &impl Fn(usize, usize) -> [f32; 3],
    ) {
        let pad = REACH * self.step;
        let rows = out.len() / width;
        let stride = width + 2 * pad;
        let mut planes: Planes = std::array::from_fn(|_| vec![0.0f32; stride * (rows + 2 * pad)]);
        // Kẹp mép: hàng và cột ngoài ảnh lặp lại điểm ở mép, như texture của GPU.
        let (mut row, mut loaded) = (vec![[0.0f32; 3]; width], None);
        for py in 0..rows + 2 * pad {
            let y = (top + py).saturating_sub(pad).min(height - 1);
            if loaded != Some(y) {
                for (x, px) in row.iter_mut().enumerate() {
                    *px = split(fetch(x, y));
                }
                loaded = Some(y);
            }
            for (c, plane) in planes.iter_mut().enumerate() {
                let line = &mut plane[py * stride..][..stride];
                line[..pad].fill(row[0][c]);
                for (v, px) in line[pad..].iter_mut().zip(&row) {
                    *v = px[c];
                }
                line[pad + width..].fill(row[width - 1][c]);
            }
        }
        let mut sums = Sums::new(width);
        for (r, out) in out.chunks_exact_mut(width).enumerate() {
            let center = (r + pad) * stride + pad;
            sums.start(&planes, center);
            for tap in &self.taps {
                let [dx, dy] = tap.at.map(|v| v as isize * self.step as isize);
                let other = center.wrapping_add_signed(dy * stride as isize + dx);
                sums.add(&planes, center, other, tap, self.inverse);
            }
            for (x, px) in out.iter_mut().enumerate() {
                let (near, all) = (1.0 / sums.near[x], 1.0 / sums.all[x]);
                *px = join([
                    sums.planes[0][x] * near,
                    sums.planes[1][x] * all,
                    sums.planes[2][x] * all,
                ])
                .map(f16::from_f32);
            }
        }
    }
}

/// Tổng có trọng số của một hàng. Cộng theo từng điểm lấy mẫu cho cả hàng để trình biên dịch vector hoá được.
struct Sums {
    /// Tổng trọng số của phần sáng.
    near: Vec<f32>,
    /// Tổng trọng số của phần màu.
    all: Vec<f32>,
    planes: Planes,
}

impl Sums {
    fn new(width: usize) -> Self {
        Self {
            near: vec![0.0; width],
            all: vec![0.0; width],
            planes: std::array::from_fn(|_| vec![0.0; width]),
        }
    }

    /// Bắt đầu một hàng bằng chính các điểm của nó, trọng số 1.
    fn start(&mut self, planes: &Planes, center: usize) {
        self.near.fill(1.0);
        self.all.fill(1.0);
        for (sum, plane) in self.planes.iter_mut().zip(planes) {
            let width = sum.len();
            sum.copy_from_slice(&plane[center..center + width]);
        }
    }

    /// Cộng thêm các điểm lệch theo `tap`, bắt đầu ở chỉ số `other`.
    fn add(&mut self, planes: &Planes, center: usize, other: usize, tap: &Tap, inverse: [f32; 2]) {
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: vừa kiểm tra CPU có AVX2.
            unsafe { self.add_avx2(planes, center, other, tap, inverse) };
            return;
        }
        self.add_body(planes, center, other, tap, inverse);
    }

    /// [`Self::add_body`] biên dịch với AVX2.
    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    fn add_avx2(&mut self, planes: &Planes, center: usize, other: usize, tap: &Tap, inverse: [f32; 2]) {
        self.add_body(planes, center, other, tap, inverse);
    }

    #[inline(always)]
    fn add_body(&mut self, planes: &Planes, center: usize, other: usize, tap: &Tap, [luma, color]: [f32; 2]) {
        let width = self.near.len();
        let here = planes.each_ref().map(|p| &p[center..][..width]);
        let there = planes.each_ref().map(|p| &p[other..][..width]);
        let [sum_l, sum_r, sum_b] = self.planes.each_mut().map(|p| &mut p[..width]);
        let (near, all) = (&mut self.near[..width], &mut self.all[..width]);
        let weight_near = if tap.near { tap.weight } else { 0.0 };
        for x in 0..width {
            let dl = there[0][x] - here[0][x];
            let dr = there[1][x] - here[1][x];
            let db = there[2][x] - here[2][x];
            let (dl, dc) = (dl * dl * luma, (dr * dr + db * db) * color);
            let w = (1.0 - dl - dc).max(0.0);
            let w = w * w * weight_near;
            near[x] += w;
            sum_l[x] += w * there[0][x];
            let w = (1.0 - 0.25 * dl - dc).max(0.0);
            let w = w * w * tap.weight;
            all[x] += w;
            sum_r[x] += w * there[1][x];
            sum_b[x] += w * there[2][x];
        }
    }
}

/// Rec.2020 tuyến tính → `[sáng, đỏ − lục, lam − lục]` trong miền căn bậc hai có dấu.
#[inline]
fn split(rgb: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|v| v.abs().sqrt().copysign(v));
    [0.25 * r + 0.5 * g + 0.25 * b, r - g, b - g]
}

/// Phép ngược của [`split`].
#[inline]
fn join([l, r, b]: [f32; 3]) -> [f32; 3] {
    let g = l - 0.25 * (r + b);
    [g + r, g, g + b].map(|v| v * v.abs())
}

/// Ảnh Rec.2020 tuyến tính đã khử nhiễu.
#[derive(Debug, Clone)]
pub struct Denoised {
    width: usize,
    texels: Vec<[f16; 3]>,
}

impl Denoised {
    /// Điểm ảnh `(x, y)`. Panic nếu ra ngoài ảnh.
    #[inline]
    pub fn at(&self, x: usize, y: usize) -> [f32; 3] {
        self.texels[y * self.width + x].map(f16::to_f32)
    }
}

/// Hạt phim: nhiễu sáng tối mịn cộng vào ảnh sau mọi bước màu, trên giá trị sRGB. Hạt gắn với ảnh gốc, nên cắt hay đổi cỡ
/// không làm nó chạy, và mờ dần ở chỗ trắng hẳn hoặc đen hẳn.
#[derive(Debug, Clone, Copy)]
pub struct Grain {
    amount: f32,
    /// Đổi toạ độ 0..1 sang ô hạt.
    scale: [f32; 2],
}

impl Grain {
    /// `None` khi recipe không có hạt phim. `(width, height)`: cỡ ảnh đã xoay đúng chiều, chưa cắt (px), vẽ ở đúng cỡ.
    pub fn new(recipe: &EditRecipe, (width, height): (usize, usize)) -> Option<Self> {
        let strength = (recipe.effects.grain / 100.0).min(1.0);
        if strength.is_nan() || strength <= 0.0 {
            return None;
        }
        let per_px = GRAIN_CELLS / width.max(height) as f32;
        Some(Self {
            // Điểm ảnh rộng hơn một ô thì nó là trung bình của nhiều hạt, nên hạt nhạt đi.
            amount: strength * GRAIN_AMOUNT / per_px.max(1.0),
            scale: [width as f32 * per_px, height as f32 * per_px],
        })
    }

    /// Cộng hạt vào một điểm sRGB 0..1 tại toạ độ ảnh nguồn `uv` (0..1).
    #[inline]
    pub fn apply(&self, px: &mut [f32; 3], [u, v]: [f32; 2]) {
        let (x, y) = (u * self.scale[0], v * self.scale[1]);
        // Hai lớp lệch góc và lệch cỡ, để mắt không thấy lưới.
        let noise = value_noise(x, y) + value_noise(1.04 * x + 0.78 * y, 1.04 * y - 0.78 * x + 4000.0) - 1.0;
        let luma = (0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2]).clamp(0.0, 1.0);
        let t = (2.0 * luma - 1.0) * (2.0 * luma - 1.0);
        let delta = self.amount * (1.0 - t * t) * noise;
        *px = px.map(|c| c + delta);
    }
}

/// Nhiễu giá trị 0..1 nội suy mượt giữa các nút lưới nguyên. Toạ độ phải ≥ 0.
#[inline]
fn value_noise(x: f32, y: f32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (fx, fy) = (ease(x - x0), ease(y - y0));
    let (ix, iy) = (x0 as u32, y0 as u32);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    mix(
        mix(hash(ix, iy), hash(ix + 1, iy), fx),
        mix(hash(ix, iy + 1), hash(ix + 1, iy + 1), fx),
        fy,
    )
}

/// Số giả ngẫu nhiên 0..1 của một nút lưới; phép nguyên nên GPU cho đúng cùng giá trị.
#[inline]
fn hash(x: u32, y: u32) -> f32 {
    let h = x.wrapping_mul(374_761_393).wrapping_add(y.wrapping_mul(668_265_263));
    let h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65_535.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe(denoise: f32, grain: f32) -> EditRecipe {
        let mut r = EditRecipe::default();
        (r.effects.denoise, r.effects.grain) = (denoise, grain);
        r
    }

    fn spread(values: &[f32]) -> f32 {
        let mean = values.iter().sum::<f32>() / values.len() as f32;
        (values.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / values.len() as f32).sqrt()
    }

    #[test]
    fn nothing_to_do_at_zero() {
        assert!(Denoise::new(&recipe(0.0, 0.0), 3000).is_none());
        assert!(Grain::new(&recipe(0.0, 0.0), (300, 200)).is_none());
    }

    /// Nhiễu hai bên giảm mạnh, cạnh sáng tối giữa hai bên còn nguyên, độ sáng trung bình không đổi.
    #[test]
    fn denoise_smooths_noise_and_keeps_edges() {
        let (w, h) = (200, 150);
        let noise = |x: usize, y: usize, c: u32| 0.16 * (hash(x as u32 * 3 + c, y as u32) - 0.5);
        let level = |x: usize| if x < 100 { 0.08f32 } else { 0.4 };
        let noisy =
            |x: usize, y: usize| std::array::from_fn(|c| level(x) + noise(x, y, c as u32) * level(x).sqrt() * 0.5);
        let done = Denoise::new(&recipe(100.0, 0.0), w).expect("bật").run(w, h, noisy);
        for (from, want) in [(10, 0.08f32), (110, 0.4)] {
            let collect = |f: &dyn Fn(usize, usize) -> f32| -> Vec<f32> {
                (10..140)
                    .flat_map(|y| (from..from + 80).map(move |x| (x, y)))
                    .map(|(x, y)| f(x, y))
                    .collect()
            };
            let (before, after) = (collect(&|x, y| noisy(x, y)[1]), collect(&|x, y| done.at(x, y)[1]));
            assert!(
                spread(&after) < 0.4 * spread(&before),
                "{} {}",
                spread(&before),
                spread(&after)
            );
            let mean = after.iter().sum::<f32>() / after.len() as f32;
            assert!((mean / want - 1.0).abs() < 0.02, "{mean}");
        }
        assert!(done.at(99, 75)[1] < 0.12 && done.at(100, 75)[1] > 0.34);
    }

    /// Chia dải không để lại đường nối, kể cả khi ảnh nhỏ hơn tầm lấy mẫu.
    #[test]
    fn bands_and_tiny_images_work() {
        let fetch = |x: usize, y: usize| [hash(x as u32, y as u32) * 0.1 + 0.2, 0.25, 0.2];
        let all = Denoise::new(&recipe(60.0, 0.0), 9000).expect("bật");
        assert_eq!(all.step, 3);
        let tall = all.run(40, 200, fetch);
        let shifted = all.run(40, 180, |x, y| fetch(x, y + 20));
        for y in 20..140 {
            assert_eq!(tall.at(7, y + 20), shifted.at(7, y));
        }
        assert!(all.run(3, 2, fetch).at(2, 1).iter().all(|v| v.is_finite()));
    }

    #[test]
    fn split_and_join_are_inverse() {
        for rgb in [[0.2, 0.5, 0.01], [-0.01, 0.0, 3.0]] {
            let back = join(split(rgb));
            assert!(rgb.iter().zip(back).all(|(a, b)| (a - b).abs() < 1e-5), "{back:?}");
        }
    }

    /// Hạt có trung bình 0, mạnh ở tông giữa, tắt ở trắng và đen, và nhạt đi trên ảnh nhỏ.
    #[test]
    fn grain_is_neutral_and_fades_at_the_ends() {
        let run = |size: usize, level: f32| -> Vec<f32> {
            let grain = Grain::new(&recipe(0.0, 100.0), (size, size)).expect("bật");
            (0..40_000)
                .map(|i| {
                    let mut px = [level; 3];
                    grain.apply(
                        &mut px,
                        [(i % 200) as f32 / size as f32, (i / 200) as f32 / size as f32],
                    );
                    assert!((px[0] - px[2]).abs() < 1e-6, "hạt không có màu");
                    px[0] - level
                })
                .collect()
        };
        let mid = run(6000, 0.5);
        let mean = mid.iter().sum::<f32>() / mid.len() as f32;
        assert!(mean.abs() < 0.003, "{mean}");
        assert!((0.02..0.05).contains(&spread(&mid)), "{}", spread(&mid));
        assert!(run(6000, 1.0).iter().chain(&run(6000, 0.0)).all(|v| v.abs() < 1e-6));
        assert!(spread(&run(500, 0.5)) < 0.5 * spread(&mid));
    }
}
