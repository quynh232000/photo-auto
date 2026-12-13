//! Ma trận không gian màu và cân bằng trắng Bradford (bước 1–3, ADR-05).
//!
//! - Bước 1: Camera RGB → sRGB tuyến tính (`rgb_cam` của LibRaw) → Rec.2020 tuyến tính D65.
//! - Bước 2: Temp/Tint → quỹ tích Planck (xấp xỉ Kim 2002) + dịch pháp tuyến uv 1960
//!   (1 đơn vị tint = 1/3000) → Bradford CAT sang D65 (6500 K, tint 0).
//! - Bước 3: Phơi sáng `2^EV`, gộp chung vào một ma trận 3×3 với WB để chạy trong 1 phép nhân.

#![allow(clippy::excessive_precision)]

/// Ma trận 3×3 theo hàng (`m[hàng][cột]`).
pub type Mat3 = [[f32; 3]; 3];

/// Ma trận chuyển sRGB / Rec.709 tuyến tính (D65) → Rec.2020 tuyến tính (D65).
pub const SRGB_TO_REC2020: Mat3 = [
    [0.627_403_9, 0.329_283_0, 0.043_313_1],
    [0.069_097_3, 0.919_540_4, 0.011_362_3],
    [0.016_391_4, 0.088_013_3, 0.895_595_3],
];

/// Ma trận chuyển Rec.2020 tuyến tính (D65) → sRGB / Rec.709 tuyến tính (D65).
pub const REC2020_TO_SRGB: Mat3 = [
    [1.660_491_0, -0.587_641_1, -0.072_849_9],
    [-0.124_550_5, 1.132_899_9, -0.008_349_4],
    [-0.018_150_8, -0.100_578_9, 1.118_729_7],
];

/// Ma trận Rec.2020 tuyến tính → CIE XYZ (D65).
pub const REC2020_TO_XYZ: Mat3 = [
    [0.636_958_0, 0.144_616_9, 0.168_881_0],
    [0.262_700_2, 0.677_998_1, 0.059_301_7],
    [0.000_000_0, 0.028_072_7, 1.060_985_1],
];

/// Ma trận CIE XYZ (D65) → Rec.2020 tuyến tính.
pub const XYZ_TO_REC2020: Mat3 = [
    [1.716_651_2, -0.355_670_8, -0.253_366_3],
    [-0.666_684_4, 1.616_481_2, 0.015_768_5],
    [0.017_639_9, -0.042_770_6, 0.942_103_1],
];

/// Ma trận Bradford XYZ → LMS.
const BRADFORD: Mat3 = [
    [0.895_100_0, 0.266_400_0, -0.161_400_0],
    [-0.750_200_0, 1.713_500_0, 0.036_700_0],
    [0.038_900_0, -0.068_500_0, 1.029_600_0],
];

/// Ma trận nghịch đảo Bradford LMS → XYZ.
const BRADFORD_INV: Mat3 = [
    [0.986_992_9, -0.147_054_3, 0.159_962_7],
    [0.432_305_3, 0.518_360_3, 0.049_291_2],
    [-0.008_528_7, 0.040_042_8, 0.968_486_7],
];

/// Nhân ma trận 3×3 với vector 3 chiều.
#[inline]
pub fn mul_vec(m: &Mat3, v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

/// Nhân hai ma trận 3×3 (`a * b`).
#[inline]
pub fn mul_mat(a: &Mat3, b: &Mat3) -> Mat3 {
    let mut out = [[0.0f32; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            out[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c];
        }
    }
    out
}

/// Nhân ma trận 3×3 với vô hướng `s`.
#[inline]
pub fn scale_mat(m: &Mat3, s: f32) -> Mat3 {
    [
        [m[0][0] * s, m[0][1] * s, m[0][2] * s],
        [m[1][0] * s, m[1][1] * s, m[1][2] * s],
        [m[2][0] * s, m[2][1] * s, m[2][2] * s],
    ]
}

/// Ma trận bước 1: đổi Camera RGB (đã WB as-shot) sang Rec.2020 tuyến tính.
pub fn camera_to_rec2020(cam_to_srgb: &Mat3) -> Mat3 {
    mul_mat(&SRGB_TO_REC2020, cam_to_srgb)
}

/// Toạ độ sắc độ CIE xy trên quỹ tích Planck theo xấp xỉ Kim (2002) cho `temp` ∈ [1667, 25000] K.
fn planck_xy(temp: f32) -> (f64, f64) {
    let t = f64::from(temp.clamp(1667.0, 25000.0));
    let inv_t = 1.0 / t;
    let inv_t2 = inv_t * inv_t;
    let inv_t3 = inv_t2 * inv_t;

    let x = if t <= 4000.0 {
        -0.2661239e9 * inv_t3 - 0.2343580e6 * inv_t2 + 0.8776956e3 * inv_t + 0.179910
    } else {
        -3.0258469e9 * inv_t3 + 2.1070379e6 * inv_t2 + 0.2226347e3 * inv_t + 0.240390
    };

    let x2 = x * x;
    let x3 = x2 * x;
    let y = if t <= 2222.0 {
        -1.1063814 * x3 - 1.34811020 * x2 + 2.18555832 * x - 0.20219683
    } else if t <= 4000.0 {
        -0.9549476 * x3 - 1.37418593 * x2 + 2.09137015 * x - 0.16748867
    } else {
        3.0817580 * x3 - 5.87338670 * x2 + 3.75112997 * x - 0.37001483
    };
    (x, y)
}

/// Đổi CIE xy sang CIE 1960 UCS (u, v).
fn xy_to_uv(x: f64, y: f64) -> (f64, f64) {
    let d = -2.0 * x + 12.0 * y + 3.0;
    (4.0 * x / d, 6.0 * y / d)
}

/// Đổi CIE 1960 UCS (u, v) sang điểm trắng CIE XYZ (Y = 1).
fn uv_to_xyz(u: f64, v: f64) -> [f32; 3] {
    let denom = 2.0 * u - 8.0 * v + 4.0;
    let x = 3.0 * u / denom;
    let y = 2.0 * v / denom;
    [(x / y) as f32, 1.0, ((1.0 - x - y) / y) as f32]
}

/// Điểm trắng CIE XYZ (Y = 1) ứng với `(temp, tint)`:
/// `temp` theo quỹ tích Planck, `tint` dịch theo pháp tuyến trong uv 1960 (1 đơn vị = 1/3000).
pub fn temp_tint_to_xyz(temp: f32, tint: f32) -> [f32; 3] {
    let (x0, y0) = planck_xy(temp);
    let (u0, v0) = xy_to_uv(x0, y0);

    // Tiếp tuyến số quanh `temp` để lấy vectơ pháp tuyến của quỹ tích Planck trong không gian uv.
    let dt = (temp * 0.005).max(1.0);
    let (x1, y1) = planck_xy(temp + dt);
    let (u1, v1) = xy_to_uv(x1, y1);
    let du = u1 - u0;
    let dv = v1 - v0;
    let len = (du * du + dv * dv).sqrt().max(1e-12);
    // Pháp tuyến hướng về phía xanh lá (v tăng) khi tint < 0, hồng/tím khi tint > 0.
    let nx = -dv / len;
    let ny = du / len;
    let duv = -f64::from(tint) / 3000.0;

    uv_to_xyz(u0 + nx * duv, v0 + ny * duv)
}

/// Ma trận gộp bước 2 (WB Bradford từ `(temp, tint)` về 6500 K / tint 0) và bước 3
/// (Exposure `2^ev`) tác động trực tiếp trên không gian Rec.2020 tuyến tính.
pub fn wb_exposure_matrix(temp: f32, tint: f32, ev: f32) -> Mat3 {
    let src_xyz = temp_tint_to_xyz(temp, tint);
    let dst_xyz = temp_tint_to_xyz(6500.0, 0.0);

    let src_lms = mul_vec(&BRADFORD, src_xyz);
    let dst_lms = mul_vec(&BRADFORD, dst_xyz);

    let diag: Mat3 = [
        [dst_lms[0] / src_lms[0].max(1e-6), 0.0, 0.0],
        [0.0, dst_lms[1] / src_lms[1].max(1e-6), 0.0],
        [0.0, 0.0, dst_lms[2] / src_lms[2].max(1e-6)],
    ];

    let cat_xyz = mul_mat(&BRADFORD_INV, &mul_mat(&diag, &BRADFORD));
    let cat_rec2020 = mul_mat(&XYZ_TO_REC2020, &mul_mat(&cat_xyz, &REC2020_TO_XYZ));
    scale_mat(&cat_rec2020, 2.0f32.powf(ev))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_wb_and_zero_ev_is_identity_matrix() {
        let m = wb_exposure_matrix(6500.0, 0.0, 0.0);
        for (r, row) in m.iter().enumerate() {
            for (c, &val) in row.iter().enumerate() {
                let expected = if r == c { 1.0 } else { 0.0 };
                assert!((val - expected).abs() < 1e-4, "m[{r}][{c}] = {val}");
            }
        }
    }

    #[test]
    fn srgb_rec2020_roundtrip() {
        let m = mul_mat(&REC2020_TO_SRGB, &SRGB_TO_REC2020);
        for (r, row) in m.iter().enumerate() {
            for (c, &val) in row.iter().enumerate() {
                let expected = if r == c { 1.0 } else { 0.0 };
                assert!((val - expected).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn positive_ev_doubles_values() {
        let m = wb_exposure_matrix(6500.0, 0.0, 1.0);
        let out = mul_vec(&m, [0.18, 0.18, 0.18]);
        assert!((out[0] - 0.36).abs() < 1e-4);
        assert!((out[1] - 0.36).abs() < 1e-4);
        assert!((out[2] - 0.36).abs() < 1e-4);
    }
}
