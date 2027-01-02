//! Mask mọi người trong ảnh, cho phần chỉnh riêng Người và Nền (05-pipeline-spec §2.1).
//!
//! Model tách người chỉ nhìn ảnh 256 × 256, nên chạy nhiều lượt: cả ảnh để biết người ở đâu, rồi từng khung quanh mỗi
//! cụm người hay mỗi khuôn mặt để lấy mép nét hơn. Mép của từng khung được làm sắc theo chính ảnh như khi bóp eo
//! ([`crate::waist`]), rồi các khung được ghép lại.

use crate::brush::Rect;
use crate::grid::LinearGrid;
use crate::inpaint::Look;
use crate::waist::{Mask, Person, View, sample_plane, smoothstep};
use pa_ai::PERSON_EDGE;
use pa_color::{PersonMask, SkinFace};
use rayon::prelude::*;

/// Phiên bản cách dựng mask người; đổi khi kết quả khác đi, để kết quả cũ trong cache bị dựng lại.
pub const PERSON_VERSION: u32 = 1;

/// Số khung chạy riêng tối đa của một ảnh.
const MAX_REGIONS: usize = 10;
/// Ô có xác suất trên mức này ở lượt cả ảnh được coi là có người.
const SEEN: f32 = 0.3;
/// Cụm không có ô nào đạt mức này bị coi là nhận nhầm (tường, khung cửa, vật nhòe ở tiền cảnh). Đo trên 19 ảnh cưới: cụm
/// người thật luôn lên tới 0,98, cụm nhầm hầu hết dưới 0,85; một cánh cửa tối lên tới 0,98 nên vẫn lọt. Người bị bỏ oan mà
/// thấy mặt thì vẫn được tìm lại nhờ khuôn mặt.
const SURE: f32 = 0.9;
/// Cụm nhỏ hơn chừng này ô là nhiễu.
const MIN_CELLS: usize = 24;
/// Khung rộng hơn cụm người chừng này lần, để model thấy cả nền quanh họ.
const MARGIN: f32 = 1.25;
/// Cạnh khung quanh một khuôn mặt, theo cỡ mặt: đủ đầu, vai và phần lớn thân.
const BODY: f32 = 7.0;
/// Tâm khung này nằm dưới tâm mặt chừng này lần cỡ mặt.
const BODY_DOWN: f32 = 2.0;
/// Khuôn mặt nằm trong một khung đã có, nhỏ hơn khung đó ít hơn chừng này lần, thì không cần khung riêng.
const ENOUGH: f32 = 1.7;
/// Khung tan dần vào khung bên cạnh trong phần này của cạnh.
const FADE: f32 = 0.08;

/// Mask mọi người trong ảnh, cùng cỡ với `grid`.
///
/// - `grid`: ảnh Rec.2020 tuyến tính đã xoay đúng chiều, chưa cắt, cạnh dài khoảng [`crate::GRID_EDGE`].
/// - `ev`: nền phơi sáng của ảnh (EV), để model thấy ảnh sáng như bình thường.
/// - `faces`: các khuôn mặt đã biết, mặt lớn trước; để trống cũng được, chỉ kém nét với người nhỏ trong ảnh.
/// - `segment(ảnh)`: xác suất là người trên lưới [`PERSON_EDGE`]², đầu vào sRGB 0..=1.
///
/// # Errors
/// Lỗi đầu tiên mà `segment` trả về.
pub fn build_person_mask<E>(
    grid: &LinearGrid,
    ev: f32,
    faces: &[SkinFace],
    mut segment: impl FnMut(&[[f32; 3]]) -> Result<Vec<f32>, E>,
) -> Result<PersonMask, E> {
    let (w, h) = (grid.width, grid.height);
    let look = Look::new(ev);
    let shown: Vec<[f32; 3]> = grid.rgb.par_iter().map(|&p| look.encode(p)).collect();
    let color = |x: usize, y: usize| shown[y * w + x];
    let mut run = |at: &Rect, side: f32| {
        let view = View::new(at, side, w, h);
        let seen = segment(&view.read(color, w, h))?;
        Ok(View { grid: seen, ..view })
    };

    let long = w.max(h) as f32;
    let mut whole = run(&[0.0, 0.0, w as f32, h as f32], long)?;
    let people = clusters(&mut whole.grid);
    let (mut sum, mut total) = (vec![0.0f32; w * h], vec![0.0f32; w * h]);
    for (at, side) in regions(&whole, people, faces, (w, h)) {
        let view = run(&at, side)?;
        let (origin, size) = view.pixels(w, h);
        let place = (view.x, view.y, view.side);
        let views = vec![whole.clone(), view.or(&whole)];
        let mask = Mask::refine(Person { views }, origin, size, color);
        sum.par_chunks_exact_mut(w)
            .zip(total.par_chunks_exact_mut(w))
            .enumerate()
            .skip(origin[1])
            .take(size[1])
            .for_each(|(y, (sum, total))| {
                for x in origin[0]..origin[0] + size[0] {
                    let weight = fade((x as f32 + 0.5, y as f32 + 0.5), place, (w, h));
                    sum[x] += weight * mask.alpha(x, y, color(x, y));
                    total[x] += weight;
                }
            });
    }
    let data = sum
        .par_iter()
        .zip(&total)
        .map(|(sum, total)| (sum / total.max(1.0) * 255.0 + 0.5) as u8)
        .collect();
    Ok(PersonMask::new(w, h, data).expect("mask bằng đúng cỡ lưới"))
}

/// Trọng số của một khung `(x, y, cạnh)` tại điểm `p`: 1 ở giữa, tan dần ra cạnh khung, trừ cạnh trùng mép ảnh.
fn fade((px, py): (f32, f32), (x, y, side): (f32, f32, f32), (w, h): (usize, usize)) -> f32 {
    let axis = |p: f32, from: f32, end: f32| {
        let low = if from <= 0.5 { 1.0 } else { (p - from) / (FADE * side) };
        let high = if from + side >= end - 0.5 {
            1.0
        } else {
            (from + side - p) / (FADE * side)
        };
        smoothstep(low) * smoothstep(high)
    };
    axis(px, x, w as f32) * axis(py, y, h as f32)
}

/// Những khung (hình bao, cạnh) cần chạy riêng: mỗi cụm người một khung, và mỗi khuôn mặt còn quá nhỏ trong khung đó.
fn regions(whole: &View, people: Vec<Rect>, faces: &[SkinFace], (w, h): (usize, usize)) -> Vec<(Rect, f32)> {
    let long = w.max(h) as f32;
    let mut found: Vec<(Rect, f32)> = people
        .into_iter()
        .map(|cells| {
            let at = [
                whole.x + cells[0] * whole.cell(),
                whole.y + cells[1] * whole.cell(),
                whole.x + cells[2] * whole.cell(),
                whole.y + cells[3] * whole.cell(),
            ];
            let side = (at[2] - at[0]).max(at[3] - at[1]) * MARGIN;
            (at, side.clamp(PERSON_EDGE as f32 / 4.0, long))
        })
        .collect();
    for face in faces {
        let (x, y, size) = (face.at[0] * w as f32, face.at[1] * h as f32, face.size * long);
        let side = (size * BODY).min(long);
        let covered = found.iter().any(|(at, s)| {
            let inside = x >= at[0] && x <= at[2] && y >= at[1] && y <= at[3];
            inside && *s <= side * ENOUGH
        });
        if !covered && side > 1.0 {
            let (cy, half) = (y + BODY_DOWN * size, side / 2.0);
            found.push(([x - half, cy - half, x + half, cy + half], side));
        }
    }
    found.truncate(MAX_REGIONS);
    found
}

/// Hình bao (theo ô) của các cụm ô liền nhau có người, cụm lớn trước. Cụm không đủ chắc ([`SURE`]) hay quá nhỏ bị xóa
/// khỏi `grid`, để nó không lọt lại vào mask qua khung của người đứng cạnh.
fn clusters(grid: &mut [f32]) -> Vec<Rect> {
    let n = PERSON_EDGE;
    let mut waiting: Vec<bool> = grid.iter().map(|&p| p > SEEN).collect();
    let mut found = Vec::new();
    let mut stack = Vec::new();
    for start in 0..waiting.len() {
        if !std::mem::take(&mut waiting[start]) {
            continue;
        }
        let mut at = [n, n, 0, 0];
        let mut cells = Vec::new();
        stack.push(start);
        while let Some(i) = stack.pop() {
            let (x, y) = (i % n, i / n);
            cells.push(i);
            at = [at[0].min(x), at[1].min(y), at[2].max(x + 1), at[3].max(y + 1)];
            let next = [
                (x > 0).then(|| i - 1),
                (x + 1 < n).then(|| i + 1),
                i.checked_sub(n),
                (y + 1 < n).then(|| i + n),
            ];
            for i in next.into_iter().flatten() {
                if std::mem::take(&mut waiting[i]) {
                    stack.push(i);
                }
            }
        }
        if cells.len() >= MIN_CELLS && cells.iter().any(|&i| grid[i] >= SURE) {
            found.push((cells.len(), at.map(|v| v as f32)));
        } else {
            cells.iter().for_each(|&i| grid[i] = 0.0);
        }
    }
    found.sort_by_key(|(count, _)| std::cmp::Reverse(*count));
    found.into_iter().map(|(_, at)| at).collect()
}

/// Trung bình của mask trên cả ảnh (0..=1): gần 0 là không tìm thấy ai.
pub fn person_share(mask: &PersonMask) -> f32 {
    let sum: u64 = mask.data().par_iter().map(|&v| u64::from(v)).sum();
    sum as f32 / 255.0 / mask.data().len() as f32
}

impl View {
    /// Lấy thêm những chỗ `other` chắc hơn khung này: nhìn gần thì mép nét nhưng hay bỏ sót quần áo ở xa mặt, nhìn cả ảnh
    /// thì ngược lại.
    fn or(mut self, other: &Self) -> Self {
        let n = PERSON_EDGE;
        for (i, p) in self.grid.iter_mut().enumerate() {
            let at = |k: usize, from: f32, start: f32| {
                (from + (k as f32 + 0.5) * self.side / n as f32 - start) / other.cell() - 0.5
            };
            let (x, y) = (at(i % n, self.x, other.x), at(i / n, self.y, other.y));
            *p = p.max(sample_plane(&other.grid, n, n, x, y));
        }
        self
    }

    /// Phần khung nằm trong ảnh, tính bằng điểm: góc, kích thước.
    fn pixels(&self, width: usize, height: usize) -> ([usize; 2], [usize; 2]) {
        let span = |from: f32, n: usize| {
            let a = (from.floor().max(0.0) as usize).min(n - 1);
            let b = ((from + self.side).ceil() as usize).clamp(a + 1, n);
            (a, b - a)
        };
        let ((x, w), (y, h)) = (span(self.x, width), span(self.y, height));
        ([x, y], [w, h])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ảnh xám có các hình chữ nhật sáng là "người"; model giả nhận ra chúng theo màu.
    fn scene(w: usize, h: usize, people: &[[usize; 4]]) -> LinearGrid {
        let inside = |x: usize, y: usize| people.iter().any(|p| x >= p[0] && y >= p[1] && x < p[2] && y < p[3]);
        LinearGrid {
            width: w,
            height: h,
            rgb: (0..w * h)
                .map(|i| {
                    if inside(i % w, i / w) {
                        [0.6, 0.3, 0.2]
                    } else {
                        [0.05; 3]
                    }
                })
                .collect(),
        }
    }

    fn by_color(rgb: &[[f32; 3]]) -> Result<Vec<f32>, ()> {
        Ok(rgb
            .iter()
            .map(|p| ((p[0] - p[2]) * 6.0 - 0.5).clamp(0.0, 1.0))
            .collect())
    }

    #[test]
    fn finds_everyone_with_sharp_edges() {
        let grid = scene(900, 600, &[[100, 150, 220, 600], [600, 200, 700, 520]]);
        let mask = build_person_mask(&grid, 0.0, &[], by_color).expect("mask");
        assert_eq!((mask.width(), mask.height()), (900, 600));
        let at = |x: usize, y: usize| mask.data()[y * 900 + x];
        for (x, y) in [(160, 400), (650, 350), (110, 590)] {
            assert!(at(x, y) > 250, "({x},{y}) {}", at(x, y));
        }
        for (x, y) in [(400, 300), (20, 20), (880, 590), (90, 400), (230, 400)] {
            assert!(at(x, y) < 5, "({x},{y}) {}", at(x, y));
        }
        let share = person_share(&mask);
        let expected = (120.0 * 450.0 + 100.0 * 320.0) / (900.0 * 600.0);
        assert!((share - expected).abs() < 0.01, "{share} {expected}");
    }

    #[test]
    fn empty_photos_give_an_empty_mask() {
        let mut runs = 0;
        let mask = build_person_mask(&scene(300, 200, &[]), 0.0, &[], |rgb| {
            runs += 1;
            by_color(rgb)
        });
        assert_eq!((person_share(&mask.expect("mask")), runs), (0.0, 1));
        let failed = build_person_mask(&scene(300, 200, &[]), 0.0, &[], |_| Err("hỏng"));
        assert_eq!(failed, Err("hỏng"));
    }

    /// Chỗ model chỉ ngờ ngợ là người thì bỏ, kể cả khi nằm trong khung của người đứng cạnh.
    #[test]
    fn doubtful_places_are_dropped() {
        let mut grid = scene(600, 600, &[[200, 100, 320, 560]]);
        for y in 200..400 {
            for x in 345..385 {
                grid.rgb[y * 600 + x] = [0.3, 0.2, 0.2];
            }
        }
        // Chỉ lượt đầu (cả ảnh) ngờ ngợ vệt bên cạnh; nhìn gần thì model không thấy nữa.
        let mut whole = true;
        let mask = build_person_mask(&grid, 0.0, &[], |rgb| {
            let doubt = if std::mem::take(&mut whole) { 0.6 } else { 0.0 };
            let score = |p: &[f32; 3]| match p[0] - p[2] {
                d if d > 0.25 => 1.0,
                d if d > 0.05 => doubt,
                _ => 0.0,
            };
            Ok::<_, ()>(rgb.iter().map(score).collect())
        })
        .expect("mask");
        let at = |x: usize, y: usize| mask.data()[y * mask.width() + x];
        assert!(at(260, 300) > 250, "{}", at(260, 300));
        assert!(at(365, 300) < 5, "{}", at(365, 300));
    }

    /// Mặt nhỏ trong một cụm đông người có khung riêng; mặt đã đủ lớn thì không.
    #[test]
    fn small_faces_get_their_own_view() {
        let grid = scene(1000, 1000, &[[100, 300, 900, 1000]]);
        let count = |size: f32| {
            let faces = [SkinFace { at: [0.5, 0.4], size }];
            let mut runs = 0;
            let done = build_person_mask(&grid, 0.0, &faces, |rgb| {
                runs += 1;
                by_color(rgb)
            });
            assert!(done.is_ok());
            runs
        };
        assert_eq!((count(0.04), count(0.2)), (3, 2));
    }
}
