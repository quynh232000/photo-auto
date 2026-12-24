//! Nền phơi sáng của từng ảnh trong dự án (05-pipeline-spec §2, bước 3).
//!
//! Đo bằng [`pa_render::measure_baseline`] rồi lưu vào bảng `analysis`. Mọi con số phơi sáng trong recipe
//! engine 2 cộng thêm vào nền này, nên màn Chỉnh màu, bộ cân cảnh và bản xuất phải dùng **đúng một số**, và số
//! đó không được đổi khi người dùng đã chỉnh ảnh. Vì vậy:
//! - kết quả đầu tiên được giữ mãi ([`remember`] không ghi đè), kể cả khi không đo được và phải lấy mức
//!   mặc định [`NOMINAL_BASELINE_EV`];
//! - chỉ đo lại khi file gốc đổi nội dung (băm khác).
//!
//! Ảnh được đo ở nơi nào cần tới nó đầu tiên: mở trong màn Chỉnh màu, đo cho Cân theo cảnh, hoặc xuất. Dự án cũ
//! đã có ảnh đo và preview trong cache nên cả bộ ảnh cưới chỉ mất vài giây, không phải mở lại RAW ([`fill`]).
//!
//! Ảnh nguồn JPEG không cần đo: nền của chúng luôn là mức mặc định (xem `pa_render::WorkingImage::from_jpeg`).

use crate::develop::{self, WorkingFrame, load_working_image};
use crate::import::apply_orientation;
use crate::measure::MEASURE_CONCURRENCY;
use crate::proxy::{self, Proxy};
use image::{ImageReader, RgbImage};
use pa_catalog::{Catalog, CatalogPaths, DecodeSupport, NewAnalysis, Photo, PhotoId, StoredAnalysis};
use pa_color::{Engine, NOMINAL_BASELINE_EV};
use pa_normalize::MEASURE_EDGE;
use pa_raw::RawFile;
use pa_render::{LinearImage, measure_baseline};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Cursor;
use std::path::Path;
use tokio::sync::Mutex;

/// `kind` trong bảng `analysis`.
const KIND: &str = "baseline";
/// Phiên bản phép đo. Nó là một phần của engine màu 2: đổi cách đo thì phải tăng `engine_version`.
const MODEL_REF: &str = "base-look@1";
/// Cạnh dài tối thiểu của JPEG lấy thẳng từ RAW khi cache không còn preview (px).
const EMBEDDED_EDGE: u32 = 1024;

/// Ghi lần lượt, để hai nơi cùng đo một ảnh không thay nhau ghi hai số lệch nhau chút ít.
static LOCK: Mutex<()> = Mutex::const_new(());

/// Kết quả lưu trong `payload`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Baseline {
    /// Nền phơi sáng (EV).
    pub ev: f32,
    /// Độ chênh luma còn lại so với JPEG của máy (mức 0–255); `None` khi không đo được và `ev` là mức mặc
    /// định.
    pub error: Option<f32>,
}

impl Baseline {
    /// Dùng khi không đo được.
    const NOMINAL: Self = Self {
        ev: NOMINAL_BASELINE_EV,
        error: None,
    };
}

/// Nền phơi sáng đã biết của các ảnh trong dự án.
#[derive(Debug, Default)]
pub struct Baselines(HashMap<PhotoId, f32>);

impl Baselines {
    /// Đọc mọi nền còn hợp lệ của dự án.
    ///
    /// # Errors
    /// Lỗi catalog hoặc dữ liệu đã lưu hỏng, dạng chuỗi.
    pub async fn load(catalog: &Catalog) -> Result<Self, String> {
        let rows = catalog
            .analyses_of_kind(KIND, MODEL_REF)
            .await
            .map_err(|e| e.to_string())?;
        rows.into_iter()
            .map(|r| Ok((r.photo_id, parse(r)?)))
            .collect::<Result<_, _>>()
            .map(Self)
    }

    /// Nền của `photo`; `None` khi ảnh chưa được đo.
    pub fn get(&self, photo: &Photo) -> Option<f32> {
        match photo.decode_support {
            DecodeSupport::PreviewOnly => Some(NOMINAL_BASELINE_EV),
            DecodeSupport::Full => self.0.get(&photo.id).copied(),
        }
    }
}

/// Những ảnh chưa có nền thì được đo từ đâu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    /// Chỉ từ cache (~10 ms mỗi ảnh); ảnh chưa có trong cache thì để trống.
    Cache,
    /// Cache trước, còn thiếu thì giải mã RAW (~0,1–0,3 s mỗi ảnh). File không đọc được nhận mức mặc định,
    /// nên mọi ảnh đều có nền.
    Full,
}

/// Nền của mọi ảnh trong `photos`, đo và lưu những ảnh chưa có theo `depth`.
///
/// # Errors
/// Lỗi catalog hoặc dữ liệu đã lưu hỏng, dạng chuỗi.
pub async fn fill(catalog: &Catalog, photos: &[Photo], depth: Depth) -> Result<Baselines, String> {
    let known = Baselines::load(catalog).await?;
    let missing: Vec<Photo> = photos.iter().filter(|p| known.get(p).is_none()).cloned().collect();
    if missing.is_empty() {
        return Ok(known);
    }
    let paths = catalog.paths().clone();
    let measured = tokio::task::spawn_blocking(move || measure_all(missing, &paths, depth))
        .await
        .map_err(|e| e.to_string())?;
    remember(catalog, &measured).await
}

/// Nền đã lưu của một ảnh; `None` khi chưa được đo.
///
/// # Errors
/// Lỗi catalog hoặc dữ liệu đã lưu hỏng, dạng chuỗi.
pub async fn of_photo(catalog: &Catalog, photo: &Photo) -> Result<Option<f32>, String> {
    if photo.decode_support == DecodeSupport::PreviewOnly {
        return Ok(Some(NOMINAL_BASELINE_EV));
    }
    let rows = catalog.analyses(photo.id).await.map_err(|e| e.to_string())?;
    rows.into_iter()
        .find(|r| r.kind == KIND && r.model_ref == MODEL_REF && r.input_hash == photo.file_hash)
        .map(parse)
        .transpose()
}

/// Lưu các kết quả vừa đo rồi trả nền của mọi ảnh trong dự án. Ảnh đã có nền thì giữ số cũ.
///
/// # Errors
/// Lỗi catalog, dạng chuỗi.
pub async fn remember(catalog: &Catalog, measured: &[(Photo, Baseline)]) -> Result<Baselines, String> {
    let _guard = LOCK.lock().await;
    let mut known = Baselines::load(catalog).await?;
    let mut items = Vec::new();
    for (photo, baseline) in measured {
        if known.get(photo).is_none() {
            items.push(NewAnalysis {
                photo_id: photo.id,
                kind: KIND.to_string(),
                model_ref: MODEL_REF.to_string(),
                input_hash: photo.file_hash.clone(),
                payload: serde_json::to_value(baseline).map_err(|e| e.to_string())?,
                data: None,
            });
            known.0.insert(photo.id, baseline.ev);
        }
    }
    catalog.save_analyses(&items).await.map_err(|e| e.to_string())?;
    Ok(known)
}

/// Đo nhiều ảnh song song; bỏ qua ảnh không đo được theo `depth`.
fn measure_all(photos: Vec<Photo>, paths: &CatalogPaths, depth: Depth) -> Vec<(Photo, Baseline)> {
    let (mut done, rest): (Vec<_>, Vec<_>) =
        photos
            .into_par_iter()
            .partition_map(|photo| match from_cache(&photo, paths) {
                Some(working) => {
                    let baseline = measure(&photo, paths, &working);
                    rayon::iter::Either::Left((photo, baseline))
                }
                None => rayon::iter::Either::Right(photo),
            });
    if depth == Depth::Full && !rest.is_empty() {
        // LibRaw giải nén đơn luồng và mỗi ảnh chiếm ~200 MB: giới hạn như khi đo cho Cân theo cảnh.
        let decode = || {
            rest.into_par_iter().map(|p| {
                let baseline = decode_and_measure(&p, paths);
                (p, baseline)
            })
        };
        match rayon::ThreadPoolBuilder::new().num_threads(MEASURE_CONCURRENCY).build() {
            Ok(pool) => done.extend(pool.install(|| decode().collect::<Vec<_>>())),
            Err(e) => tracing::warn!("không tạo được nhóm luồng đo nền phơi sáng: {e}"),
        }
    }
    done
}

/// Bản thu nhỏ của ảnh làm việc đã có sẵn trong cache: ảnh đo, hoặc ảnh làm việc của màn Chỉnh màu.
fn from_cache(photo: &Photo, paths: &CatalogPaths) -> Option<LinearImage> {
    let name = develop::cache_name(photo, Engine::V2);
    if let Some(p) = Proxy::read(&proxy::path(&paths.normalize, &name)) {
        return Some(LinearImage {
            width: p.width as usize,
            height: p.height as usize,
            rgb: p.unpack(),
        });
    }
    develop::cached_frame(photo, paths, Engine::V2).map(|frame| shrink(&frame))
}

/// Bản thu nhỏ của ảnh làm việc đã đóng gói, cùng cỡ với ảnh đo.
pub fn shrink(frame: &WorkingFrame) -> LinearImage {
    LinearImage::shrink(frame.width as usize, frame.height as usize, MEASURE_EDGE, |x, y| {
        frame.pixel(x, y)
    })
}

/// Đo nền của một ảnh RAW từ bản thu nhỏ `working` của ảnh làm việc và JPEG của máy. Mức mặc định khi file
/// không có JPEG dùng được.
pub fn measure(photo: &Photo, paths: &CatalogPaths, working: &LinearImage) -> Baseline {
    camera_jpeg(photo, paths)
        .and_then(|jpeg| measure_baseline(working, &jpeg))
        .map_or(Baseline::NOMINAL, |fit| Baseline {
            ev: fit.ev,
            error: Some(fit.error),
        })
}

/// Đo nền của một ảnh, giải mã RAW nếu cache chưa có. Chạy trên luồng blocking.
pub fn decode_and_measure(photo: &Photo, paths: &CatalogPaths) -> Baseline {
    let working = from_cache(photo, paths).or_else(|| {
        let image = load_working_image(photo, Engine::V2);
        image.map(|image| image.downscale(MEASURE_EDGE)).ok()
    });
    working.map_or(Baseline::NOMINAL, |w| measure(photo, paths, &w))
}

/// JPEG máy dựng cho ảnh này, đúng chiều hiển thị: preview trong cache, hoặc lấy lại từ RAW.
fn camera_jpeg(photo: &Photo, paths: &CatalogPaths) -> Option<RgbImage> {
    let cached = paths.previews.join(format!("{}.jpg", photo.file_hash));
    let decode = |bytes: &[u8]| {
        let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
        reader.decode().ok()
    };
    if let Some(img) = std::fs::read(cached).ok().and_then(|b| decode(&b)) {
        return Some(img.to_rgb8());
    }
    let mut raw = RawFile::open(Path::new(&photo.source_path)).ok()?;
    let orientation = raw.metadata().orientation;
    let jpeg = raw.preview(EMBEDDED_EDGE).ok()?.jpeg;
    Some(apply_orientation(decode(&jpeg)?, orientation).to_rgb8())
}

/// EV trong một hàng đã lưu.
fn parse(row: StoredAnalysis) -> Result<f32, String> {
    serde_json::from_value::<Baseline>(row.payload)
        .map(|b| b.ev)
        .map_err(|e| format!("Ảnh #{}: nền phơi sáng đã lưu bị hỏng: {e}", row.photo_id.0))
}

#[cfg(test)]
pub(crate) mod testutil {
    use super::*;

    /// Đặt sẵn nền phơi sáng `ev` cho một ảnh, như thể đã đo.
    pub async fn seed(catalog: &Catalog, id: PhotoId, ev: f32) {
        let photo = catalog.photo(id).await.expect("ảnh");
        let measured = [(photo, Baseline { ev, error: Some(3.0) })];
        remember(catalog, &measured).await.expect("ghi nền");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pa_catalog::NewPhoto;
    use pa_color::{ColorPipeline, EditRecipe};

    /// Cảnh thử có đủ dải sáng tối.
    fn scene() -> LinearImage {
        let (width, height) = (96usize, 64usize);
        LinearImage {
            width,
            height,
            rgb: (0..width * height)
                .map(|i| [((i % width) as f32 / 14.0 - 6.5).exp2(); 3])
                .collect(),
        }
    }

    /// JPEG của một máy có nền `ev`.
    fn camera(img: &LinearImage, ev: f32) -> RgbImage {
        let pipeline = ColorPipeline::build(&EditRecipe::default(), ev, None);
        RgbImage::from_fn(img.width as u32, img.height as u32, |x, y| {
            let p = pipeline.process_pixel(img.rgb[y as usize * img.width + x as usize]);
            image::Rgb(p.map(|v| (v * 255.0).round() as u8))
        })
    }

    /// Dự án có 4 ảnh "RAW" mà file gốc không còn, và 1 ảnh JPEG.
    async fn project() -> (tempfile::TempDir, Catalog, Vec<Photo>) {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cat = Catalog::create(&tmp.path().join("Dự án"), "nền")
            .await
            .expect("catalog");
        let source = cat.add_source(Path::new("E:/Ảnh")).await.expect("nguồn");
        let new: Vec<NewPhoto> = (0..5)
            .map(|i| NewPhoto {
                source_path: format!("E:/Ảnh/{i}.ARW"),
                file_hash: format!("{i:016x}"),
                decode_support: if i == 4 {
                    DecodeSupport::PreviewOnly
                } else {
                    DecodeSupport::Full
                },
                ..NewPhoto::default()
            })
            .collect();
        let ids = cat.upsert_photos(source, &new).await.expect("ảnh");
        let mut photos = Vec::new();
        for id in ids {
            photos.push(cat.photo(id).await.expect("ảnh"));
        }
        (tmp, cat, photos)
    }

    /// Ghi ảnh đo và preview của ảnh vào cache như bước đo và bước nhập làm.
    fn seed_cache(cat: &Catalog, photo: &Photo, ev: f32) {
        let (img, paths) = (scene(), cat.paths());
        std::fs::create_dir_all(&paths.normalize).expect("thư mục");
        std::fs::create_dir_all(&paths.previews).expect("thư mục");
        Proxy::pack(&img)
            .write(&proxy::path(&paths.normalize, &photo.file_hash))
            .expect("ghi ảnh đo");
        let preview = paths.previews.join(format!("{}.jpg", photo.file_hash));
        camera(&img, ev).save(preview).expect("ghi preview");
    }

    /// Dự án cũ: nền được đo từ cache, ảnh chưa có trong cache thì để trống, và số đã lưu không đổi nữa.
    #[tokio::test]
    async fn fills_from_the_cache_and_keeps_the_first_value() {
        let (_tmp, cat, photos) = project().await;
        seed_cache(&cat, &photos[0], 1.1);
        seed_cache(&cat, &photos[1], 1.7);
        let known = fill(&cat, &photos, Depth::Cache).await.expect("đo");
        for (i, ev) in [(0, 1.1), (1, 1.7)] {
            let got = known.get(&photos[i]).expect("đo được");
            assert!((got - ev).abs() < 0.03, "ảnh {i}: {got}");
        }
        assert_eq!(known.get(&photos[2]), None, "chưa có trong cache");
        assert_eq!(known.get(&photos[4]), Some(NOMINAL_BASELINE_EV), "JPEG không cần đo");

        let first = of_photo(&cat, &photos[0]).await.expect("đọc");
        assert_eq!(first, known.get(&photos[0]));
        let again = [(photos[0].clone(), Baseline { ev: 3.0, error: None })];
        remember(&cat, &again).await.expect("ghi lại");
        assert_eq!(of_photo(&cat, &photos[0]).await.expect("đọc"), first);
    }

    /// Cần đủ mọi ảnh: file mất hoặc JPEG hỏng thì nhận mức mặc định và giữ luôn mức đó.
    #[tokio::test]
    async fn unreadable_photos_get_the_nominal_value() {
        let (_tmp, cat, photos) = project().await;
        seed_cache(&cat, &photos[3], 1.4);
        std::fs::write(cat.paths().previews.join(format!("{}.jpg", photos[3].file_hash)), b"x").expect("ghi");
        let known = fill(&cat, &photos, Depth::Full).await.expect("đo");
        assert!(photos.iter().all(|p| known.get(p) == Some(NOMINAL_BASELINE_EV)));

        seed_cache(&cat, &photos[3], 1.4);
        let known = fill(&cat, &photos, Depth::Full).await.expect("đọc lại");
        assert_eq!(known.get(&photos[3]), Some(NOMINAL_BASELINE_EV));
    }

    /// Ảnh làm việc trong cache của màn Chỉnh màu cũng dùng để đo được.
    #[test]
    fn a_develop_frame_measures_like_the_proxy() {
        let img = scene();
        let rgba_f16 = img
            .rgb
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 1.0])
            .flat_map(|v| develop::f32_to_f16(v).to_le_bytes())
            .collect();
        let frame = WorkingFrame {
            width: img.width as u32,
            height: img.height as u32,
            rgba_f16,
        };
        let fit = measure_baseline(&shrink(&frame), &camera(&img, 1.25)).expect("đo được");
        assert!((fit.ev - 1.25).abs() < 0.03, "{}", fit.ev);
    }
}
