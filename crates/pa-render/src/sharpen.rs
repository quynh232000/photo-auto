//! Làm nét đầu ra (output sharpening): bù độ mềm do resize và do môi trường hiển thị (màn hình,
//! giấy in), áp **sau resize, trước encode** trên ảnh sRGB đã lượng tử (05 §1).
//!
//! Đây là bước của [`crate::ExportProfile`], không thuộc `EditRecipe`: preview Develop không hiển
//! thị nó, nên không nằm trong ràng buộc tương đương GPU/CPU của ADR-03. Bán kính tính theo
//! **pixel đầu ra** (khác quy tắc "theo cạnh dài" của tham số recipe), vì độ nét cần bù phụ thuộc
//! mật độ điểm ảnh của file đích chứ không phụ thuộc nội dung ảnh.
//!
//! Thuật toán: unsharp mask trên luma (Rec.709, giá trị đã mã hoá gamma). Cộng cùng một độ lệch
//! vào cả R, G, B nên không sinh viền màu; ngưỡng mềm để không khuếch đại nhiễu ở vùng phẳng.
//! Chạy song song theo dải [`BAND_ROWS`] hàng; mỗi dải tự làm mờ ngang các hàng nó cần (kèm
//! phần đệm trên/dưới) vào một vòng đệm nhỏ; luma toàn ảnh giữ cùng kiểu mẫu với ảnh.

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

/// Nơi ảnh xuất sẽ được xem; quyết định bán kính và mức làm nét.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SharpenMedium {
    /// Màn hình, web, mạng xã hội: bán kính nhỏ, mức nhẹ.
    #[default]
    Screen,
    /// In giấy mờ (matte): mực loang nhiều hơn, cần làm nét mạnh nhất.
    Matte,
    /// In giấy bóng (glossy/luster): giữa màn hình và giấy mờ.
    Glossy,
}

/// Mức làm nét do người dùng chọn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SharpenAmount {
    /// Nhẹ.
    Low,
    /// Chuẩn (mặc định).
    #[default]
    Standard,
    /// Mạnh.
    High,
}

/// Cấu hình làm nét đầu ra trong [`crate::ExportProfile::sharpen_output`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OutputSharpen {
    /// Nơi xem ảnh.
    pub medium: SharpenMedium,
    /// Mức làm nét.
    pub amount: SharpenAmount,
}

/// Tham số unsharp mask dẫn ra từ [`OutputSharpen`].
#[derive(Debug, Clone, Copy, PartialEq)]
struct UsmParams {
    /// Độ lệch chuẩn Gaussian (pixel đầu ra).
    sigma: f32,
    /// Hệ số nhân phần chi tiết (luma − luma mờ).
    amount: f32,
    /// Ngưỡng mềm theo luma `[0, 1]`: chi tiết nhỏ hơn bị giảm tuyến tính về 0.
    threshold: f32,
}

impl OutputSharpen {
    /// Bảng tham số. Giá trị chọn theo cảm quan trên ảnh chân dung/cưới (máy dev), tham khảo
    /// mức "Low/Standard/High" quen thuộc của các app chỉnh ảnh; in ấn chưa tính theo ppi.
    fn params(self) -> UsmParams {
        let (sigma, [low, standard, high]) = match self.medium {
            SharpenMedium::Screen => (0.6, [0.30, 0.55, 0.85]),
            SharpenMedium::Glossy => (0.8, [0.45, 0.80, 1.15]),
            SharpenMedium::Matte => (1.0, [0.60, 1.00, 1.40]),
        };
        let amount = match self.amount {
            SharpenAmount::Low => low,
            SharpenAmount::Standard => standard,
            SharpenAmount::High => high,
        };
        UsmParams {
            sigma,
            amount,
            threshold: 1.0 / 255.0,
        }
    }
}

/// Kiểu mẫu của bộ đệm sRGB đã lượng tử (u8 cho JPEG, u16 cho TIFF).
pub(crate) trait Sample: Copy + Send + Sync {
    /// Giá trị lớn nhất của kiểu (255 hoặc 65 535).
    const FULL: f32;
    /// Đổi sang f32 (đơn vị mẫu, chưa chuẩn hoá).
    fn to_f32(self) -> f32;
    /// Kẹp `[0, FULL]` rồi làm tròn về kiểu mẫu.
    fn from_f32(v: f32) -> Self;
}

impl Sample for u8 {
    const FULL: f32 = 255.0;
    #[inline]
    fn to_f32(self) -> f32 {
        f32::from(self)
    }
    #[inline]
    fn from_f32(v: f32) -> Self {
        (v.clamp(0.0, Self::FULL) + 0.5) as u8
    }
}

impl Sample for u16 {
    const FULL: f32 = 65535.0;
    #[inline]
    fn to_f32(self) -> f32 {
        f32::from(self)
    }
    #[inline]
    fn from_f32(v: f32) -> Self {
        (v.clamp(0.0, Self::FULL) + 0.5) as u16
    }
}

/// Số hàng mỗi tác vụ rayon. Mỗi dải mờ ngang thừa `2r` hàng (r ≤ 3): ≤ 10% với 64 hàng.
const BAND_ROWS: usize = 64;

/// Nhân Gaussian rời rạc chuẩn hoá (tổng = 1), bán kính `ceil(3σ)`, tối thiểu 1.
fn gaussian_kernel(sigma: f32) -> Vec<f32> {
    let r = ((3.0 * sigma).ceil() as usize).max(1);
    let k: Vec<f32> = (0..=2 * r)
        .map(|i| {
            let x = i as f32 - r as f32;
            (-x * x / (2.0 * sigma * sigma)).exp()
        })
        .collect();
    let sum: f32 = k.iter().sum();
    k.into_iter().map(|v| v / sum).collect()
}

/// Làm mờ ngang một hàng luma (cùng kiểu mẫu với ảnh) vào `out` (f32 chuẩn hoá `[0, 1]`), kẹp ở
/// hai mép.
///
/// `padded` là bộ đệm tạm dài `src.len() + kernel.len() - 1`. Hàng được chép một lần sang f32 có
/// phần đệm lặp điểm mép, rồi cộng dồn theo từng hệ số của nhân: vòng trong chỉ là nhân-cộng hai
/// mảng liền nhau nên trình biên dịch vector hoá được (cách cũ cộng ngang từng điểm thì không).
#[inline(always)]
fn blur_row<T: Sample>(src: &[T], out: &mut [f32], kernel: &[f32], padded: &mut [f32]) {
    let w = src.len();
    let r = kernel.len() / 2;
    let scale = 1.0 / T::FULL;
    let first = src[0].to_f32() * scale;
    let last = src[w - 1].to_f32() * scale;
    padded[..r].fill(first);
    for (p, &v) in padded[r..r + w].iter_mut().zip(src) {
        *p = v.to_f32() * scale;
    }
    padded[r + w..].fill(last);
    out.fill(0.0);
    for (t, &k) in kernel.iter().enumerate() {
        for (o, &v) in out.iter_mut().zip(&padded[t..t + w]) {
            *o += k * v;
        }
    }
}

/// Làm nét tại chỗ bộ đệm RGB xếp liền theo hàng `width × height` (u8 hoặc u16).
///
/// - `buf`: `width * height * 3` mẫu sRGB đã lượng tử; được sửa tại chỗ.
/// - `width`, `height`: kích thước ảnh (px), sau resize.
/// - `sharpen`: nơi xem và mức làm nét.
///
/// Hot path: ~(2r+1)×2 phép nhân-cộng mỗi điểm ảnh cho luma, cộng một lượt đọc/ghi RGB; song song
/// theo dải. Khâu này bị giới hạn bởi băng thông bộ nhớ nhiều hơn phép tính, nên luma giữ cùng
/// kiểu mẫu với ảnh (1 byte/điểm cho JPEG, 2 byte cho TIFF) cộng bộ đệm mờ ngang mỗi dải.
///
/// # Panics
/// Nếu `buf.len() != width * height * 3`.
pub(crate) fn sharpen_rgb<T: Sample>(buf: &mut [T], width: usize, height: usize, sharpen: OutputSharpen) {
    assert_eq!(buf.len(), width * height * 3, "kích thước bộ đệm RGB không khớp");
    if width == 0 || height == 0 {
        return;
    }
    let p = sharpen.params();
    let kernel = gaussian_kernel(p.sigma);

    // Luma Rec.709 trên giá trị đã mã hoá gamma, cùng kiểu mẫu với ảnh.
    let mut luma: Vec<T> = Vec::with_capacity(width * height);
    luma.par_extend(
        buf.par_chunks_exact(3)
            .map(|px| T::from_f32(0.2126 * px[0].to_f32() + 0.7152 * px[1].to_f32() + 0.0722 * px[2].to_f32())),
    );

    let ctx = BandCtx {
        luma: &luma,
        width,
        height,
        kernel: &kernel,
        gain: p.amount * T::FULL,
        inv_th: 1.0 / p.threshold,
    };
    buf.par_chunks_mut(width * 3 * BAND_ROWS)
        .enumerate()
        .for_each(|(band, chunk)| run_band(&ctx, band * BAND_ROWS, chunk));
}

/// Dữ liệu chỉ đọc dùng chung cho mọi dải của [`sharpen_rgb`].
struct BandCtx<'a, T> {
    /// Luma toàn ảnh, `width × height`.
    luma: &'a [T],
    /// Chiều rộng ảnh (px).
    width: usize,
    /// Chiều cao ảnh (px).
    height: usize,
    /// Nhân Gaussian chuẩn hoá, dài `2r + 1`.
    kernel: &'a [f32],
    /// `amount × FULL`: đổi chi tiết luma `[0, 1]` sang đơn vị mẫu.
    gain: f32,
    /// Nghịch đảo ngưỡng mềm.
    inv_th: f32,
}

/// Chọn đường AVX2 lúc chạy nếu CPU có (cùng phép tính, chỉ rộng thanh ghi hơn: kết quả trùng
/// từng bit vì không bật FMA), ngược lại chạy bản build mặc định (SSE2).
fn run_band<T: Sample>(ctx: &BandCtx<'_, T>, y0: usize, chunk: &mut [T]) {
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("avx2") {
        // SAFETY: CPU hỗ trợ AVX2 (vừa kiểm tra ở trên).
        unsafe { band_avx2(ctx, y0, chunk) };
        return;
    }
    band(ctx, y0, chunk);
}

/// [`band`] biên dịch với AVX2.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn band_avx2<T: Sample>(ctx: &BandCtx<'_, T>, y0: usize, chunk: &mut [T]) {
    band(ctx, y0, chunk);
}

/// Làm nét một dải bắt đầu ở hàng `y0`; `chunk` là các hàng RGB của dải (dải cuối có thể ít
/// hàng hơn [`BAND_ROWS`]).
#[inline(always)]
fn band<T: Sample>(ctx: &BandCtx<'_, T>, y0: usize, chunk: &mut [T]) {
    let BandCtx {
        luma,
        width,
        height,
        kernel,
        gain,
        inv_th,
    } = *ctx;
    let row_len = width * 3;
    let rows = chunk.len() / row_len;
    let taps = kernel.len();
    let r = taps / 2;
    // Vòng đệm 2r+1 hàng đã mờ ngang (~200 KB với ảnh 8K, vừa L2): hàng nguồn `y` nằm ở ô
    // `y mod taps`. Mỗi hàng đích chỉ cần mờ ngang thêm một hàng mới.
    let src_row = |y: isize| {
        let sy = y.clamp(0, height as isize - 1) as usize;
        &luma[sy * width..(sy + 1) * width]
    };
    let slot = |y: isize| y.rem_euclid(taps as isize) as usize;
    let mut ring = vec![0.0f32; taps * width];
    let mut padded = vec![0.0f32; width + 2 * r];
    let top = y0 as isize - r as isize;
    for y in top..top + taps as isize - 1 {
        let s = slot(y);
        blur_row(src_row(y), &mut ring[s * width..(s + 1) * width], kernel, &mut padded);
    }
    let mut delta = vec![0.0f32; width];
    for row in 0..rows {
        let yc = (y0 + row) as isize;
        let newest = yc + r as isize;
        let s = slot(newest);
        blur_row(
            src_row(newest),
            &mut ring[s * width..(s + 1) * width],
            kernel,
            &mut padded,
        );
        // Mờ dọc trên các hàng yc − r … yc + r.
        delta.fill(0.0);
        for (t, &k) in kernel.iter().enumerate() {
            let s = slot(yc - r as isize + t as isize);
            for (b, &v) in delta.iter_mut().zip(&ring[s * width..(s + 1) * width]) {
                *b += k * v;
            }
        }
        // Chi tiết = luma − mờ; ngưỡng mềm không rẽ nhánh: |d| < ngưỡng thì nhân |d|/ngưỡng.
        let lrow = &luma[(y0 + row) * width..(y0 + row + 1) * width];
        for (b, &l) in delta.iter_mut().zip(lrow) {
            let d = l.to_f32() * (1.0 / T::FULL) - *b;
            *b = gain * d * (d.abs() * inv_th).min(1.0);
        }
        let out = &mut chunk[row * row_len..(row + 1) * row_len];
        for (px, &dl) in out.as_chunks_mut::<3>().0.iter_mut().zip(&delta) {
            for c in px {
                *c = T::from_f32(c.to_f32() + dl);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bản tham chiếu đơn giản: luma f32 toàn ảnh, làm mờ 2 chiều không chia dải.
    fn reference(buf: &[u16], w: usize, h: usize, s: OutputSharpen) -> Vec<u16> {
        let p = s.params();
        let k = gaussian_kernel(p.sigma);
        let r = k.len() as isize / 2;
        let luma: Vec<f32> = buf
            .as_chunks::<3>()
            .0
            .iter()
            .map(|px| {
                let v = 0.2126 * f32::from(px[0]) + 0.7152 * f32::from(px[1]) + 0.0722 * f32::from(px[2]);
                (v + 0.5).min(65535.0).floor() / 65535.0
            })
            .collect();
        let at =
            |x: isize, y: isize| luma[(y.clamp(0, h as isize - 1) as usize) * w + x.clamp(0, w as isize - 1) as usize];
        let mut out = buf.to_vec();
        for y in 0..h as isize {
            for x in 0..w as isize {
                let mut b = 0.0;
                for (j, &kj) in k.iter().enumerate() {
                    for (i, &ki) in k.iter().enumerate() {
                        b += kj * ki * at(x + i as isize - r, y + j as isize - r);
                    }
                }
                let d = at(x, y) - b;
                let ad = d.abs();
                let d = if ad < p.threshold { d * ad / p.threshold } else { d };
                let delta = p.amount * d * 65535.0;
                let i = (y as usize * w + x as usize) * 3;
                for c in &mut out[i..i + 3] {
                    *c = u16::from_f32(f32::from(*c) + delta);
                }
            }
        }
        out
    }

    #[test]
    fn kernel_is_normalized_and_symmetric() {
        for sigma in [0.6, 0.8, 1.0] {
            let k = gaussian_kernel(sigma);
            assert!((k.iter().sum::<f32>() - 1.0).abs() < 1e-6);
            assert!(k.iter().zip(k.iter().rev()).all(|(a, b)| (a - b).abs() < 1e-7));
        }
    }

    #[test]
    fn flat_image_is_unchanged() {
        let mut buf = vec![120u8; 40 * 30 * 3];
        sharpen_rgb(&mut buf, 40, 30, OutputSharpen::default());
        assert!(buf.iter().all(|&v| v == 120));
    }

    /// Cạnh tối/sáng: phía tối tối hơn, phía sáng sáng hơn, xa cạnh giữ nguyên; xám vẫn xám.
    #[test]
    fn step_edge_gains_contrast_without_colour_fringes() {
        let (w, h) = (24, 8);
        let mut buf: Vec<u8> = (0..w * h)
            .flat_map(|i| [if i % w < w / 2 { 60 } else { 180 }; 3])
            .collect();
        let s = OutputSharpen {
            medium: SharpenMedium::Matte,
            amount: SharpenAmount::High,
        };
        sharpen_rgb(&mut buf, w, h, s);
        let px = |x: usize| &buf[(3 * w + x) * 3..(3 * w + x) * 3 + 3];
        assert!(
            px(w / 2 - 1)[0] < 60 && px(w / 2)[0] > 180,
            "{:?} {:?}",
            px(w / 2 - 1),
            px(w / 2)
        );
        assert_eq!(px(1)[0], 60);
        assert_eq!(px(w - 2)[0], 180);
        assert!(buf.as_chunks::<3>().0.iter().all(|p| p[0] == p[1] && p[1] == p[2]));
    }

    /// Chia dải (kể cả dải cuối thiếu hàng, ảnh hẹp hơn nhân) cho cùng kết quả bản tham chiếu.
    #[test]
    fn banded_matches_reference() {
        for (w, h) in [(53, 2 * BAND_ROWS + 7), (3, 5)] {
            let buf: Vec<u16> = (0..w * h * 3)
                .map(|i| (((i * 7919) ^ (i / 3 * 104_729)) % 65536) as u16)
                .collect();
            for medium in [SharpenMedium::Screen, SharpenMedium::Matte] {
                let s = OutputSharpen {
                    medium,
                    amount: SharpenAmount::Standard,
                };
                let mut got = buf.clone();
                sharpen_rgb(&mut got, w, h, s);
                let want = reference(&buf, w, h, s);
                let max_diff = got
                    .iter()
                    .zip(&want)
                    .map(|(&a, &b)| (i32::from(a) - i32::from(b)).abs())
                    .max()
                    .unwrap_or(0);
                assert!(max_diff <= 2, "{w}×{h} {medium:?}: lệch {max_diff}");
            }
        }
    }

    /// JSON camelCase khớp kiểu TS (`modules/export/types`).
    #[test]
    fn serde_shape() {
        let s = OutputSharpen {
            medium: SharpenMedium::Glossy,
            amount: SharpenAmount::High,
        };
        let json = serde_json::to_string(&s).expect("json");
        assert_eq!(json, r#"{"medium":"glossy","amount":"high"}"#);
        let back: OutputSharpen = serde_json::from_str(r#"{"medium":"matte"}"#).expect("parse");
        assert_eq!(back.amount, SharpenAmount::Standard, "thiếu trường dùng mặc định");
    }
}
