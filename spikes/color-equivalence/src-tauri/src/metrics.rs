//! Đo sai khác màu: ΔE2000 giữa hai giá trị sRGB, và histogram để lấy P99 trên toàn bộ
//! hàng tỉ điểm ảnh mà không phải giữ hết trong RAM.

/// Giải mã sRGB → tuyến tính.
fn srgb_eotf(v: f32) -> f64 {
    let v = v.clamp(0.0, 1.0) as f64;
    if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// RGB mã hoá sRGB (0..1) → CIELAB (D65), tính bằng f64.
pub fn lab(srgb: [f32; 3]) -> [f64; 3] {
    let [r, g, b] = srgb.map(srgb_eotf);
    let x = (0.412_456_4 * r + 0.357_576_1 * g + 0.180_437_5 * b) / 0.950_47;
    let y = 0.212_672_9 * r + 0.715_152_2 * g + 0.072_175_0 * b;
    let z = (0.019_333_9 * r + 0.119_192 * g + 0.950_304_1 * b) / 1.088_83;
    let f = |t: f64| if t > 216.0 / 24389.0 { t.cbrt() } else { (24389.0 / 27.0 * t + 16.0) / 116.0 };
    let (fx, fy, fz) = (f(x), f(y), f(z));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// Khoảng cách màu CIEDE2000 giữa hai màu Lab (theo công thức chuẩn của Sharma, Wu, Dalal 2005).
/// Khoảng 1,0 là ngưỡng mắt thường bắt đầu thấy khác khi đặt cạnh nhau.
pub fn delta_e2000(p: [f64; 3], q: [f64; 3]) -> f64 {
    let (l1, a1, b1) = (p[0], p[1], p[2]);
    let (l2, a2, b2) = (q[0], q[1], q[2]);
    let c1 = (a1 * a1 + b1 * b1).sqrt();
    let c2 = (a2 * a2 + b2 * b2).sqrt();
    let cb7 = ((c1 + c2) / 2.0).powi(7);
    let g = 0.5 * (1.0 - (cb7 / (cb7 + 25f64.powi(7))).sqrt());
    let (a1p, a2p) = ((1.0 + g) * a1, (1.0 + g) * a2);
    let (c1p, c2p) = ((a1p * a1p + b1 * b1).sqrt(), (a2p * a2p + b2 * b2).sqrt());
    let hue = |b: f64, a: f64| {
        if a == 0.0 && b == 0.0 {
            0.0
        } else {
            let h = b.atan2(a).to_degrees();
            if h < 0.0 { h + 360.0 } else { h }
        }
    };
    let (h1, h2) = (hue(b1, a1p), hue(b2, a2p));
    let dl = l2 - l1;
    let dc = c2p - c1p;
    let dhp = if c1p * c2p == 0.0 {
        0.0
    } else if (h2 - h1).abs() <= 180.0 {
        h2 - h1
    } else if h2 - h1 > 180.0 {
        h2 - h1 - 360.0
    } else {
        h2 - h1 + 360.0
    };
    let dh = 2.0 * (c1p * c2p).sqrt() * (dhp.to_radians() / 2.0).sin();
    let lb = (l1 + l2) / 2.0;
    let cb = (c1p + c2p) / 2.0;
    let hb = if c1p * c2p == 0.0 {
        h1 + h2
    } else if (h1 - h2).abs() <= 180.0 {
        (h1 + h2) / 2.0
    } else if h1 + h2 < 360.0 {
        (h1 + h2 + 360.0) / 2.0
    } else {
        (h1 + h2 - 360.0) / 2.0
    };
    let t = 1.0 - 0.17 * (hb - 30.0).to_radians().cos()
        + 0.24 * (2.0 * hb).to_radians().cos()
        + 0.32 * (3.0 * hb + 6.0).to_radians().cos()
        - 0.20 * (4.0 * hb - 63.0).to_radians().cos();
    let dtheta = 30.0 * (-((hb - 275.0) / 25.0).powi(2)).exp();
    let cb7 = cb.powi(7);
    let rc = 2.0 * (cb7 / (cb7 + 25f64.powi(7))).sqrt();
    let sl = 1.0 + 0.015 * (lb - 50.0).powi(2) / (20.0 + (lb - 50.0).powi(2)).sqrt();
    let sc = 1.0 + 0.045 * cb;
    let sh = 1.0 + 0.015 * cb * t;
    let rt = -(2.0 * dtheta).to_radians().sin() * rc;
    ((dl / sl).powi(2) + (dc / sc).powi(2) + (dh / sh).powi(2) + rt * (dc / sc) * (dh / sh)).sqrt()
}

/// Histogram ΔE với bin cố định: 0..10, bước 0,001; bin cuối gom mọi giá trị ≥ 10.
#[derive(Clone)]
pub struct Hist {
    pub bins: Vec<u64>,
    pub sum: f64,
    pub n: u64,
    pub max: f64,
}

const STEP: f64 = 0.001;
const NBINS: usize = 10_001;

impl Default for Hist {
    fn default() -> Self {
        Hist { bins: vec![0; NBINS], sum: 0.0, n: 0, max: 0.0 }
    }
}

impl Hist {
    /// Thêm một giá trị.
    pub fn add(&mut self, v: f64) {
        let i = ((v / STEP) as usize).min(NBINS - 1);
        self.bins[i] += 1;
        self.sum += v;
        self.n += 1;
        if v > self.max {
            self.max = v;
        }
    }
    /// Gộp histogram khác vào (dùng khi tính song song).
    pub fn merge(&mut self, o: &Hist) {
        for (a, b) in self.bins.iter_mut().zip(&o.bins) {
            *a += b;
        }
        self.sum += o.sum;
        self.n += o.n;
        self.max = self.max.max(o.max);
    }
    /// Giá trị trung bình.
    pub fn mean(&self) -> f64 {
        if self.n == 0 { 0.0 } else { self.sum / self.n as f64 }
    }
    /// Phân vị `q` (0..1), trả về cận trên của bin chứa nó (sai số ≤ 0,001).
    pub fn quantile(&self, q: f64) -> f64 {
        let target = (self.n as f64 * q).ceil() as u64;
        let mut acc = 0;
        for (i, &c) in self.bins.iter().enumerate() {
            acc += c;
            if acc >= target {
                return (i + 1) as f64 * STEP;
            }
        }
        self.max
    }
}
