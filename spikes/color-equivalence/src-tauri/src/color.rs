//! Bản tham chiếu chạy trên CPU của pipeline màu (05 §2), dùng công thức tạm "v0" cho spike D3.
//!
//! - Vào: một điểm ảnh RGB tuyến tính Rec.2020 (scene-referred, có thể > 1 hoặc < 0).
//! - Ra: RGB đã mã hoá sRGB, mỗi kênh trong [0,1].
//!
//! Mọi phép tính dùng f32, cùng thứ tự và cùng các điều kiện chặn với shader trong
//! `src/pipeline.ts`, để so được từng điểm ảnh. Công thức đánh dấu "v0" là giá trị tạm
//! (03-planning yêu cầu có trước D3), **chưa** phải màu chốt cho sản phẩm.
//!
//! Đây là bản mẫu cho crate `pa-color` ở Phase 1.

use serde::Serialize;

// ------------------------------------------------------------------ hằng số (dùng chung với GLSL)

/// Ma trận RGB tuyến tính Rec.2020 → Rec.709 (nghịch đảo của BT.2087), xếp theo hàng.
pub const M2020_TO_709: [f32; 9] = [
    1.660_491, -0.587_641_1, -0.072_849_9, //
    -0.124_550_5, 1.132_899_9, -0.008_349_4, //
    -0.018_150_8, -0.100_578_9, 1.118_729_7,
];
/// Ma trận RGB tuyến tính Rec.2020 → XYZ (điểm trắng D65).
const M2020_TO_XYZ: [f64; 9] = [
    0.636_958_0, 0.144_616_9, 0.168_881_0, //
    0.262_700_2, 0.677_998_1, 0.059_301_7, //
    0.000_000_0, 0.028_072_7, 1.060_985_1,
];
const XYZ_TO_2020: [f64; 9] = [
    1.716_651_2, -0.355_670_8, -0.253_366_3, //
    -0.666_684_4, 1.616_481_2, 0.015_768_5, //
    0.017_639_9, -0.042_770_6, 0.942_103_1,
];
const BRADFORD: [f64; 9] = [0.8951, 0.2664, -0.1614, -0.7502, 1.7135, 0.0367, 0.0389, -0.0685, 1.0296];

/// Tone map v0: Reinhard mở rộng theo từng kênh; giá trị scene bằng `TONEMAP_WHITE` cho ra đúng 1,0.
pub const TONEMAP_WHITE: f32 = 16.0;
/// Tâm 8 dải HSL v0, theo góc hue OkLCh (độ): đỏ, cam, vàng, lục, lam ngọc, lam, tím, hồng.
pub const HSL_CENTERS: [f32; 8] = [20.0, 50.0, 95.0, 140.0, 195.0, 250.0, 290.0, 330.0];
pub const CURVE_SIZE: usize = 1024;

// ------------------------------------------------------------------ tham số

/// Mọi thứ một lần render cần, đã quy về con số (cũng gửi sang shader dưới dạng JSON).
/// Tạo từ recipe bằng `Recipe::params`.
#[derive(Clone, Serialize)]
pub struct Params {
    /// Ma trận 3×3 (xếp theo hàng) gộp WB (Bradford) × exposure, nhân vào RGB tuyến tính Rec.2020.
    pub m_in: [f32; 9],
    /// Số mũ contrast k (1 = tắt), áp trên trục log2 quanh mức xám 0,18.
    pub contrast: f32,
    /// Có áp tone curve không.
    pub use_curve: bool,
    /// Tone curve lấy mẫu đều trên [0,1], `CURVE_SIZE` điểm, trong không gian display Rec.709 gamma 2,4.
    pub curve: Vec<f32>,
    /// Có áp HSL không.
    pub use_hsl: bool,
    /// Mỗi dải: [dịch hue (độ), hệ số chroma − 1, dịch độ sáng L của OkLab].
    pub hsl: [[f32; 3]; 8],
    /// Saturation: chroma nhân thêm (1 + saturation). 0 = tắt.
    pub saturation: f32,
    /// Vibrance: như saturation nhưng mạnh ở màu nhạt, giảm ở tông da. 0 = tắt.
    pub vibrance: f32,
    /// Mức trộn creative LUT, 0..1 (0 = không dùng LUT).
    pub lut_strength: f32,
}

impl Params {
    fn needs_oklab(&self) -> bool {
        self.use_hsl || self.saturation != 0.0 || self.vibrance != 0.0
    }
}

/// LUT 3D dạng lưới đều: creative LUT (từ file `.cube`) hoặc LUT nướng của bước 7–10.
pub struct Lut {
    /// Số điểm lưới mỗi chiều (vd. 33, 65).
    pub size: usize,
    /// Giá trị RGB tại các nút, chỉ số = (b · size + g) · size + r (cùng thứ tự file `.cube`).
    pub data: Vec<f32>,
}

// ------------------------------------------------------------------ toán nhỏ

/// Nhân ma trận 3×3 (xếp theo hàng, f32) với vector RGB.
fn mul3(m: &[f32; 9], v: [f32; 3]) -> [f32; 3] {
    [
        m[0] * v[0] + m[1] * v[1] + m[2] * v[2],
        m[3] * v[0] + m[4] * v[1] + m[5] * v[2],
        m[6] * v[0] + m[7] * v[1] + m[8] * v[2],
    ]
}

/// Nhân hai ma trận 3×3 (f64).
fn mm64(a: &[f64; 9], b: &[f64; 9]) -> [f64; 9] {
    let mut r = [0f64; 9];
    for i in 0..3 {
        for j in 0..3 {
            r[i * 3 + j] = (0..3).map(|k| a[i * 3 + k] * b[k * 3 + j]).sum();
        }
    }
    r
}

/// Nhân ma trận 3×3 (f64) với vector.
fn mv64(m: &[f64; 9], v: [f64; 3]) -> [f64; 3] {
    [
        m[0] * v[0] + m[1] * v[1] + m[2] * v[2],
        m[3] * v[0] + m[4] * v[1] + m[5] * v[2],
        m[6] * v[0] + m[7] * v[1] + m[8] * v[2],
    ]
}

/// Nghịch đảo ma trận 3×3 (f64) theo công thức định thức.
fn inv64(m: &[f64; 9]) -> [f64; 9] {
    let [a, b, c, d, e, f, g, h, i] = *m;
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    [
        (e * i - f * h) / det,
        (c * h - b * i) / det,
        (b * f - c * e) / det,
        (f * g - d * i) / det,
        (a * i - c * g) / det,
        (c * d - a * f) / det,
        (d * h - e * g) / det,
        (b * g - a * h) / det,
        (a * e - b * d) / det,
    ]
}

// ------------------------------------------------------------------ cân bằng trắng (v0)

/// Toạ độ xy trên quỹ tích Planck cho nhiệt độ màu `t` (K), xấp xỉ bậc ba của Kim và cộng sự (2002).
/// Ngoài khoảng 1667–25000 K thì kẹp về biên.
fn planck_xy(t: f64) -> (f64, f64) {
    let t = t.clamp(1667.0, 25000.0);
    let x = if t <= 4000.0 {
        -0.266_123_9e9 / t.powi(3) - 0.234_358_9e6 / t.powi(2) + 0.877_695_6e3 / t + 0.179_910
    } else {
        -3.025_846_9e9 / t.powi(3) + 2.107_037_9e6 / t.powi(2) + 0.222_634_7e3 / t + 0.240_390
    };
    let y = if t <= 2222.0 {
        -1.106_381_4 * x.powi(3) - 1.348_110_20 * x.powi(2) + 2.185_558_32 * x - 0.202_196_83
    } else if t <= 4000.0 {
        -0.954_947_6 * x.powi(3) - 1.374_185_93 * x.powi(2) + 2.091_370_15 * x - 0.167_488_67
    } else {
        3.081_758_0 * x.powi(3) - 5.873_386_70 * x.powi(2) + 3.751_129_97 * x - 0.370_014_83
    };
    (x, y)
}

/// Điểm trắng XYZ (Y = 1) của cặp (temp, tint).
///
/// Lấy xy trên quỹ tích Planck, rồi dịch theo pháp tuyến của quỹ tích trong không gian uv CIE 1960.
/// Thang v0: 1 đơn vị tint = 1/3000 uv (theo DNG SDK); tint dương = về phía hồng tím.
fn white_xyz(temp: f64, tint: f64) -> [f64; 3] {
    let uv = |(x, y): (f64, f64)| {
        let d = -2.0 * x + 12.0 * y + 3.0;
        (4.0 * x / d, 6.0 * y / d)
    };
    let (u0, v0) = uv(planck_xy(temp));
    let (u1, v1) = uv(planck_xy(temp + 10.0));
    let (du, dv) = (u1 - u0, v1 - v0);
    let len = (du * du + dv * dv).sqrt().max(1e-12);
    // normal pointing away from green (towards magenta) for positive tint
    let (nu, nv) = (dv / len, -du / len);
    let (u, v) = (u0 + nu * tint / 3000.0, v0 + nv * tint / 3000.0);
    let d = 2.0 * u - 8.0 * v + 4.0;
    let (x, y) = (3.0 * u / d, 2.0 * v / d);
    [x / y, 1.0, (1.0 - x - y) / y]
}

/// Ma trận WB 3×3 cho RGB tuyến tính Rec.2020.
///
/// Nghĩa v0: `temp`/`tint` mô tả nguồn sáng của cảnh. Ma trận đưa nguồn sáng đó về chuẩn trung
/// tính (6500 K, tint 0) bằng phép thích nghi màu Bradford. Với 6500/0, ma trận là đơn vị.
pub fn wb_matrix(temp: f64, tint: f64) -> [f64; 9] {
    let src = white_xyz(temp, tint);
    let dst = white_xyz(6500.0, 0.0);
    let (ls, ld) = (mv64(&BRADFORD, src), mv64(&BRADFORD, dst));
    let diag = [ld[0] / ls[0], 0.0, 0.0, 0.0, ld[1] / ls[1], 0.0, 0.0, 0.0, ld[2] / ls[2]];
    let cat = mm64(&inv64(&BRADFORD), &mm64(&diag, &BRADFORD));
    mm64(&XYZ_TO_2020, &mm64(&cat, &M2020_TO_XYZ))
}

/// Ma trận vào cuối cùng = WB(temp, tint) × 2^ev, đổi sang f32 để dùng chung với shader.
pub fn input_matrix(temp: f64, tint: f64, ev: f64) -> [f32; 9] {
    let m = wb_matrix(temp, tint);
    let s = 2f64.powf(ev);
    m.map(|v| (v * s) as f32)
}

// ------------------------------------------------------------------ đường cong tông

/// Dựng tone curve từ các điểm điều khiển bằng spline bậc ba đơn điệu (Fritsch–Carlson), không bị
/// đảo tông. `points`: các cặp [x, y] trong [0,1], x tăng dần. Trả về `CURVE_SIZE` mẫu đều trên [0,1].
pub fn bake_curve(points: &[[f32; 2]]) -> Vec<f32> {
    let n = points.len();
    let (xs, ys): (Vec<f64>, Vec<f64>) = points.iter().map(|p| (p[0] as f64, p[1] as f64)).unzip();
    let d: Vec<f64> = (0..n - 1).map(|i| (ys[i + 1] - ys[i]) / (xs[i + 1] - xs[i])).collect();
    let mut m = vec![0f64; n];
    m[0] = d[0];
    m[n - 1] = d[n - 2];
    for i in 1..n - 1 {
        m[i] = if d[i - 1] * d[i] <= 0.0 { 0.0 } else { (d[i - 1] + d[i]) / 2.0 };
    }
    for i in 0..n - 1 {
        if d[i] == 0.0 {
            m[i] = 0.0;
            m[i + 1] = 0.0;
            continue;
        }
        let (a, b) = (m[i] / d[i], m[i + 1] / d[i]);
        let s = a * a + b * b;
        if s > 9.0 {
            let t = 3.0 / s.sqrt();
            m[i] = t * a * d[i];
            m[i + 1] = t * b * d[i];
        }
    }
    (0..CURVE_SIZE)
        .map(|k| {
            let x = k as f64 / (CURVE_SIZE - 1) as f64;
            if x <= xs[0] {
                return ys[0] as f32;
            }
            if x >= xs[n - 1] {
                return ys[n - 1] as f32;
            }
            let i = (0..n - 1).find(|&i| x <= xs[i + 1]).unwrap();
            let h = xs[i + 1] - xs[i];
            let t = (x - xs[i]) / h;
            let (t2, t3) = (t * t, t * t * t);
            let y = (2.0 * t3 - 3.0 * t2 + 1.0) * ys[i]
                + (t3 - 2.0 * t2 + t) * h * m[i]
                + (-2.0 * t3 + 3.0 * t2) * ys[i + 1]
                + (t3 - t2) * h * m[i + 1];
            y.clamp(0.0, 1.0) as f32
        })
        .collect()
}

/// Tra tone curve đã lấy mẫu tại `v` (nội suy tuyến tính giữa hai mẫu kề nhau).
fn curve_at(c: &[f32], v: f32) -> f32 {
    let x = v.clamp(0.0, 1.0) * (CURVE_SIZE - 1) as f32;
    let i = (x.floor() as usize).min(CURVE_SIZE - 2);
    let f = x - i as f32;
    c[i] + (c[i + 1] - c[i]) * f
}

// ------------------------------------------------------------------ OkLab

/// Căn bậc ba giữ dấu (viết bằng `powf` để khớp với `pow` bên GLSL).
fn cbrt_s(x: f32) -> f32 {
    if x < 0.0 { -(-x).powf(1.0 / 3.0) } else { x.powf(1.0 / 3.0) }
}

/// RGB tuyến tính Rec.709 → OkLab (Björn Ottosson, 2020).
fn lin709_to_oklab(c: [f32; 3]) -> [f32; 3] {
    let l = 0.412_221_47 * c[0] + 0.536_332_55 * c[1] + 0.051_445_995 * c[2];
    let m = 0.211_903_5 * c[0] + 0.680_699_5 * c[1] + 0.107_396_96 * c[2];
    let s = 0.088_302_46 * c[0] + 0.281_718_84 * c[1] + 0.629_978_7 * c[2];
    let (l, m, s) = (cbrt_s(l), cbrt_s(m), cbrt_s(s));
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

/// OkLab → RGB tuyến tính Rec.709.
fn oklab_to_lin709(c: [f32; 3]) -> [f32; 3] {
    let l = c[0] + 0.396_337_78 * c[1] + 0.215_803_76 * c[2];
    let m = c[0] - 0.105_561_346 * c[1] - 0.063_854_17 * c[2];
    let s = c[0] - 0.089_484_18 * c[1] - 1.291_485_5 * c[2];
    let (l, m, s) = (l * l * l, m * m * m, s * s * s);
    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
}

/// Bước 8–9 (v0): HSL theo 8 dải, rồi saturation và vibrance, tính trong OkLCh.
/// Vào/ra: RGB display Rec.709 gamma 2,4, mỗi kênh [0,1].
fn hsl_vib(p: &Params, d: [f32; 3]) -> [f32; 3] {
    let lin = d.map(|v| v.powf(2.4));
    let lab = lin709_to_oklab(lin);
    let mut l = lab[0];
    let mut c = (lab[1] * lab[1] + lab[2] * lab[2]).sqrt();
    let mut h = lab[2].atan2(lab[1]).to_degrees();
    if h < 0.0 {
        h += 360.0;
    }
    if p.use_hsl {
        // raised-cosine weights between the two neighbouring band centres (partition of unity)
        let mut j = 7usize;
        for k in 0..8 {
            if h >= HSL_CENTERS[k] {
                j = k;
            }
        }
        let c0 = HSL_CENTERS[j];
        let mut c1 = HSL_CENTERS[(j + 1) % 8];
        let mut hh = h;
        if c1 <= c0 {
            c1 += 360.0;
        }
        if hh < c0 {
            hh += 360.0;
        }
        let t = (hh - c0) / (c1 - c0);
        let w0 = 0.5 + 0.5 * (std::f32::consts::PI * t).cos();
        let w1 = 1.0 - w0;
        let (a, b) = (&p.hsl[j], &p.hsl[(j + 1) % 8]);
        let colorful = (c / 0.1).min(1.0);
        h += (w0 * a[0] + w1 * b[0]) * colorful;
        c *= 1.0 + w0 * a[1] + w1 * b[1];
        l += (w0 * a[2] + w1 * b[2]) * colorful;
    }
    c *= 1.0 + p.saturation;
    if p.vibrance != 0.0 {
        // stronger on muted colours, halved on skin hues (≈ 30°–80°)
        let muted = 1.0 - (c / 0.25).min(1.0);
        let skin = 1.0 - 0.5 * (1.0 - ((h - 55.0) / 25.0).clamp(-1.0, 1.0).abs());
        c *= 1.0 + p.vibrance * muted * skin;
    }
    let c = c.max(0.0);
    let hr = h.to_radians();
    let lin = oklab_to_lin709([l, c * hr.cos(), c * hr.sin()]);
    lin.map(|v| v.clamp(0.0, 1.0).powf(1.0 / 2.4))
}

// ------------------------------------------------------------------ LUT 3D

/// Tra LUT 3D bằng nội suy tứ diện. `d`: RGB trong [0,1]³ (ngoài khoảng thì kẹp).
/// Chia ô lập phương thành 6 tứ diện theo thứ tự lớn bé của phần lẻ r, g, b.
pub fn lut_tetra(lut: &Lut, d: [f32; 3]) -> [f32; 3] {
    let n = lut.size;
    let s = (n - 1) as f32;
    let f = d.map(|v| v.clamp(0.0, 1.0) * s);
    let i0 = f.map(|v| (v.floor() as usize).min(n - 2));
    let fr = [f[0] - i0[0] as f32, f[1] - i0[1] as f32, f[2] - i0[2] as f32];
    let at = |dr: usize, dg: usize, db: usize| -> [f32; 3] {
        let k = (((i0[2] + db) * n + i0[1] + dg) * n + i0[0] + dr) * 3;
        [lut.data[k], lut.data[k + 1], lut.data[k + 2]]
    };
    let (x, y, z) = (fr[0], fr[1], fr[2]);
    let c000 = at(0, 0, 0);
    let c111 = at(1, 1, 1);
    // pick the tetrahedron, weights (w0..w3) on (c000, a, b, c111)
    let (a, b, w) = if x >= y {
        if y >= z {
            (at(1, 0, 0), at(1, 1, 0), [1.0 - x, x - y, y - z, z])
        } else if x >= z {
            (at(1, 0, 0), at(1, 0, 1), [1.0 - x, x - z, z - y, y])
        } else {
            (at(0, 0, 1), at(1, 0, 1), [1.0 - z, z - x, x - y, y])
        }
    } else if z >= y {
        (at(0, 0, 1), at(0, 1, 1), [1.0 - z, z - y, y - x, x])
    } else if z >= x {
        (at(0, 1, 0), at(0, 1, 1), [1.0 - y, y - z, z - x, x])
    } else {
        (at(0, 1, 0), at(1, 1, 0), [1.0 - y, y - x, x - z, z])
    };
    [0, 1, 2].map(|c| w[0] * c000[c] + w[1] * a[c] + w[2] * b[c] + w[3] * c111[c])
}

// ------------------------------------------------------------------ pipeline

/// Hàm truyền sRGB: tuyến tính → mã hoá.
fn srgb_oetf(x: f32) -> f32 {
    if x <= 0.003_130_8 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }
}

/// Bước 2–6: WB × exposure, contrast, tone map; rồi đổi sang display Rec.709 gamma 2,4.
/// Vào: RGB tuyến tính Rec.2020. Ra: RGB display, mỗi kênh [0,1].
#[inline]
pub fn scene_to_display(p: &Params, rgb: [f32; 3]) -> [f32; 3] {
    // 2–3: WB × exposure
    let mut x = mul3(&p.m_in, rgb);
    // 5: contrast in log2 around 0.18 (v0: negatives clipped first)
    for v in &mut x {
        *v = v.max(0.0);
        if p.contrast != 1.0 && *v > 1e-10 {
            *v = 0.18 * ((*v / 0.18).log2() * p.contrast).exp2();
        }
    }
    // 6: tone map (v0 extended Reinhard, per channel), still Rec.2020
    let w2 = TONEMAP_WHITE * TONEMAP_WHITE;
    for v in &mut x {
        *v = (*v * (1.0 + *v / w2) / (1.0 + *v)).min(1.0);
    }
    // → display Rec.709, gamma 2.4
    let y = mul3(&M2020_TO_709, x);
    y.map(|v| v.clamp(0.0, 1.0).powf(1.0 / 2.4))
}

/// Bước 7–10: tone curve, HSL, vibrance/saturation, creative LUT.
/// Chỉ phụ thuộc giá trị display, nên nướng được thành LUT 3D (xem [`bake`]).
#[inline]
pub fn display_stage(p: &Params, lut: Option<&Lut>, mut d: [f32; 3]) -> [f32; 3] {
    // 7: tone curve
    if p.use_curve {
        d = d.map(|v| curve_at(&p.curve, v));
    }
    // 8–9: HSL, vibrance, saturation (OkLCh)
    if p.needs_oklab() {
        d = hsl_vib(p, d);
    }
    // 10: creative LUT
    if let Some(l) = lut {
        if p.lut_strength > 0.0 {
            let t = lut_tetra(l, d);
            d = [0, 1, 2].map(|c| d[c] + (t[c] - d[c]) * p.lut_strength);
        }
    }
    d
}

/// Bước 12: display gamma 2,4 → tuyến tính → mã hoá sRGB.
#[inline]
pub fn encode(d: [f32; 3]) -> [f32; 3] {
    d.map(|v| srgb_oetf(v.clamp(0.0, 1.0).powf(2.4)))
}

/// Render một điểm ảnh, tính trực tiếp mọi bước. Vào: RGB tuyến tính Rec.2020.
/// Ra: sRGB, mỗi kênh [0,1].
#[inline]
pub fn render_pixel(p: &Params, lut: Option<&Lut>, rgb: [f32; 3]) -> [f32; 3] {
    encode(display_stage(p, lut, scene_to_display(p, rgb)))
}

/// Nướng bước 7–10 thành LUT n³: tính [`display_stage`] tại từng nút lưới (song song).
/// Lưới và thứ tự giống atlas bên GLSL. Với n = 65, CPU mất vài ms.
pub fn bake(p: &Params, lut: Option<&Lut>, n: usize) -> Lut {
    use rayon::prelude::*;
    let s = (n - 1) as f32;
    let mut data = vec![0f32; n * n * n * 3];
    data.par_chunks_mut(3).enumerate().for_each(|(i, o)| {
        let (r, g, b) = (i % n, (i / n) % n, i / (n * n));
        o.copy_from_slice(&display_stage(p, lut, [r as f32 / s, g as f32 / s, b as f32 / s]));
    });
    Lut { size: n, data }
}

/// Render một điểm ảnh, bước 7–10 lấy từ LUT đã nướng (đặc tả chốt sau D3).
#[inline]
pub fn render_pixel_baked(p: &Params, baked: &Lut, rgb: [f32; 3]) -> [f32; 3] {
    encode(lut_tetra(baked, scene_to_display(p, rgb)))
}
