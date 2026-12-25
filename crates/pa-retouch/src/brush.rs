//! Từ nét cọ của người dùng tới vùng cần xoá, tính bằng điểm ảnh của ảnh gốc.
//!
//! Các nét chạm nhau (hoặc gần nhau) được gom thành một vùng và dựng lại cùng lúc; những vùng xa nhau được dựng
//! riêng, mỗi vùng có khung hình vừa với nó. Vùng xoá rộng hơn nét cọ một chút: bóng và viền nhoè của vật thường
//! lọt ra ngoài nét tô, mà còn sót lại là model dựng lại đúng cái vật vừa xoá.

use pa_color::{BrushStroke, InpaintOp};
use rayon::prelude::*;

/// Nới vùng xoá thêm chừng này lần cạnh của vùng.
const GROW: f32 = 0.07;
/// Nới thêm tối thiểu, theo tỉ lệ cạnh dài của ảnh.
const GROW_MIN: f32 = 0.002;
/// Nới thêm tối đa, theo tỉ lệ cạnh dài của ảnh.
const GROW_MAX: f32 = 0.016;
/// Phần ngoài cùng của dải nới dành cho viền mềm.
const FEATHER: f32 = 0.4;
/// Viền mềm hẹp nhất (px).
const MIN_FEATHER: f32 = 2.0;

/// Hình chữ nhật `[trái, trên, phải, dưới]` (px), hai cạnh cuối không tính.
pub(crate) type Rect = [f32; 4];

/// Hai hình chữ nhật có phần chung.
pub(crate) fn overlaps(a: &Rect, b: &Rect) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// Nới hình chữ nhật ra mọi phía `by` px.
pub(crate) fn grown(r: &Rect, by: f32) -> Rect {
    [r[0] - by, r[1] - by, r[2] + by, r[3] + by]
}

fn union(a: &Rect, b: &Rect) -> Rect {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// Một nét cọ tính bằng px.
#[derive(Debug, Clone)]
struct Stroke {
    points: Vec<[f32; 2]>,
    radius: f32,
    fill: bool,
}

/// Một vùng cần xoá: các nét gần nhau.
#[derive(Debug, Clone)]
pub(crate) struct Area {
    strokes: Vec<Stroke>,
    /// Hình bao của các nét, chưa nới.
    pub bounds: Rect,
    /// Độ nới (px).
    pub margin: f32,
}

/// Vùng xoá tô ra điểm ảnh, trong khung `origin` + `size`.
pub(crate) struct Raster {
    /// Góc trên trái trong ảnh (px).
    pub origin: [usize; 2],
    /// Rộng, cao (px).
    pub size: [usize; 2],
    /// Khoảng cách (px) tới mép ngoài của vùng đã nới: âm là ở trong.
    distance: Vec<f32>,
    feather: f32,
}

impl Area {
    /// Các vùng xoá của `op` trên ảnh `width × height` (px). Nét không có điểm hợp lệ thì bỏ qua.
    pub fn split(op: &InpaintOp, width: usize, height: usize) -> Vec<Self> {
        let long = width.max(height) as f32;
        let mut areas: Vec<Self> = Vec::new();
        for stroke in op
            .strokes
            .iter()
            .filter_map(|s| to_pixels(s, width as f32, height as f32))
        {
            let mut merged = Self::around(vec![stroke], long);
            // Vùng mới có thể nối nhiều vùng cũ lại với nhau, và lớn lên thì chạm thêm vùng khác.
            while let Some(i) = areas.iter().position(|a| {
                overlaps(
                    &grown(&a.bounds, a.margin + merged.margin),
                    &grown(&merged.bounds, a.margin + merged.margin),
                )
            }) {
                let mut strokes = areas.swap_remove(i).strokes;
                strokes.append(&mut merged.strokes);
                merged = Self::around(strokes, long);
            }
            areas.push(merged);
        }
        // Từ trên xuống, trái sang phải: kết quả không phụ thuộc thứ tự tô.
        areas.sort_by(|a, b| {
            a.bounds[1]
                .total_cmp(&b.bounds[1])
                .then(a.bounds[0].total_cmp(&b.bounds[0]))
        });
        areas
    }

    fn around(strokes: Vec<Stroke>, long: f32) -> Self {
        let bounds = strokes
            .iter()
            .flat_map(|s| {
                s.points
                    .iter()
                    .map(|&[x, y]| [x - s.radius, y - s.radius, x + s.radius, y + s.radius])
            })
            .reduce(|a, b| union(&a, &b))
            .unwrap_or_default();
        let size = (bounds[2] - bounds[0]).max(bounds[3] - bounds[1]);
        Self {
            strokes,
            bounds,
            margin: (GROW * size + GROW_MIN * long)
                .min(GROW_MAX * long)
                .max(MIN_FEATHER + 1.0),
        }
    }

    /// Cạnh lớn của vùng đã nới (px).
    pub fn extent(&self) -> f32 {
        let r = grown(&self.bounds, self.margin);
        (r[2] - r[0]).max(r[3] - r[1])
    }

    /// Tô vùng đã nới thêm `scale` lần độ nới, cắt theo ảnh `width × height`; `None` khi vùng nằm ngoài ảnh.
    pub fn raster(&self, width: usize, height: usize, scale: f32) -> Option<Raster> {
        let margin = self.margin * scale;
        let r = grown(&self.bounds, margin);
        let low = |v: f32| v.floor().max(0.0) as usize;
        let (x0, y0) = (low(r[0]), low(r[1]));
        let (x1, y1) = (
            (r[2].ceil().max(0.0) as usize).min(width),
            (r[3].ceil().max(0.0) as usize).min(height),
        );
        if x0 >= x1 || y0 >= y1 {
            return None;
        }
        let (w, h) = (x1 - x0, y1 - y0);
        let mut distance = vec![f32::INFINITY; w * h];
        distance.par_chunks_exact_mut(w).enumerate().for_each(|(row, out)| {
            let y = (y0 + row) as f32 + 0.5;
            for s in &self.strokes {
                s.scan(y, x0 as f32 + 0.5, s.radius + margin, out);
            }
        });
        Some(Raster {
            origin: [x0, y0],
            size: [w, h],
            distance,
            feather: (margin * FEATHER).max(MIN_FEATHER),
        })
    }
}

impl Stroke {
    /// Hạ `out` xuống khoảng cách tới mép nét (đã nới thành bán kính `reach`) trên hàng `y`; `out[0]` ở hoành độ
    /// `x0`.
    fn scan(&self, y: f32, x0: f32, reach: f32, out: &mut [f32]) {
        let n = self.points.len();
        let segments = if self.fill { n } else { n.saturating_sub(1).max(1) };
        let mut crossings = Vec::new();
        for i in 0..segments {
            let (a, b) = (self.points[i], self.points[(i + 1) % n]);
            if self.fill && (a[1] <= y) != (b[1] <= y) {
                crossings.push(a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
            }
            if y < a[1].min(b[1]) - reach || y > a[1].max(b[1]) + reach {
                continue;
            }
            let clip = |x: f32| (x - x0).clamp(0.0, out.len() as f32) as usize;
            let (from, to) = (
                clip((a[0].min(b[0]) - reach).floor()),
                clip((a[0].max(b[0]) + reach).ceil() + 1.0),
            );
            let d = [b[0] - a[0], b[1] - a[1]];
            let len2 = (d[0] * d[0] + d[1] * d[1]).max(1e-9);
            for (k, out) in out.iter_mut().enumerate().take(to).skip(from) {
                let p = [x0 + k as f32 - a[0], y - a[1]];
                let t = ((p[0] * d[0] + p[1] * d[1]) / len2).clamp(0.0, 1.0);
                *out = out.min((p[0] - t * d[0]).hypot(p[1] - t * d[1]) - reach);
            }
        }
        crossings.sort_by(f32::total_cmp);
        for pair in crossings.as_chunks::<2>().0 {
            for (k, out) in out.iter_mut().enumerate() {
                let x = x0 + k as f32;
                if x >= pair[0] && x <= pair[1] {
                    *out = -reach;
                }
            }
        }
    }
}

impl Raster {
    /// Khoảng cách tới mép ngoài vùng xoá tại điểm `(x, y)` của ảnh (px, âm là ở trong).
    #[inline]
    pub fn distance(&self, x: usize, y: usize) -> f32 {
        let (dx, dy) = (x.wrapping_sub(self.origin[0]), y.wrapping_sub(self.origin[1]));
        if dx >= self.size[0] || dy >= self.size[1] {
            return f32::INFINITY;
        }
        self.distance[dy * self.size[0] + dx]
    }

    /// Độ che phủ 0..=1 của miếng vá tại điểm `(x, y)`: 1 ở trong, giảm êm về 0 ở mép ngoài.
    #[inline]
    pub fn cover(&self, x: usize, y: usize) -> f32 {
        let t = (-self.distance(x, y) / self.feather).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

/// Nét cọ đổi sang px, bỏ điểm hỏng; `None` khi không còn điểm nào.
fn to_pixels(s: &BrushStroke, width: f32, height: f32) -> Option<Stroke> {
    let points: Vec<_> = s
        .points
        .iter()
        .filter(|p| p.iter().all(|v| v.is_finite()))
        .map(|&[x, y]| [x * width, y * height])
        .collect();
    let radius = s.radius * width.max(height);
    (!points.is_empty() && radius.is_finite() && radius > 0.0).then_some(Stroke {
        radius: radius.max(1.0),
        fill: s.fill && points.len() > 2,
        points,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(radius: f32, fill: bool, points: &[[f32; 2]]) -> BrushStroke {
        BrushStroke {
            radius,
            fill,
            points: points.to_vec(),
        }
    }

    fn op(strokes: Vec<BrushStroke>) -> InpaintOp {
        InpaintOp {
            strokes,
            ..InpaintOp::default()
        }
    }

    /// Nét chạm nhau thành một vùng, nét ở xa thành vùng riêng; điểm hỏng bị bỏ.
    #[test]
    fn strokes_are_grouped_by_distance() {
        let near = op(vec![
            stroke(0.02, false, &[[0.2, 0.2]]),
            stroke(0.02, false, &[[0.8, 0.8]]),
            stroke(0.02, false, &[[0.22, 0.2], [0.25, 0.2]]),
            stroke(0.02, false, &[[f32::NAN, 0.2]]),
            stroke(0.0, false, &[[0.5, 0.5]]),
        ]);
        let areas = Area::split(&near, 1000, 1000);
        assert_eq!(areas.len(), 2);
        assert_eq!((areas[0].strokes.len(), areas[1].strokes.len()), (2, 1));
    }

    /// Nét thẳng tô đúng bề rộng (cộng độ nới), viền mềm nằm ngoài nét cọ.
    #[test]
    fn a_line_covers_its_width() {
        let areas = Area::split(&op(vec![stroke(0.02, false, &[[0.2, 0.5], [0.8, 0.5]])]), 1000, 600);
        let a = &areas[0];
        let r = a.raster(1000, 600, 1.0).expect("trong ảnh");
        assert_eq!(r.cover(500, 300), 1.0);
        assert_eq!(r.cover(500, 319), 1.0, "mép nét cọ vẫn che kín");
        assert_eq!(r.cover(500, 321 + a.margin as usize), 0.0);
        assert_eq!(r.cover(100, 300), 0.0);
        let edge = r.cover(500, (320.0 + a.margin * 0.8) as usize);
        assert!(edge > 0.0 && edge < 1.0, "{edge}");
    }

    /// Nét khoanh tròn chọn cả bên trong; không khoanh thì chỉ chọn đường viền.
    #[test]
    fn a_closed_loop_selects_its_inside() {
        let square = [[0.3, 0.3], [0.7, 0.3], [0.7, 0.7], [0.3, 0.7], [0.3, 0.32]];
        for (fill, inside) in [(true, 1.0), (false, 0.0)] {
            let area = &Area::split(&op(vec![stroke(0.01, fill, &square)]), 800, 800)[0];
            let r = area.raster(800, 800, 1.0).expect("trong ảnh");
            assert_eq!(r.cover(400, 400), inside);
            assert_eq!(r.cover(240, 400), 1.0);
            assert_eq!(r.cover(100, 400), 0.0);
        }
    }

    /// Nét thò ra ngoài ảnh bị cắt theo ảnh; nét ở hẳn bên ngoài thì không có gì để tô.
    #[test]
    fn areas_are_clipped_to_the_image() {
        let edge = &Area::split(&op(vec![stroke(0.05, false, &[[0.0, 0.0]])]), 400, 300)[0];
        assert_eq!(edge.raster(400, 300, 1.0).expect("góc").origin, [0, 0]);
        let out = &Area::split(&op(vec![stroke(0.05, false, &[[1.5, 0.5]])]), 400, 300)[0];
        assert!(out.raster(400, 300, 1.0).is_none());
    }
}
