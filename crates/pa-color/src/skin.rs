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
//!
//! **Mức riêng từng người.** Bản đồ mang theo các khuôn mặt ([`SkinFace`]) mà nó được dựng từ đó. Mỗi điểm da thuộc về
//! người gần nhất, tính theo cỡ mặt và biết thân người nằm dưới mặt ([`SkinTone::level`]); ranh giới giữa hai người
//! được trộn mềm. Phép chia này chỉ gồm vài phép tính trên toạ độ, nên shader làm lại y hệt.

use crate::recipe::SkinRetouch;

/// Mức đổi lớn nhất bản đồ ghi được (EV, mỗi chiều). Khớp `SKIN_RANGE` trong `gl-pipeline/src/shaders.ts`.
pub const SKIN_RANGE_EV: f32 = 0.75;
/// Giá trị byte ứng với "không đổi".
const NEUTRAL: u8 = 128;
/// Số bậc từ trung tính tới [`SKIN_RANGE_EV`].
const STEPS: f32 = 127.0;

/// Mức riêng áp cho khuôn mặt có tâm cách vị trí đã lưu trong chừng này lần cỡ mặt.
const MATCH_WITHIN: f32 = 0.5;
/// Thân người ở ngay dưới mặt coi như cách mặt chừng này (lần cỡ mặt)...
const BODY_START: f32 = 0.6;
/// ...và xa thêm chừng này mỗi khi xuống một lần cỡ mặt. Lớn hơn 0 để cổ người đứng trước không bị tính cho người đứng sau.
const BODY_SLOPE: f32 = 0.3;
/// Hai người có khoảng cách chênh nhau dưới mức này (lần cỡ mặt) thì trộn mức của cả hai.
const SOFT: f32 = 0.3;

/// Một khuôn mặt trong ảnh mà bản đồ da được dựng từ đó.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkinFace {
    /// Tâm mặt `[x, y]`, 0..1 theo chiều rộng và chiều cao ảnh.
    pub at: [f32; 2],
    /// Cỡ mặt (căn bậc hai diện tích khung mặt), theo tỉ lệ cạnh dài của ảnh.
    pub size: f32,
}

/// Bản đồ da của một ảnh, theo ảnh đã xoay đúng chiều và **chưa cắt**.
#[derive(Debug, Clone, PartialEq)]
pub struct SkinMap {
    /// Số cột.
    width: usize,
    /// Số hàng.
    height: usize,
    /// `[ΔY, Δ(R/G), Δ(B/G)]` mỗi điểm, theo hàng từ trên xuống.
    texels: Vec<[u8; 3]>,
    /// Các khuôn mặt, mặt lớn trước.
    faces: Vec<SkinFace>,
}

impl SkinMap {
    /// Số khuôn mặt tối đa một bản đồ mang theo. Khớp `MAX_SKIN_FACES` trong `gl-pipeline/src/shaders.ts`.
    pub const MAX_FACES: usize = 64;

    /// Bản đồ từ dữ liệu đã mã hoá (xem [`Self::encode`]); `None` khi rỗng hoặc sai số điểm.
    pub fn new(width: usize, height: usize, texels: Vec<[u8; 3]>) -> Option<Self> {
        (width > 0 && height > 0 && width.checked_mul(height) == Some(texels.len())).then_some(Self {
            width,
            height,
            texels,
            faces: Vec::new(),
        })
    }

    /// Bản đồ kèm các khuôn mặt của ảnh, **mặt lớn trước**; chỉ giữ [`Self::MAX_FACES`] mặt đầu.
    pub fn with_faces(mut self, mut faces: Vec<SkinFace>) -> Self {
        faces.truncate(Self::MAX_FACES);
        self.faces = faces;
        self
    }

    /// Các khuôn mặt của ảnh, mặt lớn trước.
    pub fn faces(&self) -> &[SkinFace] {
        &self.faces
    }

    /// Bản đồ một điểm, không đổi gì: ảnh không có khuôn mặt nào.
    pub fn neutral() -> Self {
        Self {
            width: 1,
            height: 1,
            texels: vec![[NEUTRAL; 3]],
            faces: Vec::new(),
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

/// Một khuôn mặt và mức của người đó, đã đổi đơn vị sẵn cho hot path.
#[derive(Debug, Clone, Copy)]
struct Owner {
    /// Tâm mặt, đơn vị là cạnh dài của ảnh.
    at: [f32; 2],
    /// Nghịch đảo cỡ mặt.
    per_size: f32,
    /// `[mịn, đều]`, 0..1.
    level: [f32; 2],
}

impl Owner {
    /// Khoảng cách từ người này tới điểm `[x, y]` (đơn vị cạnh dài), tính bằng lần cỡ mặt.
    #[inline]
    fn distance(&self, [x, y]: [f32; 2]) -> f32 {
        let (dx, dy) = ((x - self.at[0]) * self.per_size, (y - self.at[1]) * self.per_size);
        let face = (dx * dx + dy * dy).sqrt();
        let body = BODY_START + dx.abs() + BODY_SLOPE * dy;
        if dy > 0.0 { face.min(body) } else { face }
    }
}

/// Phép làm mịn da của một recipe trên bản đồ của ảnh.
#[derive(Debug, Clone)]
pub struct SkinTone<'a> {
    map: &'a SkinMap,
    /// Mức `[mịn, đều]` 0..1 khi mọi người như nhau.
    level: [f32; 2],
    /// Mức của từng người; rỗng khi mọi người như nhau.
    owners: Vec<Owner>,
    /// Đổi toạ độ 0..1 sang đơn vị cạnh dài.
    aspect: [f32; 2],
}

impl SkinRetouch {
    /// Mức riêng nào áp cho một khuôn mặt: mục trong `people` nằm gần tâm mặt nhất, trong nửa cỡ mặt. `None` khi người này
    /// theo mức chung.
    ///
    /// - `aspect`: `[rộng, cao]` của ảnh chia cho cạnh dài.
    pub fn person_of(&self, face: &SkinFace, aspect: [f32; 2]) -> Option<usize> {
        let mut nearest = MATCH_WITHIN * face.size;
        let mut found = None;
        for (i, person) in self.people.iter().enumerate() {
            let dx = (person.at[0] - face.at[0]) * aspect[0];
            let dy = (person.at[1] - face.at[1]) * aspect[1];
            let distance = (dx * dx + dy * dy).sqrt();
            if distance < nearest {
                nearest = distance;
                found = Some(i);
            }
        }
        found
    }
}

impl<'a> SkinTone<'a> {
    /// `None` khi recipe không dùng, chưa có bản đồ, hoặc ảnh không có khuôn mặt: không phải làm gì.
    ///
    /// Mỗi khuôn mặt lấy mức riêng nằm gần tâm nó nhất, trong nửa cỡ mặt; không có thì theo mức chung.
    pub fn new(skin: &SkinRetouch, map: Option<&'a SkinMap>) -> Option<Self> {
        let map = map.filter(|m| !m.is_neutral())?;
        let share = |v: f32| (v / 100.0).clamp(0.0, 1.0);
        let long = map.width.max(map.height) as f32;
        let aspect = [map.width as f32 / long, map.height as f32 / long];
        let base = [share(skin.smooth), share(skin.even)];
        let owners: Vec<Owner> = map
            .faces
            .iter()
            .map(|face| {
                let own = skin.person_of(face, aspect).map(|i| &skin.people[i]);
                let level = own.map_or(base, |p| [share(p.smooth), share(p.even)]);
                Owner {
                    at: [face.at[0] * aspect[0], face.at[1] * aspect[1]],
                    per_size: 1.0 / face.size.max(1e-6),
                    level,
                }
            })
            .collect();
        let level = owners.first().map_or(base, |o| o.level);
        let same = owners.iter().all(|o| o.level == level);
        (!same || level != [0.0; 2]).then(|| Self {
            map,
            level,
            owners: if same { Vec::new() } else { owners },
            aspect,
        })
    }

    /// Mức `[mịn, đều]` (0..1) tại toạ độ ảnh nguồn `(u, v)`: của người gần nhất, trộn mềm ở ranh giới.
    #[inline]
    pub fn level(&self, [u, v]: [f32; 2]) -> [f32; 2] {
        if self.owners.is_empty() {
            return self.level;
        }
        let at = [u * self.aspect[0], v * self.aspect[1]];
        let nearest = self.owners.iter().map(|o| o.distance(at)).fold(f32::MAX, f32::min);
        let (mut sum, mut total) = ([0.0f32; 2], 0.0f32);
        for owner in &self.owners {
            let w = 1.0 - (owner.distance(at) - nearest) / SOFT;
            if w > 0.0 {
                let w = w * w;
                sum[0] += w * owner.level[0];
                sum[1] += w * owner.level[1];
                total += w;
            }
        }
        [sum[0] / total, sum[1] / total]
    }

    /// Nhân điểm ảnh **Rec.2020 tuyến tính**, chưa cân bằng trắng, tại toạ độ ảnh nguồn `(u, v)` (0..1). Hot path.
    #[inline]
    pub fn apply(&self, px: &mut [f32; 3], uv: [f32; 2]) {
        if let Some([l, r, b]) = self.map.sample(uv[0], uv[1]) {
            let [smooth, even] = self.level(uv);
            let l = l * smooth;
            px[0] *= (l + r * even).exp2();
            px[1] *= l.exp2();
            px[2] *= (l + b * even).exp2();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipe::SkinPerson;

    fn skin(smooth: f32, even: f32) -> SkinRetouch {
        SkinRetouch {
            smooth,
            even,
            people: Vec::new(),
        }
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

    /// Ảnh 3:2 có hai người: trái mặt to, phải mặt nhỏ hơn.
    fn couple() -> SkinMap {
        let texels = vec![SkinMap::encode([0.5, 0.0, 0.0]); 30 * 20];
        let face = |x, y, size| SkinFace { at: [x, y], size };
        let faces = vec![face(0.3, 0.4, 0.12), face(0.7, 0.4, 0.1)];
        SkinMap::new(30, 20, texels).unwrap().with_faces(faces)
    }

    fn person(x: f32, y: f32, smooth: f32) -> SkinPerson {
        SkinPerson {
            at: [x, y],
            smooth,
            even: 0.0,
        }
    }

    #[test]
    fn each_person_keeps_their_own_level() {
        let map = couple();
        let mut recipe = skin(40.0, 0.0);
        recipe.people = vec![person(0.31, 0.41, 0.0)];
        let tone = SkinTone::new(&recipe, Some(&map)).unwrap();
        assert_eq!(tone.level([0.3, 0.4])[0], 0.0, "người trái có mức riêng");
        assert_eq!(tone.level([0.32, 0.95])[0], 0.0, "tay người trái, xa dưới mặt");
        assert!(
            (tone.level([0.7, 0.4])[0] - 0.4).abs() < 1e-6,
            "người phải theo mức chung"
        );
        let mut px = [0.2; 3];
        tone.apply(&mut px, [0.3, 0.4]);
        assert_eq!(px, [0.2; 3]);
    }

    /// Đi từ người này sang người kia, mức đổi dần chứ không nhảy bậc.
    #[test]
    fn the_border_between_people_is_soft() {
        let map = couple();
        let mut recipe = skin(0.0, 0.0);
        recipe.people = vec![person(0.3, 0.4, 100.0)];
        let tone = SkinTone::new(&recipe, Some(&map)).unwrap();
        let steps: Vec<f32> = (0..=400)
            .map(|i| tone.level([0.3 + i as f32 * 0.001, 0.4])[0])
            .collect();
        assert_eq!((steps[0], steps[400]), (1.0, 0.0));
        assert!(steps.windows(2).all(|w| w[1] <= w[0] && w[0] - w[1] < 0.1), "{steps:?}");
    }

    /// Người ngồi trước che thân người đứng sau: mặt và cổ người trước vẫn là của họ.
    #[test]
    fn a_face_in_front_of_a_body_is_not_the_body() {
        let face = |y| SkinFace {
            at: [0.5, y],
            size: 0.1,
        };
        let map = SkinMap::new(20, 20, vec![[200; 3]; 400]).unwrap();
        let map = map.with_faces(vec![face(0.3), face(0.45)]);
        let mut recipe = skin(0.0, 0.0);
        recipe.people = vec![person(0.5, 0.45, 100.0)];
        let tone = SkinTone::new(&recipe, Some(&map)).unwrap();
        assert_eq!(tone.level([0.5, 0.45])[0], 1.0);
        assert_eq!(tone.level([0.5, 0.54])[0], 1.0, "cổ người trước");
        assert_eq!(tone.level([0.5, 0.3])[0], 0.0);
    }

    /// Cô dâu đứng sát, mặt to hơn: tay chú rể ngay dưới mặt chú rể vẫn là của chú rể (tỉ lệ từ một ảnh cưới thật).
    #[test]
    fn hands_belong_to_the_face_above_them() {
        let face = |x, y, size| SkinFace { at: [x, y], size };
        let map = SkinMap::new(20, 30, vec![[200; 3]; 600]).unwrap();
        let map = map.with_faces(vec![face(0.7, 0.29, 0.257), face(0.29, 0.225, 0.199)]);
        let mut recipe = skin(0.0, 0.0);
        recipe.people = vec![person(0.7, 0.29, 100.0)];
        let tone = SkinTone::new(&recipe, Some(&map)).unwrap();
        assert_eq!(tone.level([0.28, 0.5])[0], 0.0, "tay chú rể");
        assert_eq!(tone.level([0.47, 0.54])[0], 1.0, "tay cô dâu");
    }

    #[test]
    fn levels_that_match_no_face_are_ignored() {
        let map = couple();
        let mut recipe = skin(0.0, 0.0);
        recipe.people = vec![person(0.5, 0.9, 100.0)];
        assert!(SkinTone::new(&recipe, Some(&map)).is_none(), "không có mặt nào ở đó");
        recipe.people = vec![person(0.3, 0.4, 70.0), person(0.7, 0.4, 70.0)];
        let tone = SkinTone::new(&recipe, Some(&map)).unwrap();
        assert!(tone.owners.is_empty(), "mọi người như nhau thì không phải chia vùng");
        assert!((tone.level([0.5, 0.5])[0] - 0.7).abs() < 1e-6);
        recipe.smooth = 50.0;
        recipe.people = vec![person(0.3, 0.4, 0.0), person(0.7, 0.4, 0.0)];
        assert!(SkinTone::new(&recipe, Some(&map)).is_none(), "ai cũng tắt");
    }
}
