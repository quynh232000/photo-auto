//! Bóp eo cho một người mà không làm cong hậu cảnh (05-pipeline-spec §7).
//!
//! Kéo cả ảnh vào như công cụ Liquify thì tường, khung cửa sau lưng cong theo. Ở đây tách làm hai lớp:
//!
//! 1. [`build_waist_base`] (cần AI, một lần cho mỗi vị trí): tìm người quanh eo, làm sắc mép theo chính ảnh gốc, và dựng
//!    nền sau lưng người. Kết quả lưu thành **lớp nền**: màu là nền đã dựng, độ che phủ là "đây là người".
//! 2. [`reshape`] (không cần AI, nhanh): co lớp người vào, đặt lại lên nền đã dựng.
//!
//! Lượng co chỉ phụ thuộc đường ngang eo người dùng kéo, không phụ thuộc hình dáng tìm được. Nhờ vậy tay, hoa, hay áo che
//! eo co theo liền mạch thay vì bị xé.

use crate::blur::{Blur, Window as Kernel};
use crate::brush::Rect;
use crate::inpaint::{Hole, Look, Window};
use half::f16;
use pa_ai::PERSON_EDGE;
use pa_color::{MAX_WAIST_SQUEEZE, Patch, WaistOp};
use rayon::prelude::*;
use std::f32::consts::PI;

/// Phiên bản cách bóp eo; đổi khi kết quả khác đi, để kết quả cũ trong cache bị dựng lại.
pub const WAIST_VERSION: u32 = 1;

/// Khung cho model rộng gấp mấy lần vùng ảnh hưởng.
pub(crate) const CONTEXT: f32 = 2.4;
/// Bên ngoài mép eo, lượng co tắt dần và hết ở chừng này lần nửa đường eo tính từ tâm.
const FAR: f32 = 2.0;
/// Đường eo ngắn hơn chừng này (px) thì bỏ qua.
const MIN_LINE: f32 = 8.0;
/// Giới hạn của tầm ảnh hưởng dọc thân, theo độ dài đường eo.
const REACH: [f32; 2] = [0.2, 3.0];
/// Cạnh dài tối đa của lưới dùng để làm sắc mép.
const FINE_EDGE: f32 = 640.0;
/// Bán kính của từng lượt làm sắc mép, theo ô của model.
const REFINE_CELLS: [f32; 2] = [1.5, 1.0];
/// Độ trơn của phép làm sắc: vân có phương sai màu dưới mức này không được coi là mép.
const REFINE_EPS: f64 = 1e-4;
/// Điểm có phần người trên mức này thì nền ở đó phải dựng lại.
const HOLE_LEVEL: f32 = 0.1;
/// Nới vùng dựng nền ra ngoài mép người, theo ô của model. Giữ hẹp: tường thật lọt giữa tay và thân là chỗ dựa tốt nhất
/// để dựng phần bị che.
const HOLE_CELLS: f32 = 0.8;
/// Phần đường eo phải nằm trên người ít nhất chừng này.
const MIN_BODY: f32 = 0.35;
/// Từ mức này trở lên, màu của điểm là của người, không lẫn nền.
const SOLID: f32 = 0.98;
/// Mép người nhoè hơn chừng này lần nửa đường eo thì coi là không chắc.
const DOUBT_WIDTH: f32 = 0.05;
/// Cộng thêm chừng này px: ảnh nào mép cũng nhoè vài điểm.
const DOUBT_PIXELS: f32 = 3.0;

/// Hệ toạ độ của một lần bóp: gốc ở giữa đường eo, `u` dọc theo đường eo, `v` dọc thân.
struct Frame {
    center: [f32; 2],
    /// Hướng `u` (dài 1).
    axis: [f32; 2],
    /// Nửa đường eo (px).
    half: f32,
    /// Tầm ảnh hưởng dọc thân (px).
    reach: f32,
}

impl Frame {
    /// `None` khi đường eo hỏng hoặc quá ngắn.
    fn new(op: &WaistOp, width: usize, height: usize) -> Option<Self> {
        let px = |p: [f32; 2]| [p[0] * width as f32, p[1] * height as f32];
        let (a, b) = (px(op.from), px(op.to));
        let d = [b[0] - a[0], b[1] - a[1]];
        let length = d[0].hypot(d[1]);
        (length.is_finite() && length >= MIN_LINE && op.reach.is_finite()).then(|| Self {
            center: [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0],
            axis: [d[0] / length, d[1] / length],
            half: length / 2.0,
            reach: op.reach.clamp(REACH[0], REACH[1]) * length,
        })
    }

    /// Toạ độ `(u, v)` (px) của điểm ảnh `(x, y)`.
    #[inline]
    fn local(&self, x: f32, y: f32) -> (f32, f32) {
        let ([cx, cy], [ax, ay]) = (self.center, self.axis);
        let (dx, dy) = (x - cx, y - cy);
        (dx * ax + dy * ay, dy * ax - dx * ay)
    }

    /// Hình bao của vùng ảnh hưởng (px, chưa cắt theo ảnh).
    fn bounds(&self) -> Rect {
        let ([cx, cy], [ax, ay]) = (self.center, self.axis.map(f32::abs));
        let (u, v) = (self.half * FAR, self.reach);
        let (w, h) = (u * ax + v * ay, u * ay + v * ax);
        [cx - w, cy - h, cx + w, cy + h]
    }

    /// Hình bao cắt theo ảnh, tính bằng điểm: góc, kích thước. `None` khi nằm ngoài ảnh.
    fn pixels(&self, width: usize, height: usize) -> Option<([usize; 2], [usize; 2])> {
        let [x0, y0, x1, y1] = self.bounds();
        let span = |a: f32, b: f32, n: usize| {
            let from = a.floor().max(0.0) as usize;
            let to = (b.ceil().max(0.0) as usize).min(n);
            (from < to).then(|| (from, to - from))
        };
        let ((x, w), (y, h)) = (span(x0, x1, width)?, span(y0, y1, height)?);
        Some(([x, y], [w, h]))
    }

    /// Điểm ở `(u, v)` sau khi co lấy từ điểm nào: phần cộng thêm vào `u` (px). Trơn, liền mạch, và không bao giờ gấp
    /// ảnh lại.
    #[inline]
    fn shift(&self, u: f32, v: f32, squeeze: f32) -> f32 {
        if v.abs() >= self.reach {
            return 0.0;
        }
        let along = 0.5 + 0.5 * (PI * v / self.reach).cos();
        let ratio = 1.0 / (1.0 - squeeze * along) - 1.0;
        let t = ((u.abs() / self.half - 1.0) / (FAR - 1.0)).clamp(0.0, 1.0);
        u.clamp(-self.half, self.half) * ratio * (1.0 - smoothstep(t))
    }
}

/// Hình bao vùng ảnh hưởng của `op` trên ảnh `width × height` (px); `None` khi đường eo hỏng.
pub(crate) fn bounds(op: &WaistOp, width: usize, height: usize) -> Option<Rect> {
    Frame::new(op, width, height).map(|f| f.bounds())
}

#[inline]
pub(crate) fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Tìm người quanh eo và dựng nền sau lưng họ. Kết quả dùng cho mọi mức bóp ([`reshape`]) của cùng một vị trí.
///
/// - `width`, `height`: ảnh gốc đã xoay đúng chiều, chưa cắt (px).
/// - `ev`: nền phơi sáng của ảnh (EV), để model thấy ảnh sáng như bình thường.
/// - `pixel(x, y)`: điểm ảnh gốc Rec.2020 tuyến tính, đã dán kết quả của các phép sửa trước.
/// - `segment(ảnh)`: xác suất là người trên lưới [`PERSON_EDGE`]², đầu vào sRGB 0..=1.
/// - `infer(ảnh, vùng xoá)`: dựng lại vùng bị che, như ở [`crate::build_patches`].
///
/// Trả `None` khi không có người nào ở đường eo, hoặc đường eo nằm ngoài ảnh.
///
/// # Errors
/// Lỗi đầu tiên mà `segment` hoặc `infer` trả về.
pub fn build_waist_base<E>(
    op: &WaistOp,
    (width, height): (usize, usize),
    ev: f32,
    pixel: impl Fn(usize, usize) -> [f32; 3] + Sync,
    mut segment: impl FnMut(&[[f32; 3]]) -> Result<Vec<f32>, E>,
    mut infer: impl FnMut(&[[f32; 3]], &[bool]) -> Result<Vec<[f32; 3]>, E>,
) -> Result<Option<Patch>, E> {
    let Some(frame) = Frame::new(op, width, height) else {
        return Ok(None);
    };
    let Some((origin, size)) = frame.pixels(width, height) else {
        return Ok(None);
    };
    let look = Look::new(ev);
    let at = frame.bounds();
    let extent = (at[2] - at[0]).max(at[3] - at[1]);

    // Cả ảnh cho biết đâu là người; khung quanh eo cho mép nét hơn.
    let mut views = Vec::new();
    for side in [width.max(height) as f32, extent * CONTEXT] {
        let view = View::new(&at, side, width, height);
        let rgb = view.read(|x, y| look.encode(pixel(x, y)), width, height);
        views.push(View {
            grid: segment(&rgb)?,
            ..view
        });
    }
    let person = Person { views };
    if frame.body_share(&person) < MIN_BODY {
        return Ok(None);
    }

    let mask = Mask::refine(person, origin, size, |x, y| look.encode(pixel(x, y)));
    let window = Window::around(&at, extent * CONTEXT, width, height);
    let clean = window.rebuild(&mask, &look, false, &pixel, &mut infer)?;
    let [x0, y0] = origin;
    let [w, h] = size;
    let texels = (0..w * h)
        .into_par_iter()
        .with_min_len(w)
        .map(|i| {
            let (x, y) = (x0 + i % w, y0 + i / w);
            let mut rgb = pixel(x, y);
            let alpha = mask.alpha(x, y, look.encode(rgb));
            if let Some(clean) = &clean {
                clean.apply(x, y, &mut rgb);
            }
            [rgb[0], rgb[1], rgb[2], alpha].map(f16::from_f32)
        })
        .collect();
    let int = |v: [usize; 2]| v.map(|v| v as u32);
    Ok(Patch::new(int([width, height]), int(origin), int(size), texels))
}

impl Frame {
    /// Phần của đường eo nằm trên người (0..=1).
    fn body_share(&self, person: &Person) -> f32 {
        const STEPS: usize = 41;
        let on = (0..STEPS).filter(|&i| {
            let u = (i as f32 / (STEPS - 1) as f32 * 2.0 - 1.0) * self.half * 0.9;
            let ([cx, cy], [ax, ay]) = (self.center, self.axis);
            person.at(cx + u * ax, cy + u * ay) > 0.5
        });
        on.count() as f32 / STEPS as f32
    }
}

/// Một lượt chạy model tách người trên một khung vuông (px ảnh gốc).
#[derive(Clone)]
pub(crate) struct View {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) side: f32,
    /// Xác suất là người, [`PERSON_EDGE`]² ô; trống khi chưa chạy model.
    pub(crate) grid: Vec<f32>,
}

impl View {
    /// Khung cạnh `side` quanh tâm của `at`; bằng cả ảnh thì đặt ảnh vào giữa.
    pub(crate) fn new(at: &Rect, side: f32, width: usize, height: usize) -> Self {
        let place = |low: f32, high: f32, n: usize| {
            let (n, start) = (n as f32, (low + high - side) / 2.0);
            if n <= side {
                (n - side) / 2.0
            } else {
                start.clamp(0.0, n - side)
            }
        };
        Self {
            x: place(at[0], at[2], width),
            y: place(at[1], at[3], height),
            side,
            grid: Vec::new(),
        }
    }

    /// Cỡ một ô của model (px).
    pub(crate) fn cell(&self) -> f32 {
        self.side / PERSON_EDGE as f32
    }

    /// Ảnh vuông đưa cho model; ngoài ảnh để đen.
    pub(crate) fn read(
        &self,
        pixel: impl Fn(usize, usize) -> [f32; 3] + Sync,
        width: usize,
        height: usize,
    ) -> Vec<[f32; 3]> {
        let (n, cell) = (PERSON_EDGE, self.cell());
        let samples = (cell.round() as usize).clamp(1, 4);
        (0..n * n)
            .into_par_iter()
            .with_min_len(n)
            .map(|i| {
                let mut sum = [0.0f32; 3];
                for k in 0..samples * samples {
                    let sub = |k: usize| (k as f32 + 0.5) / samples as f32;
                    let x = self.x + ((i % n) as f32 + sub(k % samples)) * cell;
                    let y = self.y + ((i / n) as f32 + sub(k / samples)) * cell;
                    if x >= 0.0 && y >= 0.0 && x < width as f32 && y < height as f32 {
                        for (s, v) in sum.iter_mut().zip(pixel(x as usize, y as usize)) {
                            *s += v;
                        }
                    }
                }
                sum.map(|v| v / (samples * samples) as f32)
            })
            .collect()
    }
}

/// Xác suất là người ở vị trí bất kỳ, ghép từ các lượt chạy: lượt sau nét hơn và đè lên lượt trước.
pub(crate) struct Person {
    pub(crate) views: Vec<View>,
}

impl Person {
    fn at(&self, x: f32, y: f32) -> f32 {
        let n = PERSON_EDGE;
        let mut p = 0.0;
        for (i, view) in self.views.iter().enumerate() {
            let (s, t) = ((x - view.x) / view.side, (y - view.y) / view.side);
            // Tan dần ở mép khung để không có đường ráp.
            let edge = |s: f32| smoothstep((0.5 - (s - 0.5).abs()) / 0.08);
            let weight = if i == 0 { 1.0 } else { edge(s) * edge(t) };
            if weight > 0.0 {
                let value = sample_plane(&view.grid, n, n, s * n as f32 - 0.5, t * n as f32 - 0.5);
                p += (value - p) * weight;
            }
        }
        p
    }

    /// Cỡ một ô của lượt nét nhất (px).
    fn cell(&self) -> f32 {
        self.views.last().map_or(1.0, View::cell)
    }
}

/// Màu sRGB và xác suất là người ở một ô lưới.
type Sample = ([f32; 3], f32);

/// Mask người đã làm sắc, trên một lưới thưa phủ vùng ảnh hưởng.
pub(crate) struct Mask {
    person: Person,
    origin: [usize; 2],
    size: [usize; 2],
    /// Px ảnh gốc mỗi ô lưới.
    step: f32,
    cols: usize,
    rows: usize,
    /// `alpha = a·rgb + b`: ba hệ số và phần cộng thêm, đã lọc.
    fit: [Vec<f32>; 4],
    /// Xác suất trung bình quanh mỗi ô: gần 0 hoặc gần 1 thì không cần hỏi tới màu.
    around: Vec<f32>,
    /// Phần diện tích quanh mỗi ô là người: để nới vùng phải dựng nền.
    near: Vec<f32>,
}

impl Mask {
    /// Làm sắc mép theo màu ảnh (guided filter): trong mỗi cửa sổ nhỏ, người và nền được tách bằng một hàm bậc nhất của
    /// màu, nên mép mới nằm đúng chỗ màu đổi.
    pub(crate) fn refine(
        person: Person,
        origin: [usize; 2],
        size: [usize; 2],
        color: impl Fn(usize, usize) -> [f32; 3] + Sync,
    ) -> Self {
        let step = (size[0].max(size[1]) as f32 / FINE_EDGE).max(1.0);
        let (cols, rows) = (cells(size[0], step), cells(size[1], step));
        let n = cols * rows;
        let mut samples: Vec<Sample> = (0..n)
            .into_par_iter()
            .with_min_len(cols)
            .map(|i| {
                let (cx, cy) = ((i % cols) as f32 + 0.5, (i / cols) as f32 + 0.5);
                let clip = |v: f32, axis: usize| origin[axis] + (v as usize).min(size[axis] - 1);
                let rgb = color(clip(cx * step, 0), clip(cy * step, 1));
                (
                    rgb,
                    person.at(origin[0] as f32 + cx * step, origin[1] as f32 + cy * step),
                )
            })
            .collect();

        let cell = person.cell() / step;
        let mut blur = Blur::new(cols, rows);
        let mut mask = Self {
            person,
            origin,
            size,
            step,
            cols,
            rows,
            fit: std::array::from_fn(|_| Vec::new()),
            around: Vec::new(),
            near: Vec::new(),
        };
        // Lượt sau bắt đầu từ mép của lượt trước và nhìn hẹp hơn, nên bỏ được vệt lưng chừng ở chỗ áo gần giống nền.
        for cells in REFINE_CELLS {
            let radius = (cells * cell).max(2.0);
            let mut mean = |f: &(dyn Fn(&Sample) -> f32 + Sync), radius: f32| {
                let mut plane: Vec<f32> = samples.par_iter().map(f).collect();
                blur.run(&mut plane, Kernel::radius(radius), 1);
                plane
            };
            // Ngoài mép lưới coi là 0, nên mọi trung bình đều chia cho trung bình của 1.
            let weight = mean(&|_| 1.0, radius);
            let p = mean(&|s| s.1, radius);
            let i: [Vec<f32>; 3] = std::array::from_fn(|c| mean(&move |s| s.0[c], radius));
            let ip: [Vec<f32>; 3] = std::array::from_fn(|c| mean(&move |s| s.0[c] * s.1, radius));
            const PAIRS: [[usize; 2]; 6] = [[0, 0], [0, 1], [0, 2], [1, 1], [1, 2], [2, 2]];
            let ii: [Vec<f32>; 6] =
                std::array::from_fn(|k| mean(&move |s| s.0[PAIRS[k][0]] * s.0[PAIRS[k][1]], radius));

            let solved: Vec<[f32; 4]> = (0..n)
                .into_par_iter()
                .with_min_len(cols)
                .map(|at| {
                    let w = f64::from(weight[at]);
                    let value = |v: &[f32]| f64::from(v[at]) / w;
                    let (mp, mi) = (value(&p), [value(&i[0]), value(&i[1]), value(&i[2])]);
                    let mut m = [[0.0f64; 3]; 3];
                    for (k, [a, b]) in PAIRS.into_iter().enumerate() {
                        let v = value(&ii[k]) - mi[a] * mi[b] + if a == b { REFINE_EPS } else { 0.0 };
                        m[a][b] = v;
                        m[b][a] = v;
                    }
                    let a = solve(&m, std::array::from_fn(|c| value(&ip[c]) - mi[c] * mp));
                    let b = mp - a[0] * mi[0] - a[1] * mi[1] - a[2] * mi[2];
                    [a[0], a[1], a[2], b].map(|v| v as f32)
                })
                .collect();
            let normal = |mut plane: Vec<f32>| {
                plane.par_iter_mut().zip(&weight).for_each(|(v, w)| *v /= w);
                plane
            };
            mask.fit = std::array::from_fn(|c| {
                let mut plane: Vec<f32> = solved.par_iter().map(|s| s[c]).collect();
                blur.run(&mut plane, Kernel::radius(radius), 1);
                normal(plane)
            });
            mask.around = normal(p);
            let alpha: Vec<f32> = samples
                .par_iter()
                .enumerate()
                .map(|(i, s)| mask.alpha_at(((i % cols) as f32, (i / cols) as f32), s.0))
                .collect();
            samples.iter_mut().zip(alpha).for_each(|(s, a)| s.1 = a);
        }
        let mut near: Vec<f32> = samples.iter().map(|s| f32::from(u8::from(s.1 > HOLE_LEVEL))).collect();
        let grow = (HOLE_CELLS * cell).max(2.0);
        blur.run(&mut near, Kernel::radius(grow), 1);
        mask.near = near;
        mask
    }

    /// Toạ độ lưới của tâm điểm ảnh; `None` khi ngoài vùng ảnh hưởng.
    fn grid(&self, x: usize, y: usize) -> Option<(f32, f32)> {
        let (dx, dy) = (x.wrapping_sub(self.origin[0]), y.wrapping_sub(self.origin[1]));
        (dx < self.size[0] && dy < self.size[1])
            .then(|| ((dx as f32 + 0.5) / self.step - 0.5, (dy as f32 + 0.5) / self.step - 0.5))
    }

    fn read(&self, plane: &[f32], (gx, gy): (f32, f32)) -> f32 {
        sample_plane(plane, self.cols, self.rows, gx, gy)
    }

    /// Độ che phủ 0..=1 của người ở điểm `(x, y)` có màu `rgb` (sRGB).
    pub(crate) fn alpha(&self, x: usize, y: usize, rgb: [f32; 3]) -> f32 {
        self.grid(x, y).map_or(0.0, |at| self.alpha_at(at, rgb))
    }

    /// Như [`Mask::alpha`] tại toạ độ lưới `at`.
    fn alpha_at(&self, at: (f32, f32), rgb: [f32; 3]) -> f32 {
        let around = self.read(&self.around, at);
        if around <= 0.01 {
            return 0.0;
        }
        if around >= 0.99 {
            return 1.0;
        }
        let [r, g, b, plus] = &self.fit;
        let q = self.read(r, at) * rgb[0] + self.read(g, at) * rgb[1] + self.read(b, at) * rgb[2] + self.read(plus, at);
        ((q - 0.15) / 0.7).clamp(0.0, 1.0)
    }
}

impl Hole for Mask {
    fn frame(&self) -> ([usize; 2], [usize; 2]) {
        (self.origin, self.size)
    }

    fn missing(&self, x: usize, y: usize) -> bool {
        match self.grid(x, y) {
            Some(at) => self.read(&self.near, at) > 0.01,
            None => self.person.at(x as f32 + 0.5, y as f32 + 0.5) > 0.3,
        }
    }

    fn cover(&self, x: usize, y: usize) -> f32 {
        self.grid(x, y)
            .map_or(0.0, |at| smoothstep(self.read(&self.near, at) / 0.25))
    }
}

/// Số ô cỡ `step` phủ hết `length` px.
fn cells(length: usize, step: f32) -> usize {
    ((length as f32 / step).ceil() as usize).max(1)
}

/// Nội suy hai chiều trên lưới `cols × rows`, số nguyên là tâm ô, kẹp ở mép.
#[inline]
pub(crate) fn sample_plane(plane: &[f32], cols: usize, rows: usize, x: f32, y: f32) -> f32 {
    let (x, y) = (x.clamp(0.0, (cols - 1) as f32), y.clamp(0.0, (rows - 1) as f32));
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(cols - 1), (y0 + 1).min(rows - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let row = |y: usize| plane[y * cols + x0] * (1.0 - fx) + plane[y * cols + x1] * fx;
    row(y0) * (1.0 - fy) + row(y1) * fy
}

/// Nghiệm `m·x = v` của ma trận đối xứng xác định dương 3×3.
fn solve(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    let minor = |r: usize, c: usize| {
        let (r1, r2, c1, c2) = ((r + 1) % 3, (r + 2) % 3, (c + 1) % 3, (c + 2) % 3);
        m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1]
    };
    let det = (0..3).map(|c| m[0][c] * minor(0, c)).sum::<f64>();
    std::array::from_fn(|c| (0..3).map(|r| minor(r, c) * v[r]).sum::<f64>() / det)
}

/// Bóp eo ở mức `op.amount` trên lớp nền `base` của [`build_waist_base`]. Song song, vài trăm ms với ảnh 24 MP.
///
/// - `pixel(x, y)`: như khi dựng `base`.
///
/// Trả `None` khi mức bóp bằng 0, hoặc `base` không thuộc ảnh này.
pub fn reshape(op: &WaistOp, base: &Patch, pixel: impl Fn(usize, usize) -> [f32; 3] + Sync) -> Option<Patch> {
    let [width, height] = base.image.map(|v| v as usize);
    let frame = Frame::new(op, width, height)?;
    let squeeze = (op.amount / 100.0).clamp(0.0, 1.0) * MAX_WAIST_SQUEEZE;
    if squeeze.is_nan() || squeeze <= 0.0 {
        return None;
    }
    let ([x0, y0], [w, h]) = (base.origin.map(|v| v as usize), base.size.map(|v| v as usize));
    let alpha = |x: i64, y: i64| {
        let x = x.clamp(x0 as i64, (x0 + w - 1) as i64) as usize;
        let y = y.clamp(y0 as i64, (y0 + h - 1) as i64) as usize;
        base.texel(x, y).map_or(0.0, |t| t[3])
    };
    let read = |x: i64, y: i64| {
        pixel(
            x.clamp(0, width as i64 - 1) as usize,
            y.clamp(0, height as i64 - 1) as usize,
        )
    };
    let [ax, ay] = frame.axis;
    // Tìm màu thuần của người trong tầm này.
    let search = (frame.half * 0.12).clamp(4.0, 40.0) as i32;
    let texels = (0..w * h)
        .into_par_iter()
        .with_min_len(w)
        .map(|i| {
            let (x, y) = (x0 + i % w, y0 + i / w);
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let (u, v) = frame.local(px, py);
            let shift = frame.shift(u, v, squeeze);
            let cover = smoothstep(shift.abs() / 0.75);
            if cover <= 0.0 {
                return [f16::ZERO; 4];
            }
            let (sx, sy) = (px + shift * ax - 0.5, py + shift * ay - 0.5);
            let body = bilinear(&alpha, sx, sy);
            let [r, g, b, _] = base.texel(x, y).unwrap_or_default();
            let mut rgb = [r, g, b];
            if body > 0.0 {
                // Điểm ở mép đã lẫn màu nền cũ; mang nó sang chỗ mới sẽ thành viền sáng quanh người.
                let mut own = None;
                if body < SOLID {
                    own = (1..=search).flat_map(|d| [d as f32, -d as f32]).find_map(|d| {
                        let (x, y) = ((sx + d * ax).round() as i64, (sy + d * ay).round() as i64);
                        (alpha(x, y) >= SOLID).then(|| read(x, y))
                    });
                }
                let own = own.unwrap_or_else(|| sharp(&read, sx, sy));
                for (out, own) in rgb.iter_mut().zip(own) {
                    *out += (own - *out) * body;
                }
            }
            [rgb[0], rgb[1], rgb[2], cover].map(f16::from_f32)
        })
        .collect();
    Patch::new(base.image, base.origin, base.size, texels)
}

/// Mép người quanh eo không rõ (áo gần trùng màu nền, tóc, voan): kết quả của `base` nên được xem kỹ.
pub fn edge_is_unclear(op: &WaistOp, base: &Patch) -> bool {
    let [width, height] = base.image.map(|v| v as usize);
    Frame::new(op, width, height).is_some_and(|f| edge_width(&f, base) > DOUBT_WIDTH * f.half + DOUBT_PIXELS)
}

/// Bề rộng trung bình (px) của dải mép nhoè quanh người, ở phần eo bị co nhiều nhất.
fn edge_width(frame: &Frame, base: &Patch) -> f32 {
    let ([x0, y0], [w, h]) = (base.origin.map(|v| v as usize), base.size.map(|v| v as usize));
    let at = |x: usize, y: usize| base.texel(x, y).map_or(0.0, |t| t[3]);
    let (soft, crossings) = (y0..y0 + h)
        .into_par_iter()
        .map(|y| {
            let (mut soft, mut crossings) = (0u32, 0u32);
            for x in x0..x0 + w {
                let (u, v) = frame.local(x as f32 + 0.5, y as f32 + 0.5);
                if u.abs() > frame.half * 1.4 || v.abs() > frame.reach * 0.5 {
                    continue;
                }
                let a = at(x, y);
                soft += u32::from(a > 0.1 && a < 0.9);
                let side = a >= 0.5;
                crossings += u32::from(side != (at(x + 1, y) >= 0.5) || side != (at(x, y + 1) >= 0.5));
            }
            (soft, crossings)
        })
        .reduce(|| (0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    soft as f32 / crossings.max(1) as f32
}

/// Nội suy hai chiều tại `(x, y)`, số nguyên là tâm điểm ảnh.
#[inline]
fn bilinear(read: &impl Fn(i64, i64) -> f32, x: f32, y: f32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (x0, y0) = (x0 as i64, y0 as i64);
    let row = |y: i64| read(x0, y) * (1.0 - fx) + read(x0 + 1, y) * fx;
    row(y0) * (1.0 - fy) + row(y0 + 1) * fy
}

/// Nội suy bậc ba (Catmull–Rom) tại `(x, y)`: giữ vân vải nét hơn nội suy hai chiều. Kết quả không âm.
#[inline]
fn sharp(read: &impl Fn(i64, i64) -> [f32; 3], x: f32, y: f32) -> [f32; 3] {
    let weights = |t: f32| {
        let (t2, t3) = (t * t, t * t * t);
        [
            0.5 * (2.0 * t2 - t - t3),
            0.5 * (3.0 * t3 - 5.0 * t2 + 2.0),
            0.5 * (4.0 * t2 - 3.0 * t3 + t),
            0.5 * (t3 - t2),
        ]
    };
    let (x0, y0) = (x.floor(), y.floor());
    let (wx, wy) = (weights(x - x0), weights(y - y0));
    let mut out = [0.0f32; 3];
    for (j, wy) in wy.into_iter().enumerate() {
        for (i, wx) in wx.into_iter().enumerate() {
            let rgb = read(x0 as i64 + i as i64 - 1, y0 as i64 + j as i64 - 1);
            for (o, v) in out.iter_mut().zip(rgb) {
                *o += v * wx * wy;
            }
        }
    }
    out.map(|v| v.max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::convert::Infallible;

    const W: usize = 1200;
    const H: usize = 1000;
    const CENTER: f32 = 600.0;

    /// Nửa bề rộng hình nộm ở hàng `y`.
    fn half_width(y: f32) -> f32 {
        110.0 + 0.0006 * (y - 500.0).powi(2)
    }

    fn stripes(x: usize) -> f32 {
        if (x / 24).is_multiple_of(2) { 0.3 } else { 0.12 }
    }

    /// Hình nộm màu `body` trước tường kẻ sọc dọc.
    fn mannequin(body: [f32; 3]) -> impl Fn(usize, usize) -> [f32; 3] + Sync {
        move |x, y| {
            let inside = (half_width(y as f32) - (x as f32 + 0.5 - CENTER).abs() + 0.5).clamp(0.0, 1.0);
            body.map(|v| v * inside + stripes(x) * (1.0 - inside))
        }
    }

    fn op(amount: f32) -> WaistOp {
        WaistOp {
            from: [(CENTER - 110.0) / W as f32, 0.5],
            to: [(CENTER + 110.0) / W as f32, 0.5],
            amount,
            ..WaistOp::default()
        }
    }

    /// "Model" tách người: biết đúng hình nộm nhưng chỉ ở mức ô lưới, tuỳ khung đang xem.
    fn segment(op: &WaistOp) -> impl FnMut(&[[f32; 3]]) -> Result<Vec<f32>, Infallible> {
        let at = bounds(op, W, H).expect("khung");
        let extent = (at[2] - at[0]).max(at[3] - at[1]);
        let mut sides = vec![extent * CONTEXT, W as f32];
        move |_| {
            let view = View::new(&at, sides.pop().expect("hai lượt"), W, H);
            let n = PERSON_EDGE;
            let probability = |i: usize| {
                let x = view.x + ((i % n) as f32 + 0.5) * view.cell();
                let y = view.y + ((i / n) as f32 + 0.5) * view.cell();
                ((half_width(y) - (x - CENTER).abs()) / view.cell() / 3.0 + 0.5).clamp(0.0, 1.0)
            };
            Ok((0..n * n).map(probability).collect())
        }
    }

    type Filled = Result<Vec<[f32; 3]>, Infallible>;

    /// "Model" dựng nền: chép cột cùng pha của sọc từ hàng nền thật, tức dựng đúng tường.
    fn wall(op: &WaistOp) -> impl FnMut(&[[f32; 3]], &[bool]) -> Filled {
        let at = bounds(op, W, H).expect("khung");
        let extent = (at[2] - at[0]).max(at[3] - at[1]);
        let window = Window::around(&at, extent * CONTEXT, W, H);
        let look = Look::new(1.2);
        move |rgb, _| {
            let n = pa_ai::INPAINT_EDGE;
            let (x0, cell) = window.column();
            Ok((0..rgb.len())
                .map(|i| {
                    let x = (x0 + ((i % n) as f32 + 0.5) * cell).clamp(0.0, W as f32 - 1.0);
                    look.encode([stripes(x as usize); 3])
                })
                .collect())
        }
    }

    fn run(op: &WaistOp, body: [f32; 3]) -> (Patch, Patch) {
        let image = mannequin(body);
        let base = build_waist_base(op, (W, H), 1.2, &image, segment(op), wall(op))
            .expect("dựng")
            .expect("có người");
        let out = reshape(op, &base, &image).expect("bóp");
        (base, out)
    }

    /// Eo hẹp đi đúng mức, tường sau lưng vẫn thẳng, xa eo thì không đổi.
    #[test]
    fn the_waist_narrows_and_the_wall_stays_straight() {
        let body = [0.35, 0.03, 0.05];
        let image = mannequin(body);
        let (base, out) = run(&op(100.0), body);
        assert!(!edge_is_unclear(&op(100.0), &base));
        let after = |x: usize, y: usize| {
            let mut rgb = image(x, y);
            out.apply(x, y, &mut rgb);
            rgb
        };
        let width = |y: usize| (0..W).filter(|&x| after(x, y)[0] > 2.5 * after(x, y)[1]).count() as f32;
        assert!((width(500) / 220.0 - 0.88).abs() < 0.02, "{}", width(500) / 220.0);
        assert!((width(300) - 2.0 * half_width(300.0)).abs() < 3.0);
        for y in [440, 500, 560] {
            // Phần tường vừa lộ ra ở hàng hẹp nhất.
            let exposed = if y == 500 {
                vec![492, 495, 498, 702, 705, 707]
            } else {
                Vec::new()
            };
            for x in (380..480).chain(720..820).chain(exposed) {
                let (got, want) = (after(x, y)[1], stripes(x));
                // Cột ngay cạnh vạch sọc có thể lẫn hai màu do lưới của model.
                if x % 24 > 3 && x % 24 < 21 {
                    assert!((got - want).abs() < 0.03, "({x}, {y}): {got} thay vì {want}");
                }
            }
        }
        assert_eq!(after(600, 100), image(600, 100));
    }

    /// Áo gần trùng màu tường: vẫn ra kết quả nhưng báo là không chắc.
    #[test]
    fn look_alike_clothes_are_flagged() {
        let op = op(60.0);
        let image = mannequin([0.2; 3]);
        let plain = |x: usize, y: usize| image(x, y).map(|_| 0.2);
        let base = build_waist_base(&op, (W, H), 1.2, plain, segment(&op), wall(&op));
        let base = base.expect("dựng").expect("có người");
        assert!(edge_is_unclear(&op, &base));
    }

    /// Lượng co không gấp ảnh, đối xứng, và tắt hẳn ở biên.
    #[test]
    fn the_field_is_smooth_and_never_folds() {
        let frame = Frame::new(&op(100.0), W, H).expect("khung");
        for v in [-170.0, -60.0, 0.0, 90.0] {
            let source = |u: f32| u + frame.shift(u, v, MAX_WAIST_SQUEEZE);
            for i in -300..300 {
                let u = i as f32;
                assert!(source(u + 1.0) - source(u) > 0.5, "gấp ở {u}");
                assert!((source(u) + source(-u)).abs() < 1e-3);
            }
            assert_eq!(source(220.0), 220.0);
        }
        assert_eq!(frame.shift(100.0, frame.reach, MAX_WAIST_SQUEEZE), 0.0);
    }

    /// Không có người, đường eo hỏng, mức 0, model lỗi.
    #[test]
    fn nothing_to_do_and_errors() {
        let image = mannequin([0.3, 0.1, 0.1]);
        let nobody = |_: &[[f32; 3]]| Ok::<_, &str>(vec![0.0; PERSON_EDGE * PERSON_EDGE]);
        let fail = |_: &[[f32; 3]], _: &[bool]| Err("hỏng");
        assert_eq!(build_waist_base(&op(50.0), (W, H), 1.2, &image, nobody, fail), Ok(None));
        let everyone = |_: &[[f32; 3]]| Ok::<_, &str>(vec![1.0; PERSON_EDGE * PERSON_EDGE]);
        assert_eq!(
            build_waist_base(&op(50.0), (W, H), 1.2, &image, everyone, fail),
            Err("hỏng")
        );
        for bad in [[f32::NAN, 0.5], op(1.0).from] {
            let broken = WaistOp { to: bad, ..op(50.0) };
            assert_eq!(build_waist_base(&broken, (W, H), 1.2, &image, everyone, fail), Ok(None));
        }
        let (base, _) = run(&op(50.0), [0.3, 0.05, 0.05]);
        assert_eq!(reshape(&op(0.0), &base, &image), None);
        assert_eq!(reshape(&op(f32::NAN), &base, &image), None);
    }

    /// Đường eo nghiêng ở sát góc ảnh: không lỗi, miếng vá nằm trong ảnh.
    #[test]
    fn tilted_lines_near_the_border() {
        let op = WaistOp {
            from: [0.0, 0.05],
            to: [0.15, 0.12],
            amount: 80.0,
            ..WaistOp::default()
        };
        let everyone = |_: &[[f32; 3]]| Ok::<_, Infallible>(vec![1.0; PERSON_EDGE * PERSON_EDGE]);
        let same = |rgb: &[[f32; 3]], _: &[bool]| Ok(rgb.to_vec());
        let image = mannequin([0.3, 0.1, 0.1]);
        let base = build_waist_base(&op, (W, H), 1.2, &image, everyone, same).expect("dựng");
        let out = reshape(&op, &base.expect("có người"), &image).expect("bóp");
        assert_eq!(out.origin, [0, 0]);
    }
}
