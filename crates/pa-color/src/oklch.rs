//! Chuyển đổi Rec.709 tuyến tính ↔ Oklab / OkLCh và bước 8 (HSL 8 dải) + bước 9
//! (Vibrance/Saturation bảo vệ tông da) theo 05-pipeline-spec §2.

#![allow(clippy::excessive_precision)]

use crate::recipe::HslAdjust;
use std::f32::consts::PI;

/// Tâm 8 dải HSL trong không gian OkLCh (độ): Đỏ, Cam, Vàng, Lục, Lam ngọc, Lam, Tím, Hồng.
pub const HSL_CENTERS_DEG: [f32; 8] = [20.0, 50.0, 95.0, 140.0, 195.0, 250.0, 290.0, 330.0];

/// Chuyển Rec.709 tuyến tính → Oklab `(L, a, b)` (công thức chính xác của Björn Ottosson).
#[inline]
pub fn linear_rec709_to_oklab(rgb: [f32; 3]) -> [f32; 3] {
    let l = 0.412_221_47 * rgb[0] + 0.536_332_54 * rgb[1] + 0.051_445_99 * rgb[2];
    let m = 0.211_903_50 * rgb[0] + 0.680_699_55 * rgb[1] + 0.107_396_96 * rgb[2];
    let s = 0.088_302_46 * rgb[0] + 0.281_718_84 * rgb[1] + 0.629_978_70 * rgb[2];

    let l_ = l.max(0.0).cbrt();
    let m_ = m.max(0.0).cbrt();
    let s_ = s.max(0.0).cbrt();

    [
        0.210_454_26 * l_ + 0.793_617_79 * m_ - 0.004_072_05 * s_,
        1.977_998_50 * l_ - 2.428_592_20 * m_ + 0.450_593_71 * s_,
        0.025_904_04 * l_ + 0.782_771_77 * m_ - 0.808_675_77 * s_,
    ]
}

/// Chuyển Oklab `(L, a, b)` → Rec.709 tuyến tính.
#[inline]
pub fn oklab_to_linear_rec709(lab: [f32; 3]) -> [f32; 3] {
    let l_ = lab[0] + 0.396_337_78 * lab[1] + 0.215_803_76 * lab[2];
    let m_ = lab[0] - 0.105_561_35 * lab[1] - 0.063_854_17 * lab[2];
    let s_ = lab[0] - 0.089_484_18 * lab[1] - 1.291_485_55 * lab[2];

    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;

    [
        4.076_741_66 * l - 3.307_711_59 * m + 0.230_969_93 * s,
        -1.268_438_00 * l + 2.609_757_40 * m - 0.341_319_40 * s,
        -0.004_196_09 * l - 0.703_418_61 * m + 1.707_614_70 * s,
    ]
}

/// Khoảng cách góc có dấu trong `[-180, 180]` độ.
#[inline]
fn angle_diff_deg(a: f32, b: f32) -> f32 {
    let mut d = (a - b) % 360.0;
    if d > 180.0 {
        d -= 360.0;
    }
    if d < -180.0 {
        d += 360.0;
    }
    d
}

/// Áp bước 8 (HSL 8 dải) và bước 9 (Vibrance/Saturation) lên màu Rec.709 tuyến tính.
///
/// Trọng số dải HSL dùng hàm raised-cosine mượt giữa hai dải kề nhau; Vibrance tăng mạnh
/// hơn ở vùng bão hoà thấp và giảm một nửa tác động ở tông da (55° ± 25°).
pub fn apply_hsl_and_vibrance(rgb_lin: [f32; 3], hsl: &HslAdjust, vibrance: f32, saturation: f32) -> [f32; 3] {
    if hsl.is_identity() && vibrance == 0.0 && saturation == 0.0 {
        return rgb_lin;
    }

    let [mut l, a, b] = linear_rec709_to_oklab(rgb_lin);
    let mut c = (a * a + b * b).sqrt();
    let mut h_rad = b.atan2(a);
    let mut h_deg = h_rad.to_degrees();
    if h_deg < 0.0 {
        h_deg += 360.0;
    }

    // Bước 8: HSL 8 dải (chỉ tác động rõ khi có sắc độ để không tô màu lên vùng xám).
    if !hsl.is_identity() && c > 1e-5 {
        let bands = hsl.bands();
        let mut dh = 0.0f32;
        let mut ds = 0.0f32;
        let mut dl = 0.0f32;

        for i in 0..8 {
            let center = HSL_CENTERS_DEG[i];
            let prev = HSL_CENTERS_DEG[(i + 7) % 8];
            let next = HSL_CENTERS_DEG[(i + 1) % 8];
            let d = angle_diff_deg(h_deg, center);
            let span = if d >= 0.0 {
                angle_diff_deg(next, center).abs().max(1.0)
            } else {
                angle_diff_deg(center, prev).abs().max(1.0)
            };
            let t = d.abs() / span;
            if t < 1.0 {
                let w = 0.5 * (1.0 + (PI * t).cos());
                dh += w * bands[i].h;
                ds += w * bands[i].s;
                dl += w * bands[i].l;
            }
        }

        let chroma_mask = (c / 0.04).min(1.0);
        h_deg = (h_deg + dh * 0.30).rem_euclid(360.0);
        h_rad = h_deg.to_radians();
        c = (c * (1.0 + ds / 100.0)).max(0.0);
        l = (l + (dl / 100.0) * 0.25 * chroma_mask).clamp(0.0, 1.0);
    }

    // Bước 9: Vibrance + Saturation trong OkLCh.
    if vibrance != 0.0 || saturation != 0.0 {
        let skin_d = angle_diff_deg(h_deg, 55.0).abs();
        let skin_w = if skin_d < 25.0 {
            0.5 * (1.0 + (PI * skin_d / 25.0).cos())
        } else {
            0.0
        };
        let skin_protect = 1.0 - 0.5 * skin_w;
        let low_sat_boost = (1.0 - (c / 0.25).min(1.0)).max(0.0);
        let vib_mul = 1.0 + (vibrance / 100.0) * low_sat_boost * skin_protect;
        let sat_mul = 1.0 + (saturation / 100.0);
        c = (c * vib_mul * sat_mul).max(0.0);
    }

    let out_lin = oklab_to_linear_rec709([l, c * h_rad.cos(), c * h_rad.sin()]);
    [
        out_lin[0].clamp(0.0, 1.0),
        out_lin[1].clamp(0.0, 1.0),
        out_lin[2].clamp(0.0, 1.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oklab_roundtrip() {
        let samples = [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0], [0.5, 0.2, 0.1], [0.1, 0.7, 0.4]];
        for s in samples {
            let back = oklab_to_linear_rec709(linear_rec709_to_oklab(s));
            for i in 0..3 {
                assert!((s[i] - back[i]).abs() < 1e-4, "mismatch at {i}: {:?} vs {:?}", s, back);
            }
        }
    }

    #[test]
    fn zero_hsl_and_vibrance_is_identity() {
        let c = [0.42, 0.27, 0.15];
        let out = apply_hsl_and_vibrance(c, &HslAdjust::default(), 0.0, 0.0);
        assert_eq!(out, c);
    }
}
