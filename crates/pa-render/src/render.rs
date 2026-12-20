//! Render full-size một ảnh (RAW hoặc JPEG) qua `pa-color` CPU và ghi file xuất nguyên tử
//! (`*.tmp` → rename).

use crate::crop::CropMap;
use crate::demosaic::demosaic_cfa;
use crate::error::Result;
use crate::icc::srgb_profile;
use crate::jpeg::{JpegSegments, encode_rgb_parallel};
use crate::metadata::{SourceMetadata, build_ifds, jpeg_exif, normalize_source_exif, xmp_packet};
use crate::profile::{ExportFormat, ExportProfile};
use crate::sharpen::sharpen_rgb;
use crate::tiff::{TiffTags, write_tiff16};
use image::imageops::FilterType;
use image::{DynamicImage, ImageBuffer, ImageDecoder, ImageReader, Rgb};
use pa_color::{ColorPipeline, EditRecipe, Lut3D, SRGB_TO_REC2020, camera_to_rec2020, srgb_to_linear};
use pa_raw::{Orientation, RawFile};
use rayon::prelude::*;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::{Duration, Instant};

/// Thời gian từng khâu khi xuất một ảnh RAW (đo bằng đồng hồ thực, gồm cả thời gian chờ luồng).
#[derive(Debug, Clone, Copy, Default)]
pub struct RenderTimings {
    /// Mở file + `unpack` của LibRaw (đơn luồng).
    pub unpack: Duration,
    /// Demosaic full-size (song song theo hàng).
    pub demosaic: Duration,
    /// Camera → Rec.2020, xoay theo EXIF, pipeline màu `pa-color` (song song theo hàng),
    /// gồm cả [`Self::color_build`].
    pub color: Duration,
    /// Phần của `color` dành cho dựng `ColorPipeline` (nướng LUT 65³ + bảng hàm truyền).
    pub color_build: Duration,
    /// Resize Lanczos3 (nếu có). Lượng tử hoá 8/16-bit nay nằm trong [`Self::color`].
    pub resize: Duration,
    /// Làm nét đầu ra (nếu `ExportProfile::sharpen_output` bật), song song theo dải.
    pub sharpen: Duration,
    /// Mã hoá JPEG (song song theo dải) / TIFF và ghi file nguyên tử.
    pub encode: Duration,
    /// Số điểm ảnh của ảnh sau demosaic (để tính MP/s).
    pub pixels: usize,
}

impl RenderTimings {
    /// Tổng thời gian các khâu.
    pub fn total(&self) -> Duration {
        self.unpack + self.demosaic + self.color + self.resize + self.sharpen + self.encode
    }
}

/// Thông tin kết quả sau khi xuất một ảnh thành công.
#[derive(Debug, Clone)]
pub struct RenderedOutput {
    /// Chiều rộng ảnh đã xuất (px).
    pub width: u32,
    /// Chiều cao ảnh đã xuất (px).
    pub height: u32,
    /// Dung lượng file đã ghi (byte).
    pub bytes: u64,
}

#[inline]
fn map_oriented_coords(dx: usize, dy: usize, src_w: usize, src_h: usize, orientation: Orientation) -> (usize, usize) {
    match orientation {
        Orientation::Normal => (dx, dy),
        Orientation::Rotate180 => (src_w - 1 - dx, src_h - 1 - dy),
        Orientation::Rotate90Cw => (dy, src_h - 1 - dx),
        Orientation::Rotate90Ccw => (src_w - 1 - dy, dx),
    }
}

/// Xuất một ảnh RAW full-size sang `dest_path` theo `recipe` và `profile`.
///
/// Luôn ghi vào file tạm `.tmp` rồi đổi tên để không bao giờ để lại file hỏng khi gián đoạn.
pub fn render_raw_to_file(
    source_path: &Path,
    recipe: &EditRecipe,
    creative_lut: Option<&Lut3D>,
    dest_path: &Path,
    profile: &ExportProfile,
) -> Result<RenderedOutput> {
    render_raw_to_file_timed(source_path, recipe, creative_lut, dest_path, profile).map(|(out, _)| out)
}

/// Như [`render_raw_to_file`] nhưng trả thêm [`RenderTimings`] từng khâu (dùng cho benchmark
/// `examples/export_bench.rs` và log hiệu năng). Chi phí đo không đáng kể (vài `Instant::now`).
///
/// # Errors
/// Lỗi đọc/giải mã RAW hoặc ghi file.
pub fn render_raw_to_file_timed(
    source_path: &Path,
    recipe: &EditRecipe,
    creative_lut: Option<&Lut3D>,
    dest_path: &Path,
    profile: &ExportProfile,
) -> Result<(RenderedOutput, RenderTimings)> {
    let mut t = RenderTimings::default();
    let t0 = Instant::now();
    let mut raw = RawFile::open(source_path)?;
    let meta = raw.metadata();
    let cam_color = raw.camera_color();
    let cfa = raw.unpack()?;
    t.unpack = t0.elapsed();

    let t0 = Instant::now();
    let cam_rgb = demosaic_cfa(&cfa, cam_color.as_shot_wb);
    drop(cfa);
    t.demosaic = t0.elapsed();
    t.pixels = cam_rgb.width * cam_rgb.height;

    let t0 = Instant::now();
    let to_rec2020 = camera_to_rec2020(&cam_color.cam_to_srgb);
    let pipeline = ColorPipeline::build(recipe, creative_lut);
    t.color_build = t0.elapsed();
    // Gộp camera → Rec.2020 với WB + Exposure: một phép nhân ma trận mỗi điểm ảnh.
    let fused = pipeline.fused_input_matrix(&to_rec2020);
    let orientation = meta.orientation;

    let (oriented_w, oriented_h) = if orientation.swaps_axes() {
        (cam_rgb.height, cam_rgb.width)
    } else {
        (cam_rgb.width, cam_rgb.height)
    };
    // Vùng cắt tính trên ảnh đã xoay theo EXIF (cùng quy ước với preview).
    let crop = CropMap::new(recipe.crop.as_ref(), oriented_w, oriented_h);
    let (dst_w, dst_h) = crop.map_or((oriented_w, oriented_h), |m| (m.width, m.height));
    let fetch = |x: usize, y: usize| {
        let (sx, sy) = map_oriented_coords(x, y, cam_rgb.width, cam_rgb.height, orientation);
        let idx = (sy * cam_rgb.width + sx) * 3;
        [cam_rgb.data[idx], cam_rgb.data[idx + 1], cam_rgb.data[idx + 2]]
    };

    // Ảnh xoay 90°: đi theo cột đích trong mỗi dải để đọc nguồn theo hàng (liền bộ nhớ).
    let quantized = render_quantized(
        dst_w,
        dst_h,
        profile.format,
        orientation.swaps_axes(),
        |dx, dy| match &crop {
            Some(m) => m.sample(dx, dy, &fetch),
            None => fetch(dx, dy),
        },
        |px| pipeline.process_batch_with_matrix(&fused, px),
    );
    drop(cam_rgb);
    t.color = t0.elapsed();

    let source = SourceMetadata::Raw(meta);
    let out = encode_quantized(
        quantized,
        dst_w as u32,
        dst_h as u32,
        dest_path,
        profile,
        &source,
        &mut t,
    )?;
    Ok((out, t))
}

/// Xuất một ảnh JPEG (chế độ `PreviewOnly`) qua cùng `ColorPipeline` sang `dest_path`.
///
/// Khối EXIF của file nguồn được giữ nguyên trong file JPEG xuất (xem `crate::metadata`).
pub fn render_jpeg_to_file(
    source_path: &Path,
    recipe: &EditRecipe,
    creative_lut: Option<&Lut3D>,
    dest_path: &Path,
    profile: &ExportProfile,
) -> Result<RenderedOutput> {
    let mut decoder = ImageReader::open(source_path)?.with_guessed_format()?.into_decoder()?;
    let source_exif = decoder.exif_metadata().ok().flatten().and_then(normalize_source_exif);
    let img = DynamicImage::from_decoder(decoder)?.to_rgb8();
    let (w, h) = img.dimensions();
    let raw_pixels = img.as_raw();
    let pipeline = ColorPipeline::build(recipe, creative_lut);
    let fused = pipeline.fused_input_matrix(&SRGB_TO_REC2020);
    // Đầu vào 8-bit chỉ có 256 mức: giải mã sRGB → tuyến tính bằng bảng.
    let to_linear: [f32; 256] = std::array::from_fn(|v| srgb_to_linear(v as f32 / 255.0));

    let width = w as usize;
    let crop = CropMap::new(recipe.crop.as_ref(), width, h as usize);
    let (dst_w, dst_h) = crop.map_or((width, h as usize), |m| (m.width, m.height));
    let fetch = |x: usize, y: usize| {
        let i = (y * width + x) * 3;
        [
            to_linear[usize::from(raw_pixels[i])],
            to_linear[usize::from(raw_pixels[i + 1])],
            to_linear[usize::from(raw_pixels[i + 2])],
        ]
    };
    let quantized = render_quantized(
        dst_w,
        dst_h,
        profile.format,
        false,
        |dx, dy| match &crop {
            Some(m) => m.sample(dx, dy, &fetch),
            None => fetch(dx, dy),
        },
        |px| pipeline.process_batch_with_matrix(&fused, px),
    );

    let source = source_exif.map_or(SourceMetadata::None, SourceMetadata::Exif);
    encode_quantized(
        quantized,
        dst_w as u32,
        dst_h as u32,
        dest_path,
        profile,
        &source,
        &mut RenderTimings::default(),
    )
}

/// Số hàng đích mỗi tác vụ rayon của vòng lặp màu.
///
/// Với ảnh xoay 90°, trong một dải các điểm ảnh liền nhau theo cột đích lấy từ cùng một hàng
/// nguồn: đi theo cột trong dải thì đọc nguồn liên tục, thay vì mỗi điểm một dòng cache khác
/// (đo trên máy dev: ảnh dọc chậm hơn ảnh ngang ~35% khi đọc theo cột).
const BAND_ROWS: usize = 16;

/// Bộ đệm sRGB đã lượng tử theo định dạng xuất, xếp RGB liền nhau theo hàng.
enum Quantized {
    /// 8-bit cho JPEG.
    U8(Vec<u8>),
    /// 16-bit cho TIFF.
    U16(Vec<u16>),
}

/// Số điểm ảnh mỗi lô đưa vào `pa-color` (`process_batch_with_matrix`): đủ lớn cho đường AVX2,
/// đủ nhỏ để lô nằm gọn trong L1 (64 × 12 byte).
const BATCH: usize = 64;

/// Dựng ảnh đích `width × height` và lượng tử **ngay trong vòng lặp** theo `format` (không giữ bộ
/// đệm f32 trung gian: bớt ~12 byte/điểm ảnh bộ nhớ và một lượt đọc/ghi toàn ảnh). Song song theo
/// dải [`BAND_ROWS`] hàng.
///
/// - `source(dx, dy)`: điểm ảnh đầu vào (chưa xử lý màu) của điểm đích `(dx, dy)`.
/// - `process`: xử lý màu tại chỗ một lô điểm ảnh, ra sRGB `[0, 1]`.
/// - `column_order`: trong mỗi dải đi theo cột thay vì theo hàng (dùng khi nguồn bị xoay 90°).
fn render_quantized(
    width: usize,
    height: usize,
    format: ExportFormat,
    column_order: bool,
    source: impl Fn(usize, usize) -> [f32; 3] + Sync,
    process: impl Fn(&mut [[f32; 3]]) + Sync,
) -> Quantized {
    let bands = Bands {
        width,
        height,
        column_order,
        source: &source,
        process: &process,
    };
    match format {
        ExportFormat::Jpeg { .. } => Quantized::U8(bands.fill(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)),
        ExportFormat::Tiff16 => Quantized::U16(bands.fill(|v| (v.clamp(0.0, 1.0) * 65535.0 + 0.5) as u16)),
    }
}

/// Tham số chung của [`render_quantized`].
struct Bands<'a, S, P> {
    width: usize,
    height: usize,
    column_order: bool,
    source: &'a S,
    process: &'a P,
}

impl<S, P> Bands<'_, S, P>
where
    S: Fn(usize, usize) -> [f32; 3] + Sync,
    P: Fn(&mut [[f32; 3]]) + Sync,
{
    /// Gom tối đa [`BATCH`] điểm ảnh theo thứ tự duyệt, xử lý màu cả lô, rồi lượng tử vào đúng
    /// vị trí trong dải.
    fn fill<T: Copy + Default + Send>(&self, quantize: impl Fn(f32) -> T + Sync) -> Vec<T> {
        let row_len = self.width * 3;
        let mut buf = vec![T::default(); row_len * self.height];
        if row_len == 0 {
            return buf;
        }
        buf.par_chunks_mut(row_len * BAND_ROWS)
            .enumerate()
            .for_each(|(band, chunk)| {
                let y0 = band * BAND_ROWS;
                let rows = chunk.len() / row_len;
                let mut px = [[0.0f32; 3]; BATCH];
                let mut at = [0usize; BATCH];
                let mut n = 0;
                let flush = |px: &mut [[f32; 3]; BATCH], at: &[usize; BATCH], n: usize, chunk: &mut [T]| {
                    (self.process)(&mut px[..n]);
                    for (o, &i) in px[..n].iter().zip(&at[..n]) {
                        chunk[i] = quantize(o[0]);
                        chunk[i + 1] = quantize(o[1]);
                        chunk[i + 2] = quantize(o[2]);
                    }
                };
                let mut visit = |dx: usize, r: usize, chunk: &mut [T]| {
                    px[n] = (self.source)(dx, y0 + r);
                    at[n] = r * row_len + dx * 3;
                    n += 1;
                    if n == BATCH {
                        flush(&mut px, &at, n, chunk);
                        n = 0;
                    }
                };
                if self.column_order {
                    for dx in 0..self.width {
                        for r in 0..rows {
                            visit(dx, r, chunk);
                        }
                    }
                } else {
                    for r in 0..rows {
                        for dx in 0..self.width {
                            visit(dx, r, chunk);
                        }
                    }
                }
                if n > 0 {
                    flush(&mut px, &at, n, chunk);
                }
            });
        buf
    }
}

/// Resize (nếu có `max_long_edge`), làm nét đầu ra (nếu có `sharpen_output`) và mã hoá bộ đệm đã
/// lượng tử ra JPEG hoặc TIFF 16-bit bằng ghi nguyên tử (`*.tmp` → rename), kèm profile ICC sRGB,
/// EXIF và XMP theo `profile.metadata`; ghi thời gian khâu resize, sharpen và encode vào `t`.
fn encode_quantized(
    quantized: Quantized,
    width: u32,
    height: u32,
    dest_path: &Path,
    profile: &ExportProfile,
    source: &SourceMetadata,
    t: &mut RenderTimings,
) -> Result<RenderedOutput> {
    let opts = &profile.metadata;
    let xmp = xmp_packet(opts);
    let t0 = Instant::now();
    if let Some(parent) = dest_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let tmp_path = dest_path.with_extension(format!("{}.tmp", profile.format.extension()));
    let (out_w, out_h) = match (quantized, profile.format) {
        (Quantized::U8(buf), ExportFormat::Jpeg { quality }) => {
            let img: ImageBuffer<Rgb<u8>, Vec<u8>> =
                ImageBuffer::from_raw(width, height, buf).expect("buffer size matches");
            let mut final_img = maybe_resize_u8(img, profile.max_long_edge);
            let dims = final_img.dimensions();
            t.resize = t0.elapsed();
            t.sharpen = maybe_sharpen(&mut final_img, dims, profile);

            // `jpeg-encoder` (AVX2 khi CPU hỗ trợ; 4:4:4 từ q90, 4:2:0 dưới q90), chạy song song theo dải 256 hàng rồi
            // ghép bằng restart marker (xem `crate::jpeg`).
            let file = File::create(&tmp_path)?;
            let mut writer = BufWriter::with_capacity(1 << 20, file);
            let (w16, h16) = jpeg_dims(dims)?;
            let exif = jpeg_exif(source, opts, dims.0, dims.1);
            let segments = JpegSegments {
                exif: exif.as_deref(),
                xmp: xmp.as_deref(),
                icc: Some(srgb_profile()),
            };
            encode_rgb_parallel(
                &mut writer,
                final_img.as_raw(),
                w16,
                h16,
                quality.clamp(1, 100),
                &segments,
            )?;
            writer.flush()?;
            dims
        }
        (Quantized::U16(buf), ExportFormat::Tiff16) => {
            let img: ImageBuffer<Rgb<u16>, Vec<u16>> =
                ImageBuffer::from_raw(width, height, buf).expect("buffer size matches");
            let mut final_img = maybe_resize_u16(img, profile.max_long_edge);
            let dims = final_img.dimensions();
            t.resize = t0.elapsed();
            t.sharpen = maybe_sharpen(&mut final_img, dims, profile);

            // Nguồn JPEG không có thông tin máy ở dạng dựng được: TIFF chỉ ghi phần chung.
            let camera = match source {
                SourceMetadata::Raw(m) if opts.camera => Some(m),
                _ => None,
            };
            let (ifd0, exif) = build_ifds(camera, opts, dims.0, dims.1);
            let tags = TiffTags {
                ifd0,
                exif,
                xmp,
                icc: srgb_profile(),
            };
            let file = File::create(&tmp_path)?;
            let mut writer = BufWriter::with_capacity(1 << 20, file);
            write_tiff16(&mut writer, final_img.as_raw(), dims.0, dims.1, tags)?;
            writer.flush()?;
            dims
        }
        _ => unreachable!("render_quantized chọn kiểu mẫu theo đúng profile.format"),
    };

    if dest_path.exists() {
        let _ = std::fs::remove_file(dest_path);
    }
    std::fs::rename(&tmp_path, dest_path)?;
    let bytes = std::fs::metadata(dest_path)?.len();
    t.encode = t0.elapsed().saturating_sub(t.resize + t.sharpen);

    Ok(RenderedOutput {
        width: out_w,
        height: out_h,
        bytes,
    })
}

/// Làm nét đầu ra tại chỗ theo `profile.sharpen_output` (không làm gì nếu tắt); trả thời gian.
///
/// `buf` là bộ đệm RGB `w × h` sau resize.
fn maybe_sharpen<T: crate::sharpen::Sample>(buf: &mut [T], (w, h): (u32, u32), profile: &ExportProfile) -> Duration {
    let Some(sharpen) = profile.sharpen_output else {
        return Duration::ZERO;
    };
    let t0 = Instant::now();
    sharpen_rgb(buf, w as usize, h as usize, sharpen);
    t0.elapsed()
}

/// Kích thước JPEG tối đa 65 535 px mỗi cạnh (giới hạn của định dạng).
///
/// Lỗi: [`crate::RenderError::InvalidConfig`] nếu một cạnh vượt giới hạn.
fn jpeg_dims((w, h): (u32, u32)) -> Result<(u16, u16)> {
    match (u16::try_from(w), u16::try_from(h)) {
        (Ok(w), Ok(h)) => Ok((w, h)),
        _ => Err(crate::error::RenderError::InvalidConfig(format!(
            "ảnh {w}×{h} vượt giới hạn 65535 px mỗi cạnh của JPEG"
        ))),
    }
}

fn maybe_resize_u8(img: ImageBuffer<Rgb<u8>, Vec<u8>>, max_long_edge: Option<u32>) -> ImageBuffer<Rgb<u8>, Vec<u8>> {
    let Some(limit) = max_long_edge else {
        return img;
    };
    let (w, h) = img.dimensions();
    let long = w.max(h);
    if limit == 0 || long <= limit {
        return img;
    }
    let scale = f64::from(limit) / f64::from(long);
    let nw = ((f64::from(w) * scale).round() as u32).max(1);
    let nh = ((f64::from(h) * scale).round() as u32).max(1);
    image::imageops::resize(&img, nw, nh, FilterType::Lanczos3)
}

fn maybe_resize_u16(
    img: ImageBuffer<Rgb<u16>, Vec<u16>>,
    max_long_edge: Option<u32>,
) -> ImageBuffer<Rgb<u16>, Vec<u16>> {
    let Some(limit) = max_long_edge else {
        return img;
    };
    let (w, h) = img.dimensions();
    let long = w.max(h);
    if limit == 0 || long <= limit {
        return img;
    }
    let scale = f64::from(limit) / f64::from(long);
    let nw = ((f64::from(w) * scale).round() as u32).max(1);
    let nh = ((f64::from(h) * scale).round() as u32).max(1);
    image::imageops::resize(&img, nw, nh, FilterType::Lanczos3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn encodes_jpeg_and_tiff16_atomically() {
        let dir = tempdir().expect("tempdir");
        let gray = |_: usize, _: usize| [0.5f32; 3];
        let keep = |_: &mut [[f32; 3]]| {};
        let mut t = RenderTimings::default();

        let jpg = dir.path().join("out.jpg");
        let prof_jpg = ExportProfile::default();
        let q = render_quantized(16, 12, prof_jpg.format, false, gray, keep);
        let none = SourceMetadata::None;
        let r1 = encode_quantized(q, 16, 12, &jpg, &prof_jpg, &none, &mut t).expect("jpg");
        assert_eq!((r1.width, r1.height), (16, 12));
        assert!(r1.bytes > 0 && jpg.exists());

        let tif = dir.path().join("out.tif");
        let prof_tif = ExportProfile {
            format: ExportFormat::Tiff16,
            max_long_edge: Some(8),
            ..ExportProfile::default()
        };
        let q = render_quantized(16, 12, prof_tif.format, false, gray, keep);
        let r2 = encode_quantized(q, 16, 12, &tif, &prof_tif, &none, &mut t).expect("tif");
        assert_eq!((r2.width, r2.height), (8, 6));
        assert!(r2.bytes > 0 && tif.exists());
    }

    /// Đi theo cột hay theo hàng trong dải đều cho cùng kết quả, kể cả dải cuối thiếu hàng.
    #[test]
    fn banded_fill_is_order_independent() {
        let (w, h) = (37, 2 * BAND_ROWS + 5);
        let f = |x: usize, y: usize| {
            [
                x as f32 / w as f32,
                y as f32 / h as f32,
                ((x * 7 + y) % 11) as f32 / 10.0,
            ]
        };
        // Xử lý theo lô phải ghi đúng vị trí: đảo kênh để lộ lỗi ghép sai chỗ.
        let swap = |px: &mut [[f32; 3]]| px.iter_mut().for_each(|p| p.reverse());
        let fmt = ExportFormat::Tiff16;
        let (Quantized::U16(a), Quantized::U16(b)) = (
            render_quantized(w, h, fmt, false, f, swap),
            render_quantized(w, h, fmt, true, f, swap),
        ) else {
            panic!("TIFF phải ra u16");
        };
        assert_eq!(a, b);
        let i = (5 * w + 3) * 3;
        assert_eq!(
            a[i..i + 3],
            [f(3, 5)[2], f(3, 5)[1], f(3, 5)[0]].map(|v| (v * 65535.0 + 0.5) as u16)
        );
    }

    /// File xuất có ICC sRGB, giữ EXIF của JPEG nguồn, và XMP chứa tác giả tiếng Việt; TIFF cũng
    /// có ICC và tác giả.
    #[test]
    fn embeds_icc_exif_and_xmp() {
        use crate::metadata::MetadataOptions;
        let dir = tempdir().expect("tempdir");
        let src = dir.path().join("nguồn.jpg");
        let src_exif = jpeg_exif(
            &SourceMetadata::None,
            &MetadataOptions {
                copyright: "nguồn".into(),
                ..MetadataOptions::default()
            },
            32,
            24,
        )
        .expect("exif nguồn");
        let mut bytes = Vec::new();
        let mut enc = jpeg_encoder::Encoder::new(&mut bytes, 90);
        enc.add_exif_metadata(&src_exif).expect("exif");
        enc.encode(&[128u8; 32 * 24 * 3], 32, 24, jpeg_encoder::ColorType::Rgb)
            .expect("encode nguồn");
        std::fs::write(&src, &bytes).expect("ghi nguồn");

        let metadata = MetadataOptions {
            artist: "Nguyễn Văn A".into(),
            copyright: "© 2026 Studio".into(),
            software: "photo-auto 0.1".into(),
            ..MetadataOptions::default()
        };
        let read_back = |path: &Path| {
            let mut dec = ImageReader::open(path)
                .expect("mở")
                .with_guessed_format()
                .expect("định dạng")
                .into_decoder()
                .expect("decoder");
            let icc = dec.icc_profile().expect("icc");
            let exif = dec.exif_metadata().expect("exif");
            (icc, exif, std::fs::read(path).expect("đọc"))
        };
        let contains = |hay: &[u8], needle: &str| hay.windows(needle.len()).any(|w| w == needle.as_bytes());

        let jpg = dir.path().join("out.jpg");
        let prof_jpg = ExportProfile {
            metadata: metadata.clone(),
            ..ExportProfile::default()
        };
        render_jpeg_to_file(&src, &EditRecipe::default(), None, &jpg, &prof_jpg).expect("xuất jpg");
        let (icc, exif, file) = read_back(&jpg);
        assert_eq!(icc.as_deref(), Some(srgb_profile()));
        let exif = exif.and_then(normalize_source_exif).expect("có EXIF");
        assert_eq!(exif, src_exif, "EXIF nguồn JPEG giữ nguyên");
        assert!(contains(&file, "Nguyễn Văn A") && contains(&file, "http://ns.adobe.com/xap/1.0/"));

        let tif = dir.path().join("out.tif");
        let prof_tif = ExportProfile {
            format: ExportFormat::Tiff16,
            metadata,
            ..ExportProfile::default()
        };
        render_jpeg_to_file(&src, &EditRecipe::default(), None, &tif, &prof_tif).expect("xuất tif");
        // Đọc TIFF bằng `TiffDecoder` trực tiếp: qua `ImageReader::into_decoder`, `image` 0.25.10
        // trả `None` cho ICC của mọi file TIFF (Pillow/LittleCMS đọc được profile của ta).
        let file = std::fs::read(&tif).expect("đọc tif");
        let mut dec = image::codecs::tiff::TiffDecoder::new(std::io::Cursor::new(&file)).expect("tif");
        assert_eq!(dec.icc_profile().expect("icc").as_deref(), Some(srgb_profile()));
        assert!(contains(&file, "Nguyễn Văn A") && contains(&file, "photo-auto 0.1"));
    }

    /// Trung bình kênh R/B của một file JPEG đã xuất.
    fn mean_rb(path: &Path) -> (f32, f32) {
        let img = image::open(path).expect("open").to_rgb8();
        let n = (img.width() * img.height()) as f32;
        let (r, b) = img
            .pixels()
            .fold((0.0, 0.0), |(r, b), p| (r + f32::from(p[0]), b + f32::from(p[2])));
        (r / n, b / n)
    }

    /// LUT sáng tạo chỉ áp khi recipe có `lut_ref`, và trộn theo `strength` (bước 10, ADR-03).
    #[test]
    fn creative_lut_applies_only_with_lut_ref() {
        let dir = tempdir().expect("tempdir");
        let src = dir.path().join("ảnh gốc.jpg");
        image::RgbImage::from_pixel(32, 24, image::Rgb([200, 120, 60]))
            .save(&src)
            .expect("save src");

        // LUT đảo kênh R ↔ B.
        let mut swap = Lut3D::identity(17);
        for rgb in &mut swap.data {
            rgb.swap(0, 2);
        }
        let profile = ExportProfile::default();
        let render = |recipe: &EditRecipe, lut: Option<&Lut3D>, name: &str| {
            let out = dir.path().join(name);
            render_jpeg_to_file(&src, recipe, lut, &out, &profile).expect("render");
            mean_rb(&out)
        };

        let plain = EditRecipe::default();
        let (r0, b0) = render(&plain, None, "none.jpg");
        assert!(r0 > b0 + 50.0, "ảnh gốc ấm: r={r0} b={b0}");

        // Có LUT nhưng recipe không tham chiếu: bỏ qua LUT.
        let (r1, b1) = render(&plain, Some(&swap), "no-ref.jpg");
        assert!((r1 - r0).abs() < 1.0 && (b1 - b0).abs() < 1.0);

        let mut with_ref = EditRecipe {
            lut_ref: Some(pa_color::LutRef {
                strength: 1.0,
                ..pa_color::LutRef::default()
            }),
            ..EditRecipe::default()
        };
        let (r2, b2) = render(&with_ref, Some(&swap), "full.jpg");
        assert!((r2 - b0).abs() < 3.0 && (b2 - r0).abs() < 3.0, "đảo R/B: r={r2} b={b2}");

        with_ref.lut_ref.as_mut().expect("lut_ref").strength = 0.5;
        let (r3, b3) = render(&with_ref, Some(&swap), "half.jpg");
        assert!(r3 < r0 && r3 > r2 && b3 > b0 && b3 < b2, "trộn 50%: r={r3} b={b3}");
    }

    /// Bật làm nét đầu ra thì cạnh trong ảnh (sau resize) tương phản hơn; tắt thì như cũ.
    #[test]
    fn output_sharpen_raises_edge_contrast() {
        let dir = tempdir().expect("tempdir");
        let src = dir.path().join("cạnh.jpg");
        image::RgbImage::from_fn(96, 64, |x, _| image::Rgb(if x < 48 { [70; 3] } else { [170; 3] }))
            .save(&src)
            .expect("save src");
        let render = |sharpen, name: &str| {
            let out = dir.path().join(name);
            let profile = ExportProfile {
                format: ExportFormat::Tiff16,
                max_long_edge: Some(48),
                sharpen_output: sharpen,
                ..ExportProfile::default()
            };
            let r = render_jpeg_to_file(&src, &EditRecipe::default(), None, &out, &profile).expect("render");
            assert_eq!((r.width, r.height), (48, 32));
            let img = image::open(&out).expect("open").to_rgb16();
            // Độ chênh hai bên cạnh ở hàng giữa (cạnh nằm giữa cột 23 và 24).
            i32::from(img.get_pixel(24, 16)[1]) - i32::from(img.get_pixel(23, 16)[1])
        };
        let plain = render(None, "plain.tif");
        let sharp = render(
            Some(crate::OutputSharpen {
                medium: crate::SharpenMedium::Matte,
                amount: crate::SharpenAmount::Standard,
            }),
            "sharp.tif",
        );
        assert!(sharp > plain + 2000, "plain={plain} sharp={sharp}");
    }

    /// Vùng cắt quyết định kích thước file xuất và nội dung lấy từ đúng phần ảnh gốc.
    #[test]
    fn crop_sets_output_size_and_region() {
        let dir = tempdir().expect("tempdir");
        let src = dir.path().join("cắt.jpg");
        // Nửa trái đỏ, nửa phải xanh lam.
        image::RgbImage::from_fn(64, 48, |x, _| {
            if x < 32 {
                image::Rgb([220, 30, 30])
            } else {
                image::Rgb([30, 30, 220])
            }
        })
        .save(&src)
        .expect("save src");
        let profile = ExportProfile::default();
        let crop = |c: pa_color::CropRect| EditRecipe {
            crop: Some(c),
            ..EditRecipe::default()
        };

        // Cắt nửa phải: 32×24, toàn màu xanh.
        let right = crop(pa_color::CropRect {
            x: 0.5,
            y: 0.25,
            w: 0.5,
            h: 0.5,
            angle: 0.0,
        });
        let out = dir.path().join("right.jpg");
        let r = render_jpeg_to_file(&src, &right, None, &out, &profile).expect("render");
        assert_eq!((r.width, r.height), (32, 24));
        let (red, blue) = mean_rb(&out);
        assert!(blue > red + 100.0, "nửa phải: r={red} b={blue}");

        // Xoay 90° toàn ảnh (như nút xoay trong giao diện): khung theo trục riêng 48×64,
        // chuẩn hoá theo W×H của ảnh chưa xoay.
        let turned = crop(pa_color::CropRect {
            x: 0.125,
            y: -1.0 / 6.0,
            w: 0.75,
            h: 4.0 / 3.0,
            angle: 90.0,
        });
        let out = dir.path().join("turned.jpg");
        let r = render_jpeg_to_file(&src, &turned, None, &out, &profile).expect("render");
        assert_eq!((r.width, r.height), (48, 64));
        // Xoay theo chiều kim đồng hồ: nửa trái (đỏ) của ảnh gốc lên nửa trên.
        let img = image::open(&out).expect("open").to_rgb8();
        let top = img.get_pixel(24, 8);
        let bottom = img.get_pixel(24, 56);
        assert!(
            top[0] > top[2] + 100 && bottom[2] > bottom[0] + 100,
            "top={top:?} bottom={bottom:?}"
        );
    }
}
