//! Luồng nhập thư mục ảnh (W1) chạy nền trên `pa-jobs`.
//!
//! Quét đệ quy thư mục nguồn, ghép cặp RAW + JPEG cùng tên (`sidecar_jpeg_path`), đọc EXIF
//! bằng `pa-raw`, sinh thumbnail 320 px và preview 2048 px vào thư mục cache của catalog
//! (ghi nguyên tử qua file `.tmp` rồi đổi tên), và nạp vào `pa-catalog` theo lô để UI hiện
//! ảnh dần dần.

use image::ImageReader;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use pa_catalog::{Catalog, CatalogPaths, DecodeSupport, NewPhoto, SourceId};
use pa_jobs::{JobContext, JobError, JobRunner, NewJob, ResourceClass, RunnerConfig, handler_fn};
use pa_raw::{Orientation, RawFile};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;
use xxhash_rust::xxh3::Xxh3;

/// Tên loại job nhập một thư mục nguồn.
pub const JOB_IMPORT_SOURCE: &str = "import_source";

/// Cạnh dài của thumbnail trong lưới (px, theo 05 §1).
const THUMB_LONG_EDGE: u32 = 320;
/// Cạnh dài tối thiểu yêu cầu từ ảnh nhúng cho preview (px, theo 05 §1).
const PREVIEW_LONG_EDGE: u32 = 2048;
/// Kích thước lô nạp vào SQLite để cân bằng tốc độ và hiển thị dần trên UI.
const IMPORT_BATCH_SIZE: usize = 48;
/// Số byte đầu file đọc để tính băm nhanh nhận dạng file.
const HASH_PREFIX_BYTES: usize = 64 * 1024;

/// Đuôi file RAW được nhận dạng (chữ thường).
const RAW_EXTENSIONS: &[&str] = &[
    "arw", "cr2", "cr3", "nef", "nrw", "raf", "dng", "orf", "rw2", "pef", "srw", "iiq", "3fr",
];

/// Đuôi file JPEG được nhận dạng (chữ thường).
const JPEG_EXTENSIONS: &[&str] = &["jpg", "jpeg"];

/// Payload của job [`JOB_IMPORT_SOURCE`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSourcePayload {
    /// Định danh thư mục nguồn đã đăng ký trong catalog.
    pub source_id: SourceId,
    /// Đường dẫn tuyệt đối của thư mục nguồn.
    pub root: String,
}

/// Khởi động [`JobRunner`] cho một catalog, đăng ký sẵn handler nhập ảnh, đọc bổ sung serial, xuất từng ảnh
/// (tối đa [`crate::export::EXPORT_CONCURRENCY`] ảnh cùng lúc), phân tích AI (tối đa
/// [`crate::ai::ANALYZE_CONCURRENCY`] ảnh cùng lúc, dùng chung `ai` của cả app), đo ảnh cho Smart
/// Normalize (tối đa [`crate::measure::MEASURE_CONCURRENCY`]), dựng sẵn bản đồ da
/// ([`crate::skin_batch::SKIN_MAP_CONCURRENCY`]) và nhận diện khuôn mặt ([`crate::people::IDENTIFY_CONCURRENCY`]).
pub async fn start_runner(catalog: Catalog, ai: std::sync::Arc<crate::ai::AiService>) -> pa_jobs::Result<JobRunner> {
    let cat_for_import = catalog.clone();
    let cat_for_serials = catalog.clone();
    let cat_for_export = catalog.clone();
    let cat_for_analyze = catalog.clone();
    let cat_for_measure = catalog.clone();
    let cat_for_skin = catalog.clone();
    let cat_for_people = catalog.clone();
    let ai_for_export = ai.clone();
    let ai_for_skin = ai.clone();
    let ai_for_people = ai.clone();
    let luts = std::sync::Arc::new(std::sync::Mutex::new(crate::luts::LutCache::default()));
    JobRunner::builder(catalog)
        .config(
            RunnerConfig::default()
                .with_kind_limit(crate::export::JOB_EXPORT_PHOTO, crate::export::EXPORT_CONCURRENCY)
                .with_kind_limit(crate::ai::JOB_ANALYZE_PHOTO, crate::ai::ANALYZE_CONCURRENCY)
                .with_kind_limit(crate::measure::JOB_MEASURE_PHOTO, crate::measure::MEASURE_CONCURRENCY)
                .with_kind_limit(crate::skin_batch::JOB_SKIN_MAP, crate::skin_batch::SKIN_MAP_CONCURRENCY)
                .with_kind_limit(crate::people::JOB_IDENTIFY, crate::people::IDENTIFY_CONCURRENCY),
        )
        .handler(handler_fn(JOB_IMPORT_SOURCE, move |ctx| {
            run_import_source(&cat_for_import, ctx)
        }))
        .handler(handler_fn(crate::body_serial::JOB_READ_SERIALS, move |ctx| {
            crate::body_serial::run(&cat_for_serials, ctx)
        }))
        .handler(handler_fn(crate::export::JOB_EXPORT_PHOTO, move |ctx| {
            crate::export::run_export_photo(&cat_for_export, &luts, &ai_for_export, ctx)
        }))
        .handler(handler_fn(crate::ai::JOB_ANALYZE_PHOTO, move |ctx| {
            crate::ai::run_analyze_photo(&cat_for_analyze, &ai, ctx)
        }))
        .handler(handler_fn(crate::measure::JOB_MEASURE_PHOTO, move |ctx| {
            crate::measure::run_measure_photo(&cat_for_measure, ctx)
        }))
        .handler(handler_fn(crate::skin_batch::JOB_SKIN_MAP, move |ctx| {
            crate::skin_batch::run_skin_map(&cat_for_skin, &ai_for_skin, ctx)
        }))
        .handler(handler_fn(crate::people::JOB_IDENTIFY, move |ctx| {
            crate::people::run_identify(&cat_for_people, &ai_for_people, ctx)
        }))
        .start()
        .await
}

/// Đưa một thư mục nguồn vào hàng đợi nhập ảnh (idempotent theo `source_id`).
pub async fn enqueue_import_source(
    runner: &JobRunner,
    source_id: SourceId,
    root: &Path,
) -> pa_jobs::Result<pa_jobs::Enqueued> {
    let payload = ImportSourcePayload {
        source_id,
        root: root.to_string_lossy().into_owned(),
    };
    let job = NewJob::new(
        JOB_IMPORT_SOURCE,
        ResourceClass::Io,
        serde_json::to_value(&payload).unwrap_or_default(),
    )
    .with_priority(10)
    .with_idempotency_key(format!("import_source:{}", source_id.0));
    runner.enqueue(&job).await
}

/// Một ứng viên ảnh sau bước quét thư mục.
#[derive(Debug, Clone)]
struct DiscoveredFile {
    /// Đường dẫn file chính (RAW hoặc JPEG độc lập).
    primary: PathBuf,
    /// File JPEG đi kèm nếu có (chỉ khi `primary` là RAW).
    sidecar_jpeg: Option<PathBuf>,
    /// `true` nếu file chính là RAW.
    is_raw: bool,
}

/// `ext` (không gồm dấu chấm, không kể hoa thường) là phần mở rộng của file ảnh app nhập được.
pub fn is_photo_extension(ext: &str) -> bool {
    let ext = ext.to_ascii_lowercase();
    RAW_EXTENSIONS.contains(&ext.as_str()) || JPEG_EXTENSIONS.contains(&ext.as_str())
}

/// Phần mở rộng chữ thường của đường dẫn.
fn ext_lower(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
}

/// Khoá ghép cặp RAW + JPEG cùng thư mục, cùng tên gốc (không phân biệt hoa/thường).
fn pair_key(path: &Path) -> Option<(PathBuf, String)> {
    let parent = path.parent()?.to_path_buf();
    let stem = path.file_stem()?.to_str()?.to_ascii_lowercase();
    Some((parent, stem))
}

/// Quét đệ quy thư mục `root`, ghép cặp RAW + JPEG cùng tên và giữ lại JPEG độc lập.
fn discover_files(root: &Path) -> Vec<DiscoveredFile> {
    let mut raws: Vec<PathBuf> = Vec::new();
    let mut jpegs: Vec<PathBuf> = Vec::new();

    for entry in WalkDir::new(root).follow_links(false).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.into_path();
        let Some(ext) = ext_lower(&path) else {
            continue;
        };
        if RAW_EXTENSIONS.contains(&ext.as_str()) {
            raws.push(path);
        } else if JPEG_EXTENSIONS.contains(&ext.as_str()) {
            jpegs.push(path);
        }
    }

    let mut jpeg_by_key: HashMap<(PathBuf, String), PathBuf> = HashMap::with_capacity(jpegs.len());
    for jpg in &jpegs {
        if let Some(key) = pair_key(jpg) {
            jpeg_by_key.entry(key).or_insert_with(|| jpg.clone());
        }
    }

    let mut paired_jpegs: HashSet<PathBuf> = HashSet::new();
    let mut out = Vec::with_capacity(raws.len() + jpegs.len());

    for raw in raws {
        let sidecar = pair_key(&raw).and_then(|k| jpeg_by_key.get(&k).cloned());
        if let Some(ref s) = sidecar {
            paired_jpegs.insert(s.clone());
        }
        out.push(DiscoveredFile {
            primary: raw,
            sidecar_jpeg: sidecar,
            is_raw: true,
        });
    }

    for jpg in jpegs {
        if !paired_jpegs.contains(&jpg) {
            out.push(DiscoveredFile {
                primary: jpg,
                sidecar_jpeg: None,
                is_raw: false,
            });
        }
    }

    out.sort_by(|a, b| a.primary.cmp(&b.primary));
    out
}

/// Tính băm nhận dạng nhanh (xxh3 64-bit) từ 64 KiB đầu file + kích thước + mtime.
fn compute_file_hash(path: &Path) -> std::io::Result<(String, i64)> {
    let meta = std::fs::metadata(path)?;
    let size = meta.len();
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0u128, |d| d.as_nanos());

    let mut file = File::open(path)?;
    let mut buf = vec![0u8; HASH_PREFIX_BYTES.min(size as usize)];
    if !buf.is_empty() {
        file.read_exact(&mut buf)?;
    }

    let mut hasher = Xxh3::new();
    hasher.update(&buf);
    hasher.update(&size.to_le_bytes());
    hasher.update(&mtime_ns.to_le_bytes());
    let hash = format!("{:016x}", hasher.digest());
    Ok((hash, size as i64))
}

/// Ghi dữ liệu ra file đích một cách nguyên tử (`<đích>.tmp` → rename).
fn write_atomic(dest: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = dest.with_extension("jpg.tmp");
    std::fs::write(&tmp, bytes)?;
    if dest.exists() {
        let _ = std::fs::remove_file(dest);
    }
    std::fs::rename(&tmp, dest)
}

/// Xoay ảnh theo hướng EXIF đọc từ LibRaw (vì JPEG nhúng đôi khi không mang thẻ xoay).
pub(crate) fn apply_orientation(img: image::DynamicImage, orientation: Orientation) -> image::DynamicImage {
    match orientation {
        Orientation::Normal => img,
        Orientation::Rotate180 => img.rotate180(),
        Orientation::Rotate90Cw => img.rotate90(),
        Orientation::Rotate90Ccw => img.rotate270(),
    }
}

/// Mã hoá ảnh RGB sang JPEG chất lượng `quality`.
fn encode_jpeg(img: &image::DynamicImage, quality: u8) -> Option<Vec<u8>> {
    let rgb = img.to_rgb8();
    let mut out = Vec::new();
    let mut enc = JpegEncoder::new_with_quality(&mut out, quality);
    enc.encode_image(&rgb).ok()?;
    Some(out)
}

/// Tạo và lưu thumbnail 320 px + preview 2048 px vào thư mục cache nếu chưa có.
fn ensure_cached_images(paths: &CatalogPaths, file_hash: &str, jpeg_bytes: &[u8], orientation: Orientation) {
    let thumb_path = paths.thumbs.join(format!("{file_hash}.jpg"));
    let preview_path = paths.previews.join(format!("{file_hash}.jpg"));
    let need_thumb = !thumb_path.exists();
    let need_preview = !preview_path.exists();
    if !need_thumb && !need_preview {
        return;
    }

    let decoded = ImageReader::new(Cursor::new(jpeg_bytes))
        .with_guessed_format()
        .ok()
        .and_then(|r| r.decode().ok());

    let Some(img) = decoded else {
        // Nếu không giải mã được nhưng vẫn có bytes JPEG thô, lưu làm preview dự phòng.
        if need_preview {
            let _ = write_atomic(&preview_path, jpeg_bytes);
        }
        return;
    };

    let oriented = apply_orientation(img, orientation);
    let long_edge = oriented.width().max(oriented.height());

    if need_thumb {
        let thumb = if long_edge > THUMB_LONG_EDGE {
            oriented.resize(THUMB_LONG_EDGE, THUMB_LONG_EDGE, FilterType::Triangle)
        } else {
            oriented.clone()
        };
        if let Some(bytes) = encode_jpeg(&thumb, 82) {
            let _ = write_atomic(&thumb_path, &bytes);
        }
    }

    if need_preview {
        if long_edge > PREVIEW_LONG_EDGE {
            let preview = oriented.resize(PREVIEW_LONG_EDGE, PREVIEW_LONG_EDGE, FilterType::Triangle);
            if let Some(bytes) = encode_jpeg(&preview, 88) {
                let _ = write_atomic(&preview_path, &bytes);
            }
        } else if orientation == Orientation::Normal {
            let _ = write_atomic(&preview_path, jpeg_bytes);
        } else if let Some(bytes) = encode_jpeg(&oriented, 88) {
            let _ = write_atomic(&preview_path, &bytes);
        }
    }
}

/// Đọc metadata + sinh cache cho một file ảnh; trả `None` nếu file hỏng không đọc được.
fn process_one_file(item: &DiscoveredFile, paths: &CatalogPaths) -> Option<NewPhoto> {
    let (file_hash, file_size) = compute_file_hash(&item.primary).ok()?;
    let source_path = item.primary.to_string_lossy().into_owned();
    let sidecar_jpeg_path = item.sidecar_jpeg.as_ref().map(|p| p.to_string_lossy().into_owned());

    if item.is_raw {
        match RawFile::open(&item.primary) {
            Ok(mut raw) => {
                let meta = raw.metadata();
                let preview_bytes = raw
                    .preview(PREVIEW_LONG_EDGE)
                    .ok()
                    .map(|p| p.jpeg)
                    .or_else(|| item.sidecar_jpeg.as_ref().and_then(|p| std::fs::read(p).ok()));
                if let Some(bytes) = preview_bytes {
                    ensure_cached_images(paths, &file_hash, &bytes, meta.orientation);
                }

                Some(NewPhoto {
                    source_path,
                    sidecar_jpeg_path,
                    file_hash,
                    file_size,
                    camera_make: meta.make,
                    camera_model: meta.model,
                    body_serial: Some(meta.body_serial),
                    lens: meta.lens,
                    capture_time: meta.captured_at,
                    iso: (meta.iso > 0.0).then_some(f64::from(meta.iso)),
                    shutter_s: (meta.shutter_s > 0.0).then_some(f64::from(meta.shutter_s)),
                    aperture: (meta.aperture > 0.0).then_some(f64::from(meta.aperture)),
                    focal_mm: (meta.focal_mm > 0.0).then_some(f64::from(meta.focal_mm)),
                    width: i64::from(meta.width),
                    height: i64::from(meta.height),
                    orientation: i64::from(meta.orientation.exif()),
                    decode_support: DecodeSupport::Full,
                })
            }
            Err(_) => {
                // RAW chưa được LibRaw hỗ trợ nhưng có JPEG đi kèm → nhập ở chế độ PreviewOnly.
                let jpeg_bytes = item.sidecar_jpeg.as_ref().and_then(|p| std::fs::read(p).ok())?;
                ensure_cached_images(paths, &file_hash, &jpeg_bytes, Orientation::Normal);
                let (w, h) = jpeg_dimensions(&jpeg_bytes).unwrap_or((0, 0));
                Some(NewPhoto {
                    source_path,
                    sidecar_jpeg_path,
                    file_hash,
                    file_size,
                    width: i64::from(w),
                    height: i64::from(h),
                    orientation: 1,
                    decode_support: DecodeSupport::PreviewOnly,
                    body_serial: Some(String::new()),
                    ..NewPhoto::default()
                })
            }
        }
    } else {
        let jpeg_bytes = std::fs::read(&item.primary).ok()?;
        ensure_cached_images(paths, &file_hash, &jpeg_bytes, Orientation::Normal);
        let (w, h) = jpeg_dimensions(&jpeg_bytes).unwrap_or((0, 0));
        Some(NewPhoto {
            source_path,
            sidecar_jpeg_path: None,
            file_hash,
            file_size,
            width: i64::from(w),
            height: i64::from(h),
            orientation: 1,
            decode_support: DecodeSupport::PreviewOnly,
            body_serial: Some(String::new()),
            ..NewPhoto::default()
        })
    }
}

/// Đọc kích thước (rộng, cao) từ header JPEG mà không giải mã toàn bộ pixel.
fn jpeg_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

/// Handler thực thi job [`JOB_IMPORT_SOURCE`].
fn run_import_source(catalog: &Catalog, ctx: &JobContext) -> Result<(), JobError> {
    let payload: ImportSourcePayload = ctx.payload()?;
    let root = PathBuf::from(&payload.root);
    if !root.exists() {
        return Err(JobError::fatal(format!(
            "Thư mục nguồn không tồn tại: {}",
            payload.root
        )));
    }

    ctx.progress(0.0);
    let files = discover_files(&root);
    let total = files.len();
    if total == 0 {
        ctx.progress(1.0);
        return Ok(());
    }

    let paths = catalog.paths().clone();
    let mut processed = 0usize;

    for chunk in files.chunks(IMPORT_BATCH_SIZE) {
        ctx.check_cancelled()?;
        let photos: Vec<NewPhoto> = chunk
            .par_iter()
            .filter_map(|item| process_one_file(item, &paths))
            .collect();

        if !photos.is_empty() {
            ctx.block_on(catalog.upsert_photos(payload.source_id, &photos))
                .map_err(|e| JobError::fatal(e.to_string()))?;
        }

        processed += chunk.len();
        ctx.progress(processed as f64 / total as f64);
    }

    Ok(())
}
