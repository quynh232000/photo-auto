//! Encode JPEG baseline song song theo dải ngang, ghép lại bằng restart marker.
//!
//! `jpeg-encoder` chỉ chạy một luồng (trên máy dev ~600 ms cho ảnh 37 MP, khâu chậm nhất sau khi
//! tối ưu khâu màu). JPEG cho phép cắt dòng entropy ở marker `RSTn`: sau mỗi marker, bộ giải mã
//! đặt lại DC predictor và căn byte. Vì vậy:
//!
//! 1. Cắt ảnh thành dải cao bội số cạnh MCU (8 px với 4:4:4, 16 px với 4:2:0), mỗi dải `k` MCU.
//! 2. Encode từng dải song song với `restart_interval = k`. Bảng lượng tử và bảng Huffman chuẩn
//!    giống hệt nhau giữa các dải, và trong một dải không phát sinh `RSTn` nào.
//! 3. Lấy header của dải đầu (sửa chiều cao trong SOF0), nối dữ liệu entropy các dải, chèn
//!    `RST0..RST7` (xoay vòng) giữa chúng, kết thúc bằng EOI.
//!
//! Kết quả trùng **từng byte** với encode một luồng có cùng restart interval (test
//! `parallel_matches_single_thread_bytes`). Phí: 2 byte marker + tối đa 1 byte đệm mỗi dải.

use crate::error::{RenderError, Result};
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
use rayon::prelude::*;
use std::io::Write;

/// Chiều cao dải mong muốn (px, bội số của 8 và 16): ảnh 45 MP có ~22 dải, đủ chia đều cho
/// 8–16 luồng mà phí marker vẫn không đáng kể.
const TARGET_STRIP_ROWS: usize = 256;

/// Lấy mẫu màu theo chất lượng, giữ đúng quy tắc mặc định của `jpeg-encoder` 0.7: dưới q90 dùng
/// 4:2:0 (file nhỏ cho preset mạng xã hội), từ q90 dùng 4:4:4 (giữ màu cho preset giao khách).
/// Đặt tường minh để cỡ MCU không phụ thuộc vào thay đổi mặc định của thư viện.
fn sampling_for(quality: u8) -> (SamplingFactor, usize) {
    if quality < 90 {
        (SamplingFactor::F_2_2, 16)
    } else {
        (SamplingFactor::F_1_1, 8)
    }
}

/// Cách cắt dải cho một ảnh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Plan {
    /// Lấy mẫu màu dùng cho mọi dải.
    sampling: SamplingFactor,
    /// Chiều cao mỗi dải (px), bội số cạnh MCU; dải cuối có thể thấp hơn.
    strip_rows: usize,
    /// Số MCU mỗi dải = restart interval.
    interval: u16,
}

/// Lập [`Plan`] cho ảnh rộng `width` px. Restart interval là `u16` nên số MCU một dải
/// (`cột MCU × hàng MCU`) không vượt 65 535; ảnh rộng tối đa 65 535 px vẫn được ≥ 1 hàng MCU.
fn plan(width: u16, quality: u8) -> Plan {
    let (sampling, mcu) = sampling_for(quality);
    let cols = usize::from(width).div_ceil(mcu).max(1);
    let mcu_rows = (TARGET_STRIP_ROWS / mcu).min(usize::from(u16::MAX) / cols).max(1);
    Plan {
        sampling,
        strip_rows: mcu_rows * mcu,
        // Không tràn: mcu_rows giới hạn tích này ≤ u16::MAX.
        interval: (cols * mcu_rows) as u16,
    }
}

/// Các đoạn metadata ghi vào header JPEG (sau APP0 JFIF), theo thứ tự EXIF → XMP → ICC.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct JpegSegments<'a> {
    /// Khối EXIF (cấu trúc TIFF; `jpeg-encoder` tự thêm `Exif\0\0`), đoạn APP1.
    pub exif: Option<&'a [u8]>,
    /// Gói XMP (không có tiền tố namespace), đoạn APP1.
    pub xmp: Option<&'a [u8]>,
    /// Profile ICC, đoạn APP2 (tự chia nhiều đoạn nếu > 64 KB).
    pub icc: Option<&'a [u8]>,
}

/// Bộ mã ghi vào `buf` với chất lượng, lấy mẫu màu, restart interval (nếu có) và các đoạn
/// metadata cho trước.
///
/// # Errors
/// Đoạn metadata vượt giới hạn kích thước của JPEG.
fn new_encoder<'b>(
    buf: &'b mut Vec<u8>,
    quality: u8,
    sampling: SamplingFactor,
    interval: Option<u16>,
    segments: &JpegSegments<'_>,
) -> Result<Encoder<&'b mut Vec<u8>>> {
    let mut enc = Encoder::new(buf, quality);
    enc.set_sampling_factor(sampling);
    if let Some(i) = interval {
        enc.set_restart_interval(i);
    }
    if let Some(exif) = segments.exif {
        enc.add_exif_metadata(exif)?;
    }
    if let Some(xmp) = segments.xmp {
        let mut data = crate::metadata::XMP_JPEG_HEADER.to_vec();
        data.extend_from_slice(xmp);
        enc.add_app_segment(1, data)?;
    }
    if let Some(icc) = segments.icc {
        enc.add_icc_profile(icc)?;
    }
    Ok(enc)
}

/// Encode ảnh RGB 8-bit liền hàng (`width × height × 3` byte) ra JPEG baseline vào `out`,
/// song song theo dải trên pool `rayon` hiện tại.
///
/// - `quality`: 1–100 như `jpeg_encoder::Encoder::new`; lấy mẫu màu theo [`sampling_for`].
/// - Ảnh chỉ đủ một dải thì encode thẳng (không có DRI), giống hệt encode thường.
/// - `segments`: metadata ghi vào header (chỉ bộ mã của dải đầu ghi, vì header lấy từ dải đó).
///
/// Bộ nhớ thêm: dữ liệu nén của mọi dải (cỡ file đầu ra) giữ đến khi ghi xong.
///
/// # Errors
/// [`RenderError::InvalidConfig`] nếu `rgb` sai kích thước; lỗi encode của `jpeg-encoder`
/// (kể cả ảnh 0 px, đoạn metadata quá lớn); lỗi ghi `out`.
pub(crate) fn encode_rgb_parallel<W: Write>(
    out: &mut W,
    rgb: &[u8],
    width: u16,
    height: u16,
    quality: u8,
    segments: &JpegSegments<'_>,
) -> Result<()> {
    let (w, h) = (usize::from(width), usize::from(height));
    if rgb.len() != w * h * 3 {
        return Err(RenderError::InvalidConfig(format!(
            "bộ đệm RGB {} byte không khớp ảnh {w}×{h}",
            rgb.len()
        )));
    }
    let plan = plan(width, quality);
    if h <= plan.strip_rows || w == 0 {
        let mut buf = Vec::new();
        new_encoder(&mut buf, quality, plan.sampling, None, segments)?.encode(rgb, width, height, ColorType::Rgb)?;
        out.write_all(&buf)?;
        return Ok(());
    }

    let strips: Vec<Vec<u8>> = rgb
        .par_chunks(plan.strip_rows * w * 3)
        .enumerate()
        .map(|(i, chunk)| {
            let rows = (chunk.len() / (w * 3)) as u16;
            let mut buf = Vec::with_capacity(chunk.len() / 6);
            let segs = if i == 0 { *segments } else { JpegSegments::default() };
            new_encoder(&mut buf, quality, plan.sampling, Some(plan.interval), &segs)?.encode(
                chunk,
                width,
                rows,
                ColorType::Rgb,
            )?;
            Ok(buf)
        })
        .collect::<Result<_>>()?;

    let first = parse(&strips[0])?;
    let mut header = strips[0][..first.data_start].to_vec();
    header[first.sof_height..first.sof_height + 2].copy_from_slice(&height.to_be_bytes());
    out.write_all(&header)?;
    for (i, strip) in strips.iter().enumerate() {
        let layout = if i == 0 { first } else { parse(strip)? };
        if i > 0 {
            out.write_all(&[0xFF, 0xD0 + ((i - 1) % 8) as u8])?;
        }
        out.write_all(&strip[layout.data_start..layout.data_end])?;
    }
    out.write_all(&[0xFF, 0xD9])?;
    Ok(())
}

/// Vị trí các phần trong một JPEG do `jpeg-encoder` tạo.
#[derive(Clone, Copy)]
struct Layout {
    /// Vị trí 2 byte chiều cao trong segment SOF0.
    sof_height: usize,
    /// Byte đầu tiên của dữ liệu entropy (ngay sau segment SOS).
    data_start: usize,
    /// Byte ngay sau dữ liệu entropy (vị trí marker EOI).
    data_end: usize,
}

/// Duyệt các segment từ SOI đến hết SOS. Chỉ dùng cho đầu ra của chính `jpeg-encoder`
/// (baseline, một scan), nên lỗi ở đây là lỗi lập trình chứ không phải dữ liệu người dùng.
fn parse(jpeg: &[u8]) -> Result<Layout> {
    let bad = |what: &str| RenderError::Io(std::io::Error::other(format!("ghép JPEG song song: {what}")));
    if jpeg.len() < 4 || jpeg[..2] != [0xFF, 0xD8] || jpeg[jpeg.len() - 2..] != [0xFF, 0xD9] {
        return Err(bad("thiếu SOI/EOI"));
    }
    let mut i = 2;
    let mut sof_height = None;
    while i + 4 <= jpeg.len() {
        if jpeg[i] != 0xFF {
            return Err(bad("segment không bắt đầu bằng 0xFF"));
        }
        let marker = jpeg[i + 1];
        let len = usize::from(u16::from_be_bytes([jpeg[i + 2], jpeg[i + 3]]));
        match marker {
            0xC0 => sof_height = Some(i + 5),
            0xC1..=0xCF if marker != 0xC4 && marker != 0xC8 && marker != 0xCC => {
                return Err(bad("không phải baseline"));
            }
            0xDA => {
                let sof_height = sof_height.ok_or_else(|| bad("SOS trước SOF0"))?;
                return Ok(Layout {
                    sof_height,
                    data_start: i + 2 + len,
                    data_end: jpeg.len() - 2,
                });
            }
            _ => {}
        }
        i += 2 + len;
    }
    Err(bad("không thấy SOS"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ảnh thử có chuyển sắc + nhiễu giả ngẫu nhiên để dữ liệu entropy không tầm thường.
    fn test_image(w: usize, h: usize) -> Vec<u8> {
        let mut state = 0x1234_5678u32;
        let mut v = Vec::with_capacity(w * h * 3);
        for y in 0..h {
            for x in 0..w {
                for c in 0..3 {
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let base = (x * 255 / w.max(1) + y * 97 / h.max(1) + c * 60) as u32;
                    v.push(((base + (state >> 28)) % 256) as u8);
                }
            }
        }
        v
    }

    fn single_thread(rgb: &[u8], w: u16, h: u16, q: u8, interval: Option<u16>) -> Vec<u8> {
        let mut buf = Vec::new();
        new_encoder(&mut buf, q, sampling_for(q).0, interval, &JpegSegments::default())
            .expect("bộ mã")
            .encode(rgb, w, h, ColorType::Rgb)
            .expect("encode");
        buf
    }

    #[test]
    fn parallel_matches_single_thread_bytes() {
        // Cả 4:4:4 (q ≥ 90) và 4:2:0; chiều cao không chia hết cho dải/MCU, chiều rộng lẻ,
        // và đúng bội số dải.
        for (w, h, q) in [
            (1000u16, 700u16, 92u8),
            (37, 1500, 85),
            (640, 512, 100),
            (17, 513, 50),
            (999, 777, 89),
        ] {
            let rgb = test_image(usize::from(w), usize::from(h));
            let mut par = Vec::new();
            encode_rgb_parallel(&mut par, &rgb, w, h, q, &JpegSegments::default()).expect("parallel");
            let single = single_thread(&rgb, w, h, q, Some(plan(w, q).interval));
            assert!(par == single, "{w}×{h} q{q}: khác byte với encode một luồng");

            let decoded = image::load_from_memory(&par).expect("decode").to_rgb8();
            assert_eq!(decoded.dimensions(), (u32::from(w), u32::from(h)));
        }
    }

    /// Metadata chỉ nằm một lần trong header dù ảnh có nhiều dải, và đọc lại được.
    #[test]
    fn segments_written_once_in_multi_strip_output() {
        let rgb = test_image(640, 1000);
        let icc = crate::icc::srgb_profile();
        let segs = JpegSegments {
            exif: Some(b"II*\0\x08\0\0\0\0\0\0\0\0\0"),
            xmp: Some(b"<x/>"),
            icc: Some(icc),
        };
        let mut par = Vec::new();
        encode_rgb_parallel(&mut par, &rgb, 640, 1000, 92, &segs).expect("parallel");
        let count = |needle: &[u8]| par.windows(needle.len()).filter(|w| *w == needle).count();
        assert_eq!(count(b"ICC_PROFILE\0"), 1);
        assert_eq!(count(b"Exif\0\0"), 1);
        assert_eq!(count(crate::metadata::XMP_JPEG_HEADER), 1);

        use image::ImageDecoder;
        let mut dec = image::codecs::jpeg::JpegDecoder::new(std::io::Cursor::new(&par)).expect("header");
        assert_eq!(dec.icc_profile().expect("icc").as_deref(), Some(icc));
        assert_eq!(image::DynamicImage::from_decoder(dec).expect("decode").height(), 1000);
    }

    #[test]
    fn small_image_is_plain_encode() {
        let rgb = test_image(300, 200);
        let mut par = Vec::new();
        encode_rgb_parallel(&mut par, &rgb, 300, 200, 92, &JpegSegments::default()).expect("parallel");
        assert!(par == single_thread(&rgb, 300, 200, 92, None));
    }

    #[test]
    fn wide_image_keeps_interval_in_u16() {
        // 4:2:0, 65 535 px → 4 096 cột MCU → 15 hàng MCU (61 440 MCU ≤ 65 535).
        assert_eq!(plan(u16::MAX, 85).strip_rows, 15 * 16);
        // 4:4:4, 65 535 px → 8 192 cột MCU → 7 hàng MCU.
        assert_eq!(plan(u16::MAX, 92).strip_rows, 7 * 8);
        assert_eq!(plan(8192, 92).strip_rows, TARGET_STRIP_ROWS);
        assert_eq!(plan(8192, 85).strip_rows, TARGET_STRIP_ROWS);
        let rgb = test_image(5000, 300);
        let mut par = Vec::new();
        encode_rgb_parallel(&mut par, &rgb, 5000, 300, 90, &JpegSegments::default()).expect("parallel");
        let decoded = image::load_from_memory(&par).expect("decode").to_rgb8();
        assert_eq!(decoded.dimensions(), (5000, 300));
    }

    #[test]
    fn rejects_mismatched_buffer() {
        let mut out = Vec::new();
        assert!(encode_rgb_parallel(&mut out, &[0; 10], 4, 4, 90, &JpegSegments::default()).is_err());
    }
}
