//! Điểm giống của hai ảnh đã căn khớp.

use crate::affine::Affine;
use crate::plane::Plane;

/// Cửa sổ chuẩn hoá tương phản (px ở cỡ ảnh khách gửi).
const SIGMA: f32 = 5.0;
/// Làm mờ nhẹ trước khi so, để độ nén và độ nét khác nhau không tính là khác ảnh (px).
const SOFTEN: f32 = 1.0;
/// Ảnh thư viện phải phủ từng này khung ảnh khách gửi.
const MIN_COVER: f32 = 0.5;
/// Bỏ chừng này px sát mép phần chung, nơi cửa sổ chuẩn hoá lấn ra ngoài ảnh.
const MARGIN: f64 = 4.0;

/// Ảnh khách gửi đã chuẩn hoá sẵn để so với nhiều ảnh.
pub(crate) fn reference(query: &Plane) -> Plane {
    query.blur(SOFTEN).local_norm(SIGMA)
}

/// Tương quan −1..1 giữa `reference` (ảnh khách gửi, từ [`reference`]) và ảnh thư viện `lib` kéo về cùng khung bằng
/// `map` (toạ độ ảnh khách gửi → toạ độ `lib`). 0 khi hai ảnh chung nhau quá ít.
pub(crate) fn similarity(reference: &Plane, lib: &Plane, map: &Affine) -> f32 {
    let (w, h) = (reference.w, reference.h);
    let warped = lib.warp(map, w, h).blur(SOFTEN).local_norm(SIGMA);
    // Phần lề MARGIN đổi sang px của ảnh thư viện.
    let margin = MARGIN * map.0[0].hypot(map.0[3]);
    let (right, bottom) = (lib.w as f64 - 1.0 - margin, lib.h as f64 - 1.0 - margin);
    let (mut ab, mut aa, mut bb, mut n) = (0f64, 0f64, 0f64, 0usize);
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = map.apply(x as f64, y as f64);
            if sx < margin || sy < margin || sx > right || sy > bottom {
                continue;
            }
            let (a, b) = (f64::from(reference.data[y * w + x]), f64::from(warped.data[y * w + x]));
            ab += a * b;
            aa += a * a;
            bb += b * b;
            n += 1;
        }
    }
    if (n as f32) < MIN_COVER * (w * h) as f32 || aa * bb <= 0.0 {
        return 0.0;
    }
    (ab / (aa * bb).sqrt()) as f32
}
