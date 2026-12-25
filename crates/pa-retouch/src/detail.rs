//! Chọn chỗ lấy chi tiết thật cho vùng vừa dựng lại.
//!
//! Model chỉ trả ảnh 512 điểm, phóng lên cỡ gốc thì mờ và mất hạt nhiễu, nhìn là biết ảnh bị vá. Với mỗi điểm của
//! vùng dựng lại, tìm trong phần ảnh thật quanh đó một mảng giống nó nhất (PatchMatch), để bên gọi lấy phần chi tiết
//! nhỏ của mảng ấy ghép vào. Các điểm cạnh nhau thường chọn cùng một độ dời nên vân ảnh liền mạch.
//!
//! Ở nền nhiều vân (cành cây, ren) model còn để lại quầng màu không có trong ảnh. [`Search::refine`] thay những chỗ đó
//! bằng trung bình các mảng thật vừa tìm được; chỗ trơn thì giữ nguyên của model, vốn đã liền mạch hơn.

/// Nửa cạnh mảng so sánh (điểm lưới): mảng 5×5.
const RADIUS: usize = 2;
/// Chừa quanh vùng xoá chừng này điểm lưới, để chi tiết lấy về không dính vật vừa xoá.
const CLEARANCE: usize = RADIUS + 1;
/// Số lượt lan truyền.
const ROUNDS: usize = 5;
/// Số lần thay màu lạ rồi tìm lại.
const REFINES: usize = 3;
/// Số lượt lan truyền mỗi lần tìm lại.
const REFINE_ROUNDS: usize = 2;
/// Mảng thật lệch model dưới mức đầu thì giữ nguyên của model, trên mức sau thì thay hẳn (sRGB 0..=1).
const FOREIGN: [f32; 2] = [0.012, 0.035];
/// Mỗi điểm thử thêm tối đa chừng này vị trí ngẫu nhiên ở lượt đầu cho lưới 512 điểm.
const SHRINK: f32 = 0.5;

/// Lưới vuông cạnh `edge` điểm.
pub(crate) struct Search<'a> {
    /// Cạnh lưới (điểm).
    pub edge: usize,
    /// Ảnh sau khi model dựng lại, sRGB 0..=1.
    pub image: Vec<[f32; 3]>,
    /// Điểm thuộc vùng xoá.
    pub hole: &'a [bool],
    /// Điểm nằm trong ảnh thật (không phải phần đệm ngoài mép).
    pub inside: &'a [bool],
}

/// Bộ sinh số giả ngẫu nhiên xorshift, khởi tạo cố định để cùng một nét cọ luôn ra cùng một ảnh.
struct Rng(u32);

impl Rng {
    /// Số nguyên trong `0..n`.
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as usize % n.max(1)
    }
}

/// Độ dời từ điểm `from` tới điểm `to` trên lưới cạnh `n`.
fn offset(n: usize, from: usize, to: usize) -> [i32; 2] {
    [(to % n) as i32 - (from % n) as i32, (to / n) as i32 - (from / n) as i32]
}

impl Search<'_> {
    /// Với mỗi điểm lưới thuộc vùng xoá: độ dời `[dx, dy]` (điểm lưới) tới mảng ảnh thật giống nó nhất; `None` ở
    /// các điểm khác, hoặc ở mọi điểm khi không còn chỗ nào để lấy. `image` được bỏ màu lạ trên đường đi.
    ///
    /// Đơn luồng, ~0,1–0,3 s với vùng xoá chiếm 1/5 lưới 512.
    pub fn run(&mut self) -> Vec<Option<[i32; 2]>> {
        let n = self.edge;
        let mut found: Vec<Option<[i32; 2]>> = vec![None; n * n];
        let usable = self.usable();
        let sources: Vec<usize> = (0..n * n).filter(|&i| usable[i]).collect();
        let targets: Vec<usize> = (0..n * n).filter(|&i| self.hole[i]).collect();
        if sources.is_empty() || targets.is_empty() {
            return found;
        }
        let mut rng = Rng(0x9E37_79B9);
        for &t in &targets {
            found[t] = Some(offset(n, t, sources[rng.below(sources.len())]));
        }
        self.search(&mut found, &usable, &sources, &targets, &mut rng, ROUNDS);
        for _ in 0..REFINES {
            self.refine(&found, &targets);
            self.search(&mut found, &usable, &sources, &targets, &mut rng, REFINE_ROUNDS);
        }
        found
    }

    /// Thay những điểm có màu khác hẳn các mảng thật quanh nó bằng trung bình của các mảng ấy.
    fn refine(&mut self, found: &[Option<[i32; 2]>], targets: &[usize]) {
        let n = self.edge as i32;
        let radius = RADIUS as i32;
        let real: Vec<[f32; 3]> = targets
            .iter()
            .map(|&t| {
                let (x, y) = (t as i32 % n, t as i32 / n);
                let (mut sum, mut count) = ([0.0f32; 3], 0.0f32);
                // Mỗi mảng phủ lên điểm này góp một phiếu.
                for (dy, dx) in (-radius..=radius).flat_map(|dy| (-radius..=radius).map(move |dx| (dy, dx))) {
                    let (cx, cy) = (x + dx, y + dy);
                    if cx < 0 || cy < 0 || cx >= n || cy >= n {
                        continue;
                    }
                    if let Some([ox, oy]) = found[(cy * n + cx) as usize] {
                        let p = self.image[((y + oy) * n + x + ox) as usize];
                        for c in 0..3 {
                            sum[c] += p[c];
                        }
                        count += 1.0;
                    }
                }
                sum.map(|v| v / count)
            })
            .collect();
        for (&t, real) in targets.iter().zip(real) {
            let p = &mut self.image[t];
            let gap = (0..3).map(|c| (p[c] - real[c]).abs()).fold(0.0, f32::max);
            let k = ((gap - FOREIGN[0]) / (FOREIGN[1] - FOREIGN[0])).clamp(0.0, 1.0);
            for c in 0..3 {
                p[c] += (real[c] - p[c]) * k;
            }
        }
    }

    /// Cải thiện `found` bằng `rounds` lượt lan truyền và thử ngẫu nhiên.
    fn search(
        &self,
        found: &mut [Option<[i32; 2]>],
        usable: &[bool],
        sources: &[usize],
        targets: &[usize],
        rng: &mut Rng,
        rounds: usize,
    ) {
        let n = self.edge;
        let mut cost = vec![f32::INFINITY; n * n];
        for &t in targets {
            cost[t] = self.cost(t, found[t].unwrap_or_default(), f32::INFINITY);
        }
        for round in 0..rounds {
            let forward = round % 2 == 0;
            for k in 0..targets.len() {
                let t = targets[if forward { k } else { targets.len() - 1 - k }];
                let (x, y) = ((t % n) as i32, (t / n) as i32);
                let mut best = (cost[t], found[t].unwrap_or_default());
                let mut consider = |to: [i32; 2]| {
                    let (sx, sy) = (x + to[0], y + to[1]);
                    let edge = 0..n as i32;
                    if to == best.1
                        || !edge.contains(&sx)
                        || !edge.contains(&sy)
                        || !usable[(sy as usize) * n + sx as usize]
                    {
                        return;
                    }
                    let c = self.cost(t, to, best.0);
                    if c < best.0 {
                        best = (c, to);
                    }
                };
                let step = if forward { -1 } else { 1 };
                for (nx, ny) in [(x + step, y), (x, y + step)] {
                    if (0..n as i32).contains(&nx)
                        && (0..n as i32).contains(&ny)
                        && let Some(to) = found[ny as usize * n + nx as usize]
                    {
                        consider(to);
                    }
                }
                consider(offset(n, t, sources[rng.below(sources.len())]));
                let mut reach = n as f32 * SHRINK;
                let from = found[t].unwrap_or_default();
                while reach >= 1.0 {
                    let span = reach as usize * 2 + 1;
                    let jitter = |r: &mut Rng| r.below(span) as i32 - reach as i32;
                    consider([from[0] + jitter(rng), from[1] + jitter(rng)]);
                    reach *= SHRINK;
                }
                cost[t] = best.0;
                found[t] = Some(best.1);
            }
        }
    }

    /// Điểm lưới lấy làm nguồn được: cả mảng quanh nó nằm trong ảnh thật và cách xa vùng xoá.
    fn usable(&self) -> Vec<bool> {
        let n = self.edge;
        // Bảng tổng dồn của các điểm không dùng được.
        let mut sums = vec![0u32; (n + 1) * (n + 1)];
        for y in 0..n {
            for x in 0..n {
                let bad = u32::from(self.hole[y * n + x] || !self.inside[y * n + x]);
                sums[(y + 1) * (n + 1) + x + 1] =
                    bad + sums[y * (n + 1) + x + 1] + sums[(y + 1) * (n + 1) + x] - sums[y * (n + 1) + x];
            }
        }
        let mut out = vec![false; n * n];
        for y in CLEARANCE..n.saturating_sub(CLEARANCE) {
            for x in CLEARANCE..n.saturating_sub(CLEARANCE) {
                let (x0, x1, y0, y1) = (x - CLEARANCE, x + CLEARANCE + 1, y - CLEARANCE, y + CLEARANCE + 1);
                let bad = sums[y1 * (n + 1) + x1] + sums[y0 * (n + 1) + x0]
                    - sums[y0 * (n + 1) + x1]
                    - sums[y1 * (n + 1) + x0];
                out[y * n + x] = bad == 0;
            }
        }
        out
    }

    /// Độ khác nhau giữa mảng quanh `at` và mảng dời đi `to`; dừng sớm khi đã vượt `limit`. Hot path.
    fn cost(&self, at: usize, to: [i32; 2], limit: f32) -> f32 {
        let n = self.edge;
        let (x, y) = (at % n, at / n);
        let mut sum = 0.0;
        for dy in 0..=2 * RADIUS {
            // Mảng quanh điểm sát mép lưới thì lặp lại hàng, cột ngoài cùng.
            let ty = (y + dy).saturating_sub(RADIUS).min(n - 1);
            let sy = (y as i32 + to[1]) as usize + dy - RADIUS;
            for dx in 0..=2 * RADIUS {
                let tx = (x + dx).saturating_sub(RADIUS).min(n - 1);
                let sx = (x as i32 + to[0]) as usize + dx - RADIUS;
                let (a, b) = (&self.image[ty * n + tx], &self.image[sy * n + sx]);
                for c in 0..3 {
                    sum += (a[c] - b[c]) * (a[c] - b[c]);
                }
            }
            if sum >= limit {
                return sum;
            }
        }
        sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Vân sọc đứng: mọi điểm trong lỗ tìm được chỗ cùng pha sọc, ở ngoài lỗ và trong ảnh thật.
    #[test]
    fn finds_matching_texture_outside_the_hole() {
        let n = 64;
        let image: Vec<_> = (0..n * n)
            .map(|i| [if (i % n) % 8 < 4 { 0.2 } else { 0.8 }; 3])
            .collect();
        let hole: Vec<_> = (0..n * n)
            .map(|i| (24..40).contains(&(i % n)) && (24..40).contains(&(i / n)))
            .collect();
        let inside: Vec<_> = (0..n * n).map(|i| i % n < 56).collect();
        let mut search = Search {
            edge: n,
            image,
            hole: &hole,
            inside: &inside,
        };
        let found = search.run();
        let mut exact = 0;
        for i in 0..n * n {
            let Some([dx, dy]) = found[i] else {
                assert!(!hole[i]);
                continue;
            };
            let s = ((i / n) as i32 + dy) as usize * n + ((i % n) as i32 + dx) as usize;
            assert!(!hole[s] && inside[s]);
            exact += usize::from(dx.rem_euclid(8) == 0);
        }
        assert!(exact >= 250, "{exact}/256 điểm đúng pha sọc");
    }

    /// Màu không có trong ảnh thật bị thay bằng màu thật; phần lệch rất nhẹ của model thì giữ.
    #[test]
    fn foreign_colours_are_replaced() {
        let n = 64;
        let hole: Vec<_> = (0..n * n)
            .map(|i| (24..40).contains(&(i % n)) && (24..40).contains(&(i / n)))
            .collect();
        for (model, expected) in [([0.7, 0.3, 0.6], [0.5; 3]), ([0.505; 3], [0.505; 3])] {
            let mut search = Search {
                edge: n,
                image: hole.iter().map(|&h| if h { model } else { [0.5; 3] }).collect(),
                hole: &hole,
                inside: &vec![true; n * n],
            };
            search.run();
            let got = search.image[32 * n + 32];
            assert!((0..3).all(|c| (got[c] - expected[c]).abs() < 1e-3), "{got:?}");
        }
    }

    /// Xoá gần hết ảnh thì không có chỗ nào để lấy, và không panic.
    #[test]
    fn no_source_left() {
        let n = 16;
        let mut search = Search {
            edge: n,
            image: vec![[0.5; 3]; n * n],
            hole: &vec![true; n * n],
            inside: &vec![true; n * n],
        };
        assert!(search.run().iter().all(Option::is_none));
    }
}
