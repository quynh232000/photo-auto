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
use crate::working::{JpegDecode, orient};
use image::imageops::FilterType;
use image::{DynamicImage, ImageBuffer, ImageDecoder, ImageReader, Rgb};
use pa_color::{
    ColorPipeline, Denoise, EditRecipe, Engine, Grain, HighlightRecovery, LocalAdjust, Lut3D, Mat3,
    NOMINAL_BASELINE_EV, Patch, PersonMask, SRGB_TO_REC2020, SkinMap, SkinTone, ToneMask, camera_to_rec2020, mul_vec,
};
use pa_raw::RawFile;
use rayon::prelude::*;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::ops::Range;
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
    /// gồm cả [`Self::color_build`] và [`Self::tone_mask`].
    pub color: Duration,
    /// Phần của `color` dành cho dựng `ColorPipeline` (nướng LUT 65³ + bảng hàm truyền).
    pub color_build: Duration,
    /// Phần của `color` dành cho dựng mask Highlights / Shadows; 0 nếu recipe không dùng.
    pub tone_mask: Duration,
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

/// Dữ liệu dựng sẵn cho riêng một ảnh mà recipe cần tới. Thiếu thì phần chỉnh tương ứng bị bỏ qua, nên bên gọi phải
/// tự báo lỗi. Mặc định là không có gì.
#[derive(Debug, Clone, Copy, Default)]
pub struct PhotoLayers<'a> {
    /// Bản đồ da, cần khi recipe có chỉnh da ([`pa_color::SkinRetouch::is_active`]).
    pub skin: Option<&'a SkinMap>,
    /// Mask người, cần khi recipe chỉnh riêng người hoặc nền ([`EditRecipe::needs_person_mask`]).
    pub person: Option<&'a PersonMask>,
    /// Miếng vá của `EditRecipe::retouch_ops`, theo đúng thứ tự.
    pub patches: &'a [Patch],
}

/// Xuất một ảnh RAW full-size sang `dest_path` theo `recipe` và `profile`.
///
/// `baseline_ev` là nền phơi sáng của ảnh ([`crate::measure_baseline`]); phải là đúng số mà màn Chỉnh màu
/// dùng thì file xuất mới giống ảnh đã xem. Recipe engine 1 bỏ qua nó.
///
/// `layers` là những gì dựng sẵn cho riêng ảnh này; xem [`PhotoLayers`].
///
/// Luôn ghi vào file tạm `.tmp` rồi đổi tên để không bao giờ để lại file hỏng khi gián đoạn.
///
/// # Errors
/// Lỗi đọc/giải mã RAW hoặc ghi file.
pub fn render_raw_to_file(
    source_path: &Path,
    recipe: &EditRecipe,
    baseline_ev: f32,
    creative_lut: Option<&Lut3D>,
    layers: PhotoLayers<'_>,
    dest_path: &Path,
    profile: &ExportProfile,
) -> Result<RenderedOutput> {
    render_raw_to_file_timed(
        source_path,
        recipe,
        baseline_ev,
        creative_lut,
        layers,
        dest_path,
        profile,
    )
    .map(|(out, _)| out)
}

/// Như [`render_raw_to_file`] nhưng trả thêm [`RenderTimings`] từng khâu (dùng cho benchmark
/// `examples/export_bench.rs` và log hiệu năng). Chi phí đo không đáng kể (vài `Instant::now`).
///
/// # Errors
/// Lỗi đọc/giải mã RAW hoặc ghi file.
pub fn render_raw_to_file_timed(
    source_path: &Path,
    recipe: &EditRecipe,
    baseline_ev: f32,
    creative_lut: Option<&Lut3D>,
    layers: PhotoLayers<'_>,
    dest_path: &Path,
    profile: &ExportProfile,
) -> Result<(RenderedOutput, RenderTimings)> {
    check_rendered_format(profile.format)?;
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
    let orientation = meta.orientation;
    let (oriented_w, oriented_h) = if orientation.swaps_axes() {
        (cam_rgb.height, cam_rgb.width)
    } else {
        (cam_rgb.width, cam_rgb.height)
    };
    let recovery = HighlightRecovery::new(cam_color.as_shot_wb);
    let fetch = |x: usize, y: usize| {
        let (sx, sy) = orient(x, y, cam_rgb.width, cam_rgb.height, orientation);
        let idx = (sy * cam_rgb.width + sx) * 3;
        recovery.apply([cam_rgb.data[idx], cam_rgb.data[idx + 1], cam_rgb.data[idx + 2]])
    };
    let input = ColorInput {
        width: oriented_w,
        height: oriented_h,
        to_rec2020: camera_to_rec2020(&cam_color.cam_to_srgb),
        // Ảnh xoay 90°: đi theo cột đích trong mỗi dải để đọc nguồn theo hàng (liền bộ nhớ).
        column_order: orientation.swaps_axes(),
        baseline_ev,
        skin: SkinTone::new(&recipe.skin, layers.skin),
        person: layers.person,
        fetch: &fetch,
    };
    let (quantized, dst_w, dst_h) =
        render_patched(&input, layers.patches, recipe, creative_lut, profile.format, &mut t);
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

/// Từ chối [`ExportFormat::Original`] ở các hàm render: file gốc phải đi qua [`crate::copy_original`].
fn check_rendered_format(format: ExportFormat) -> Result<()> {
    match format {
        ExportFormat::Jpeg { .. } | ExportFormat::Tiff16 => Ok(()),
        ExportFormat::Original => Err(crate::error::RenderError::InvalidConfig(
            "định dạng file gốc chỉ chép, không render".to_string(),
        )),
    }
}

/// Xuất một ảnh JPEG (chế độ `PreviewOnly`) qua cùng `ColorPipeline` sang `dest_path`. Recipe mặc định trả
/// lại đúng ảnh gốc ([`JpegDecode`]). `layers`: như [`render_raw_to_file`].
///
/// Khối EXIF của file nguồn được giữ nguyên trong file JPEG xuất (xem `crate::metadata`).
///
/// # Errors
/// Lỗi đọc/giải mã JPEG hoặc ghi file.
pub fn render_jpeg_to_file(
    source_path: &Path,
    recipe: &EditRecipe,
    creative_lut: Option<&Lut3D>,
    layers: PhotoLayers<'_>,
    dest_path: &Path,
    profile: &ExportProfile,
) -> Result<RenderedOutput> {
    check_rendered_format(profile.format)?;
    let mut decoder = ImageReader::open(source_path)?.with_guessed_format()?.into_decoder()?;
    let source_exif = decoder.exif_metadata().ok().flatten().and_then(normalize_source_exif);
    let img = DynamicImage::from_decoder(decoder)?.to_rgb8();
    let (w, h) = img.dimensions();
    let engine = recipe.engine();
    let decode = JpegDecode::new(engine);
    let fetch = |x: usize, y: usize| {
        let p = img.get_pixel(x as u32, y as u32).0;
        match engine {
            Engine::V1 => decode.linear_srgb(p),
            Engine::V2 => decode.scene(p),
        }
    };
    let input = ColorInput {
        width: w as usize,
        height: h as usize,
        to_rec2020: match engine {
            Engine::V1 => SRGB_TO_REC2020,
            // `scene` đã ở Rec.2020: đường cong phải gỡ trong không gian đó.
            Engine::V2 => IDENTITY,
        },
        column_order: false,
        baseline_ev: NOMINAL_BASELINE_EV,
        skin: SkinTone::new(&recipe.skin, layers.skin),
        person: layers.person,
        fetch: &fetch,
    };
    let mut t = RenderTimings::default();
    let (quantized, dst_w, dst_h) =
        render_patched(&input, layers.patches, recipe, creative_lut, profile.format, &mut t);

    let source = source_exif.map_or(SourceMetadata::None, SourceMetadata::Exif);
    encode_quantized(
        quantized,
        dst_w as u32,
        dst_h as u32,
        dest_path,
        profile,
        &source,
        &mut t,
    )
}

/// Ma trận đơn vị: điểm ảnh đã ở Rec.2020.
const IDENTITY: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// Ảnh nguồn tuyến tính cho khâu màu, đã xoay theo EXIF và **chưa cắt**.
struct ColorInput<'a, F> {
    /// Chiều rộng (px).
    width: usize,
    /// Chiều cao (px).
    height: usize,
    /// Ma trận từ không gian của `fetch` (camera RGB đã WB, sRGB tuyến tính…) sang Rec.2020.
    to_rec2020: Mat3,
    /// Trong mỗi dải đi theo cột thay vì theo hàng (xem [`BAND_ROWS`]).
    column_order: bool,
    /// Nền phơi sáng của ảnh (EV).
    baseline_ev: f32,
    /// Phép chỉnh da, `None` khi không dùng.
    skin: Option<SkinTone<'a>>,
    /// Mask người, `None` khi không có.
    person: Option<&'a PersonMask>,
    /// Đọc điểm ảnh `(x, y)`; chỉ được gọi với toạ độ trong ảnh.
    fetch: &'a F,
}

impl<'a, F> ColorInput<'a, F> {
    /// Cùng ảnh này, nhưng điểm ảnh đọc từ `fetch`, đã ở Rec.2020.
    fn in_rec2020<'b, G>(&'b self, column_order: bool, fetch: &'b G) -> ColorInput<'b, G>
    where
        'a: 'b,
    {
        ColorInput {
            width: self.width,
            height: self.height,
            to_rec2020: IDENTITY,
            column_order,
            baseline_ev: self.baseline_ev,
            skin: self.skin.clone(),
            person: self.person,
            fetch,
        }
    }
}

/// [`render_color`] trên ảnh đã dán `patches`. Miếng vá ở Rec.2020 nên điểm ảnh được đổi sang đó trước khi dán; ảnh
/// không có miếng vá thì giữ đường nhanh (gộp ma trận). Khử nhiễu cũng ở đây, sau khi dán: nó cần cả ảnh ở Rec.2020.
fn render_patched<F: Fn(usize, usize) -> [f32; 3] + Sync>(
    input: &ColorInput<'_, F>,
    patches: &[Patch],
    recipe: &EditRecipe,
    creative_lut: Option<&Lut3D>,
    format: ExportFormat,
    t: &mut RenderTimings,
) -> (Quantized, usize, usize) {
    let denoise = Denoise::new(recipe, input.width.max(input.height));
    if patches.is_empty() && denoise.is_none() {
        return render_color(input, recipe, creative_lut, format, t);
    }
    let fetch = |x: usize, y: usize| {
        let mut rgb = mul_vec(&input.to_rec2020, (input.fetch)(x, y));
        for patch in patches {
            patch.apply(x, y, &mut rgb);
        }
        rgb
    };
    match denoise {
        Some(denoise) => {
            let clean = denoise.run(input.width, input.height, fetch);
            // Ảnh đã lọc nằm theo hàng của ảnh đã xoay, dù file gốc xoay thế nào.
            let fetch = |x: usize, y: usize| clean.at(x, y);
            render_color(&input.in_rec2020(false, &fetch), recipe, creative_lut, format, t)
        }
        None => {
            let input = input.in_rec2020(input.column_order, &fetch);
            render_color(&input, recipe, creative_lut, format, t)
        }
    }
}

/// Khâu màu dùng chung cho mọi loại nguồn: cắt/xoay theo recipe rồi chạy toàn bộ pipeline màu.
///
/// Mask Highlights / Shadows dựng trên ảnh chưa cắt và tra theo toạ độ nguồn, nên đổi khung cắt
/// không làm đổi tông, đúng như preview. Ghi `color_build` và `tone_mask` vào `t`.
///
/// Trả bộ đệm đã lượng tử theo `format` cùng chiều rộng và chiều cao của nó (px).
fn render_color<F: Fn(usize, usize) -> [f32; 3] + Sync>(
    input: &ColorInput<'_, F>,
    recipe: &EditRecipe,
    creative_lut: Option<&Lut3D>,
    format: ExportFormat,
    t: &mut RenderTimings,
) -> (Quantized, usize, usize) {
    let (width, height, fetch) = (input.width, input.height, input.fetch);
    let t0 = Instant::now();
    let pipeline = ColorPipeline::build(recipe, input.baseline_ev, creative_lut);
    t.color_build = t0.elapsed();
    // Gộp ma trận đầu vào với WB + Exposure: một phép nhân ma trận mỗi điểm ảnh. Chỉnh da phải làm trên Rec.2020
    // nên ma trận đầu vào được nhân riêng trước đó.
    let skin = input.skin.as_ref();
    let working = if skin.is_some() { IDENTITY } else { input.to_rec2020 };
    let fused = pipeline.fused_input_matrix(&working);
    // Chỉnh từng vùng làm trên điểm ảnh đã qua ma trận gộp, nên phần còn lại của pipeline nhận ma trận đơn vị.
    let areas = LocalAdjust::new(recipe, input.baseline_ev, input.person, (width, height));
    let grain = Grain::new(recipe, (width, height));

    let t0 = Instant::now();
    let local = pipeline.local_tone(&input.to_rec2020).map(|tone| {
        let luminance = |x: usize, y: usize| tone.luminance(fetch(x, y));
        let mask = if input.column_order {
            ToneMask::build_by_columns(width, height, luminance)
        } else {
            ToneMask::build(width, height, luminance)
        };
        t.tone_mask = t0.elapsed();
        // Mask dựng từ ảnh chưa chỉnh da, như preview; phép áp dụng thì theo không gian của điểm ảnh lúc đó.
        (pipeline.local_tone(&working).unwrap_or(tone), mask)
    });

    let crop = CropMap::new(recipe.crop.as_ref(), width, height);
    let (dst_w, dst_h) = crop.map_or((width, height), |m| (m.width, m.height));
    let source_uv = |[dx, dy]: [usize; 2]| match &crop {
        Some(m) => m.source_uv(dx, dy),
        None => [(dx as f32 + 0.5) / width as f32, (dy as f32 + 0.5) / height as f32],
    };
    // Ảnh đích không xoay so với nguồn (hầu hết ảnh): nội suy mask theo dải, nhanh hơn nhiều so với
    // nội suy hai chiều từng điểm.
    let aligned = crop.as_ref().is_none_or(CropMap::is_axis_aligned);
    let columns = match &local {
        Some((_, mask)) if aligned => mask.columns((0..dst_w).map(|dx| source_uv([dx, 0])[0])),
        _ => Vec::new(),
    };
    let quantized = render_quantized(
        dst_w,
        dst_h,
        format,
        input.column_order,
        |dx, dy| match &crop {
            Some(m) => m.sample(dx, dy, fetch),
            None => fetch(dx, dy),
        },
        |band_rows| {
            let y0 = band_rows.start;
            let band = match &local {
                Some((_, mask)) if aligned => Some(mask.band(band_rows.map(|dy| source_uv([0, dy])[1]))),
                _ => None,
            };
            let (local, areas, columns, pipeline, fused) = (&local, &areas, &columns, &pipeline, &fused);
            move |px: &mut [[f32; 3]], at: &[[usize; 2]]| {
                if let Some(skin) = skin {
                    for (p, &at) in px.iter_mut().zip(at) {
                        *p = mul_vec(&input.to_rec2020, *p);
                        skin.apply(p, source_uv(at));
                    }
                }
                if let Some((tone, mask)) = local {
                    let mut coeffs = [[0.0f32; 2]; BATCH];
                    match &band {
                        Some(band) => {
                            for (c, &[dx, dy]) in coeffs.iter_mut().zip(at) {
                                *c = band.at(columns[dx], dy - y0);
                            }
                        }
                        None => {
                            for (c, &p) in coeffs.iter_mut().zip(at) {
                                let [u, v] = source_uv(p);
                                *c = mask.sample(u, v);
                            }
                        }
                    }
                    tone.apply(px, &coeffs[..px.len()]);
                }
                if let Some(areas) = areas {
                    for (p, &at) in px.iter_mut().zip(at) {
                        *p = mul_vec(fused, *p);
                        areas.apply(p, source_uv(at));
                    }
                }
                pipeline.process_batch_with_matrix(if areas.is_some() { &IDENTITY } else { fused }, px);
                if let Some(grain) = &grain {
                    for (p, &at) in px.iter_mut().zip(at) {
                        grain.apply(p, source_uv(at));
                    }
                }
            }
        },
    );
    (quantized, dst_w, dst_h)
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
/// - `band(rows)`: gọi một lần cho mỗi dải hàng đích, trả hàm `process(px, at)` xử lý màu tại chỗ một
///   lô tối đa [`BATCH`] điểm ảnh của dải đó, ra sRGB `[0, 1]`; `at[i]` là toạ độ đích `[dx, dy]` của
///   `px[i]`. Nhờ vậy dữ liệu tính sẵn theo dải chỉ dựng một lần.
/// - `column_order`: trong mỗi dải đi theo cột thay vì theo hàng (dùng khi nguồn bị xoay 90°).
fn render_quantized<P: Fn(&mut [[f32; 3]], &[[usize; 2]])>(
    width: usize,
    height: usize,
    format: ExportFormat,
    column_order: bool,
    source: impl Fn(usize, usize) -> [f32; 3] + Sync,
    band: impl Fn(Range<usize>) -> P + Sync,
) -> Quantized {
    let bands = Bands {
        width,
        height,
        column_order,
        source: &source,
        band: &band,
    };
    match format {
        ExportFormat::Jpeg { .. } => Quantized::U8(bands.fill(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8)),
        ExportFormat::Tiff16 => Quantized::U16(bands.fill(|v| (v.clamp(0.0, 1.0) * 65535.0 + 0.5) as u16)),
        ExportFormat::Original => unreachable!("check_rendered_format đã từ chối"),
    }
}

/// Tham số chung của [`render_quantized`].
struct Bands<'a, S, B> {
    width: usize,
    height: usize,
    column_order: bool,
    source: &'a S,
    band: &'a B,
}

impl<S, B, P> Bands<'_, S, B>
where
    S: Fn(usize, usize) -> [f32; 3] + Sync,
    B: Fn(Range<usize>) -> P + Sync,
    P: Fn(&mut [[f32; 3]], &[[usize; 2]]),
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
                let process = (self.band)(y0..y0 + rows);
                let mut px = [[0.0f32; 3]; BATCH];
                let mut at = [[0usize; 2]; BATCH];
                let mut n = 0;
                let flush = |px: &mut [[f32; 3]; BATCH], at: &[[usize; 2]; BATCH], n: usize, chunk: &mut [T]| {
                    process(&mut px[..n], &at[..n]);
                    for (o, &[dx, dy]) in px[..n].iter().zip(&at[..n]) {
                        let i = (dy - y0) * row_len + dx * 3;
                        chunk[i] = quantize(o[0]);
                        chunk[i + 1] = quantize(o[1]);
                        chunk[i + 2] = quantize(o[2]);
                    }
                };
                let mut visit = |dx: usize, r: usize, chunk: &mut [T]| {
                    px[n] = (self.source)(dx, y0 + r);
                    at[n] = [dx, y0 + r];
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

    let tmp_path = dest_path.with_extension(format!("{}.tmp", profile.format.extension().unwrap_or_default()));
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
    use pa_color::{LocalArea, LocalShape};
    use tempfile::tempdir;

    #[test]
    fn encodes_jpeg_and_tiff16_atomically() {
        let dir = tempdir().expect("tempdir");
        let gray = |_: usize, _: usize| [0.5f32; 3];
        let keep = |_: Range<usize>| |_: &mut [[f32; 3]], _: &[[usize; 2]]| {};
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
        let swap = |_: Range<usize>| |px: &mut [[f32; 3]], _: &[[usize; 2]]| px.iter_mut().for_each(|p| p.reverse());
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
        render_jpeg_to_file(
            &src,
            &EditRecipe::default(),
            None,
            PhotoLayers::default(),
            &jpg,
            &prof_jpg,
        )
        .expect("xuất jpg");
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
        render_jpeg_to_file(
            &src,
            &EditRecipe::default(),
            None,
            PhotoLayers::default(),
            &tif,
            &prof_tif,
        )
        .expect("xuất tif");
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
            render_jpeg_to_file(&src, recipe, lut, PhotoLayers::default(), &out, &profile).expect("render");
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

    /// Chỉnh da khi xuất: đúng vùng của bản đồ sáng lên, phần còn lại giữ nguyên, và bản đồ bám theo ảnh khi cắt.
    #[test]
    fn skin_map_changes_only_its_area_and_follows_the_crop() {
        let dir = tempdir().expect("tempdir");
        let src = dir.path().join("da.tif");
        image::RgbImage::from_pixel(128, 64, image::Rgb([150, 110, 90]))
            .save(&src)
            .expect("save src");
        // Nửa trái sáng thêm 0,4 EV.
        let texels = (0..64 * 32).map(|i| SkinMap::encode(if i % 64 < 32 { [0.4, 0.0, 0.0] } else { [0.0; 3] }));
        let map = SkinMap::new(64, 32, texels.collect()).expect("bản đồ");
        let render = |recipe: &EditRecipe, map: Option<&SkinMap>, name: &str| {
            let out = dir.path().join(name);
            let profile = ExportProfile {
                format: ExportFormat::Tiff16,
                ..ExportProfile::default()
            };
            let layers = PhotoLayers {
                skin: map,
                ..PhotoLayers::default()
            };
            render_jpeg_to_file(&src, recipe, None, layers, &out, &profile).expect("render");
            let img = image::open(&out).expect("open").to_rgb16();
            move |x: u32| i32::from(img.get_pixel(x, 20)[1])
        };
        let mut recipe = EditRecipe::default();
        let plain = render(&recipe, Some(&map), "plain.tif");
        recipe.skin.smooth = 100.0;
        // Thêm Vùng tối để đi qua cả nhánh dùng mask bước 4.
        recipe.basic.shadows = 0.01;
        let edited = render(&recipe, Some(&map), "edited.tif");
        assert!(edited(20) > plain(20) + 3_000, "{} {}", edited(20), plain(20));
        assert!((edited(100) - plain(100)).abs() < 40, "{} {}", edited(100), plain(100));

        recipe.crop = Some(pa_color::CropRect {
            x: 0.25,
            w: 0.5,
            ..pa_color::CropRect::default()
        });
        let cropped = render(&recipe, Some(&map), "cropped.tif");
        assert_eq!(cropped(10), edited(42));
        assert_eq!(cropped(50), edited(82));
    }

    /// Chỉnh riêng người chỉ đổi phần người, đi cùng mọi nhánh của khâu màu và bám theo ảnh khi cắt.
    #[test]
    fn person_area_changes_only_people_and_follows_the_crop() {
        let dir = tempdir().expect("tempdir");
        let src = dir.path().join("người.tif");
        image::RgbImage::from_pixel(128, 40, image::Rgb([120; 3]))
            .save(&src)
            .expect("save src");
        let mask: Vec<u8> = (0..128 * 40).map(|i| if i % 128 < 64 { 255 } else { 0 }).collect();
        let person = PersonMask::new(128, 40, mask).expect("mask");
        let render = |recipe: &EditRecipe, name: &str| {
            let out = dir.path().join(name);
            let profile = ExportProfile {
                format: ExportFormat::Tiff16,
                ..ExportProfile::default()
            };
            let layers = PhotoLayers {
                person: Some(&person),
                ..PhotoLayers::default()
            };
            render_jpeg_to_file(&src, recipe, None, layers, &out, &profile).expect("render");
            let img = image::open(&out).expect("open").to_rgb16();
            move |x: u32| i32::from(img.get_pixel(x, 20)[1])
        };
        let mut recipe = EditRecipe::default();
        let plain = render(&recipe, "plain.tif");
        recipe.local = vec![LocalArea {
            shape: LocalShape::Person,
            exposure: 1.0,
            ..LocalArea::default()
        }];
        let edited = render(&recipe, "edited.tif");
        assert!(edited(20) > plain(20) + 5_000, "{} {}", edited(20), plain(20));
        assert!((edited(100) - plain(100)).abs() <= 2, "{} {}", edited(100), plain(100));

        // Qua cả mask bước 4; mức kéo nhỏ nên hình gần như không đổi.
        recipe.basic.shadows = 0.01;
        assert!((render(&recipe, "zones.tif")(20) - edited(20)).abs() < 40);
        recipe.basic.shadows = 0.0;
        recipe.crop = Some(pa_color::CropRect {
            x: 0.25,
            w: 0.5,
            ..pa_color::CropRect::default()
        });
        let cropped = render(&recipe, "cropped.tif");
        assert_eq!(cropped(10), edited(42));
        assert_eq!(cropped(50), edited(82));
    }

    /// Miếng vá thay đúng vùng của nó, đi qua cùng pipeline màu, và bám theo ảnh khi cắt.
    #[test]
    fn patches_replace_their_area_before_the_color_steps() {
        let dir = tempdir().expect("tempdir");
        let src = dir.path().join("vá.tif");
        image::RgbImage::from_fn(64, 48, |x, _| image::Rgb(if x < 32 { [200, 60, 60] } else { [120; 3] }))
            .save(&src)
            .expect("save src");
        // Vá vùng (8..24, 10..20) bằng đúng màu xám của nửa phải.
        let gray = JpegDecode::new(Engine::V2).scene([120; 3]);
        let texel = [gray[0], gray[1], gray[2], 1.0].map(half::f16::from_f32);
        let patch = Patch::new([64, 48], [8, 10], [16, 10], vec![texel; 160]).expect("vá");
        let render = |recipe: &EditRecipe, patches: &[Patch], name: &str| {
            let out = dir.path().join(name);
            let profile = ExportProfile {
                format: ExportFormat::Tiff16,
                ..ExportProfile::default()
            };
            let layers = PhotoLayers {
                patches,
                ..PhotoLayers::default()
            };
            render_jpeg_to_file(&src, recipe, None, layers, &out, &profile).expect("render");
            image::open(&out).expect("open").to_rgb16()
        };
        let mut recipe = EditRecipe::default();
        recipe.basic.exposure = 0.5;
        let plain = render(&recipe, &[], "plain.tif");
        let patched = render(&recipe, std::slice::from_ref(&patch), "patched.tif");
        for (p, q) in patched.get_pixel(12, 15).0.iter().zip(patched.get_pixel(50, 15).0) {
            assert!(p.abs_diff(q) < 80, "{p} {q}");
        }
        assert!(plain.get_pixel(4, 15)[0].abs_diff(patched.get_pixel(4, 15)[0]) < 8);
        recipe.crop = Some(pa_color::CropRect {
            x: 0.125,
            w: 0.5,
            ..pa_color::CropRect::default()
        });
        let cropped = render(&recipe, std::slice::from_ref(&patch), "cropped.tif");
        assert_eq!(cropped.get_pixel(4, 15), patched.get_pixel(12, 15));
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
            let r = render_jpeg_to_file(
                &src,
                &EditRecipe::default(),
                None,
                PhotoLayers::default(),
                &out,
                &profile,
            )
            .expect("render");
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

    /// Highlights / Shadows khi xuất: mỗi thanh chỉ chỉnh vùng của mình, và cắt ảnh không làm đổi
    /// tông của phần còn lại (mask dựng trên ảnh chưa cắt).
    #[test]
    fn local_tone_is_zoned_and_independent_of_crop() {
        let dir = tempdir().expect("tempdir");
        let src = dir.path().join("sáng tối.tif");
        // Ba dải dọc: tối, giữa, sáng, có vân nhẹ để mask không phẳng.
        image::RgbImage::from_fn(180, 90, |x, y| {
            let base = [24u8, 118, 244][(x / 60) as usize];
            image::Rgb([base + ((x + y) % 5) as u8; 3])
        })
        .save(&src)
        .expect("save src");
        let profile = ExportProfile {
            format: ExportFormat::Tiff16,
            ..ExportProfile::default()
        };
        let render = |recipe: &EditRecipe, name: &str| {
            let out = dir.path().join(name);
            render_jpeg_to_file(&src, recipe, None, PhotoLayers::default(), &out, &profile).expect("render");
            image::open(&out).expect("open").to_rgb16()
        };
        let mean = |img: &ImageBuffer<Rgb<u16>, Vec<u16>>, x0: u32| {
            let sum: u64 = (0..20)
                .flat_map(|x| (30..60).map(move |y| (x0 + x, y)))
                .map(|(x, y)| u64::from(img.get_pixel(x, y)[1]))
                .sum();
            (sum / 600) as i64
        };

        let plain = render(&EditRecipe::default(), "plain.tif");
        let mut recipe = EditRecipe::default();
        recipe.basic.highlights = -100.0;
        recipe.basic.shadows = 100.0;
        let edited = render(&recipe, "edited.tif");
        assert!(mean(&edited, 20) > mean(&plain, 20) + 5_000, "vùng tối phải sáng lên");
        assert!(mean(&edited, 140) < mean(&plain, 140) - 4_000, "vùng sáng phải tối đi");

        // Cắt lấy nửa phải: từng điểm ảnh trùng với phần tương ứng của ảnh không cắt.
        recipe.crop = Some(pa_color::CropRect {
            x: 0.5,
            y: 0.0,
            w: 0.5,
            h: 1.0,
            angle: 0.0,
        });
        let cropped = render(&recipe, "cropped.tif");
        assert_eq!(cropped.dimensions(), (90, 90));
        let worst = cropped
            .enumerate_pixels()
            .map(|(x, y, p)| (i32::from(p[1]) - i32::from(edited.get_pixel(x + 90, y)[1])).abs())
            .max();
        assert_eq!(worst, Some(0));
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
        let r = render_jpeg_to_file(&src, &right, None, PhotoLayers::default(), &out, &profile).expect("render");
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
        let r = render_jpeg_to_file(&src, &turned, None, PhotoLayers::default(), &out, &profile).expect("render");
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
