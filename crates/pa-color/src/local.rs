//! Chỉnh từng vùng (05-pipeline-spec §2.1): làm sáng riêng người, làm dịu riêng nền hay trời, tô cọ chỗ muốn chỉnh.
//!
//! Một recipe có tối đa [`MAX_LOCAL_AREAS`] vùng ([`LocalArea`]). Tại mỗi điểm ảnh, mỗi vùng cho một **trọng số** 0..1,
//! tính theo thứ tự:
//!
//! 1. Hình của vùng ([`LocalShape`]): người (mask của AI), dải chuyển, hình tròn, hoặc trống (chỉ tô cọ).
//! 2. Đảo vùng nếu `invert` (người → nền).
//! 3. Các nét cọ theo thứ tự tô: nét thêm `w = max(w, s)`, nét bớt `w = w · (1 − s)`.
//!
//! Mọi chuỗi nét gộp lại đúng bằng `w = max(w₀ · giữ, thêm)`, nên chỉ cần hai số cho mỗi điểm của lưới nét cọ
//! ([`StrokeGrid`]), và kéo dải chuyển hay hình tròn không phải dựng lại lưới.
//!
//! Mức chỉnh của mọi vùng được **cộng** theo trọng số rồi áp một lần, sau cân bằng trắng, phơi sáng và
//! Highlights / Shadows, trước Whites / Blacks ([`LocalAdjust::apply`]).
//!
//! Preview tính lại y hệt bằng `gl-pipeline/src/local.ts` (lưới nét cọ) và `LOCAL_GLSL` (phần còn lại): đổi một bên là phải
//! đổi bên kia.

use crate::recipe::{CropRect, EditRecipe, LocalArea, LocalShape, LocalStroke};
use crate::tone::Engine;
use crate::zones::smoothstep;
use rayon::prelude::*;

/// Số vùng tối đa của một recipe; vùng thứ chín trở đi bị bỏ qua. Khớp `MAX_LOCAL_AREAS` trong `gl-pipeline`.
pub const MAX_LOCAL_AREAS: usize = 8;
/// Cạnh dài của lưới nét cọ (điểm).
const STROKE_EDGE: f32 = 1024.0;
/// Nét cọ đậm hoàn toàn tới chừng này phần bán kính, rồi tan dần ra mép.
const STROKE_CORE: f32 = 0.5;
/// Luminance của Rec.2020 tuyến tính, cùng số với `ZONES_GLSL`.
const LUMA: [f32; 3] = [0.262_700_2, 0.677_998_1, 0.059_301_7];
/// Mức xám trung tính, điểm đứng yên của Tương phản.
const MID_GRAY: f32 = 0.18;
/// Ấm/lạnh ở mức 100 nhân đỏ và chia lam chừng này (EV).
const WARMTH_EV: f32 = 0.35;
/// Tương phản ở mức 100 kéo giãn quanh mức xám thêm chừng này lần.
const CONTRAST_SLOPE: f32 = 0.5;
/// Tương phản thôi tăng khi cách mức xám xa hơn chừng này (EV), để vùng sáng không cháy thêm.
const CONTRAST_REACH: f32 = 3.0;

/// Viền ảnh ở mức 100 đổi sáng bốn góc chừng này (EV).
const VIGNETTE_EV: f32 = 2.0;
/// Viền bắt đầu từ chừng này phần đường từ tâm ra góc khung, và đậm hẳn ở góc.
const VIGNETTE_START: f32 = 0.3;

/// Mask người của một ảnh, do AI tìm: 255 = chắc chắn là người. Theo ảnh đã xoay đúng chiều và **chưa cắt**.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonMask {
    width: usize,
    height: usize,
    data: Vec<u8>,
}

impl PersonMask {
    /// `data`: một byte mỗi điểm, hàng trên cùng trước. `None` khi rỗng hoặc sai số điểm.
    pub fn new(width: usize, height: usize, data: Vec<u8>) -> Option<Self> {
        (width > 0 && height > 0 && width.checked_mul(height) == Some(data.len())).then_some(Self {
            width,
            height,
            data,
        })
    }

    /// Số cột.
    pub fn width(&self) -> usize {
        self.width
    }

    /// Số hàng.
    pub fn height(&self) -> usize {
        self.height
    }

    /// Một byte mỗi điểm, hàng trên cùng trước.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// Mức "là người" (0..1) tại toạ độ 0..1 của ảnh.
    fn sample(&self, uv: [f32; 2]) -> f32 {
        bilinear(self.width, self.height, uv, |i| [f32::from(self.data[i])])[0] / 255.0
    }
}

/// Nội suy song tuyến kẹp mép, tâm điểm ở `(x + ½) / rộng`, như `LINEAR` + `CLAMP_TO_EDGE` của GPU.
#[inline]
fn bilinear<const N: usize>(w: usize, h: usize, [u, v]: [f32; 2], at: impl Fn(usize) -> [f32; N]) -> [f32; N] {
    let gx = (u * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let gy = (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (gx as usize, gy as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (gx - x0 as f32, gy - y0 as f32);
    let [a, b, c, d] = [y0 * w + x0, y0 * w + x1, y1 * w + x0, y1 * w + x1].map(at);
    std::array::from_fn(|i| {
        let top = a[i] + (b[i] - a[i]) * fx;
        let bottom = c[i] + (d[i] - c[i]) * fx;
        top + (bottom - top) * fy
    })
}

/// Các nét cọ của một vùng đã vẽ ra lưới: mỗi điểm là `[giữ, thêm]` (xem đầu file).
#[derive(Debug, Clone)]
struct StrokeGrid {
    width: usize,
    height: usize,
    texels: Vec<[u8; 2]>,
}

impl StrokeGrid {
    /// Vẽ các nét lên lưới cạnh dài [`STROKE_EDGE`] của ảnh cỡ `width × height`. Song song theo hàng.
    fn new(strokes: &[LocalStroke], width: usize, height: usize) -> Self {
        let scale = STROKE_EDGE / width.max(height) as f32;
        let cells = |v: usize| ((v as f32 * scale).round() as usize).max(1);
        let (w, h) = (cells(width), cells(height));
        let long = w.max(h) as f32;
        let mut texels = vec![[255u8, 0u8]; w * h];
        texels.par_chunks_exact_mut(w).enumerate().for_each(|(y, out)| {
            let (mut keep, mut add) = (vec![1.0f32; w], vec![0.0f32; w]);
            let mut cover = vec![0.0f32; w];
            for stroke in strokes {
                cover.fill(0.0);
                if !cover_row(stroke, [w as f32, h as f32], long, y as f32 + 0.5, &mut cover) {
                    continue;
                }
                for ((keep, add), &s) in keep.iter_mut().zip(&mut add).zip(&cover) {
                    if stroke.erase {
                        *keep *= 1.0 - s;
                        *add *= 1.0 - s;
                    } else {
                        *add = add.max(s);
                    }
                }
            }
            let byte = |v: f32| (v * 255.0 + 0.5) as u8;
            for ((out, keep), add) in out.iter_mut().zip(keep).zip(add) {
                *out = [byte(keep), byte(add)];
            }
        });
        Self {
            width: w,
            height: h,
            texels,
        }
    }
}

/// Độ phủ của một nét trên hàng có tâm ở `y` (đơn vị điểm lưới). `false` khi nét không chạm hàng này.
fn cover_row(stroke: &LocalStroke, [w, h]: [f32; 2], long: f32, y: f32, cover: &mut [f32]) -> bool {
    let radius = stroke.radius * long;
    if radius.is_nan() || radius <= 0.0 {
        return false;
    }
    let mut touched = false;
    let place = |[x, y]: [f32; 2]| [x * w, y * h];
    for i in 0..stroke.points.len() {
        let b = place(stroke.points[i]);
        // Nét một điểm là một chấm.
        let a = place(stroke.points[i.saturating_sub(1)]);
        if y < a[1].min(b[1]) - radius || y > a[1].max(b[1]) + radius {
            continue;
        }
        touched = true;
        let from = (a[0].min(b[0]) - radius).floor().clamp(0.0, w) as usize;
        let to = (a[0].max(b[0]) + radius).ceil().clamp(0.0, w) as usize;
        let d = [b[0] - a[0], b[1] - a[1]];
        let len2 = d[0] * d[0] + d[1] * d[1];
        for (x, cover) in cover.iter_mut().enumerate().take(to).skip(from) {
            let p = [x as f32 + 0.5 - a[0], y - a[1]];
            let t = if len2 > 0.0 {
                ((p[0] * d[0] + p[1] * d[1]) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (dx, dy) = (p[0] - t * d[0], p[1] - t * d[1]);
            let distance = (dx * dx + dy * dy).sqrt() / radius;
            *cover = cover.max(1.0 - smoothstep([STROKE_CORE, 1.0], distance));
        }
    }
    touched
}

/// Hình của một vùng, đã đổi sang đơn vị cạnh dài.
#[derive(Debug, Clone)]
enum Shape<'a> {
    /// Chỉ có nét cọ.
    Empty,
    /// Người trong ảnh.
    Person(&'a PersonMask),
    /// `from` và hướng chia cho bình phương độ dài: tích vô hướng ra 0 ở đầu đậm, 1 ở đầu tắt.
    Linear { from: [f32; 2], dir: [f32; 2] },
    /// Tâm, nghịch đảo hai bán kính và chỗ bắt đầu tan (0..1).
    Radial {
        center: [f32; 2],
        inverse: [f32; 2],
        inner: f32,
    },
}

/// Một vùng đã dựng sẵn.
#[derive(Debug, Clone)]
struct Ready<'a> {
    shape: Shape<'a>,
    invert: bool,
    strokes: Option<StrokeGrid>,
    /// `[phơi sáng EV, tương phản, ấm/lạnh, độ màu]`, ba số sau ở -1..1.
    amount: [f32; 4],
}

impl Ready<'_> {
    /// Trọng số (0..1) tại toạ độ `uv` (0..1) của ảnh nguồn.
    fn weight(&self, uv: [f32; 2], aspect: [f32; 2]) -> f32 {
        let p = [uv[0] * aspect[0], uv[1] * aspect[1]];
        let base = match &self.shape {
            Shape::Empty => 0.0,
            Shape::Person(mask) => mask.sample(uv),
            Shape::Linear { from, dir } => {
                1.0 - smoothstep([0.0, 1.0], (p[0] - from[0]) * dir[0] + (p[1] - from[1]) * dir[1])
            }
            Shape::Radial { center, inverse, inner } => {
                let (dx, dy) = ((p[0] - center[0]) * inverse[0], (p[1] - center[1]) * inverse[1]);
                1.0 - smoothstep([*inner, 1.0], (dx * dx + dy * dy).sqrt())
            }
        };
        let base = if self.invert { 1.0 - base } else { base };
        match &self.strokes {
            Some(grid) => {
                let [keep, add] = bilinear(grid.width, grid.height, uv, |i| grid.texels[i].map(f32::from));
                (base * keep / 255.0).max(add / 255.0)
            }
            None => base,
        }
    }
}

/// Viền tối hoặc sáng theo khung đã cắt (05-pipeline-spec §2.2).
#[derive(Debug, Clone, Copy)]
struct Vignette {
    /// Mức đổi sáng ở góc khung (EV).
    ev: f32,
    /// Tâm khung, đơn vị cạnh dài.
    center: [f32; 2],
    /// Hai hàng của phép đổi độ lệch khỏi tâm sang toạ độ khung, dài 1 ở góc khung.
    rows: [[f32; 2]; 2],
}

impl Vignette {
    /// `None` khi mức bằng 0. `aspect`: cỡ ảnh chưa cắt theo đơn vị cạnh dài.
    fn new(amount: f32, crop: Option<CropRect>, aspect: [f32; 2]) -> Option<Self> {
        if amount == 0.0 {
            return None;
        }
        let CropRect { x, y, w, h, angle } = crop.unwrap_or_default();
        let (sin, cos) = angle.to_radians().sin_cos();
        // Nửa cạnh khung nhân căn hai: góc khung ở khoảng cách 1.
        let scale = |side: f32| std::f32::consts::SQRT_2 / side.max(1e-4);
        let (sx, sy) = (scale(w * aspect[0]), scale(h * aspect[1]));
        Some(Self {
            ev: (amount / 100.0).clamp(-1.0, 1.0) * VIGNETTE_EV,
            center: [(x + w / 2.0) * aspect[0], (y + h / 2.0) * aspect[1]],
            rows: [[cos * sx, -sin * sx], [sin * sy, cos * sy]],
        })
    }

    /// Mức đổi sáng (EV) tại `p` (đơn vị cạnh dài).
    fn ev_at(&self, p: [f32; 2]) -> f32 {
        let d = [p[0] - self.center[0], p[1] - self.center[1]];
        let [x, y] = self.rows.map(|r| r[0] * d[0] + r[1] * d[1]);
        self.ev * smoothstep([VIGNETTE_START, 1.0], (x * x + y * y).sqrt())
    }
}

/// Mọi vùng chỉnh của một recipe trên một ảnh, kèm viền ảnh, dựng sẵn để chạy từng điểm ảnh.
#[derive(Debug, Clone)]
pub struct LocalAdjust<'a> {
    areas: Vec<Ready<'a>>,
    vignette: Option<Vignette>,
    /// Đổi toạ độ 0..1 sang đơn vị cạnh dài.
    aspect: [f32; 2],
    /// Mức sáng mà phép làm sáng không đẩy quá (xem [`white_level`]).
    white: f32,
}

/// Mức tuyến tính ứng với cảm biến bão hoà sau phơi sáng `ev`: làm sáng một vùng tiến tới mức này chứ không vượt qua, nên
/// áo trắng, mây không mất chi tiết. Engine 1 chạm trắng ở mức 16 cố định.
fn white_level(engine: Engine, ev: f32) -> f32 {
    match engine {
        Engine::V1 => 16.0,
        Engine::V2 => ev.exp2().max(1.2),
    }
}

impl<'a> LocalAdjust<'a> {
    /// `None` khi recipe không có vùng nào làm đổi ảnh và không có viền.
    ///
    /// - `baseline_ev`: nền phơi sáng của ảnh (EV).
    /// - `person`: mask người; thiếu thì các vùng cần nó bị bỏ qua, nên bên gọi phải tự báo lỗi
    ///   ([`EditRecipe::needs_person_mask`]).
    /// - `(width, height)`: cỡ ảnh đã xoay đúng chiều, chưa cắt (px). Chỉ tỉ lệ hai cạnh là quan trọng.
    pub fn new(
        recipe: &EditRecipe,
        baseline_ev: f32,
        person: Option<&'a PersonMask>,
        (width, height): (usize, usize),
    ) -> Option<Self> {
        let long = width.max(height) as f32;
        let aspect = [width as f32 / long, height as f32 / long];
        let areas: Vec<Ready<'a>> = recipe
            .local_areas()
            .iter()
            .filter(|area| area.is_active())
            .filter_map(|area| ready(area, person, aspect, (width, height)))
            .collect();
        let vignette = Vignette::new(recipe.effects.vignette, recipe.crop, aspect);
        (!areas.is_empty() || vignette.is_some()).then(|| Self {
            areas,
            vignette,
            aspect,
            white: white_level(recipe.engine(), recipe.exposure_with_baseline(baseline_ev)),
        })
    }

    /// Chỉnh một điểm ảnh **Rec.2020 tuyến tính đã cân bằng trắng và phơi sáng** tại toạ độ ảnh nguồn `uv` (0..1).
    /// Hot path của bản xuất.
    #[inline]
    pub fn apply(&self, px: &mut [f32; 3], uv: [f32; 2]) {
        let mut amount = [0.0f32; 4];
        if let Some(vignette) = &self.vignette {
            amount[0] = vignette.ev_at([uv[0] * self.aspect[0], uv[1] * self.aspect[1]]);
        }
        for area in &self.areas {
            let w = area.weight(uv, self.aspect);
            for (sum, v) in amount.iter_mut().zip(area.amount) {
                *sum += w * v;
            }
        }
        if amount != [0.0; 4] {
            *px = adjust(*px, amount, self.white);
        }
    }
}

/// Dựng sẵn một vùng; `None` khi thiếu mask người.
fn ready<'a>(
    area: &LocalArea,
    person: Option<&'a PersonMask>,
    aspect: [f32; 2],
    (width, height): (usize, usize),
) -> Option<Ready<'a>> {
    let place = |[x, y]: [f32; 2]| [x * aspect[0], y * aspect[1]];
    let shape = match area.shape {
        LocalShape::Brush => Shape::Empty,
        LocalShape::Person => Shape::Person(person?),
        LocalShape::Linear { from, to } => {
            let (from, to) = (place(from), place(to));
            let d = [to[0] - from[0], to[1] - from[1]];
            let len2 = (d[0] * d[0] + d[1] * d[1]).max(1e-8);
            Shape::Linear {
                from,
                dir: [d[0] / len2, d[1] / len2],
            }
        }
        LocalShape::Radial {
            center,
            radius,
            feather,
        } => Shape::Radial {
            center: place(center),
            inverse: radius.map(|r| 1.0 / r.max(1e-4)),
            inner: 1.0 - feather.clamp(0.01, 1.0),
        },
    };
    let share = |v: f32| (v / 100.0).clamp(-1.0, 1.0);
    Some(Ready {
        shape,
        invert: area.invert,
        strokes: (!area.strokes.is_empty()).then(|| StrokeGrid::new(&area.strokes, width, height)),
        amount: [
            area.exposure.clamp(-4.0, 4.0),
            share(area.contrast),
            share(area.warmth),
            share(area.saturation),
        ],
    })
}

/// Áp `[phơi sáng EV, tương phản, ấm/lạnh, độ màu]` lên một điểm ảnh.
#[inline]
fn adjust(px: [f32; 3], [ev, contrast, warmth, saturation]: [f32; 4], white: f32) -> [f32; 3] {
    let luma = |c: [f32; 3]| LUMA[0] * c[0] + LUMA[1] * c[1] + LUMA[2] * c[2];
    let k = ev.exp2();
    let mut c = if k > 1.0 {
        // Nhân k ở vùng tối và vùng giữa, tiến dần tới mức trắng ở vùng sáng.
        px.map(|x| {
            if x > 0.0 {
                x.max(x * k / (1.0 + (k - 1.0) * x / white))
            } else {
                x * k
            }
        })
    } else {
        px.map(|x| x * k)
    };
    if contrast != 0.0 {
        let stops = (luma(c).max(1.0 / 16384.0) / MID_GRAY).log2();
        let gain = (contrast * CONTRAST_SLOPE * CONTRAST_REACH * (stops / CONTRAST_REACH).tanh()).exp2();
        c = c.map(|x| x * gain);
    }
    if warmth != 0.0 {
        let (r, b) = ((warmth * WARMTH_EV).exp2(), (-warmth * WARMTH_EV).exp2());
        // Giữ nguyên độ sáng của màu trung tính.
        let keep = 1.0 / luma([r, 1.0, b]);
        c = [c[0] * r * keep, c[1] * keep, c[2] * b * keep];
    }
    if saturation != 0.0 {
        let y = luma(c);
        c = c.map(|x| y + (x - y) * (1.0 + saturation));
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (usize, usize) = (600, 400);

    fn area(shape: LocalShape, exposure: f32) -> LocalArea {
        LocalArea {
            shape,
            exposure,
            ..LocalArea::default()
        }
    }

    fn recipe(areas: Vec<LocalArea>) -> EditRecipe {
        EditRecipe {
            local: areas,
            ..EditRecipe::default()
        }
    }

    fn stroke(erase: bool, radius: f32, points: &[[f32; 2]]) -> LocalStroke {
        LocalStroke {
            erase,
            radius,
            points: points.to_vec(),
        }
    }

    /// Trọng số của vùng đầu tiên tại `uv`.
    fn weight(area: LocalArea, person: Option<&PersonMask>, uv: [f32; 2]) -> f32 {
        let recipe = recipe(vec![area]);
        let local = LocalAdjust::new(&recipe, 1.2, person, SIZE).expect("có vùng");
        local.areas[0].weight(uv, local.aspect)
    }

    #[test]
    fn nothing_to_do_without_an_active_area() {
        for areas in [vec![], vec![area(LocalShape::Brush, 0.0)]] {
            assert!(LocalAdjust::new(&recipe(areas), 1.2, None, SIZE).is_none());
        }
        // Thiếu mask người thì bỏ qua vùng đó, và recipe báo là cần mask.
        let person = recipe(vec![area(LocalShape::Person, 1.0)]);
        assert!(person.needs_person_mask());
        assert!(LocalAdjust::new(&person, 1.2, None, SIZE).is_none());
    }

    /// Viền theo khung đã cắt và xoay: tâm khung giữ nguyên, bốn góc khung tối như nhau.
    #[test]
    fn vignette_follows_the_crop() {
        let mut r = recipe(vec![]);
        r.effects.vignette = -100.0;
        let at = |r: &EditRecipe, uv| {
            let mut px = [0.4f32; 3];
            LocalAdjust::new(r, 1.2, None, SIZE)
                .expect("có viền")
                .apply(&mut px, uv);
            px[0] / 0.4
        };
        assert_eq!(at(&r, [0.5, 0.5]), 1.0);
        for uv in [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]] {
            assert!((at(&r, uv) - 0.25).abs() < 1e-4);
        }
        // Khung nửa trái, xoay 90°: cạnh ngang của khung nằm dọc trên ảnh 600 × 400.
        r.crop = Some(CropRect {
            x: 0.1,
            y: 0.2,
            w: 0.4,
            h: 0.6,
            angle: 90.0,
        });
        assert_eq!(at(&r, [0.3, 0.5]), 1.0);
        for (sx, sy) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0)] {
            assert!((at(&r, [0.3 + sx * 120.0 / 600.0, 0.5 + sy * 120.0 / 400.0]) - 0.25).abs() < 1e-4);
        }
    }

    #[test]
    fn shapes_fade_from_full_to_none() {
        let linear = LocalShape::Linear {
            from: [0.5, 0.2],
            to: [0.5, 0.6],
        };
        let at = |y| weight(area(linear, 1.0), None, [0.1, y]);
        assert_eq!((at(0.0), at(0.2), at(0.7)), (1.0, 1.0, 0.0));
        assert!((at(0.4) - 0.5).abs() < 1e-3);

        // Bán kính theo cạnh dài: vùng tròn trên ảnh 3:2 vẫn tròn.
        let radial = LocalShape::Radial {
            center: [0.5, 0.5],
            radius: [0.2, 0.2],
            feather: 0.5,
        };
        let at = |u, v| weight(area(radial, 1.0), None, [u, v]);
        assert_eq!((at(0.5, 0.5), at(0.75, 0.5)), (1.0, 0.0));
        assert!((at(0.65, 0.5) - at(0.5, 0.725)).abs() < 1e-3);

        let mut outside = area(radial, 1.0);
        outside.invert = true;
        assert_eq!(weight(outside, None, [0.5, 0.5]), 0.0);
    }

    #[test]
    fn person_and_background_are_opposite() {
        let mask = PersonMask::new(2, 1, vec![255, 0]).expect("mask");
        let person = area(LocalShape::Person, 1.0);
        let background = LocalArea {
            invert: true,
            ..person.clone()
        };
        for u in [0.1, 0.5, 0.9] {
            let sum = weight(person.clone(), Some(&mask), [u, 0.5]) + weight(background.clone(), Some(&mask), [u, 0.5]);
            assert!((sum - 1.0).abs() < 1e-6);
        }
        assert_eq!(weight(person, Some(&mask), [0.1, 0.5]), 1.0);
        assert!(PersonMask::new(2, 2, vec![0]).is_none());
    }

    /// Nét sau đè nét trước: thêm, bớt rồi thêm lại.
    #[test]
    fn strokes_apply_in_order() {
        let line = [[0.2, 0.5], [0.8, 0.5]];
        let mut brush = area(LocalShape::Brush, 1.0);
        brush.strokes = vec![stroke(false, 0.05, &line)];
        assert_eq!(weight(brush.clone(), None, [0.5, 0.5]), 1.0);
        assert_eq!(weight(brush.clone(), None, [0.5, 0.7]), 0.0);
        // Mép mềm: giữa lõi và mép là nửa chừng.
        let edge = weight(brush.clone(), None, [0.5, 0.5 + 0.0375 * 1.5]);
        assert!((edge - 0.5).abs() < 0.05, "{edge}");

        brush.strokes.push(stroke(true, 0.05, &[[0.5, 0.5]]));
        assert_eq!(weight(brush.clone(), None, [0.5, 0.5]), 0.0);
        assert_eq!(weight(brush.clone(), None, [0.3, 0.5]), 1.0);
        brush.strokes.push(stroke(false, 0.02, &[[0.5, 0.5]]));
        assert_eq!(weight(brush, None, [0.5, 0.5]), 1.0);

        // Bớt khỏi một hình có sẵn.
        let mut sky = area(
            LocalShape::Linear {
                from: [0.5, 0.9],
                to: [0.5, 1.0],
            },
            1.0,
        );
        sky.strokes = vec![stroke(true, 0.05, &[[0.5, 0.3]])];
        assert_eq!(weight(sky.clone(), None, [0.5, 0.3]), 0.0);
        assert_eq!(weight(sky, None, [0.1, 0.3]), 1.0);
    }

    #[test]
    fn brightening_keeps_highlights_and_order() {
        let white = white_level(Engine::V2, 1.2);
        let up = |x: f32| adjust([x; 3], [1.0, 0.0, 0.0, 0.0], white)[0];
        // Vùng tối sáng gần đúng 1 EV, mức trắng đứng yên, thứ tự sáng tối giữ nguyên.
        assert!((up(0.01) / 0.01 - 2.0).abs() < 0.02);
        assert!((up(white) - white).abs() < 1e-5);
        let steps: Vec<f32> = (0..400).map(|i| up(i as f32 * 0.01)).collect();
        assert!(steps.windows(2).all(|w| w[1] > w[0]));
        assert_eq!(adjust([0.4; 3], [-1.0, 0.0, 0.0, 0.0], white), [0.2; 3]);
    }

    #[test]
    fn colour_sliders_keep_neutral_brightness() {
        let y = |c: [f32; 3]| c.iter().zip(LUMA).map(|(c, w)| c * w).sum::<f32>();
        let warm = adjust([0.3; 3], [0.0, 0.0, 1.0, 0.0], 2.0);
        assert!(warm[0] > warm[1] && warm[1] > warm[2]);
        assert!((y(warm) - 0.3).abs() < 1e-5);
        let gray = adjust([0.5, 0.2, 0.1], [0.0, 0.0, 0.0, -1.0], 2.0);
        assert!(gray.iter().all(|v| (v - gray[0]).abs() < 1e-6));
        // Tương phản: mức xám đứng yên, sáng thêm sáng, tối thêm tối, không đảo thứ tự ở cả hai đầu.
        for contrast in [-1.0, 1.0] {
            let at = |x: f32| adjust([x; 3], [0.0, contrast, 0.0, 0.0], 2.0)[0];
            assert!((at(MID_GRAY) - MID_GRAY).abs() < 1e-6);
            assert_eq!(at(0.5) > 0.5, contrast > 0.0);
            let steps: Vec<f32> = (1..400).map(|i| at(i as f32 * 0.02)).collect();
            assert!(steps.windows(2).all(|w| w[1] > w[0]));
        }
    }

    #[test]
    fn areas_add_up_and_extra_ones_are_ignored() {
        let everywhere = || LocalArea {
            invert: true,
            ..area(LocalShape::Brush, -0.25)
        };
        let run = |n: usize| {
            let r = recipe((0..n).map(|_| everywhere()).collect());
            let mut px = [0.4f32; 3];
            LocalAdjust::new(&r, 1.2, None, SIZE)
                .expect("có vùng")
                .apply(&mut px, [0.5, 0.5]);
            px[0]
        };
        assert!((run(2) - 0.4 * (-0.5f32).exp2()).abs() < 1e-6);
        assert_eq!(run(MAX_LOCAL_AREAS), run(MAX_LOCAL_AREAS + 3));
    }
}
