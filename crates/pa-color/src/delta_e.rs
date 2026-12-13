//! Đo sai lệch màu CIEDE2000 (ΔE2000) giữa hai màu sRGB (dùng cho golden test ADR-03).

#![allow(clippy::excessive_precision)]

use std::f32::consts::PI;

/// Chuyển sRGB chuẩn `[0, 1]` sang tuyến tính.
#[inline]
pub fn srgb_to_linear(v: f32) -> f32 {
    let x = v.clamp(0.0, 1.0);
    if x <= 0.040_45 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

/// Chuyển Rec.709 tuyến tính `[0, 1]` sang sRGB OETF từng đoạn (bước 12).
#[inline]
pub fn linear_to_srgb(v: f32) -> f32 {
    let x = v.clamp(0.0, 1.0);
    if x <= 0.003_130_8 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

/// Chuyển một điểm màu sRGB `[0, 1]` sang CIE Lab (D65).
pub fn srgb_to_lab(rgb: [f32; 3]) -> [f32; 3] {
    let r = srgb_to_linear(rgb[0]);
    let g = srgb_to_linear(rgb[1]);
    let b = srgb_to_linear(rgb[2]);

    // sRGB tuyến tính → CIE XYZ (D65).
    let x = (0.412_456_4 * r + 0.357_576_1 * g + 0.180_437_5 * b) / 0.950_47;
    let y = 0.212_672_9 * r + 0.715_152_2 * g + 0.072_175_0 * b;
    let z = (0.019_333_9 * r + 0.119_192_0 * g + 0.950_304_1 * b) / 1.088_83;

    let f = |t: f32| -> f32 {
        if t > 0.008_856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let fx = f(x);
    let fy = f(y);
    let fz = f(z);

    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// Khoảng cách màu cảm nhận CIEDE2000 giữa hai điểm CIE Lab (Sharma et al., 2005).
pub fn ciede2000(lab1: [f32; 3], lab2: [f32; 3]) -> f32 {
    let [l1, a1, b1] = lab1;
    let [l2, a2, b2] = lab2;

    let c1 = (a1 * a1 + b1 * b1).sqrt();
    let c2 = (a2 * a2 + b2 * b2).sqrt();
    let c_bar = 0.5 * (c1 + c2);
    let c_bar7 = c_bar.powi(7);
    let g = 0.5 * (1.0 - (c_bar7 / (c_bar7 + 25.0f32.powi(7))).sqrt());

    let a1_p = (1.0 + g) * a1;
    let a2_p = (1.0 + g) * a2;
    let c1_p = (a1_p * a1_p + b1 * b1).sqrt();
    let c2_p = (a2_p * a2_p + b2 * b2).sqrt();

    let hue_deg = |b: f32, a_p: f32| -> f32 {
        if b == 0.0 && a_p == 0.0 {
            0.0
        } else {
            let h = b.atan2(a_p).to_degrees();
            if h < 0.0 { h + 360.0 } else { h }
        }
    };
    let h1_p = hue_deg(b1, a1_p);
    let h2_p = hue_deg(b2, a2_p);

    let dl_p = l2 - l1;
    let dc_p = c2_p - c1_p;

    let dh_p = if c1_p * c2_p == 0.0 {
        0.0
    } else if (h2_p - h1_p).abs() <= 180.0 {
        h2_p - h1_p
    } else if h2_p - h1_p > 180.0 {
        h2_p - h1_p - 360.0
    } else {
        h2_p - h1_p + 360.0
    };
    let d_big_h_p = 2.0 * (c1_p * c2_p).sqrt() * (0.5 * dh_p * PI / 180.0).sin();

    let l_bar_p = 0.5 * (l1 + l2);
    let c_bar_p = 0.5 * (c1_p + c2_p);
    let h_bar_p = if c1_p * c2_p == 0.0 {
        h1_p + h2_p
    } else if (h1_p - h2_p).abs() <= 180.0 {
        0.5 * (h1_p + h2_p)
    } else if h1_p + h2_p < 360.0 {
        0.5 * (h1_p + h2_p + 360.0)
    } else {
        0.5 * (h1_p + h2_p - 360.0)
    };

    let t = 1.0 - 0.17 * ((h_bar_p - 30.0) * PI / 180.0).cos()
        + 0.24 * ((2.0 * h_bar_p) * PI / 180.0).cos()
        + 0.32 * ((3.0 * h_bar_p + 6.0) * PI / 180.0).cos()
        - 0.20 * ((4.0 * h_bar_p - 63.0) * PI / 180.0).cos();

    let d_theta = 30.0 * (-((h_bar_p - 275.0) / 25.0).powi(2)).exp();
    let c_bar_p7 = c_bar_p.powi(7);
    let r_c = 2.0 * (c_bar_p7 / (c_bar_p7 + 25.0f32.powi(7))).sqrt();

    let l_m50 = (l_bar_p - 50.0).powi(2);
    let s_l = 1.0 + (0.015 * l_m50) / (20.0 + l_m50).sqrt();
    let s_c = 1.0 + 0.045 * c_bar_p;
    let s_h = 1.0 + 0.015 * c_bar_p * t;
    let r_t = -(2.0 * d_theta * PI / 180.0).sin() * r_c;

    let term_l = dl_p / s_l;
    let term_c = dc_p / s_c;
    let term_h = d_big_h_p / s_h;
    (term_l * term_l + term_c * term_c + term_h * term_h + r_t * term_c * term_h)
        .max(0.0)
        .sqrt()
}

/// Tiện ích đo ΔE2000 trực tiếp giữa hai màu sRGB `[0, 1]`.
pub fn delta_e_srgb(a: [f32; 3], b: [f32; 3]) -> f32 {
    ciede2000(srgb_to_lab(a), srgb_to_lab(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_colors_have_zero_delta_e() {
        assert!(delta_e_srgb([0.5, 0.3, 0.2], [0.5, 0.3, 0.2]) < 1e-5);
    }

    #[test]
    fn sharma_reference_pair() {
        // Cặp kiểm chứng kinh điển #1 của Sharma et al. (2005): ΔE2000 = 2.0425.
        let d = ciede2000([50.0, 2.6772, -79.7751], [50.0, 0.0, -82.7485]);
        assert!((d - 2.0425).abs() < 0.01, "ΔE2000 = {d}");
    }
}
