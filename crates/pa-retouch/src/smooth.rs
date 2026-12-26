//! Thuật toán làm mịn da: tách lớp theo cỡ khuôn mặt, chỉ bỏ những gì thợ sửa ảnh cũng sẽ bỏ.
//!
//! Làm việc trên `log2` của màu tuyến tính, nên phép sửa giống nhau ở chỗ sáng lẫn chỗ tối. Mọi bán kính tính theo
//! bề rộng mặt, và mọi phép lọc chỉ nhìn các điểm trong mask da, nên tóc, áo hay nền không lem vào da.
//!
//! 1. **Loang sáng tối** (cỡ nốt mụn tới vệt thâm): guided filter tự dẫn cho ra lớp nền `base`; phần chênh giữa nó
//!    và ảnh đã lọc nhẹ `lo` là thứ cần bỏ. Chênh lớn (nếp cằm, viền mũi, nốt ruồi đậm) thì được trả lại dần.
//! 2. **Vân da** (nhỏ hơn `lo`): chỉ giảm [`FINE`], để da còn là da chứ không thành nhựa.
//! 3. **Loang màu**: tỉ lệ R/G và B/G được kéo về trung bình quanh nó. Má hồng rộng hơn bán kính nên còn nguyên.
//!
//! Ảnh nhiều người: mặt được chia nhóm theo cỡ, mỗi nhóm tính một lần, rồi trộn theo khoảng cách tới các mặt.

use crate::blur::{Blur, Window};
use crate::grid::LinearGrid;
use crate::mask::skin_mask;
use pa_ai::Face;
use pa_color::{SkinFace, SkinMap, luminance_row};
use rayon::prelude::*;
use std::ops::Range;

/// Phiên bản thuật toán, có trong tên file cache: đổi cách tính thì tăng số để bản đồ cũ được dựng lại.
pub const MAP_VERSION: u32 = 2;

/// Sàn của giá trị tuyến tính trước khi lấy `log2` (2⁻¹³): dưới mức này chỉ còn nhiễu.
const FLOOR: f32 = 1.0 / 8192.0;
/// Trọng số của điểm ngoài da: đủ để không chia cho 0, không đủ để ảnh hưởng tới da.
const OUTSIDE: f32 = 1e-4;

/// Độ lệch chuẩn của phép lọc nhẹ, theo bề rộng mặt.
const LIGHT_SIGMA: f32 = 0.009;
/// Bán kính guided filter, theo bề rộng mặt.
const GUIDED_RADIUS: f32 = 0.06;
/// Chênh sáng dưới mức này trong cửa sổ coi là loang, trên thì là khối của khuôn mặt (EV).
const GUIDED_EPS: f32 = 0.19;
/// Chênh lớn hơn cỡ này được coi là chi tiết thật và trả lại dần (EV).
const DETAIL: f32 = 0.4;
/// Phần vân da bị giảm.
const FINE: f32 = 0.4;
/// Vân da chỉ giảm tới mức này (EV): đốm sáng của mồ hôi, kim tuyến không bị xoá.
const FINE_LIMIT: f32 = 0.2;
/// Bán kính san màu, theo bề rộng mặt.
const COLOR_RADIUS: f32 = 0.035;
/// Như [`DETAIL`], cho tỉ lệ màu (EV).
const COLOR_DETAIL: f32 = 0.22;

/// Hai mặt chênh cỡ quá tỉ lệ này thì khác nhóm.
const GROUP_RATIO: f32 = 1.6;
/// Số nhóm tối đa; mặt nhỏ hơn nữa vào nhóm cuối.
const MAX_GROUPS: usize = 4;
/// Mặt hẹp hơn mức này trên lưới thì không có gì để làm mịn (điểm).
const MIN_FACE: f32 = 12.0;

/// Dựng bản đồ da của một ảnh ở độ mạnh tối đa.
///
/// - `grid`: ảnh làm việc thu về [`crate::GRID_EDGE`].
/// - `faces`: mọi mặt trong ảnh (toạ độ chuẩn hoá).
/// - `probability(u, v)`: xác suất da tại toạ độ chuẩn hoá, xem `pa_ai::SkinCoverage::at`.
///
/// Bản đồ mang theo các mặt đủ lớn để làm mịn, để chỉnh được riêng từng người.
///
/// Trả [`SkinMap::neutral`] khi ảnh không có mặt nào đủ lớn hoặc không thấy da.
pub fn build_skin_map(grid: &LinearGrid, faces: &[Face], probability: impl Fn(f32, f32) -> f32 + Sync) -> SkinMap {
    let groups = group_faces(faces, grid);
    if groups.is_empty() {
        return SkinMap::neutral();
    }
    let mask = skin_mask(grid.width, grid.height, faces, probability);
    let Some(area) = Area::of(&mask, grid.width) else {
        return SkinMap::neutral();
    };
    let layers = Layers::new(grid, &mask, &area);
    let mut blur = Blur::new(area.width(), area.height());
    let mut total = vec![[0.0f32; 3]; layers.mask.len()];
    for (i, group) in groups.iter().enumerate() {
        let change = layers.change(group.width, &mut blur);
        let shares = (groups.len() > 1).then(|| shares(&groups, i, &area));
        total.par_iter_mut().enumerate().for_each(|(at, sum)| {
            let share = shares.as_ref().map_or(1.0, |s| s[at]);
            for (s, plane) in sum.iter_mut().zip(&change) {
                *s += plane[at] * share;
            }
        });
    }
    let mut texels = vec![SkinMap::encode([0.0; 3]); grid.width * grid.height];
    let width = area.width();
    texels[area.rows.start * grid.width..area.rows.end * grid.width]
        .par_chunks_exact_mut(grid.width)
        .enumerate()
        .for_each(|(y, row)| {
            for (x, texel) in row[area.columns.clone()].iter_mut().enumerate() {
                let at = y * width + x;
                *texel = SkinMap::encode(total[at].map(|v| v * layers.mask[at]));
            }
        });
    SkinMap::new(grid.width, grid.height, texels)
        .expect("số điểm bằng đúng lưới")
        .with_faces(owners(faces, grid))
}

/// Các mặt đủ lớn để làm mịn, mặt lớn trước.
fn owners(faces: &[Face], grid: &LinearGrid) -> Vec<SkinFace> {
    let (w, h) = (grid.width as f32, grid.height as f32);
    let mut found: Vec<SkinFace> = faces
        .iter()
        .filter(|f| f.bbox[2] * w >= MIN_FACE)
        .map(|f| {
            let [x, y, fw, fh] = f.bbox;
            SkinFace {
                at: [x + fw / 2.0, y + fh / 2.0],
                size: (fw * w * fh * h).sqrt() / w.max(h),
            }
        })
        .collect();
    found.sort_by(|a, b| b.size.total_cmp(&a.size));
    found
}

/// Khung chữ nhật nhỏ nhất chứa hết da: phần còn lại của ảnh không phải tính.
struct Area {
    columns: Range<usize>,
    rows: Range<usize>,
}

impl Area {
    /// `None` khi mask toàn 0.
    fn of(mask: &[f32], width: usize) -> Option<Self> {
        let used = |row: &[f32]| {
            let first = row.iter().position(|&m| m > 0.0)?;
            let last = row.iter().rposition(|&m| m > 0.0)?;
            Some((first, last + 1))
        };
        let spans: Vec<_> = mask.par_chunks_exact(width).map(used).collect();
        let first = spans.iter().position(Option::is_some)?;
        let last = spans.iter().rposition(Option::is_some)?;
        let found = spans.iter().flatten();
        let (from, to) = found.fold((width, 0), |(a, b), &(x, y)| (a.min(x), b.max(y)));
        Some(Self {
            columns: from..to,
            rows: first..last + 1,
        })
    }

    fn width(&self) -> usize {
        self.columns.len()
    }

    fn height(&self) -> usize {
        self.rows.len()
    }
}

/// Các mặt gần cùng cỡ, tính chung một lần.
struct Group {
    /// Bề rộng mặt đại diện (điểm lưới).
    width: f32,
    /// Tâm (điểm lưới) và bề rộng từng mặt.
    faces: Vec<([f32; 2], f32)>,
}

/// Chia mặt thành nhóm theo cỡ, lớn trước.
fn group_faces(faces: &[Face], grid: &LinearGrid) -> Vec<Group> {
    let (w, h) = (grid.width as f32, grid.height as f32);
    let mut sized: Vec<([f32; 2], f32)> = faces
        .iter()
        .map(|f| {
            let [x, y, fw, fh] = f.bbox;
            ([(x + fw / 2.0) * w, (y + fh / 2.0) * h], fw * w)
        })
        .filter(|&(_, width)| width >= MIN_FACE)
        .collect();
    sized.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut groups: Vec<Vec<([f32; 2], f32)>> = Vec::new();
    for face in sized {
        let full = groups.len() == MAX_GROUPS;
        match groups.last_mut() {
            Some(g) if full || g[0].1 <= face.1 * GROUP_RATIO => g.push(face),
            _ => groups.push(vec![face]),
        }
    }
    groups
        .into_iter()
        .map(|faces| Group {
            width: (faces.iter().map(|f| f.1.ln()).sum::<f32>() / faces.len() as f32).exp(),
            faces,
        })
        .collect()
}

/// Phần của nhóm `which` ở từng điểm của `area`: da thuộc về mặt gần nó nhất, tính theo cỡ mặt, và chuyển mượt.
fn shares(groups: &[Group], which: usize, area: &Area) -> Vec<f32> {
    let width = area.width();
    let mut out = vec![0.0f32; width * area.height()];
    out.par_chunks_exact_mut(width).enumerate().for_each(|(y, row)| {
        let py = (area.rows.start + y) as f32 + 0.5;
        for (x, share) in row.iter_mut().enumerate() {
            let px = (area.columns.start + x) as f32 + 0.5;
            let pull = |g: &Group| -> f32 {
                let one = |&([cx, cy], w): &([f32; 2], f32)| {
                    let near = 1.0 / (((px - cx).powi(2) + (py - cy).powi(2)) / (w * w) + 0.3);
                    near * near
                };
                g.faces.iter().map(one).sum()
            };
            let mine = pull(&groups[which]);
            *share = mine / groups.iter().map(pull).sum::<f32>();
        }
    });
    out
}

/// Các mặt phẳng `log2` của phần ảnh có da.
struct Layers {
    /// Mask da 0..1.
    mask: Vec<f32>,
    /// Trọng số lọc: mask cộng [`OUTSIDE`].
    weight: Vec<f32>,
    /// Độ sáng, `R/G`, `B/G` (EV).
    planes: [Vec<f32>; 3],
}

impl Layers {
    fn new(grid: &LinearGrid, mask: &[f32], area: &Area) -> Self {
        let luma = luminance_row(&[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
        let rows = area.rows.clone().into_par_iter();
        let points: Vec<(f32, [f32; 3])> = rows
            .flat_map_iter(|y| {
                area.columns.clone().map(move |x| {
                    let at = y * grid.width + x;
                    let rgb = grid.rgb[at];
                    let [r, g, b] = rgb.map(|v| v.max(FLOOR).log2());
                    let y = (luma[0] * rgb[0] + luma[1] * rgb[1] + luma[2] * rgb[2]).max(FLOOR);
                    (mask[at], [y.log2(), r - g, b - g])
                })
            })
            .collect();
        let plane = |c: usize| points.par_iter().map(|p| p.1[c]).collect();
        Self {
            mask: points.par_iter().map(|p| p.0).collect(),
            weight: points.par_iter().map(|p| p.0 + OUTSIDE).collect(),
            planes: [plane(0), plane(1), plane(2)],
        }
    }

    /// Lượng cần đổi `[ΔY, Δ(R/G), Δ(B/G)]` (EV, chưa nhân mask) cho da của mặt rộng `face` điểm.
    fn change(&self, face: f32, blur: &mut Blur) -> [Vec<f32>; 3] {
        let light = Window::third_of_gauss(LIGHT_SIGMA * face);
        let guided = Window::radius((GUIDED_RADIUS * face).max(2.0));
        let color = Window::radius((COLOR_RADIUS * face).max(2.0));
        let blurred = |plane: Vec<f32>, window: Window, passes: usize, blur: &mut Blur| {
            let mut plane = plane;
            blur.run(&mut plane, window, passes);
            plane
        };
        // Giá trị × trọng số; chia cho trọng số đã lọc cùng cách để được trung bình chỉ tính trên da.
        let weighted = |plane: &[f32]| zip(plane, &self.weight, |v, w| v * w);
        let light_weight = blurred(self.weight.clone(), light, 3, blur);

        let [luma, colors @ ..] = &self.planes;
        let soft = blurred(weighted(luma), light, 3, blur);
        let soft = zip(&soft, &light_weight, |v, w| v / w);

        let near = blurred(self.weight.clone(), guided, 1, blur);
        let mean = zip(&blurred(weighted(luma), guided, 1, blur), &near, |v, w| v / w);
        let square = blurred(weighted(&zip(luma, luma, |a, b| a * b)), guided, 1, blur);
        let square = zip(&square, &near, |v, w| v / w);
        // Tỉ lệ giữ lại của mỗi cửa sổ: gần 0 ở da phẳng, gần 1 ở chỗ có khối.
        let keep = zip(&square, &mean, |sq, m| {
            let var = (sq - m * m).max(0.0);
            var / (var + GUIDED_EPS * GUIDED_EPS)
        });
        let offset = zip(&mean, &keep, |m, k| m * (1.0 - k));
        let keep = blurred(weighted(&keep), guided, 1, blur);
        let offset = blurred(weighted(&offset), guided, 1, blur);
        let mut change = vec![0.0f32; luma.len()];
        change.par_iter_mut().enumerate().for_each(|(i, out)| {
            let base = (keep[i] * soft[i] + offset[i]) / near[i];
            let fine = (luma[i] - soft[i]).clamp(-FINE_LIMIT, FINE_LIMIT);
            *out = give_back(base - soft[i], DETAIL) - FINE * fine;
        });

        let wide_weight = blurred(self.weight.clone(), color, 2, blur);
        let [red, blue] = colors.each_ref().map(|plane| {
            let soft = blurred(weighted(plane), light, 3, blur);
            let wide = blurred(weighted(plane), color, 2, blur);
            let mut out = vec![0.0f32; plane.len()];
            out.par_iter_mut().enumerate().for_each(|(i, out)| {
                *out = give_back(wide[i] / wide_weight[i] - soft[i] / light_weight[i], COLOR_DETAIL);
            });
            out
        });
        [change, red, blue]
    }
}

/// Giảm dần phép sửa `v` khi nó vượt cỡ `limit`: chênh lớn là chi tiết thật chứ không phải loang.
fn give_back(v: f32, limit: f32) -> f32 {
    v / (1.0 + (v / limit) * (v / limit))
}

/// Ghép hai mặt phẳng cùng cỡ từng điểm một, song song.
fn zip(a: &[f32], b: &[f32], f: impl Fn(f32, f32) -> f32 + Sync) -> Vec<f32> {
    a.par_iter().zip(b).map(|(&a, &b)| f(a, b)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 400;
    const H: usize = 300;

    /// Mặt rộng `width` (chuẩn hoá) có tâm ở `(u, v)`, mắt và miệng ở chỗ thường gặp.
    fn face(u: f32, v: f32, width: f32) -> Face {
        let height = width * W as f32 / H as f32;
        let at = |x: f32, y: f32| [u + x * width, v + y * height];
        let points = [
            at(-0.2, -0.1),
            at(0.2, -0.1),
            at(0.0, 0.1),
            at(-0.15, 0.27),
            at(0.15, 0.27),
        ];
        Face {
            score: 0.9,
            bbox: [u - width / 2.0, v - height / 2.0, width, height],
            landmarks: std::array::from_fn(|i| points[i / 2][i % 2]),
            sharpness: None,
            eyes: None,
        }
    }

    /// Da phẳng, cộng thêm phần chênh `[Y, R/G]` (EV) do `f(x, y)` cho.
    fn skin(f: impl Fn(usize, usize) -> [f32; 2] + Sync) -> LinearGrid {
        LinearGrid::shrink(W, H, W, |x, y| {
            let [l, c] = f(x, y);
            [0.3 * (l + c).exp2(), 0.2 * l.exp2(), 0.15 * l.exp2()]
        })
    }

    fn at(map: &SkinMap, x: usize, y: usize) -> [f32; 3] {
        map.sample((x as f32 + 0.5) / W as f32, (y as f32 + 0.5) / H as f32)
            .unwrap_or_default()
    }

    /// Đốm mờ bán kính `r` tâm `(cx, cy)`, cao `v`.
    fn spot(x: usize, y: usize, cx: f32, cy: f32, r: f32, v: f32) -> f32 {
        let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)) / (r * r);
        v * (-d).exp()
    }

    #[test]
    fn blemishes_are_lifted_and_flat_skin_is_untouched() {
        let f = face(0.5, 0.5, 0.4);
        // Nốt thâm nhỏ trên trán.
        let img = skin(|x, y| [spot(x, y, 200.0, 95.0, 4.0, -0.25), 0.0]);
        let map = build_skin_map(&img, &[f], |_, _| 1.0);
        let lift = at(&map, 200, 95)[0];
        assert!(lift > 0.08 && lift < 0.25, "{lift}");
        assert!(at(&map, 60, 200)[0].abs() < 0.01, "{:?}", at(&map, 60, 200));
    }

    /// Ranh giới sáng tối lớn (sống mũi, viền hàm) gần như còn nguyên.
    #[test]
    fn strong_edges_survive() {
        let img = skin(|x, _| [if x < 200 { 0.0 } else { -2.0 }, 0.0]);
        let map = build_skin_map(&img, &[face(0.5, 0.5, 0.4)], |_, _| 1.0);
        for x in [190, 196, 204, 210] {
            let c = at(&map, x, 95)[0];
            assert!(c.abs() < 0.15, "cột {x}: {c}");
        }
    }

    /// Đốm đỏ nhỏ được san; má hồng rộng thì giữ.
    #[test]
    fn small_redness_goes_and_wide_blush_stays() {
        let img = skin(|x, y| {
            [
                0.0,
                spot(x, y, 200.0, 95.0, 4.0, 0.12) + spot(x, y, 300.0, 180.0, 60.0, 0.12),
            ]
        });
        let map = build_skin_map(&img, &[face(0.5, 0.5, 0.4)], |_, _| 1.0);
        let (small, wide) = (at(&map, 200, 95)[1], at(&map, 300, 180)[1]);
        assert!(small < -0.04, "{small}");
        assert!(wide.abs() < 0.015, "{wide}");
    }

    /// Nền tối sát da không làm da ở mép tối theo, và ngoài da không đổi gì.
    #[test]
    fn background_does_not_bleed_in() {
        let img = skin(|x, _| [if x < 250 { 0.0 } else { -5.0 }, 0.0]);
        let map = build_skin_map(&img, &[face(0.4, 0.5, 0.4)], |u, _| {
            if u * (W as f32) < 250.0 { 1.0 } else { 0.0 }
        });
        assert!(at(&map, 247, 95)[0].abs() < 0.02, "{:?}", at(&map, 247, 95));
        assert_eq!(map.texels()[95 * W + 252], SkinMap::encode([0.0; 3]));
    }

    #[test]
    fn nothing_to_do_without_a_face_or_skin() {
        let img = skin(|_, _| [0.0; 2]);
        assert!(build_skin_map(&img, &[], |_, _| 1.0).is_neutral());
        assert!(build_skin_map(&img, &[face(0.5, 0.5, 0.01)], |_, _| 1.0).is_neutral());
        assert!(build_skin_map(&img, &[face(0.5, 0.5, 0.4)], |_, _| 0.1).is_neutral());
    }

    /// Mặt nhỏ đứng cạnh mặt lớn được lọc theo cỡ của chính nó.
    #[test]
    fn each_face_uses_its_own_scale() {
        let faces = [face(0.3, 0.5, 0.5), face(0.85, 0.5, 0.1)];
        let groups = group_faces(&faces, &skin(|_, _| [0.0; 2]));
        assert_eq!(groups.len(), 2);
        let area = Area {
            columns: 0..W,
            rows: 0..H,
        };
        let (big, small) = (shares(&groups, 0, &area), shares(&groups, 1, &area));
        assert!(big[150 * W + 120] > 0.95 && small[150 * W + 340] > 0.6);
        assert!(big.iter().zip(&small).all(|(a, b)| (a + b - 1.0).abs() < 1e-5));

        let crowd: Vec<Face> = (0..12).map(|i| face(0.5, 0.5, 0.9 * 0.75f32.powi(i))).collect();
        let groups = group_faces(&crowd, &skin(|_, _| [0.0; 2]));
        assert_eq!(groups.len(), MAX_GROUPS);
        assert_eq!(groups.iter().map(|g| g.faces.len()).sum::<usize>(), 12);
    }
}
