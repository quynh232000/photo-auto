//! Dò thô: ảnh khách gửi nằm ở đâu, cỡ nào trong một ảnh thư viện thu nhỏ.
//!
//! Hai tầng: quét hết mọi vị trí trên ảnh 80 px với một nửa số cỡ, rồi chỉ dò quanh vài chỗ tốt nhất trên ảnh 160 px.

use crate::affine::Affine;
use crate::plane::{Plane, fit, resize};
use image::GrayImage;

/// Cạnh dài ảnh thư viện khi dò (px).
pub(crate) const EDGE: u32 = 160;
/// Tầng quét nhỏ hơn tầng dò kỹ chừng này lần.
const SHRINK: usize = 2;
/// Viền trống quanh ảnh thư viện (px ở tầng dò kỹ): ảnh khách hơi rộng hơn ảnh gốc do viền cắt chưa hết vẫn khớp được.
const PAD: usize = 10;
/// Cửa sổ chuẩn hoá tương phản (px ở tầng dò kỹ).
const SIGMA: f32 = 4.0;
/// Số chỗ tốt nhất của tầng quét được dò kỹ.
const PEAKS: usize = 8;
/// Tỉ lệ giữa hai cỡ liền nhau.
const STEP: f64 = 0.965;
/// Cỡ nhỏ nhất so với cỡ vừa khít: ảnh cắt còn 38% mỗi cạnh vẫn nằm trong tầm dò.
const MIN_SCALE: f64 = 0.38;
/// Mẫu nhỏ hơn cạnh này (px ở tầng dò kỹ) không đủ chi tiết để so.
const MIN_TEMPLATE: usize = 16;

/// Vị trí khớp thô tốt nhất trong một ảnh thư viện.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoarseFit {
    /// Tương quan chuẩn hoá −1..1.
    pub score: f32,
    /// Toạ độ chuẩn hoá: ảnh khách gửi (px ở cỡ của [`crate::Query`]) → ảnh thư viện thu nhỏ cạnh dài [`EDGE`].
    pub(crate) map: Affine,
}

/// Một tầng của [`Target`]: ảnh thư viện thu nhỏ, chuẩn hoá, có viền trống.
struct Layer {
    plane: Plane,
    /// Tổng cộng dồn của giá trị và bình phương, cỡ `(w+1)×(h+1)`.
    sums: Vec<[f64; 2]>,
}

/// Ảnh thư viện đã chuẩn bị để dò, ở một góc xoay.
pub(crate) struct Target {
    /// Tầng quét.
    scan: Layer,
    /// Tầng dò kỹ.
    fine: Layer,
    /// Từ toạ độ tầng dò kỹ về toạ độ ảnh thu nhỏ chưa xoay, chưa có viền.
    back: Affine,
}

/// Kích thước tầng dò kỹ của [`Target`] dựng từ ảnh thư viện `lib` (px, gồm viền).
pub(crate) fn target_size(lib: &GrayImage) -> (usize, usize) {
    let (w, h) = small_size(lib, 1);
    (w as usize + 2 * PAD, h as usize + 2 * PAD)
}

/// Kích thước ảnh thư viện khi cạnh dài còn [`EDGE`]` / shrink`.
fn small_size(lib: &GrayImage, shrink: usize) -> (u32, u32) {
    let (w, h) = lib.dimensions();
    let s = f64::from(EDGE) / shrink as f64 / f64::from(w.max(h).max(1));
    let side = |v: u32| ((f64::from(v) * s).round() as u32).max(1);
    (side(w), side(h))
}

impl Target {
    /// Dựng từ ảnh thư viện, xoay `degrees` độ quanh tâm.
    pub fn new(lib: &GrayImage, degrees: f64) -> Self {
        let (scan, _) = Layer::new(lib, degrees, SHRINK);
        let (fine, back) = Layer::new(lib, degrees, 1);
        Self { scan, fine, back }
    }
}

impl Layer {
    /// Dựng một tầng, kèm phép biến đổi về toạ độ ảnh thu nhỏ của tầng đó.
    fn new(lib: &GrayImage, degrees: f64, shrink: usize) -> (Self, Affine) {
        let (w, h) = small_size(lib, shrink);
        let pad = PAD / shrink;
        let small = Plane::from_gray(&resize(lib, w, h)).local_norm(SIGMA / shrink as f32);
        let (pw, ph) = (small.w + 2 * pad, small.h + 2 * pad);
        let unpad = Affine::scale_shift(1.0, -(pad as f64), -(pad as f64));
        let back = Affine::rotation(degrees, small.w as f64 / 2.0, small.h as f64 / 2.0).after(&unpad);
        let plane = if degrees == 0.0 {
            let mut data = vec![0f32; pw * ph];
            for y in 0..small.h {
                data[(y + pad) * pw + pad..][..small.w].copy_from_slice(small.row(y));
            }
            Plane { w: pw, h: ph, data }
        } else {
            small.warp(&back, pw, ph)
        };
        let mut sums = vec![[0f64; 2]; (pw + 1) * (ph + 1)];
        for y in 0..ph {
            let mut line = [0f64; 2];
            for x in 0..pw {
                let v = f64::from(plane.data[y * pw + x]);
                line = [line[0] + v, line[1] + v * v];
                let above = sums[y * (pw + 1) + x + 1];
                sums[(y + 1) * (pw + 1) + x + 1] = [above[0] + line[0], above[1] + line[1]];
            }
        }
        (Self { plane, sums }, back)
    }

    /// Tổng bình phương độ lệch so với trung bình trong cửa sổ `w×h` tại `(x, y)`.
    fn energy(&self, x: usize, y: usize, w: usize, h: usize) -> f64 {
        let s = self.plane.w + 1;
        let at = |i: usize| {
            let (a, b) = (self.sums[y * s + x][i], self.sums[y * s + x + w][i]);
            self.sums[(y + h) * s + x + w][i] - self.sums[(y + h) * s + x][i] - b + a
        };
        at(1) - at(0) * at(0) / (w * h) as f64
    }
}

/// Ảnh khách gửi thu về một cỡ, đã trừ trung bình.
struct Stamp {
    plane: Plane,
    norm: f64,
}

impl Stamp {
    fn new(img: &GrayImage, w: usize, h: usize, sigma: f32) -> Self {
        let mut plane = Plane::from_gray(&resize(img, w as u32, h as u32)).local_norm(sigma);
        let mean = plane.data.iter().sum::<f32>() / plane.data.len() as f32;
        plane.data.iter_mut().for_each(|v| *v -= mean);
        let norm = plane
            .data
            .iter()
            .map(|&v| f64::from(v) * f64::from(v))
            .sum::<f64>()
            .sqrt();
        Self { plane, norm }
    }
}

/// Ảnh khách gửi ở một cỡ, cho cả hai tầng.
pub(crate) struct Template {
    /// Bản cho tầng quét; `None` ở những cỡ chỉ dùng để dò kỹ.
    scan: Option<Stamp>,
    fine: Stamp,
    /// Từ toạ độ ảnh khách gửi về toạ độ bản dò kỹ.
    scale: (f64, f64),
}

/// Mọi cỡ của ảnh khách gửi cần thử trên ảnh thư viện cỡ `target` (từ [`target_size`]), lớn nhất trước.
pub(crate) fn templates(query: &GrayImage, target: (usize, usize)) -> Vec<Template> {
    let (qw, qh) = (f64::from(query.width()), f64::from(query.height()));
    let limit = (target.0 as f64 / qw).min(target.1 as f64 / qh);
    // Thu một lần về gần cỡ lớn nhất cần dùng, các cỡ sau thu từ đó cho nhanh.
    let base = fit(query, ((limit * qw.max(qh)).ceil() as u32 * 2).max(1));
    let mut out = Vec::new();
    let mut s = limit;
    while s > limit * MIN_SCALE {
        let w = ((qw * s).round() as usize).min(target.0);
        let h = ((qh * s).round() as usize).min(target.1);
        s *= STEP;
        if w < MIN_TEMPLATE || h < MIN_TEMPLATE {
            break;
        }
        let scan = out.len() % 2 == 0;
        out.push(Template {
            scan: scan.then(|| Stamp::new(&base, w / SHRINK, h / SHRINK, SIGMA / SHRINK as f32)),
            fine: Stamp::new(&base, w, h, SIGMA),
            scale: (w as f64 / qw, h as f64 / qh),
        });
    }
    out
}

/// Tích vô hướng, chia 16 làn để trình biên dịch vector hoá.
#[inline]
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut lanes = [0f32; 16];
    let ((ca, rest_a), (cb, rest_b)) = (a.as_chunks::<16>(), b.as_chunks::<16>());
    let tail: f32 = rest_a.iter().zip(rest_b).map(|(x, y)| x * y).sum();
    for (x, y) in ca.iter().zip(cb) {
        for i in 0..16 {
            lanes[i] += x[i] * y[i];
        }
    }
    lanes.iter().sum::<f32>() + tail
}

/// Tương quan chuẩn hoá của mẫu `t` đặt tại `(x, y)`.
fn correlation(layer: &Layer, t: &Stamp, x: usize, y: usize) -> f32 {
    let (w, h) = (t.plane.w, t.plane.h);
    let sum: f32 = (0..h)
        .map(|r| dot(t.plane.row(r), &layer.plane.row(y + r)[x..x + w]))
        .sum();
    let norm = t.norm * layer.energy(x, y, w, h).max(0.0).sqrt();
    if norm < 1e-3 {
        0.0
    } else {
        (f64::from(sum) / norm) as f32
    }
}

/// Số vị trí đặt mẫu theo mỗi chiều; mẫu luôn vừa trong tầng.
fn room(layer: &Layer, t: &Stamp) -> (usize, usize) {
    (
        (layer.plane.w + 1).saturating_sub(t.plane.w),
        (layer.plane.h + 1).saturating_sub(t.plane.h),
    )
}

/// Vị trí và cỡ khớp nhất của ảnh khách gửi trong `target`.
pub(crate) fn search(target: &Target, templates: &[Template]) -> CoarseFit {
    // Tầng quét: vị trí tốt nhất của từng cỡ.
    let mut peaks: Vec<(f32, usize, usize, usize)> = Vec::new();
    for (n, stamp) in templates
        .iter()
        .enumerate()
        .filter_map(|(n, t)| Some((n, t.scan.as_ref()?)))
    {
        let (nx, ny) = room(&target.scan, stamp);
        let places = (0..ny).flat_map(|y| (0..nx).map(move |x| (x, y)));
        let scored = places.map(|(x, y)| (correlation(&target.scan, stamp, x, y), n, x, y));
        peaks.extend(scored.reduce(|a, b| if b.0 > a.0 { b } else { a }));
    }
    peaks.sort_by(|a, b| b.0.total_cmp(&a.0));

    let mut best = CoarseFit {
        score: -1.0,
        map: Affine::scale_shift(1.0, 0.0, 0.0),
    };
    // Tầng dò kỹ: quanh mỗi đỉnh, với cỡ đó và hai cỡ kề.
    for &(_, n, x0, y0) in peaks.iter().take(PEAKS) {
        let centre = &templates[n].fine.plane;
        for t in &templates[n.saturating_sub(1)..(n + 2).min(templates.len())] {
            let (nx, ny) = room(&target.fine, &t.fine);
            // Giữ tâm mẫu tại chỗ khi đổi cỡ.
            let shift = |p: usize, a: usize, b: usize| (p * SHRINK) as isize + (a as isize - b as isize) / 2;
            let (cx, cy) = (shift(x0, centre.w, t.fine.plane.w), shift(y0, centre.h, t.fine.plane.h));
            let span = |c: isize, n: usize| (c - 2).max(0) as usize..((c + 3).max(0) as usize).min(n);
            for y in span(cy, ny) {
                for x in span(cx, nx) {
                    let score = correlation(&target.fine, &t.fine, x, y);
                    if score > best.score {
                        let place = Affine([t.scale.0, 0.0, x as f64, 0.0, t.scale.1, y as f64]);
                        best = CoarseFit {
                            score,
                            map: target.back.after(&place),
                        };
                    }
                }
            }
        }
    }
    best
}
