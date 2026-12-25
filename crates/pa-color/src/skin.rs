//! Làm mịn da (05-pipeline-spec §6.1): áp **bản đồ da** tính sẵn vào điểm ảnh.
//!
//! Bản đồ ([`SkinMap`]) do `pa-retouch` dựng một lần cho mỗi ảnh ở độ mạnh tối đa; preview và bản xuất dùng
//! chung đúng bản đồ đó, nên kéo thanh trượt chỉ tốn một lần tra và hai bên không thể lệch nhau (ADR-03).
//!
//! Mỗi điểm của bản đồ là lượng đổi sáng (EV): `[ΔY, Δ(R/G), Δ(B/G)]`. Phép áp dụng nhân từng kênh trên Rec.2020
//! tuyến tính, **trước** cân bằng trắng và phơi sáng:
//!
//! ```text
//! gain = 2^(mịn · ΔY + đều · [Δ(R/G), 0, Δ(B/G)])
//! ```

use crate::recipe::SkinRetouch;

/// Mức đổi lớn nhất bản đồ ghi được (EV, mỗi chiều). Khớp `SKIN_RANGE` trong `gl-pipeline/src/shaders.ts`.
pub const SKIN_RANGE_EV: f32 = 0.75;
/// Giá trị byte ứng với "không đổi".
const NEUTRAL: u8 = 128;
/// Số bậc từ trung tính tới [`SKIN_RANGE_EV`].
const STEPS: f32 = 127.0;

/// Bản đồ da của một ảnh, theo ảnh đã xoay đúng chiều và **chưa cắt**.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkinMap {
    /// Số cột.
    width: usize,
    /// Số hàng.
    height: usize,
    /// `[ΔY, Δ(R/G), Δ(B/G)]` mỗi điểm, theo hàng từ trên xuống.
    texels: Vec<[u8; 3]>,
}

impl SkinMap {
    /// Bản đồ từ dữ liệu đã mã hoá (xem [`Self::encode`]); `None` khi rỗng hoặc sai số điểm.
    pub fn new(width: usize, height: usize, texels: Vec<[u8; 3]>) -> Option<Self> {
        (width > 0 && height > 0 && width.checked_mul(height) == Some(texels.len())).then_some(Self {
            width,
            height,
            texels,
        })
    }

    /// Bản đồ một điểm, không đổi gì: ảnh không có khuôn mặt nào.
    pub fn neutral() -> Self {
        Self {
            width: 1,
            height: 1,
            texels: vec![[NEUTRAL; 3]],
        }
    }

    /// `true` khi bản đồ không làm đổi ảnh vì không tìm thấy khuôn mặt.
    pub fn is_neutral(&self) -> bool {
        self.texels.len() == 1
    }

    /// Mã hoá một điểm: lượng đổi (EV) kẹp trong ±[`SKIN_RANGE_EV`], bậc ~0,006 EV.
    #[inline]
    pub fn encode(delta: [f32; 3]) -> [u8; 3] {
        delta.map(|v| (f32::from(NEUTRAL) + (v / SKIN_RANGE_EV).clamp(-1.0, 1.0) * STEPS).round() as u8)
    }

    /// Số cột.
    pub fn width(&self) -> usize {
        self.width
    }

    /// Số hàng.
    pub fn height(&self) -> usize {
        self.height
    }

    /// Dữ liệu đã mã hoá, theo hàng từ trên xuống.
    pub fn texels(&self) -> &[[u8; 3]] {
        &self.texels
    }

    /// Dữ liệu dạng `RGBA8` (alpha 255), nạp thẳng vào texture của preview.
    pub fn to_rgba8(&self) -> Vec<u8> {
        self.texels.iter().flat_map(|&[l, r, b]| [l, r, b, 255]).collect()
    }

    /// Lượng đổi (EV) tại toạ độ chuẩn hoá `(u, v)` (0..1, gốc trên-trái, tâm điểm ảnh `(x + ½) / W`), nội suy
    /// song tuyến, kẹp ở mép; `None` khi vùng đó không đổi gì. Hot path của bản xuất.
    #[inline]
    pub fn sample(&self, u: f32, v: f32) -> Option<[f32; 3]> {
        let gx = (u * self.width as f32 - 0.5).clamp(0.0, (self.width - 1) as f32);
        let gy = (v * self.height as f32 - 0.5).clamp(0.0, (self.height - 1) as f32);
        let (x0, y0) = (gx as usize, gy as usize);
        let x1 = (x0 + 1).min(self.width - 1);
        let top = &self.texels[y0 * self.width..][..self.width];
        let bottom = &self.texels[(y0 + 1).min(self.height - 1) * self.width..][..self.width];
        let (c00, c10, c01, c11) = (top[x0], top[x1], bottom[x0], bottom[x1]);
        // Phần lớn ảnh không phải da.
        if [c00, c10, c01, c11] == [[NEUTRAL; 3]; 4] {
            return None;
        }
        let (fx, fy) = (gx - x0 as f32, gy - y0 as f32);
        Some(std::array::from_fn(|i| {
            let [a, b, c, d] = [c00[i], c10[i], c01[i], c11[i]].map(f32::from);
            let t = a + (b - a) * fx;
            let s = c + (d - c) * fx;
            (t + (s - t) * fy - f32::from(NEUTRAL)) * (SKIN_RANGE_EV / STEPS)
        }))
    }
}

/// Phép làm mịn da của một recipe trên bản đồ của ảnh.
#[derive(Debug, Clone, Copy)]
pub struct SkinTone<'a> {
    map: &'a SkinMap,
    /// Độ mạnh làm mịn 0..1.
    smooth: f32,
    /// Độ mạnh đều màu 0..1.
    even: f32,
}

impl<'a> SkinTone<'a> {
    /// `None` khi recipe không dùng, chưa có bản đồ, hoặc ảnh không có khuôn mặt: không phải làm gì.
    pub fn new(skin: &SkinRetouch, map: Option<&'a SkinMap>) -> Option<Self> {
        let map = map.filter(|m| !m.is_neutral())?;
        skin.is_active().then(|| Self {
            map,
            smooth: (skin.smooth / 100.0).clamp(0.0, 1.0),
            even: (skin.even / 100.0).clamp(0.0, 1.0),
        })
    }

    /// Nhân điểm ảnh **Rec.2020 tuyến tính**, chưa cân bằng trắng, tại toạ độ ảnh nguồn `(u, v)` (0..1). Hot path.
    #[inline]
    pub fn apply(&self, px: &mut [f32; 3], [u, v]: [f32; 2]) {
        if let Some([l, r, b]) = self.map.sample(u, v) {
            let l = l * self.smooth;
            px[0] *= (l + r * self.even).exp2();
            px[1] *= l.exp2();
            px[2] *= (l + b * self.even).exp2();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skin(smooth: f32, even: f32) -> SkinRetouch {
        SkinRetouch { smooth, even }
    }

    /// Hai điểm: bên trái tăng 0,5 EV, bên phải không đổi.
    fn half() -> SkinMap {
        let left = SkinMap::encode([0.5, 0.25, -0.25]);
        SkinMap::new(2, 1, vec![left, SkinMap::encode([0.0; 3])]).unwrap()
    }

    #[test]
    fn encoding_is_exact_at_zero_and_clamps() {
        assert_eq!(SkinMap::encode([0.0, 5.0, -5.0]), [128, 255, 1]);
        let map = SkinMap::new(1, 2, vec![SkinMap::encode([0.3, -0.7, 0.01]); 2]).unwrap();
        let back = map.sample(0.5, 0.5).unwrap();
        for (b, want) in back.iter().zip([0.3, -0.7, 0.01]) {
            assert!((b - want).abs() < 0.003, "{b} {want}");
        }
        assert!(SkinMap::new(2, 2, vec![[128; 3]; 3]).is_none());
        assert!(SkinMap::new(0, 0, Vec::new()).is_none());
    }

    #[test]
    fn sliders_scale_the_change_and_zero_is_off() {
        let map = half();
        assert!(SkinTone::new(&skin(0.0, 0.0), Some(&map)).is_none());
        assert!(SkinTone::new(&skin(50.0, 0.0), None).is_none());
        assert!(SkinTone::new(&skin(50.0, 0.0), Some(&SkinMap::neutral())).is_none());

        let mut px = [0.2; 3];
        SkinTone::new(&skin(100.0, 0.0), Some(&map))
            .unwrap()
            .apply(&mut px, [0.1, 0.5]);
        assert!(px.iter().all(|v| (v / 0.2 - 0.5f32.exp2()).abs() < 5e-3), "{px:?}");

        let mut px = [0.2; 3];
        SkinTone::new(&skin(0.0, 50.0), Some(&map))
            .unwrap()
            .apply(&mut px, [0.1, 0.5]);
        assert!(px[0] > 0.2 && px[1] == 0.2 && px[2] < 0.2, "{px:?}");

        let mut px = [0.2; 3];
        SkinTone::new(&skin(100.0, 100.0), Some(&map))
            .unwrap()
            .apply(&mut px, [0.9, 0.5]);
        assert_eq!(px, [0.2; 3], "ngoài vùng da không đổi một bit");
    }

    #[test]
    fn rgba_has_one_opaque_texel_per_point() {
        assert_eq!(half().to_rgba8().len(), 8);
        assert_eq!(SkinMap::neutral().to_rgba8(), [128, 128, 128, 255]);
    }
}
