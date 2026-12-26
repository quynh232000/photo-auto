//! Dựng miếng vá cho một lần xoá vật thể (05-pipeline-spec §6.2).
//!
//! Với mỗi vùng tô:
//!
//! 1. lấy một khung vuông quanh vùng, rộng hơn nó vài lần để model thấy bối cảnh;
//! 2. đổi khung sang ảnh thường (sáng như người chụp nhìn thấy) và thu về 512 điểm;
//! 3. model dựng lại phần bị che;
//! 4. phóng kết quả lên cỡ gốc, rồi ghép chi tiết và hạt nhiễu lấy từ phần ảnh thật giống nó nhất;
//! 5. đổi ngược về Rec.2020 tuyến tính, che phủ với viền mềm.
//!
//! Miếng vá ở cỡ gốc nên màn Chỉnh màu và bản xuất dùng chung một kết quả.

use crate::brush::{Area, Raster, Rect, grown, overlaps};
use crate::detail::Search;
use crate::waist;
use half::f16;
use pa_ai::INPAINT_EDGE;
use pa_color::{InpaintOp, Patch, RetouchOp, ToneMap, linear_to_srgb, srgb_to_linear};
use rayon::prelude::*;

/// Phiên bản cách dựng miếng vá; đổi khi kết quả khác đi, để miếng vá cũ trong cache bị dựng lại.
pub const PATCH_VERSION: u32 = 1;

/// Khung hình nhỏ nhất (px ảnh gốc). Vết nhỏ vẫn cần đủ bối cảnh, và khung luôn lớn gấp đôi lưới để chi tiết được lấy
/// từ ảnh thật.
const MIN_WINDOW: f32 = 1024.0;
/// Mỗi ô lưới lấy trung bình tối đa chừng này điểm ảnh mỗi chiều.
const MAX_SAMPLES: usize = 5;

/// Cách dựng của mỗi lần thử.
struct Attempt {
    /// Khung rộng gấp mấy lần vùng tô.
    context: f32,
    /// Nhân với độ nới của vùng tô.
    grow: f32,
    /// Lật ngang ảnh trước khi đưa cho model, để nó cho kết quả khác.
    mirror: bool,
}

/// Lần thử đầu cho kết quả tốt nhất ở đa số ảnh; các lần sau đổi bối cảnh. Hết thì quay vòng.
const ATTEMPTS: [Attempt; 4] = [
    Attempt {
        context: 2.2,
        grow: 1.0,
        mirror: false,
    },
    Attempt {
        context: 3.0,
        grow: 1.4,
        mirror: true,
    },
    Attempt {
        context: 1.7,
        grow: 1.0,
        mirror: true,
    },
    Attempt {
        context: 4.0,
        grow: 1.7,
        mirror: false,
    },
];
/// `context` lớn nhất trong [`ATTEMPTS`].
const MAX_CONTEXT: f32 = 4.0;

/// Kết quả của `later` có thể phụ thuộc vào kết quả của `earlier` hay không, trên ảnh `width × height` px. Trả
/// `true` khi không chắc.
pub fn affects(earlier: &RetouchOp, later: &RetouchOp, width: usize, height: usize) -> bool {
    let changed: Vec<Rect> = match earlier {
        RetouchOp::Inpaint(op) => Area::split(op, width, height)
            .iter()
            .map(|s| grown(&s.bounds, s.margin * 2.0))
            .collect(),
        RetouchOp::Waist(op) => waist::bounds(op, width, height).into_iter().collect(),
    };
    // Khung có thể bị đẩy vào trong ảnh, nên với xa tới nguyên một khung về mọi phía.
    let seen = |bounds: &Rect, extent: f32, context: f32| grown(bounds, (extent * context * 1.2).max(MIN_WINDOW));
    let seen: Vec<Rect> = match later {
        RetouchOp::Inpaint(op) => Area::split(op, width, height)
            .iter()
            .map(|a| seen(&a.bounds, a.extent(), MAX_CONTEXT))
            .collect(),
        RetouchOp::Waist(op) => waist::bounds(op, width, height)
            .iter()
            .map(|b| seen(b, (b[2] - b[0]).max(b[3] - b[1]), waist::CONTEXT))
            .collect(),
    };
    seen.iter().any(|s| changed.iter().any(|c| overlaps(s, c)))
}

/// Vùng phải dựng lại, đọc theo điểm ảnh gốc.
pub(crate) trait Hole: Sync {
    /// Góc trên trái và kích thước (px) của miếng vá.
    fn frame(&self) -> ([usize; 2], [usize; 2]);
    /// Điểm `(x, y)` phải được model dựng lại; đúng cả với điểm ngoài khung miếng vá.
    fn missing(&self, x: usize, y: usize) -> bool;
    /// Độ che phủ 0..=1 của miếng vá.
    fn cover(&self, x: usize, y: usize) -> f32;
}

impl Hole for Raster {
    fn frame(&self) -> ([usize; 2], [usize; 2]) {
        (self.origin, self.size)
    }

    fn missing(&self, x: usize, y: usize) -> bool {
        self.distance(x, y) < 0.0
    }

    fn cover(&self, x: usize, y: usize) -> f32 {
        self.cover(x, y)
    }
}

/// Dựng miếng vá cho `op`: mỗi vùng tô rời nhau một miếng, theo thứ tự phải dán.
///
/// - `width`, `height`: ảnh gốc đã xoay đúng chiều, chưa cắt (px).
/// - `ev`: nền phơi sáng của ảnh (EV), để model thấy ảnh sáng như bình thường.
/// - `pixel(x, y)`: điểm ảnh gốc Rec.2020 tuyến tính, **đã dán** miếng vá của các lần xoá trước.
/// - `infer(ảnh, vùng xoá)`: chạy model trên lưới [`INPAINT_EDGE`]², sRGB 0..=1.
///
/// Song song; ngoài thời gian của model mất ~0,3–0,8 s mỗi vùng trên máy dev. Vùng nằm ngoài ảnh thì bỏ qua.
///
/// # Errors
/// Lỗi đầu tiên mà `infer` trả về.
pub fn build_patches<E>(
    op: &InpaintOp,
    (width, height): (usize, usize),
    ev: f32,
    pixel: impl Fn(usize, usize) -> [f32; 3] + Sync,
    mut infer: impl FnMut(&[[f32; 3]], &[bool]) -> Result<Vec<[f32; 3]>, E>,
) -> Result<Vec<Patch>, E> {
    let look = Look::new(ev);
    let attempt = &ATTEMPTS[op.variant as usize % ATTEMPTS.len()];
    let mut patches: Vec<Patch> = Vec::new();
    for area in Area::split(op, width, height) {
        let Some(raster) = area.raster(width, height, attempt.grow) else {
            continue;
        };
        let read = |x: usize, y: usize| {
            let mut rgb = pixel(x, y);
            for p in &patches {
                p.apply(x, y, &mut rgb);
            }
            rgb
        };
        let window = Window::around(&area.bounds, area.extent() * attempt.context, width, height);
        let patch = window.rebuild(&raster, &look, attempt.mirror, read, &mut infer)?;
        patches.extend(patch);
    }
    Ok(patches)
}

/// Đổi qua lại giữa Rec.2020 tuyến tính của cảm biến và ảnh thường 0..=1 mà model hiểu.
pub(crate) struct Look {
    gain: f32,
    map: ToneMap,
}

impl Look {
    /// - `ev`: nền phơi sáng của ảnh (EV).
    pub(crate) fn new(ev: f32) -> Self {
        Self {
            gain: ev.exp2(),
            map: ToneMap::film(ev, 0.0),
        }
    }

    /// Tuyến tính → sRGB 0..=1.
    #[inline]
    pub(crate) fn encode(&self, rgb: [f32; 3]) -> [f32; 3] {
        rgb.map(|v| linear_to_srgb(self.map.eval(v * self.gain).min(1.0)))
    }

    /// Ngược của [`Look::encode`].
    #[inline]
    pub(crate) fn decode(&self, rgb: [f32; 3]) -> [f32; 3] {
        rgb.map(|v| self.map.inverse(srgb_to_linear(v.clamp(0.0, 1.0))) / self.gain)
    }
}

/// Khung vuông quanh vùng tô; có thể thò ra ngoài ảnh khi vùng tô gần bằng cả ảnh, phần thò ra lấy đối xứng.
pub(crate) struct Window {
    /// Góc trên trái (px, có thể âm).
    x: f32,
    y: f32,
    /// Px ảnh gốc trên mỗi điểm lưới.
    cell: f32,
    width: usize,
    height: usize,
}

impl Window {
    /// Khung cạnh `side` px quanh hình chữ nhật `at`, đẩy vào trong ảnh `width × height`.
    pub(crate) fn around(at: &Rect, side: f32, width: usize, height: usize) -> Self {
        let side = side.max(MIN_WINDOW).min(width.max(height) as f32);
        let place = |low: f32, high: f32, n: usize| {
            let (n, start) = (n as f32, (low + high - side) / 2.0);
            // Ảnh hẹp hơn khung thì đặt ảnh vào giữa.
            if n <= side {
                (n - side) / 2.0
            } else {
                start.clamp(0.0, n - side)
            }
        };
        let [x0, y0, x1, y1] = *at;
        Self {
            x: place(x0, x1, width),
            y: place(y0, y1, height),
            cell: side / INPAINT_EDGE as f32,
            width,
            height,
        }
    }

    /// Mép trái và cỡ một ô lưới (px).
    #[cfg(test)]
    pub(crate) fn column(&self) -> (f32, f32) {
        (self.x, self.cell)
    }

    /// Các điểm ảnh (một trục) mà ô lưới `i` lấy trung bình, đã phản chiếu vào trong ảnh `0..n`; kèm việc ô đó có
    /// nằm trong ảnh hay không.
    fn samples(&self, start: f32, i: usize, n: usize) -> (Vec<usize>, bool) {
        let (from, to) = (start + i as f32 * self.cell, start + (i + 1) as f32 * self.cell);
        let count = (self.cell.round() as usize).clamp(1, MAX_SAMPLES);
        let at = (0..count)
            .map(|k| {
                let p = from + (k as f32 + 0.5) / count as f32 * self.cell;
                reflect(p.floor() as i64, n)
            })
            .collect();
        (at, from >= -0.5 && to <= n as f32 + 0.5)
    }

    /// Chạy các bước 2–5; `None` khi không có gì để dựng.
    pub(crate) fn rebuild<E>(
        &self,
        raster: &impl Hole,
        look: &Look,
        mirror: bool,
        pixel: impl Fn(usize, usize) -> [f32; 3] + Sync,
        infer: &mut impl FnMut(&[[f32; 3]], &[bool]) -> Result<Vec<[f32; 3]>, E>,
    ) -> Result<Option<Patch>, E> {
        const N: usize = INPAINT_EDGE;
        let columns: Vec<_> = (0..N).map(|x| self.samples(self.x, x, self.width)).collect();
        let grid: Vec<([f32; 3], bool, bool)> = (0..N * N)
            .into_par_iter()
            .with_min_len(N)
            .map(|i| {
                let ((xs, in_x), (ys, in_y)) = (&columns[i % N], self.samples(self.y, i / N, self.height));
                let (mut sum, mut hole) = ([0.0f32; 3], false);
                for &y in &ys {
                    for &x in xs {
                        let rgb = look.encode(pixel(x, y));
                        for c in 0..3 {
                            sum[c] += rgb[c];
                        }
                        hole |= raster.missing(x, y);
                    }
                }
                let n = (xs.len() * ys.len()) as f32;
                (sum.map(|v| v / n), hole, *in_x && in_y)
            })
            .collect();
        let before: Vec<[f32; 3]> = grid.iter().map(|g| g.0).collect();
        let hole: Vec<bool> = grid.iter().map(|g| g.1).collect();
        let inside: Vec<bool> = grid.iter().map(|g| g.2).collect();
        if !hole.contains(&true) {
            return Ok(None);
        }

        let answer = if mirror {
            flip(&infer(&flip(&before), &flip(&hole))?)
        } else {
            infer(&before, &hole)?
        };
        let image = (0..N * N)
            .map(|i| if hole[i] { answer[i] } else { before[i] })
            .collect();
        let mut search = Search {
            edge: N,
            image,
            hole: &hole,
            inside: &inside,
        };
        let detail = search.run();
        let after = search.image;

        // Phóng lên cỡ gốc, cộng chi tiết thật: phần chênh giữa ảnh thật và chính nó sau khi qua lưới.
        let grid_at = |x: f32, y: f32| ((x - self.x) / self.cell - 0.5, (y - self.y) / self.cell - 0.5);
        let ([x0, y0], [w, h]) = raster.frame();
        let texels: Vec<[f16; 4]> = (0..w * h)
            .into_par_iter()
            .with_min_len(w)
            .map(|i| {
                let (x, y) = (x0 + i % w, y0 + i / w);
                let cover = raster.cover(x, y);
                if cover <= 0.0 {
                    return [f16::ZERO; 4];
                }
                let (gx, gy) = grid_at(x as f32 + 0.5, y as f32 + 0.5);
                let mut rgb = bilinear(&after, gx, gy);
                let near = |v: f32| (v.round().max(0.0) as usize).min(N - 1);
                if let Some([dx, dy]) = detail[near(gy) * N + near(gx)] {
                    let sx = x as i64 + (dx as f32 * self.cell).round() as i64;
                    let sy = y as i64 + (dy as f32 * self.cell).round() as i64;
                    let (sx, sy) = (reflect(sx, self.width), reflect(sy, self.height));
                    let (ux, uy) = grid_at(sx as f32 + 0.5, sy as f32 + 0.5);
                    let (real, soft) = (look.encode(pixel(sx, sy)), bilinear(&before, ux, uy));
                    for c in 0..3 {
                        rgb[c] += real[c] - soft[c];
                    }
                }
                let [r, g, b] = look.decode(rgb);
                [r, g, b, cover].map(f16::from_f32)
            })
            .collect();
        let size = |v: usize| v as u32;
        Ok(Patch::new(
            [size(self.width), size(self.height)],
            [size(x0), size(y0)],
            [size(w), size(h)],
            texels,
        ))
    }
}

/// Chỉ số `i` phản chiếu vào `0..n`.
fn reflect(i: i64, n: usize) -> usize {
    let n = n as i64;
    let i = i.rem_euclid(2 * n);
    (if i < n { i } else { 2 * n - 1 - i }) as usize
}

/// Lưới lật ngang.
fn flip<T: Copy>(grid: &[T]) -> Vec<T> {
    grid.chunks(INPAINT_EDGE)
        .flat_map(|row| row.iter().rev().copied())
        .collect()
}

/// Nội suy hai chiều tại toạ độ lưới `(x, y)`, số nguyên là tâm ô.
#[inline]
fn bilinear(grid: &[[f32; 3]], x: f32, y: f32) -> [f32; 3] {
    let last = (INPAINT_EDGE - 1) as f32;
    let (x, y) = (x.clamp(0.0, last), y.clamp(0.0, last));
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(INPAINT_EDGE - 1), (y0 + 1).min(INPAINT_EDGE - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let at = |x: usize, y: usize| grid[y * INPAINT_EDGE + x];
    let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
    std::array::from_fn(|i| (a[i] + (b[i] - a[i]) * fx) * (1.0 - fy) + (c[i] + (d[i] - c[i]) * fx) * fy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pa_color::BrushStroke;
    use std::convert::Infallible;

    fn dot(x: f32, y: f32, radius: f32) -> InpaintOp {
        InpaintOp {
            strokes: vec![BrushStroke {
                radius,
                fill: false,
                points: vec![[x, y]],
            }],
            ..InpaintOp::default()
        }
    }

    /// Tường xám có hạt nhiễu, và một vật đỏ quanh `(cx, cy)`.
    fn wall(cx: usize, cy: usize) -> impl Fn(usize, usize) -> [f32; 3] + Sync {
        move |x, y| {
            if x.abs_diff(cx) < 40 && y.abs_diff(cy) < 40 {
                return [0.4, 0.02, 0.02];
            }
            let noise = ((x * 7919 + y * 104_729) ^ (x * y)) % 97;
            [0.2 + noise as f32 / 97.0 * 0.04; 3]
        }
    }

    /// "Model" tô phần bị che bằng màu trung bình của phần còn lại.
    fn average(rgb: &[[f32; 3]], hole: &[bool]) -> Result<Vec<[f32; 3]>, Infallible> {
        let known: Vec<_> = rgb.iter().zip(hole).filter(|(_, h)| !**h).map(|(p, _)| *p).collect();
        let mean: [f32; 3] = std::array::from_fn(|c| known.iter().map(|p| p[c]).sum::<f32>() / known.len() as f32);
        Ok(vec![mean; rgb.len()])
    }

    /// Vật biến mất, chỗ đó sáng như tường và còn nguyên hạt nhiễu; ngoài miếng vá ảnh không đổi.
    #[test]
    fn the_object_becomes_grainy_wall() {
        let (w, h) = (1600, 1200);
        let image = wall(800, 600);
        let patches = build_patches(&dot(0.5, 0.5, 0.045), (w, h), 1.2, &image, average).expect("dựng");
        assert_eq!(patches.len(), 1);
        let after = |x: usize, y: usize| {
            let mut rgb = image(x, y);
            patches[0].apply(x, y, &mut rgb);
            rgb
        };
        let stats = |x0: usize, y0: usize| {
            let v: Vec<f32> = (0..3600).map(|i| after(x0 + i % 60, y0 + i / 60)[1]).collect();
            let mean = v.iter().sum::<f32>() / v.len() as f32;
            (
                mean,
                (v.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / v.len() as f32).sqrt(),
            )
        };
        let ((mean, grain), (wall_mean, wall_grain)) = (stats(770, 570), stats(300, 300));
        assert!((mean - wall_mean).abs() < 0.004, "{mean} {wall_mean}");
        assert!((grain / wall_grain - 1.0).abs() < 0.2, "{grain} {wall_grain}");
        assert_eq!(after(600, 600), image(600, 600));
    }

    /// Hai vật xa nhau thành hai miếng vá; lần thử khác vẫn xoá được vật; vật ở góc ảnh không lỗi.
    #[test]
    fn areas_variants_and_corners() {
        let mut op = dot(0.02, 0.03, 0.05);
        op.strokes.extend(dot(0.9, 0.9, 0.02).strokes);
        for variant in 0..5 {
            op.variant = variant;
            let patches = build_patches(&op, (1400, 900), 1.2, wall(20, 20), average).expect("dựng");
            assert_eq!(patches.len(), 2);
            let mut rgb = wall(20, 20)(20, 20);
            patches.iter().for_each(|p| p.apply(20, 20, &mut rgb));
            assert!((rgb[0] - rgb[1]).abs() < 0.03 && rgb[1] > 0.15, "{variant}: {rgb:?}");
        }
    }

    /// Ảnh nhỏ hơn khung, ảnh rất dẹt: vẫn dựng được.
    #[test]
    fn tiny_and_narrow_images() {
        for size in [(300, 200), (2600, 220)] {
            let patches = build_patches(&dot(0.5, 0.5, 0.02), size, 0.0, |_, _| [0.2; 3], average).expect("dựng");
            let mut rgb = [0.9; 3];
            patches[0].apply(size.0 / 2, size.1 / 2, &mut rgb);
            assert!((rgb[0] - 0.2).abs() < 0.01, "{size:?}: {rgb:?}");
        }
    }

    #[test]
    fn model_errors_are_returned() {
        let failed = build_patches(
            &dot(0.5, 0.5, 0.05),
            (800, 600),
            1.0,
            |_, _| [0.2; 3],
            |_, _| Err("hỏng"),
        );
        assert_eq!(failed, Err("hỏng"));
        let nothing = build_patches(
            &dot(3.0, 0.5, 0.05),
            (800, 600),
            1.0,
            |_, _| [0.2; 3],
            |_, _| Err("hỏng"),
        );
        assert_eq!(nothing, Ok(Vec::new()), "ngoài ảnh thì không gọi model");
    }

    /// Đổi sang ảnh thường rồi đổi ngược về đúng giá trị cũ.
    #[test]
    fn look_roundtrips() {
        let look = Look::new(1.4);
        for v in [0.0, 0.001, 0.05, 0.2, 0.6, 0.9] {
            let back = look.decode(look.encode([v; 3]))[0];
            assert!((back - v).abs() < 2e-3 + v * 5e-3, "{v} → {back}");
        }
    }

    /// Chỉ những lần xoá ở gần mới ảnh hưởng tới nhau.
    #[test]
    fn distant_edits_are_independent() {
        let at = |x: f32| RetouchOp::Inpaint(dot(x, 0.5, 0.005));
        assert!(affects(&at(0.1), &at(0.15), 6000, 4000));
        assert!(!affects(&at(0.1), &at(0.8), 6000, 4000));
        let waist = RetouchOp::Waist(pa_color::WaistOp {
            from: [0.12, 0.5],
            to: [0.17, 0.5],
            ..pa_color::WaistOp::default()
        });
        assert!(affects(&at(0.1), &waist, 6000, 4000) && affects(&waist, &at(0.1), 6000, 4000));
        assert!(!affects(&at(0.8), &waist, 6000, 4000) && !affects(&waist, &at(0.8), 6000, 4000));
    }
}
