//! Miếng vá của công cụ Xoá vật thể (05-pipeline-spec §6.2): phần ảnh đã được dựng lại, tính sẵn ở cỡ ảnh gốc.
//!
//! Miếng vá nằm trong Rec.2020 tuyến tính và được dán vào ảnh **trước mọi phép khác** (mask vùng sáng tối, làm mịn
//! da, cân bằng trắng…), nên đổi màu sau khi xoá không phải dựng lại. Bản xuất dán đúng từng điểm
//! ([`Patch::apply`]); màn Chỉnh màu dán bản trung bình theo ô lên ảnh làm việc nhỏ hơn ([`Patch::apply_scaled`]).

use half::f16;

/// Một miếng vá hình chữ nhật trên ảnh gốc đã xoay đúng chiều, chưa cắt.
#[derive(Debug, Clone, PartialEq)]
pub struct Patch {
    /// Kích thước ảnh gốc mà miếng vá được dựng trên đó: rộng, cao (px).
    pub image: [u32; 2],
    /// Góc trên trái trong ảnh gốc (px).
    pub origin: [u32; 2],
    /// Kích thước miếng vá: rộng, cao (px).
    pub size: [u32; 2],
    /// `R, G, B` Rec.2020 tuyến tính và độ che phủ 0..=1 của từng điểm, theo hàng.
    texels: Vec<[f16; 4]>,
}

/// Số byte mỗi điểm khi ghi ra file.
const TEXEL_BYTES: usize = 8;
/// Số `u32` đứng trước dữ liệu của mỗi miếng vá.
const HEADER_WORDS: usize = 6;

impl Patch {
    /// Ghép miếng vá từ `size[0] × size[1]` điểm `R, G, B, độ che phủ`.
    ///
    /// Trả `None` khi số điểm không khớp hoặc miếng vá thò ra ngoài ảnh.
    pub fn new(image: [u32; 2], origin: [u32; 2], size: [u32; 2], texels: Vec<[f16; 4]>) -> Option<Self> {
        let inside = (0..2).all(|i| size[i] > 0 && origin[i].checked_add(size[i]).is_some_and(|end| end <= image[i]));
        let count = (size[0] as usize).checked_mul(size[1] as usize);
        (inside && count == Some(texels.len())).then_some(Self {
            image,
            origin,
            size,
            texels,
        })
    }

    /// `R, G, B, độ che phủ` tại điểm `(x, y)` của ảnh gốc; `None` khi nằm ngoài miếng vá.
    #[inline]
    pub fn texel(&self, x: usize, y: usize) -> Option<[f32; 4]> {
        let (dx, dy) = (
            x.wrapping_sub(self.origin[0] as usize),
            y.wrapping_sub(self.origin[1] as usize),
        );
        (dx < self.size[0] as usize && dy < self.size[1] as usize)
            .then(|| self.texels[dy * self.size[0] as usize + dx].map(f16::to_f32))
    }

    /// Dán vào điểm `(x, y)` của ảnh gốc. Hot path của bản xuất: gọi cho mọi điểm ảnh.
    #[inline]
    pub fn apply(&self, x: usize, y: usize, rgb: &mut [f32; 3]) {
        let Some([r, g, b, a]) = self.texel(x, y) else {
            return;
        };
        for (out, new) in rgb.iter_mut().zip([r, g, b]) {
            *out += (new - *out) * a;
        }
    }

    /// Vùng của ảnh cỡ `width × height` (cùng khung với ảnh gốc) mà miếng vá chạm tới: `(cột đầu, hàng đầu, rộng,
    /// cao)`.
    pub fn region(&self, width: usize, height: usize) -> [usize; 4] {
        let axis = |i: usize, n: usize| {
            let full = self.image[i] as usize;
            let (from, to) = (self.origin[i] as usize, (self.origin[i] + self.size[i]) as usize);
            let start = from * n / full;
            (start, (to * n).div_ceil(full).min(n) - start)
        };
        let ((x, w), (y, h)) = (axis(0, width), axis(1, height));
        [x, y, w, h]
    }

    /// Dán vào điểm `(x, y)` của ảnh cỡ `width × height` cùng khung với ảnh gốc: lấy trung bình mọi điểm gốc nằm
    /// trong ô của nó, như cách ảnh làm việc được gộp điểm.
    pub fn apply_scaled(&self, x: usize, y: usize, width: usize, height: usize, rgb: &mut [f32; 3]) {
        let cell = |i: usize, at: usize, n: usize| {
            let full = self.image[i] as usize;
            let from = at * full / n;
            from..((at + 1) * full / n).max(from + 1)
        };
        let (cols, rows) = (cell(0, x, width), cell(1, y, height));
        let count = (cols.len() * rows.len()) as f32;
        let (mut sum, mut cover) = ([0.0f32; 3], 0.0f32);
        for sy in rows {
            for sx in cols.clone() {
                let (dx, dy) = (
                    sx.wrapping_sub(self.origin[0] as usize),
                    sy.wrapping_sub(self.origin[1] as usize),
                );
                if dx < self.size[0] as usize && dy < self.size[1] as usize {
                    let [r, g, b, a] = self.texels[dy * self.size[0] as usize + dx].map(f16::to_f32);
                    for (s, v) in sum.iter_mut().zip([r, g, b]) {
                        *s += v * a;
                    }
                    cover += a;
                }
            }
        }
        for (out, s) in rgb.iter_mut().zip(sum) {
            *out = *out * (1.0 - cover / count) + s / count;
        }
    }

    /// Ghi nối miếng vá vào `out` (little-endian), đọc lại bằng [`Patch::read`].
    pub fn write(&self, out: &mut Vec<u8>) {
        for v in self.image.iter().chain(&self.origin).chain(&self.size) {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.reserve(self.texels.len() * TEXEL_BYTES);
        for v in self.texels.as_flattened() {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }

    /// Đọc một miếng vá ở đầu `bytes` và dời `bytes` qua nó; `None` khi dữ liệu hỏng.
    pub fn read(bytes: &mut &[u8]) -> Option<Self> {
        let (header, rest) = bytes.split_at_checked(HEADER_WORDS * 4)?;
        let word = |i: usize| u32::from_le_bytes(std::array::from_fn(|b| header[i * 4 + b]));
        let size = [word(4), word(5)];
        let len = (size[0] as usize)
            .checked_mul(size[1] as usize)?
            .checked_mul(TEXEL_BYTES)?;
        let (data, rest) = rest.split_at_checked(len)?;
        let texels = data
            .as_chunks::<TEXEL_BYTES>()
            .0
            .iter()
            .map(|t| std::array::from_fn(|c| f16::from_le_bytes([t[c * 2], t[c * 2 + 1]])))
            .collect();
        *bytes = rest;
        Self::new([word(0), word(1)], [word(2), word(3)], size, texels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Miếng vá 4×2 ở (2, 2) trên ảnh 8×6, đỏ dần theo cột, che kín trừ cột cuối.
    fn patch() -> Patch {
        let texels = (0..8)
            .map(|i| [(i % 4) as f32, 0.5, 0.25, if i % 4 == 3 { 0.0 } else { 1.0 }].map(f16::from_f32))
            .collect();
        Patch::new([8, 6], [2, 2], [4, 2], texels).expect("hợp lệ")
    }

    #[test]
    fn covers_only_its_area() {
        let p = patch();
        let at = |x, y| {
            let mut rgb = [9.0; 3];
            p.apply(x, y, &mut rgb);
            rgb
        };
        assert_eq!(at(1, 2), [9.0; 3]);
        assert_eq!(at(3, 3), [1.0, 0.5, 0.25]);
        assert_eq!(at(5, 2), [9.0; 3], "cột cuối không che");
        assert_eq!(at(3, 4), [9.0; 3]);
    }

    /// Dán lên ảnh nửa cỡ bằng trung bình của ảnh gốc sau khi dán.
    #[test]
    fn scaled_equals_the_average_of_the_full_image() {
        let p = patch();
        assert_eq!(p.region(4, 3), [1, 1, 2, 1]);
        for (x, y) in [(0, 0), (1, 1), (2, 1), (3, 2)] {
            let mut expected = [0.0f32; 3];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let mut rgb = [9.0; 3];
                p.apply(x * 2 + dx, y * 2 + dy, &mut rgb);
                for c in 0..3 {
                    expected[c] += rgb[c] / 4.0;
                }
            }
            let mut got = [9.0; 3];
            p.apply_scaled(x, y, 4, 3, &mut got);
            for c in 0..3 {
                assert!((got[c] - expected[c]).abs() < 1e-5, "{x},{y}: {got:?} {expected:?}");
            }
        }
    }

    #[test]
    fn roundtrip_and_broken_data() {
        let mut bytes = Vec::new();
        patch().write(&mut bytes);
        patch().write(&mut bytes);
        let mut cursor = bytes.as_slice();
        assert_eq!(Patch::read(&mut cursor), Some(patch()));
        assert_eq!(Patch::read(&mut cursor), Some(patch()));
        assert!(cursor.is_empty() && Patch::read(&mut cursor).is_none());
        assert!(Patch::read(&mut &bytes[..40]).is_none(), "cụt");
        assert!(
            Patch::new([4, 4], [2, 2], [4, 2], vec![[f16::ZERO; 4]; 8]).is_none(),
            "thò ra ngoài"
        );
    }
}
