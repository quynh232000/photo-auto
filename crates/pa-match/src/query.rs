//! Một ảnh khách gửi và các bước so nó với ảnh thư viện.

use crate::affine::Affine;
use crate::coarse::{CoarseFit, EDGE, Target, Template, search, target_size, templates};
use crate::plane::{Plane, fit};
use crate::refine::ecc;
use crate::score::{reference, similarity};
use image::GrayImage;
use rayon::prelude::*;
use std::collections::HashMap;

/// Cạnh dài ảnh khách gửi khi so (px).
const QUERY_EDGE: u32 = 720;
/// Cạnh dài ảnh thư viện nên đưa vào [`Query::verify`] (px). Ảnh lớn hơn được thu về cỡ này.
pub const LIBRARY_EDGE: u32 = 720;

/// Cửa sổ chuẩn hoá tương phản khi chỉnh tinh (px ở nửa cỡ).
const HALF_SIGMA: f32 = 6.0;
/// Điểm từ mức này chứng tỏ bước chỉnh tinh đã hội tụ đúng chỗ.
const TRUST_FINE: f32 = 0.5;

/// Phép biến đổi từ toạ độ của `small` sang ảnh gốc cỡ `w×h` của nó.
fn stretch(small: &Plane, w: f64, h: f64) -> Affine {
    Affine([w / small.w as f64, 0.0, 0.0, 0.0, h / small.h as f64, 0.0])
}

/// Ảnh khách gửi đã chuẩn bị để so với nhiều ảnh thư viện.
pub struct Query {
    gray: GrayImage,
    /// Bản chuẩn hoá để chấm điểm.
    reference: Plane,
    /// Bản nửa cỡ đã chuẩn hoá, mẫu của bước chỉnh tinh.
    half: Plane,
}

impl Query {
    /// Chuẩn bị từ ảnh xám đã cắt viền ([`crate::trim_border`]), khác rỗng. Chi phí ~20 ms.
    pub fn new(img: &GrayImage) -> Self {
        let gray = fit(img, QUERY_EDGE);
        let (w, h) = gray.dimensions();
        let half = crate::plane::resize(&gray, (w / 2).max(1), (h / 2).max(1));
        Self {
            reference: reference(&Plane::from_gray(&gray)),
            half: Plane::from_gray(&half).local_norm(HALF_SIGMA),
            gray,
        }
    }

    /// Dò thô ảnh này trên từng ảnh thư viện nhỏ trong `libs` (thumbnail cạnh dài ≥ 160 px là đủ), thử các góc
    /// xoay `degrees` (độ). Trả kết quả tốt nhất của mỗi ảnh, cùng thứ tự với `libs`.
    ///
    /// Nặng CPU, dùng mọi nhân qua rayon: gọi ngoài luồng giao diện.
    pub fn coarse(&self, libs: &[GrayImage], degrees: &[f64]) -> Vec<CoarseFit> {
        let mut by_size: HashMap<(usize, usize), Vec<Template>> = HashMap::new();
        for lib in libs {
            let size = target_size(lib);
            by_size.entry(size).or_insert_with(|| templates(&self.gray, size));
        }
        libs.par_iter()
            .map(|lib| {
                let templates = &by_size[&target_size(lib)];
                let none = CoarseFit {
                    score: -1.0,
                    map: Affine::scale_shift(1.0, 0.0, 0.0),
                };
                let fits = degrees.par_iter().map(|&d| search(&Target::new(lib, d), templates));
                fits.reduce(|| none, |a, b| if b.score > a.score { b } else { a })
            })
            .collect()
    }

    /// Điểm giống −1..1 với ảnh thư viện `lib` (bản lớn của ảnh đã dò ra `found`): chỉnh tinh phép biến đổi rồi so
    /// từng chi tiết. Cùng một ảnh thường đạt từ 0,90; hai tấm khác nhau dưới 0,2; tấm gần giống có thể tới 0,88.
    pub fn verify(&self, lib: &GrayImage, found: &CoarseFit) -> f32 {
        let lib_gray = fit(lib, LIBRARY_EDGE);
        let lib = Plane::from_gray(&lib_gray);
        // `found.map` tính trên bản thu nhỏ cạnh dài EDGE.
        let up = lib.w.max(lib.h) as f64 / f64::from(EDGE);
        let rough = Affine::scale_shift(up, 0.0, 0.0).after(&found.map);

        // Chỉnh tinh ở nửa cỡ cả hai ảnh.
        let small = crate::plane::resize(&lib_gray, (lib.w as u32 / 2).max(1), (lib.h as u32 / 2).max(1));
        let target = Plane::from_gray(&small).local_norm(HALF_SIGMA);
        let from_half = stretch(&self.half, f64::from(self.gray.width()), f64::from(self.gray.height()));
        let lib_from_half = stretch(&target, lib.w as f64, lib.h as f64);
        let refined = || {
            let start = lib_from_half.inverse()?.after(&rough).after(&from_half);
            let fine = ecc(&self.half, &target, &start)?;
            Some(lib_from_half.after(&fine).after(&from_half.inverse()?))
        };
        let fine = refined().map_or(0.0, |m| similarity(&self.reference, &lib, &m));
        if fine >= TRUST_FINE {
            return fine;
        }
        // Chỉnh tinh có thể trượt đi chỗ khác: giữ kết quả tốt hơn.
        fine.max(similarity(&self.reference, &lib, &rough))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decide::{Decision, decide};
    use image::Luma;
    use image::imageops::{FilterType, crop_imm, resize};

    /// Ảnh giả có nhiều đốm sáng tối; `seed` khác thì bố cục khác, `nudge` dời một phần các đốm (tấm gần giống).
    fn photo(seed: u32, nudge: f32) -> GrayImage {
        let rnd = |i: u32| ((i.wrapping_mul(2_654_435_761) ^ seed.wrapping_mul(40_503)).wrapping_mul(97) >> 8) as f32;
        let spots: Vec<[f32; 4]> = (0..90)
            .map(|i| {
                let shift = if i % 3 == 0 { nudge } else { 0.0 };
                let at = |k: u32, n: f32| rnd(i * 4 + k) % n;
                [
                    at(0, 720.0) + shift,
                    at(1, 480.0),
                    8.0 + at(2, 30.0),
                    at(3, 200.0) - 100.0,
                ]
            })
            .collect();
        GrayImage::from_fn(720, 480, |x, y| {
            let v = spots.iter().fold(120.0, |v, [cx, cy, r, a]| {
                let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)) / (r * r);
                if d < 9.0 { v + a * (-d).exp() } else { v }
            });
            Luma([v.clamp(0.0, 255.0) as u8])
        })
    }

    /// Cắt, thu nhỏ, đổi sáng vẫn chọn đúng tấm, kể cả khi có tấm gần giống; bỏ tấm đúng ra thì không nhận bừa.
    #[test]
    fn picks_the_original_among_lookalikes() {
        let libs = [photo(1, 0.0), photo(1, 25.0), photo(2, 0.0), photo(3, 0.0)];
        let mut sent = resize(
            &crop_imm(&libs[0], 90, 40, 560, 400).to_image(),
            420,
            300,
            FilterType::Triangle,
        );
        sent.pixels_mut()
            .for_each(|p| p.0[0] = ((f32::from(p.0[0]) / 255.0).powf(0.7) * 200.0 + 20.0) as u8);
        let query = Query::new(&sent);
        let fits = query.coarse(&libs, &[0.0]);
        let scores: Vec<f32> = libs.iter().zip(&fits).map(|(l, f)| query.verify(l, f)).collect();
        assert_eq!(decide(&scores), Decision::Certain(0), "{scores:?}");
        assert!(!matches!(decide(&scores[1..]), Decision::Certain(_)), "{scores:?}");
        assert!(scores[2] < 0.3 && scores[3] < 0.3, "{scores:?}");
    }

    /// Ảnh xoay vài độ chỉ khớp khi có thử góc xoay.
    #[test]
    fn rotated_photo_needs_the_angle_search() {
        let lib = photo(7, 0.0);
        let turn = Affine::rotation(3.5, 360.0, 240.0);
        let plane = Plane::from_gray(&lib).warp(&turn, 720, 480);
        let turned = GrayImage::from_fn(720, 480, |x, y| Luma([plane.data[(y * 720 + x) as usize] as u8]));
        let sent = crop_imm(&turned, 40, 40, 640, 400).to_image();
        let query = Query::new(&sent);
        let fits = query.coarse(std::slice::from_ref(&lib), &[-4.0, -2.0, 0.0, 2.0, 4.0]);
        assert!(query.verify(&lib, &fits[0]) > 0.9);
    }
}
