//! Bước 4 của pipeline màu (05-pipeline-spec §2): Highlights, Shadows, Whites, Blacks.
//!
//! **Highlights / Shadows** chỉnh sáng *cục bộ* theo mask luminance đã làm mờ có giữ biên (guided
//! filter), để nén vùng sáng / nâng vùng tối mà không mất tương phản chi tiết và không sinh quầng
//! sáng quanh cạnh mạnh. Gồm hai phần tách rời:
//! - [`ToneMask`]: hệ số guided filter `[a, b]` trên **lưới thấp cố định** (cạnh dài
//!   [`MASK_EDGE`]) của `log2(luminance)` ảnh đầu vào. Chỉ phụ thuộc ảnh, không phụ thuộc thanh
//!   trượt, nên tính một lần mỗi ảnh. Lưới không theo số pixel của ảnh nguồn, nên ảnh làm việc nửa
//!   cỡ (preview) và ảnh full-size (export) cho cùng một mask.
//! - [`LocalTone`]: từ mask và luminance của chính điểm ảnh suy ra "nền sáng" của vùng, đổi sang
//!   hệ số nhân sáng. Hệ số là một số vô hướng nên áp trước ma trận WB + Exposure cũng cho đúng
//!   kết quả như áp sau (bước 4 đứng sau bước 2–3).
//!
//! Nền sáng tính bằng EV: `base = a · log2(Y) + b + EV`. Guided filter trong miền log2 dịch chuyển
//! đúng theo hằng số, nên đổi Exposure chỉ là cộng `EV`, không phải lọc lại. `Y` lấy **trước** WB
//! người dùng (sau WB as-shot): đổi Temp/Tint làm luminance lệch dưới 0,1 EV, không đáng lọc lại.
//!
//! **Whites / Blacks** ([`Endpoints`]) đặt điểm trắng và điểm đen, là phép *toàn ảnh* theo từng kênh,
//! chạy sau Highlights / Shadows. Vì chỉ phụ thuộc một biến nên được gộp vào bảng tra hàm truyền
//! của `ColorPipeline`, không tốn thêm khi xuất.
//!
//! Preview GPU (`packages/gl-pipeline`) nhận đúng [`ToneMask`] từ Rust và chạy lại công thức của
//! [`LocalTone`] và [`Endpoints`] trong shader; golden test ADR-03 giữ hai bên khớp nhau. Đổi hằng
//! số ở đây phải đổi cả `packages/gl-pipeline/src/{shaders,math}.ts`.

use crate::matrix::Mat3;
use crate::tone::Engine;
use rayon::prelude::*;

/// Cạnh dài của lưới mask (điểm). Ảnh nhỏ hơn thì lưới bằng đúng kích thước ảnh.
pub const MASK_EDGE: usize = 512;

/// Bán kính cửa sổ guided filter, tính theo tỉ lệ cạnh dài của lưới (cũng là của ảnh).
const RADIUS: f32 = 0.025;
/// Ngưỡng phương sai của guided filter (EV²): vùng dao động dưới ~0,7 EV được coi là chi tiết và
/// làm mờ, trên mức đó là cạnh và giữ nguyên.
const EPSILON: f32 = 0.5;
/// Luminance nhỏ nhất đưa vào `log2` (`2^-14`), dưới mọi vùng mà các hàm trọng số còn thay đổi.
const MIN_LUMINANCE: f32 = 1.0 / 16_384.0;
/// `log2(0.18)`: mức xám trung tính, gốc 0 của trục EV.
const LOG2_MID_GRAY: f32 = -2.473_931_2;

/// Mức đổi sáng tối đa của Highlights khi thanh trượt ở ±100 (EV).
const HIGHLIGHTS_EV: f32 = 1.25;
/// Khoảng chuyển của trọng số Highlights (EV so với xám trung tính): 0 ở đầu thấp, 1 ở đầu cao.
const HIGHLIGHTS_RANGE: [f32; 2] = [-0.5, 3.0];
/// Mức đổi sáng tối đa của Shadows khi thanh trượt ở ±100 (EV).
const SHADOWS_EV: f32 = 2.0;
/// Khoảng chuyển của trọng số Shadows (EV so với xám trung tính): 1 ở đầu thấp, 0 ở đầu cao.
const SHADOWS_RANGE: [f32; 2] = [-4.5, 0.5];

/// Độ trong ở +100 kéo chi tiết rộng thêm, ở −100 thu hẹp lại, chừng này phần.
const CLARITY_GAIN: [f32; 2] = [0.7, 0.6];
/// Chi tiết lệch khỏi nền chừng này EV thì mức kéo còn một nửa, để cạnh mạnh không bị gắt.
const CLARITY_SOFT: f32 = 2.0;
/// Khoảng chuyển của trọng số Độ trong (EV so với xám trung tính): tắt ở vùng gần đen, nơi chi tiết chủ yếu là nhiễu.
const CLARITY_RANGE: [f32; 2] = [-7.0, -3.0];

/// Mức đổi sáng tối đa của Whites khi thanh trượt ở ±100 (EV).
const WHITES_EV: f32 = 1.25;
/// Khoảng chuyển của trọng số Whites (EV so với xám trung tính): 0 ở đầu thấp, 1 ở đầu cao.
const WHITES_RANGE: [f32; 2] = [0.5, 3.5];
/// Mức nâng điểm đen khi Blacks = +100 (giá trị scene-linear cộng vào đen tuyệt đối), theo engine. Chân
/// đường cong của engine 2 dốc hơn nên cần cộng nhiều hơn để đen hiện cùng một mức (~22/255).
const fn blacks_lift(engine: Engine) -> f32 {
    match engine {
        Engine::V1 => 0.008,
        Engine::V2 => 0.023,
    }
}
/// Mức hạ điểm đen khi Blacks = −100 (giá trị scene-linear trừ đi, có chân mềm).
const BLACKS_CRUSH: f32 = 0.015;
/// Blacks hết tác dụng từ giá trị scene-linear này (nửa mức xám trung tính).
const BLACKS_RANGE: [f32; 2] = [0.0, 0.09];

/// Hàng luminance của Rec.2020 tuyến tính (hàng Y của ma trận Rec.2020 → XYZ).
const REC2020_LUMA: [f32; 3] = [0.2627002, 0.6779981, 0.0593017];

/// Số điểm ảnh xử lý mỗi lượt trong [`LocalTone::apply`] (vừa một thanh ghi AVX2).
const LANES: usize = 8;

/// Số mẫu mỗi trục cần cho một ô lưới khi dựng [`ToneMask`]. Ảnh làm việc 11 MP có 8 điểm mỗi trục
/// nên được đọc hết; ảnh full-size có 12 (24 MP) tới 19 (61 MP) điểm nên đọc cách 2–3 điểm. Đủ chính
/// xác vì sau đó còn lấy trung bình cửa sổ hàng trăm ô.
const CELL_SAMPLES: f32 = 6.0;

/// Hệ số để tính luminance Rec.2020 từ điểm ảnh ở không gian đầu vào.
///
/// `input_to_rec2020`: ma trận đưa điểm ảnh về Rec.2020 tuyến tính (đơn vị nếu đã là Rec.2020).
/// Trả hàng `w` sao cho `Y = w · rgb`.
pub fn luminance_row(input_to_rec2020: &Mat3) -> [f32; 3] {
    std::array::from_fn(|c| (0..3).map(|r| REC2020_LUMA[r] * input_to_rec2020[r][c]).sum())
}

/// Hệ số guided filter của `log2(luminance)` trên lưới thấp, dùng chung cho preview và export.
#[derive(Debug, Clone, PartialEq)]
pub struct ToneMask {
    /// Số cột của lưới.
    pub width: usize,
    /// Số hàng của lưới.
    pub height: usize,
    /// `[a, b]` mỗi nút lưới, theo hàng từ trên xuống: `nền = a · log2(Y) + b`.
    pub coeffs: Vec<[f32; 2]>,
}

impl ToneMask {
    /// Dựng mask cho ảnh `src_w × src_h` (đã xoay theo EXIF, **chưa cắt**: đổi khung cắt không được
    /// làm đổi tông), lưới cạnh dài [`MASK_EDGE`].
    ///
    /// `luminance(x, y)`: luminance tuyến tính của điểm nguồn (xem [`luminance_row`]), được gọi tối
    /// đa một lần mỗi điểm (xem [`CELL_SAMPLES`]), song song theo hàng lưới. Chi phí ngoài các lời
    /// gọi này: vài ms.
    pub fn build(src_w: usize, src_h: usize, luminance: impl Fn(usize, usize) -> f32 + Sync) -> Self {
        Self::build_with_edge(src_w, src_h, MASK_EDGE, luminance)
    }

    /// Như [`Self::build`] cho ảnh mà mỗi **cột** nằm liền nhau trong bộ nhớ (ảnh dọc: dữ liệu cảm biến
    /// xoay 90°). Đọc theo cột nên nhanh như ảnh ngang; kết quả tương đương.
    pub fn build_by_columns(src_w: usize, src_h: usize, luminance: impl Fn(usize, usize) -> f32 + Sync) -> Self {
        let (width, height) = grid_size(src_w, src_h, MASK_EDGE);
        let turned = log_luminance_grid(src_h, src_w, height, width, |y, x| luminance(x, y));
        let mut log_y = Vec::with_capacity(turned.len());
        for gy in 0..height {
            log_y.extend((0..width).map(|gx| turned[gx * height + gy]));
        }
        Self::from_log_luminance(&log_y, width, height)
    }

    /// Như [`Self::build`] với cạnh dài lưới tuỳ chọn `edge` (điểm, ≥ 1). Dùng cho test cần lưới nhỏ
    /// hơn ảnh; sản phẩm luôn dùng [`MASK_EDGE`].
    pub fn build_with_edge(
        src_w: usize,
        src_h: usize,
        edge: usize,
        luminance: impl Fn(usize, usize) -> f32 + Sync,
    ) -> Self {
        let (width, height) = grid_size(src_w, src_h, edge);
        let log_y = log_luminance_grid(src_w, src_h, width, height, luminance);
        Self::from_log_luminance(&log_y, width, height)
    }

    /// Lọc lưới `log2(luminance)` `width × height` thành mask.
    fn from_log_luminance(log_y: &[f32], width: usize, height: usize) -> Self {
        let radius = ((RADIUS * width.max(height) as f32).round() as usize).max(1);
        let coeffs = guided_coeffs(log_y, width, height, radius);
        Self { width, height, coeffs }
    }

    /// Mask trung tính (`a = 1, b = 0`): nền sáng của mỗi điểm là chính nó, tức Highlights/Shadows
    /// thành phép toàn ảnh. Dùng khi chưa có mask thật.
    pub fn neutral() -> Self {
        Self {
            width: 1,
            height: 1,
            coeffs: vec![[1.0, 0.0]],
        }
    }

    /// Hệ số `[a, b]` tại toạ độ chuẩn hoá `(u, v)` (0..1, gốc trên-trái, tâm điểm ảnh `(x + ½) / W`),
    /// nội suy song tuyến giữa các nút lưới, kẹp ở mép.
    #[inline]
    pub fn sample(&self, u: f32, v: f32) -> [f32; 2] {
        let gx = (u * self.width as f32 - 0.5).clamp(0.0, (self.width - 1) as f32);
        let gy = (v * self.height as f32 - 0.5).clamp(0.0, (self.height - 1) as f32);
        let (x0, y0) = (gx as usize, gy as usize);
        let (fx, fy) = (gx - x0 as f32, gy - y0 as f32);
        let x1 = (x0 + 1).min(self.width - 1);
        let top = &self.coeffs[y0 * self.width..][..self.width];
        let bottom = &self.coeffs[(y0 + 1).min(self.height - 1) * self.width..][..self.width];
        let (c00, c10, c01, c11) = (top[x0], top[x1], bottom[x0], bottom[x1]);
        std::array::from_fn(|i| {
            let t = c00[i] + (c10[i] - c00[i]) * fx;
            let b = c01[i] + (c11[i] - c01[i]) * fx;
            t + (b - t) * fy
        })
    }

    /// Vị trí trên lưới của từng cột ảnh có toạ độ chuẩn hoá `u` (cùng quy ước với [`Self::sample`]),
    /// để đọc nhanh bằng [`MaskBand::at`].
    pub fn columns(&self, u: impl Iterator<Item = f32>) -> Vec<GridColumn> {
        u.map(|u| {
            let g = (u * self.width as f32 - 0.5).clamp(0.0, (self.width - 1) as f32);
            GridColumn {
                index: g as u32,
                frac: g - g.floor(),
            }
        })
        .collect()
    }

    /// Nội suy sẵn theo chiều dọc cho một dải hàng ảnh có toạ độ chuẩn hoá `v`.
    ///
    /// Chi phí bằng `(số cột lưới) × (số hàng)` phép nội suy, không đáng kể so với số điểm ảnh của dải.
    pub fn band(&self, v: impl Iterator<Item = f32>) -> MaskBand {
        let rows: Vec<(usize, usize, f32)> = v
            .map(|v| {
                let g = (v * self.height as f32 - 0.5).clamp(0.0, (self.height - 1) as f32);
                let y0 = g as usize;
                (
                    y0 * self.width,
                    (y0 + 1).min(self.height - 1) * self.width,
                    g - y0 as f32,
                )
            })
            .collect();
        let mut coeffs = Vec::with_capacity((self.width + 1) * rows.len());
        // Lặp lại cột cuối một lần để `at` không phải kẹp chỉ số.
        for x in (0..self.width).chain(Some(self.width - 1)) {
            for &(top, bottom, f) in &rows {
                let (t, b) = (self.coeffs[top + x], self.coeffs[bottom + x]);
                coeffs.push([t[0] + (b[0] - t[0]) * f, t[1] + (b[1] - t[1]) * f]);
            }
        }
        MaskBand {
            rows: rows.len(),
            coeffs,
        }
    }

    /// Hệ số dạng byte `f32` little-endian xen kẽ `a, b` (`width × height × 8` byte), nạp thẳng
    /// vào texture `RG32F` của preview.
    pub fn to_le_bytes(&self) -> Vec<u8> {
        self.coeffs.iter().flatten().flat_map(|v| v.to_le_bytes()).collect()
    }
}

/// Vị trí của một cột ảnh trên lưới mask (xem [`ToneMask::columns`]).
#[derive(Debug, Clone, Copy)]
pub struct GridColumn {
    /// Nút lưới bên trái.
    index: u32,
    /// Phần lẻ tới nút bên phải, `[0, 1)`.
    frac: f32,
}

/// Mask đã nội suy theo chiều dọc cho một dải hàng ảnh (xem [`ToneMask::band`]): mỗi điểm ảnh chỉ còn
/// một phép nội suy theo chiều ngang. Dùng khi ảnh đích không xoay so với ảnh nguồn; nhanh hơn
/// [`ToneMask::sample`] nhiều lần trong vòng lặp xuất full-size.
#[derive(Debug, Clone)]
pub struct MaskBand {
    /// Số hàng ảnh của dải.
    rows: usize,
    /// `[a, b]` xếp theo cột lưới trước, hàng ảnh sau: hai cột kề nhau của cùng một hàng cách nhau
    /// `rows` phần tử.
    coeffs: Vec<[f32; 2]>,
}

impl MaskBand {
    /// Hệ số `[a, b]` tại cột ảnh `col` và hàng thứ `row` của dải. Panic nếu ra ngoài dải.
    #[inline(always)]
    pub fn at(&self, col: GridColumn, row: usize) -> [f32; 2] {
        let i = col.index as usize * self.rows + row;
        let (l, r) = (self.coeffs[i], self.coeffs[i + self.rows]);
        [l[0] + (r[0] - l[0]) * col.frac, l[1] + (r[1] - l[1]) * col.frac]
    }
}

/// Kích thước lưới mask cho ảnh `w × h`: cạnh dài tối đa `edge`, giữ tỉ lệ, mỗi cạnh ≥ 1.
fn grid_size(w: usize, h: usize, edge: usize) -> (usize, usize) {
    let long = w.max(h);
    if long <= edge {
        return (w.max(1), h.max(1));
    }
    let scale = |v: usize| ((v as f64 * edge as f64 / long as f64).round() as usize).max(1);
    (scale(w), scale(h))
}

/// Lưới `width × height` của `log2(luminance)`, mỗi ô là trung bình phần ảnh nguồn nằm trong ô.
///
/// Lấy trung bình trên luminance **tuyến tính** rồi mới log2: trung bình của ảnh đã gộp điểm (preview)
/// trùng với trung bình của ảnh full-size. Đọc trọn từng hàng nguồn trước khi sang hàng khác, để
/// truy cập bộ nhớ liên tục.
fn log_luminance_grid(
    src_w: usize,
    src_h: usize,
    width: usize,
    height: usize,
    luminance: impl Fn(usize, usize) -> f32 + Sync,
) -> Vec<f32> {
    let cell_px = src_w.max(src_h) as f32 / width.max(height) as f32;
    let step = ((cell_px / CELL_SAMPLES).round() as usize).max(1);
    let mut grid = vec![0.0f32; width * height];
    grid.par_chunks_mut(width.max(1)).enumerate().for_each(|(gy, sums)| {
        let mut counts = vec![0u32; width];
        for (i, y) in cell(gy, height, src_h).step_by(step).enumerate() {
            // So le giữa các hàng để không trùng nhịp với mẫu lọc màu của cảm biến.
            let shift = (i % 2) * (step / 2);
            for (gx, (sum, count)) in sums.iter_mut().zip(&mut counts).enumerate() {
                let cols = cell(gx, width, src_w);
                for x in (cols.start + shift..cols.end).step_by(step) {
                    *sum += luminance(x, y);
                    *count += 1;
                }
            }
        }
        for (v, n) in sums.iter_mut().zip(counts) {
            *v = (*v / n.max(1) as f32).max(MIN_LUMINANCE).log2();
        }
    });
    grid
}

/// Khoảng điểm nguồn thuộc ô lưới thứ `i` trên một trục (`n` ô phủ `src` điểm); không bao giờ rỗng
/// khi `src ≥ n`.
fn cell(i: usize, n: usize, src: usize) -> std::ops::Range<usize> {
    i * src / n..(i + 1) * src / n
}

/// Guided filter tự dẫn (ảnh dẫn = ảnh lọc = `src`): trả hệ số `[a, b]` đã lấy trung bình cửa sổ.
fn guided_coeffs(src: &[f32], w: usize, h: usize, radius: usize) -> Vec<[f32; 2]> {
    let squared: Vec<f32> = src.iter().map(|v| v * v).collect();
    let mean = box_mean(src, w, h, radius);
    let mean_sq = box_mean(&squared, w, h, radius);
    let a: Vec<f32> = mean
        .iter()
        .zip(&mean_sq)
        .map(|(m, sq)| {
            let var = (sq - m * m).max(0.0);
            var / (var + EPSILON)
        })
        .collect();
    let b: Vec<f32> = mean.iter().zip(&a).map(|(m, a)| m * (1.0 - a)).collect();
    let a = box_mean(&a, w, h, radius);
    let b = box_mean(&b, w, h, radius);
    a.into_iter().zip(b).map(|(a, b)| [a, b]).collect()
}

/// Trung bình cửa sổ vuông `(2·radius + 1)²`, ở mép ảnh chỉ lấy phần nằm trong ảnh.
///
/// Bảng tổng tích luỹ `f64`, chi phí không phụ thuộc bán kính.
fn box_mean(src: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    let stride = w + 1;
    let mut sat = vec![0.0f64; stride * (h + 1)];
    for y in 0..h {
        let mut run = 0.0f64;
        for x in 0..w {
            run += f64::from(src[y * w + x]);
            sat[(y + 1) * stride + x + 1] = sat[y * stride + x + 1] + run;
        }
    }
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        let (y0, y1) = (y.saturating_sub(radius), (y + radius + 1).min(h));
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(radius), (x + radius + 1).min(w));
            let sum = sat[y1 * stride + x1] - sat[y0 * stride + x1] - sat[y1 * stride + x0] + sat[y0 * stride + x0];
            out.push((sum / ((y1 - y0) * (x1 - x0)) as f64) as f32);
        }
    }
    out
}

/// Phép Highlights / Shadows và Độ trong đã chuẩn bị cho một recipe và một không gian đầu vào.
#[derive(Debug, Clone, Copy)]
pub struct LocalTone {
    /// Hàng luminance trong không gian đầu vào (xem [`luminance_row`]).
    luma: [f32; 3],
    /// `EV − log2(0.18)`: đưa nền sáng về trục EV so với xám trung tính, sau Exposure.
    offset: f32,
    /// Mức đổi sáng của Highlights ở trọng số 1 (EV, có dấu).
    highlights: f32,
    /// Mức đổi sáng của Shadows ở trọng số 1 (EV, có dấu).
    shadows: f32,
    /// Phần chi tiết cộng thêm (dương) hoặc bớt đi (âm).
    clarity: f32,
}

impl LocalTone {
    /// Chuẩn bị phép cục bộ; `None` khi cả ba thanh trượt bằng 0 (không cần mask, không tốn gì).
    ///
    /// - `highlights`, `shadows`, `clarity`: −100..=100.
    /// - `ev`: phơi sáng hiệu dụng của bước 3 (EV).
    /// - `input_to_rec2020`: ma trận từ không gian của điểm ảnh đưa vào [`Self::apply`] sang Rec.2020.
    pub(crate) fn new([highlights, shadows, clarity]: [f32; 3], ev: f32, input_to_rec2020: &Mat3) -> Option<Self> {
        if [highlights, shadows, clarity] == [0.0; 3] {
            return None;
        }
        Some(Self {
            luma: luminance_row(input_to_rec2020),
            offset: ev - LOG2_MID_GRAY,
            highlights: highlights / 100.0 * HIGHLIGHTS_EV,
            shadows: shadows / 100.0 * SHADOWS_EV,
            clarity: clarity / 100.0 * CLARITY_GAIN[usize::from(clarity < 0.0)],
        })
    }

    /// Luminance Rec.2020 tuyến tính của một điểm ảnh đầu vào (để dựng [`ToneMask`]).
    #[inline]
    pub fn luminance(&self, rgb: [f32; 3]) -> f32 {
        self.luma[0] * rgb[0] + self.luma[1] * rgb[1] + self.luma[2] * rgb[2]
    }

    /// Độ đổi sáng (EV) của vùng có nền sáng `x` (EV so với xám trung tính, sau Exposure).
    ///
    /// `x + delta(x)` luôn tăng theo `x` với mọi vị trí thanh trượt, nên không bao giờ đảo tông.
    #[inline(always)]
    fn delta(&self, x: f32) -> f32 {
        self.highlights * smoothstep(HIGHLIGHTS_RANGE, x) + self.shadows * (1.0 - smoothstep(SHADOWS_RANGE, x))
    }

    /// Độ đổi sáng (EV) của Độ trong cho một điểm lệch `detail` EV so với nền sáng `x` của nó. Giữ đúng thứ tự sáng tối
    /// của các điểm cạnh nhau.
    #[inline(always)]
    fn sharpen(&self, detail: f32, x: f32) -> f32 {
        self.clarity * detail * (CLARITY_SOFT / (CLARITY_SOFT + detail.abs())) * smoothstep(CLARITY_RANGE, x)
    }

    /// Nhân hệ số sáng cục bộ vào `px` tại chỗ.
    ///
    /// - `px`: điểm ảnh tuyến tính ở không gian đầu vào, trước ma trận WB + Exposure.
    /// - `coeffs`: hệ số mask của từng điểm ([`ToneMask::sample`] tại vị trí điểm đó trên ảnh nguồn
    ///   chưa cắt), cùng độ dài với `px`.
    ///
    /// Hot path của xuất full-size: 8 điểm một lượt, chọn đường AVX2 lúc chạy (cùng phép tính, không
    /// FMA, nên trùng bit với bản mặc định).
    ///
    /// # Panics
    /// Khi `px.len() != coeffs.len()`.
    pub fn apply(&self, px: &mut [[f32; 3]], coeffs: &[[f32; 2]]) {
        assert_eq!(px.len(), coeffs.len(), "mỗi điểm ảnh cần một cặp hệ số mask");
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: vừa kiểm tra CPU có AVX2.
            unsafe { self.apply_avx2(px, coeffs) };
            return;
        }
        self.apply_body(px, coeffs);
    }

    /// [`Self::apply_body`] biên dịch với AVX2.
    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    fn apply_avx2(&self, px: &mut [[f32; 3]], coeffs: &[[f32; 2]]) {
        self.apply_body(px, coeffs);
    }

    #[inline(always)]
    fn apply_body(&self, px: &mut [[f32; 3]], coeffs: &[[f32; 2]]) {
        let (chunks, tail) = px.as_chunks_mut::<LANES>();
        let (coeff_chunks, coeff_tail) = coeffs.as_chunks::<LANES>();
        for (p, c) in chunks.iter_mut().zip(coeff_chunks) {
            self.apply_lanes(p, c);
        }
        if !tail.is_empty() {
            let mut p = [[0.0f32; 3]; LANES];
            let mut c = [[0.0f32; 2]; LANES];
            p[..tail.len()].copy_from_slice(tail);
            c[..tail.len()].copy_from_slice(coeff_tail);
            self.apply_lanes(&mut p, &c);
            tail.copy_from_slice(&p[..tail.len()]);
        }
    }

    /// Một lượt [`LANES`] điểm. Vòng lặp tách theo từng phép để trình biên dịch vector hoá.
    #[inline(always)]
    fn apply_lanes(&self, px: &mut [[f32; 3]; LANES], coeffs: &[[f32; 2]; LANES]) {
        let mut y = [0.0f32; LANES];
        for (y, p) in y.iter_mut().zip(px.iter()) {
            *y = self.luminance(*p);
        }
        let mut gain = [0.0f32; LANES];
        for ((g, y), c) in gain.iter_mut().zip(&y).zip(coeffs) {
            let log_y = log2_fast(y.max(MIN_LUMINANCE));
            let base = c[0] * log_y + c[1];
            let x = base + self.offset;
            *g = exp2_fast(self.delta(x) + self.sharpen(log_y - base, x));
        }
        for (p, g) in px.iter_mut().zip(&gain) {
            p[0] *= g;
            p[1] *= g;
            p[2] *= g;
        }
    }
}

/// Whites / Blacks đã chuẩn bị cho một recipe: hàm một biến theo từng kênh scene-linear.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Endpoints {
    /// Mức đổi sáng của Whites ở trọng số 1 (EV, có dấu).
    whites: f32,
    /// Lượng cộng vào điểm đen (≥ 0).
    lift: f32,
    /// Lượng trừ khỏi điểm đen (≥ 0).
    crush: f32,
}

impl Endpoints {
    /// `whites`, `blacks`: −100..=100.
    pub(crate) fn new(engine: Engine, whites: f32, blacks: f32) -> Self {
        Self {
            whites: whites / 100.0 * WHITES_EV,
            lift: (blacks / 100.0).max(0.0) * blacks_lift(engine),
            crush: (-blacks / 100.0).max(0.0) * BLACKS_CRUSH,
        }
    }

    /// Giá trị kênh sau Whites rồi Blacks; đầu vào âm coi như 0, đầu ra luôn ≥ 0. Đơn điệu tăng.
    ///
    /// Blacks âm dùng chân mềm `x − c·(1 − e^(−x/c))` thay cho phép trừ rồi cắt ở 0, nên vùng tối
    /// chìm dần chứ không bị cắt cứng thành mảng đen.
    #[inline]
    pub(crate) fn eval(&self, x: f32) -> f32 {
        let mut v = x.max(0.0);
        if self.whites != 0.0 && v > 0.0 {
            v *= (self.whites * smoothstep(WHITES_RANGE, v.log2() - LOG2_MID_GRAY)).exp2();
        }
        if self.lift > 0.0 {
            v += self.lift * (1.0 - smoothstep(BLACKS_RANGE, v));
        }
        if self.crush > 0.0 {
            // `exp_m1` thay cho `1 − exp`: hai số gần bằng nhau ở vùng sát đen làm mất chữ số.
            v += self.crush * (-v / self.crush).exp_m1() * (1.0 - smoothstep(BLACKS_RANGE, v));
        }
        v
    }
}

/// `smoothstep` Hermite: 0 khi `x ≤ range[0]`, 1 khi `x ≥ range[1]`.
#[inline(always)]
pub(crate) fn smoothstep(range: [f32; 2], x: f32) -> f32 {
    let t = ((x - range[0]) * (1.0 / (range[1] - range[0]))).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `log2(x)` xấp xỉ cho `x > 0` hữu hạn, sai số ≤ 1e-6 EV: tách mũ từ bit, đa thức bậc 7 cho phần
/// định trị (đúng tuyệt đối ở hai đầu quãng tám nên liên tục).
#[inline(always)]
fn log2_fast(x: f32) -> f32 {
    let bits = x.to_bits();
    let exp = (bits >> 23) as i32 - 127;
    let t = f32::from_bits((bits & 0x007f_ffff) | 0x3f80_0000) - 1.0;
    let mut p = 0.015_209_09;
    for c in [
        -0.078_534_91,
        0.193_029_57,
        -0.325_140_13,
        0.473_324_17,
        -0.720_554_23,
        1.442_666_4,
    ] {
        p = p * t + c;
    }
    exp as f32 + p * t
}

/// `2^x` xấp xỉ cho `|x| < 100`, sai số tương đối ≤ 3e-7: đa thức bậc 5 cho phần lẻ, phần nguyên ghép
/// thẳng vào mũ.
#[inline(always)]
fn exp2_fast(x: f32) -> f32 {
    let i = x.floor();
    let f = x - i;
    let mut p = 0.001_896_85;
    for c in [0.008_947_75, 0.055_855_296, 0.240_147_12, 0.693_152_98, 1.0] {
        p = p * f + c;
    }
    p * f32::from_bits(((i as i32 + 127) as u32) << 23)
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDENTITY: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

    fn tone(highlights: f32, shadows: f32, ev: f32) -> LocalTone {
        LocalTone::new([highlights, shadows, 0.0], ev, &IDENTITY).expect("có chỉnh")
    }

    /// Hệ số sáng tại một điểm xám `y` với hệ số mask cho trước.
    fn gain(t: &LocalTone, y: f32, coeffs: [f32; 2]) -> f32 {
        let mut px = [[y; 3]];
        t.apply(&mut px, &[coeffs]);
        px[0][0] / y
    }

    /// Độ trong kéo điểm sáng hơn nền lên và điểm tối hơn nền xuống, giữ nguyên chính nền đó, không đảo thứ tự.
    #[test]
    fn clarity_stretches_detail_around_the_base() {
        // Nền cố định ở mức xám trung tính.
        let base = [0.0, LOG2_MID_GRAY];
        for (clarity, wider) in [(100.0, true), (-100.0, false)] {
            let t = LocalTone::new([0.0, 0.0, clarity], 0.0, &IDENTITY).expect("có chỉnh");
            assert!((gain(&t, 0.18, base) - 1.0).abs() < 1e-5);
            assert_eq!(gain(&t, 0.25, base) > 1.0, wider);
            assert_eq!(gain(&t, 0.12, base) < 1.0, wider);
            let steps: Vec<f32> = (-60..60)
                .map(|i| 0.18 * (i as f32 * 0.1).exp2())
                .map(|y| y * gain(&t, y, base))
                .collect();
            assert!(steps.windows(2).all(|w| w[1] > w[0]));
            // Vùng gần đen không bị đụng tới.
            assert!((gain(&t, 0.0005, [0.0, -12.0]) - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn fast_log2_and_exp2_are_accurate() {
        for i in 0..200_000 {
            let x = ((i as f32 / 200_000.0) * 40.0 - 20.0).exp2();
            assert!((log2_fast(x) - x.log2()).abs() < 3e-6, "log2({x})");
            let e = (i as f32 / 200_000.0) * 16.0 - 8.0;
            assert!((exp2_fast(e) / e.exp2() - 1.0).abs() < 1e-6, "exp2({e})");
        }
        assert_eq!((log2_fast(1.0), log2_fast(0.25)), (0.0, -2.0));
        assert_eq!((exp2_fast(0.0), exp2_fast(-3.0)), (1.0, 0.125));
    }

    #[test]
    fn zero_sliders_need_no_local_pass() {
        assert!(LocalTone::new([0.0; 3], 1.0, &IDENTITY).is_none());
    }

    /// Không đảo tông: vùng sáng hơn trước khi chỉnh vẫn sáng hơn sau khi chỉnh, ở mọi tổ hợp.
    #[test]
    fn tone_order_is_preserved_at_every_slider_extreme() {
        for h in [-100.0f32, -50.0, 0.0, 50.0, 100.0] {
            for s in [-100.0f32, -50.0, 0.0, 50.0, 100.0] {
                if h == 0.0 && s == 0.0 {
                    continue;
                }
                let t = tone(h, s, 0.0);
                let out = |i: i32| {
                    let x = i as f32 * 0.01;
                    x + t.delta(x)
                };
                for i in -1200..800 {
                    assert!(out(i + 1) - out(i) > 0.002, "h={h} s={s} x={}", i as f32 * 0.01);
                }
            }
        }
    }

    #[test]
    fn sliders_move_only_their_own_zone() {
        let flat = [0.0, 0.0];
        let at = |t: &LocalTone, ev: f32| {
            let y = 0.18 * ev.exp2();
            gain(t, y, [flat[0], y.log2()]).log2()
        };
        let hi = tone(-100.0, 0.0, 0.0);
        assert!((at(&hi, 4.0) + HIGHLIGHTS_EV).abs() < 1e-3);
        assert!(at(&hi, -1.0).abs() < 1e-3);
        let sh = tone(0.0, 100.0, 0.0);
        assert!((at(&sh, -5.0) - SHADOWS_EV).abs() < 1e-3);
        assert!(at(&sh, 1.0).abs() < 1e-3);
    }

    /// Đổi Exposure bằng cách cộng EV vào nền sáng cho đúng kết quả như dựng lại mask từ ảnh đã
    /// nhân sáng: đây là lý do kéo thanh Phơi sáng không phải tính lại mask.
    #[test]
    fn exposure_shifts_the_base_without_refiltering() {
        let (w, h) = (96, 64);
        let lum = |x: usize, y: usize| 0.02 + 0.6 * ((x * 13 + y * 7) % 41) as f32 / 41.0 + (x / 48) as f32;
        let ev = 1.3f32;
        let before = ToneMask::build(w, h, lum);
        let after = ToneMask::build(w, h, |x, y| lum(x, y) * ev.exp2());
        let shifted = tone(-80.0, 60.0, ev);
        let rebuilt = tone(-80.0, 60.0, 0.0);
        for (x, y) in [(3, 3), (47, 30), (48, 30), (80, 60)] {
            let (u, v) = ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
            let a = gain(&shifted, lum(x, y), before.sample(u, v));
            let b = gain(&rebuilt, lum(x, y) * ev.exp2(), after.sample(u, v));
            assert!((a / b - 1.0).abs() < 2e-3, "({x},{y}): {a} và {b}");
        }
    }

    /// Cạnh mạnh (5 EV): nền sáng ngay sát cạnh vẫn theo đúng phía của nó, nên không có quầng.
    #[test]
    fn strong_edges_do_not_bleed() {
        let (w, h) = (400, 200);
        let lum = |x: usize, _: usize| if x < 200 { 0.02 } else { 0.64 };
        let mask = ToneMask::build(w, h, lum);
        let t = tone(-100.0, 100.0, 0.0);
        let at = |x: usize| {
            let g = gain(&t, lum(x, 0), mask.sample((x as f32 + 0.5) / w as f32, 0.5));
            g.log2()
        };
        for (near, far) in [(198, 20), (201, 380)] {
            assert!(
                (at(near) - at(far)).abs() < 0.2,
                "x={near}: {} so với {}",
                at(near),
                at(far)
            );
        }
    }

    /// Ảnh dọc đọc theo cột cho cùng mask với đọc theo hàng (chỉ khác chỗ đặt mẫu so le).
    #[test]
    fn building_by_columns_matches_building_by_rows() {
        let (w, h) = (1400, 2100);
        let lum = |x: usize, y: usize| 0.05 + 0.4 * ((x / 90 + y / 140) % 2) as f32 + 0.01 * ((x * 7 + y) % 5) as f32;
        let (a, b) = (ToneMask::build(w, h, lum), ToneMask::build_by_columns(w, h, lum));
        assert_eq!((a.width, a.height), (b.width, b.height));
        for (a, b) in a.coeffs.iter().zip(&b.coeffs) {
            assert!(
                (a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.03,
                "{a:?} và {b:?}"
            );
        }
    }

    /// Đọc theo dải (đường nhanh của export) cho cùng hệ số với `sample`, kể cả ở bốn mép ảnh.
    #[test]
    fn band_reading_matches_sample() {
        let (w, h) = (900, 610);
        let lum = |x: usize, y: usize| 0.01 + ((x * 31 + y * 17) % 97) as f32 / 97.0;
        let mask = ToneMask::build_with_edge(w, h, 64, lum);
        let (u, v) = (
            |x: usize| (x as f32 + 0.5) / w as f32,
            |y: usize| (y as f32 + 0.5) / h as f32,
        );
        let columns = mask.columns((0..w).map(u));
        for y0 in [0, 7, 304, h - 16] {
            let band = mask.band((y0..y0 + 16).map(v));
            for r in 0..16 {
                for (x, &column) in columns.iter().enumerate() {
                    let (a, b) = (band.at(column, r), mask.sample(u(x), v(y0 + r)));
                    assert!(
                        (a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5,
                        "({x},{}): {a:?} và {b:?}",
                        y0 + r
                    );
                }
            }
        }
    }

    /// Chi tiết nhỏ (±0,2 EV) trong một vùng giữ nguyên tương phản: hệ số sáng gần như không đổi
    /// giữa điểm sáng và điểm tối cạnh nhau.
    #[test]
    fn fine_texture_keeps_its_contrast() {
        let (w, h) = (400, 200);
        let lum = |x: usize, y: usize| {
            0.5 * (if (x / 2 + y / 2).is_multiple_of(2) {
                0.2f32
            } else {
                -0.2
            })
            .exp2()
        };
        let mask = ToneMask::build(w, h, lum);
        let t = tone(-100.0, 0.0, 0.0);
        let at = |x: usize, y: usize| {
            let c = mask.sample((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
            gain(&t, lum(x, y), c).log2()
        };
        assert!(at(100, 100) < -0.4, "vùng sáng phải bị kéo xuống: {}", at(100, 100));
        assert!((at(100, 100) - at(102, 100)).abs() < 0.03);
    }

    /// Cùng một cảnh ở hai độ phân giải (ảnh nhỏ = trung bình 2×2 của ảnh lớn) ra cùng mask.
    #[test]
    fn mask_does_not_depend_on_resolution() {
        let scene = |x: usize, y: usize| {
            let (fx, fy) = (x as f32 / 2400.0, y as f32 / 1600.0);
            let detail = 0.15 * (((x * 31 + y * 17) % 97) as f32 / 97.0);
            0.03 + 0.9 * fx * fx + 0.3 * (fy * 9.0).sin().abs() + detail
        };
        let full = ToneMask::build(2400, 1600, scene);
        let half = ToneMask::build(1200, 800, |x, y| {
            (scene(2 * x, 2 * y) + scene(2 * x + 1, 2 * y) + scene(2 * x, 2 * y + 1) + scene(2 * x + 1, 2 * y + 1))
                / 4.0
        });
        assert_eq!((full.width, full.height), (half.width, half.height));
        let worst = full
            .coeffs
            .iter()
            .zip(&half.coeffs)
            .map(|(a, b)| (a[0] - b[0]).abs().max((a[1] - b[1]).abs()))
            .fold(0.0f32, f32::max);
        assert!(worst < 0.02, "lệch hệ số lớn nhất: {worst}");
    }

    /// Whites/Blacks: giữ thứ tự tông, không ra số âm, không đụng vùng giữa.
    #[test]
    fn endpoints_are_monotonic_and_leave_midtones() {
        for engine in [Engine::V1, Engine::V2] {
            for whites in [-100.0f32, 0.0, 100.0] {
                for blacks in [-100.0f32, 0.0, 100.0] {
                    let e = Endpoints::new(engine, whites, blacks);
                    let mut prev = e.eval(0.0);
                    assert!(prev >= 0.0);
                    for i in 0..40_000 {
                        let v = e.eval((-16.0 + i as f32 * 0.0006).exp2());
                        assert!(v >= prev, "{engine:?} w={whites} b={blacks} i={i}: {v} < {prev}");
                        prev = v;
                    }
                    assert!((e.eval(0.18) - 0.18).abs() < 1e-6, "xám trung tính đứng yên");
                }
            }
            assert_eq!(Endpoints::new(engine, 0.0, 0.0).eval(0.5), 0.5);
            assert_eq!(
                Endpoints::new(engine, 0.0, 100.0).eval(0.0),
                blacks_lift(engine),
                "đen tuyệt đối được nâng"
            );
            assert_eq!(Endpoints::new(engine, 0.0, -100.0).eval(0.0), 0.0);
        }
    }

    #[test]
    fn grid_and_sampling_edges() {
        assert_eq!(grid_size(6000, 4000, 512), (512, 341));
        assert_eq!(grid_size(4000, 6000, 512), (341, 512));
        assert_eq!(grid_size(300, 200, 512), (300, 200));
        assert_eq!(grid_size(9000, 3, 512), (512, 1));
        let mask = ToneMask {
            width: 2,
            height: 2,
            coeffs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]],
        };
        assert_eq!(mask.sample(0.5, 0.5), [0.5, 0.5]);
        assert_eq!(mask.sample(0.25, 0.75), [0.0, 1.0]);
        assert_eq!(mask.sample(-1.0, 5.0), [0.0, 1.0], "kẹp ngoài mép");
        assert_eq!(ToneMask::neutral().sample(0.3, 0.9), [1.0, 0.0]);
        assert_eq!(mask.to_le_bytes().len(), 2 * 2 * 8);
    }

    /// Đường AVX2 và đường mặc định trùng từng bit, kể cả phần đuôi lẻ và đầu vào bất thường.
    #[test]
    fn avx2_matches_default_bitwise() {
        let t = tone(-70.0, 85.0, 0.4);
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 40) as f32 / (1u64 << 24) as f32
        };
        let mut px: Vec<[f32; 3]> = (0..10_003)
            .map(|_| [0; 3].map(|_| (next() * 30.0 - 20.0).exp2() - 1e-4))
            .collect();
        px.extend([[0.0; 3], [-1.0, 0.0, 0.5], [f32::MAX, 0.0, 0.0], [f32::NAN; 3]]);
        let coeffs: Vec<[f32; 2]> = px.iter().map(|_| [next(), next() * -8.0]).collect();
        let mut dispatched = px.clone();
        let mut body = px;
        t.apply(&mut dispatched, &coeffs);
        t.apply_body(&mut body, &coeffs);
        for (a, b) in dispatched.iter().flatten().zip(body.iter().flatten()) {
            assert!(a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan()), "{a} khác {b}");
        }
    }
}
