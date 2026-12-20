//! Ghi TIFF 16-bit RGB không nén, kèm EXIF, profile ICC và XMP.
//!
//! Tự ghi thay vì dùng `TiffEncoder` của crate `image`, vì encoder đó không ghi được EXIF/XMP.
//! Bố cục file: header (8 byte) → IFD0 (thẻ ảnh, máy ảnh, ICC, XMP) → IFD EXIF → dữ liệu pixel
//! chia strip [`ROWS_PER_STRIP`] hàng, little-endian.

use crate::error::{RenderError, Result};
use crate::ifd::{Ifd, Value, tiff_header};
use crate::metadata::TAG_EXIF_IFD;
use std::io::Write;

/// Số hàng mỗi strip (~3 MB với ảnh rộng 8 000 px): bảng offset ngắn mà trình đọc vẫn đọc từng
/// phần được.
const ROWS_PER_STRIP: u32 = 64;

const TAG_IMAGE_WIDTH: u16 = 256;
const TAG_IMAGE_LENGTH: u16 = 257;
const TAG_BITS_PER_SAMPLE: u16 = 258;
const TAG_COMPRESSION: u16 = 259;
const TAG_PHOTOMETRIC: u16 = 262;
const TAG_STRIP_OFFSETS: u16 = 273;
const TAG_SAMPLES_PER_PIXEL: u16 = 277;
const TAG_ROWS_PER_STRIP: u16 = 278;
const TAG_STRIP_BYTE_COUNTS: u16 = 279;
const TAG_PLANAR_CONFIG: u16 = 284;
const TAG_XMP: u16 = 700;
const TAG_ICC_PROFILE: u16 = 34675;

/// Metadata nhúng vào file TIFF.
pub(crate) struct TiffTags<'a> {
    /// Thẻ IFD0 từ [`crate::metadata::build_ifds`]; thẻ cấu trúc ảnh được thêm khi ghi.
    pub ifd0: Ifd,
    /// IFD EXIF từ [`crate::metadata::build_ifds`].
    pub exif: Ifd,
    /// Gói XMP (thẻ 700), nếu có.
    pub xmp: Option<Vec<u8>>,
    /// Profile ICC (thẻ 34675).
    pub icc: &'a [u8],
}

/// Ghi ảnh RGB 16-bit liền hàng (`width × height × 3` mẫu) ra TIFF vào `out`, kèm `tags`.
///
/// # Errors
/// [`RenderError::InvalidConfig`] nếu bộ đệm sai kích thước hoặc file vượt 4 GB (giới hạn TIFF
/// cổ điển, ảnh ~700 MP); lỗi ghi `out`.
pub(crate) fn write_tiff16<W: Write>(
    out: &mut W,
    rgb: &[u16],
    width: u32,
    height: u32,
    tags: TiffTags<'_>,
) -> Result<()> {
    let TiffTags {
        mut ifd0,
        exif,
        xmp,
        icc,
    } = tags;
    let row_samples = width as usize * 3;
    if rgb.len() != row_samples * height as usize || width == 0 || height == 0 {
        return Err(RenderError::InvalidConfig(format!(
            "bộ đệm TIFF {} mẫu không khớp ảnh {width}×{height}",
            rgb.len()
        )));
    }
    let row_bytes = row_samples as u64 * 2;
    if row_bytes * u64::from(height) > u64::from(u32::MAX) - (1 << 20) {
        return Err(RenderError::InvalidConfig(format!(
            "ảnh {width}×{height} vượt giới hạn 4 GB của TIFF"
        )));
    }

    let strips = height.div_ceil(ROWS_PER_STRIP);
    let counts: Vec<u32> = (0..strips)
        .map(|i| (ROWS_PER_STRIP.min(height - i * ROWS_PER_STRIP) as u64 * row_bytes) as u32)
        .collect();

    ifd0.set(TAG_IMAGE_WIDTH, Value::Long(vec![width]));
    ifd0.set(TAG_IMAGE_LENGTH, Value::Long(vec![height]));
    ifd0.set(TAG_BITS_PER_SAMPLE, Value::Short(vec![16; 3]));
    ifd0.set(TAG_COMPRESSION, Value::Short(vec![1]));
    ifd0.set(TAG_PHOTOMETRIC, Value::Short(vec![2]));
    ifd0.set(TAG_SAMPLES_PER_PIXEL, Value::Short(vec![3]));
    ifd0.set(TAG_ROWS_PER_STRIP, Value::Long(vec![ROWS_PER_STRIP]));
    ifd0.set(TAG_STRIP_BYTE_COUNTS, Value::Long(counts.clone()));
    ifd0.set(TAG_PLANAR_CONFIG, Value::Short(vec![1]));
    ifd0.set(TAG_ICC_PROFILE, Value::Undefined(icc.to_vec()));
    if let Some(xmp) = xmp {
        ifd0.set(TAG_XMP, Value::Byte(xmp));
    }
    // Giữ chỗ cùng độ dài để tính offset, rồi điền giá trị thật.
    ifd0.set(TAG_STRIP_OFFSETS, Value::Long(vec![0; counts.len()]));
    ifd0.set(TAG_EXIF_IFD, Value::Long(vec![0]));
    let exif_at = 8 + ifd0.byte_len() as u32;
    let data_at = exif_at + exif.byte_len() as u32;
    let mut offsets = Vec::with_capacity(counts.len());
    let mut at = data_at;
    for &c in &counts {
        offsets.push(at);
        at += c;
    }
    ifd0.set(TAG_STRIP_OFFSETS, Value::Long(offsets));
    ifd0.set(TAG_EXIF_IFD, Value::Long(vec![exif_at]));

    let mut head = Vec::with_capacity(data_at as usize);
    tiff_header(&mut head);
    ifd0.write(0, &mut head);
    exif.write(0, &mut head);
    debug_assert_eq!(head.len(), data_at as usize);
    out.write_all(&head)?;

    let mut bytes = Vec::with_capacity(ROWS_PER_STRIP as usize * row_bytes as usize);
    for strip in rgb.chunks(ROWS_PER_STRIP as usize * row_samples) {
        bytes.clear();
        strip.iter().for_each(|v| bytes.extend_from_slice(&v.to_le_bytes()));
        out.write_all(&bytes)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metadata::{MetadataOptions, build_ifds};

    #[test]
    fn written_tiff_decodes_with_same_pixels_and_icc() {
        let (w, h) = (37u32, 150u32); // nhiều strip, strip cuối thiếu hàng
        let rgb: Vec<u16> = (0..w * h * 3).map(|i| (i * 977 % 65536) as u16).collect();
        let (ifd0, exif) = build_ifds(None, &MetadataOptions::default(), w, h);
        let icc = crate::icc::srgb_profile();
        let mut file = Vec::new();
        let tags = TiffTags {
            ifd0,
            exif,
            xmp: None,
            icc,
        };
        write_tiff16(&mut file, &rgb, w, h, tags).expect("ghi");

        let mut dec = image::codecs::tiff::TiffDecoder::new(std::io::Cursor::new(&file)).expect("đọc header TIFF");
        use image::ImageDecoder;
        assert_eq!(dec.icc_profile().expect("icc").as_deref(), Some(icc));
        let img = image::DynamicImage::from_decoder(dec).expect("giải mã").to_rgb16();
        assert_eq!(img.dimensions(), (w, h));
        assert_eq!(img.as_raw(), &rgb);
    }

    #[test]
    fn rejects_wrong_buffer() {
        let (ifd0, exif) = build_ifds(None, &MetadataOptions::default(), 2, 2);
        let tags = TiffTags {
            ifd0,
            exif,
            xmp: None,
            icc: &[],
        };
        let err = write_tiff16(&mut Vec::new(), &[0; 5], 2, 2, tags);
        assert!(err.is_err());
    }
}
