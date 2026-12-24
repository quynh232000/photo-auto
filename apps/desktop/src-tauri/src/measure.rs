//! Đo ảnh cho Smart Normalize (05 §5): mở mỗi file gốc **một lần**, lưu số đo màu vào bảng `analysis`
//! và ảnh thu nhỏ 512 px vào `cache/normalize/` ([`crate::proxy`]). Cân lại sau đó chỉ tính trên số đã
//! lưu.
//!
//! - Job [`JOB_MEASURE_PHOTO`] không cần AI, nên chạy được cả trên máy chưa có model.
//! - Đo da thì cần khuôn mặt, mà kết quả nhận diện mặt có thể tới sau. Vì vậy phần này làm ngay trước
//!   khi cân ([`skin_samples`]), từ ảnh đo đã lưu, chứ không cần thêm một lượt job.
//! - Job cũng đo luôn nền phơi sáng của ảnh ([`crate::baseline`]), vì đã có sẵn điểm ảnh trong tay.
//! - Job không ghi ảnh làm việc đầy đủ của Develop (`cache/develop/`, 35–90 MB mỗi ảnh): đo cả đám cưới
//!   sẽ ghi hàng trăm GB.
//!
//! Bộ cân tính cho engine màu 2, nên ảnh nguồn JPEG được đo trên ảnh làm việc của engine đó
//! ([`crate::develop::cache_name`]).

use crate::ai::KIND_FACES;
use crate::baseline;
use crate::develop::{cache_name, load_working_image, source_error};
use crate::job_groups;
use crate::proxy::{self, Proxy};
use pa_ai::{Analyzer, Face};
use pa_catalog::{AnalysisKey, Catalog, Flag, NewAnalysis, NewJob, Photo, PhotoFilter, PhotoId, ResourceClass};
use pa_catalog::{DecodeSupport, StoredAnalysis};
use pa_color::Engine;
use pa_culling::subject_faces;
use pa_jobs::{JobContext, JobError, JobRunner};
use pa_normalize::{
    COLOR_STAT_REF, CameraWhite, ColorStats, ImageView, MEASURE_EDGE, SkinSample, measure_color, measure_skin,
};
use pa_raw::RawFile;
use pa_render::WorkingImage;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::path::Path;

/// Loại job đo một ảnh.
pub const JOB_MEASURE_PHOTO: &str = "measure_photo";
/// Loại nhóm job "đo cả dự án".
pub const GROUP_MEASURE: &str = "measure";
/// Số ảnh đo cùng lúc. Phần lớn thời gian là LibRaw giải nén đơn luồng; quá 3 ảnh thì trên máy 4 nhân
/// chỉ tốn thêm RAM (~200 MB mỗi ảnh 24 MP).
pub const MEASURE_CONCURRENCY: usize = 3;
/// Ưu tiên: sau nhập ảnh (10) và phân tích AI (7), trước xuất (5).
const MEASURE_PRIORITY: i64 = 6;

/// `kind` của số đo màu trong bảng `analysis`.
const KIND_COLOR: &str = "color";
/// `kind` của số đo da.
const KIND_SKIN: &str = "skin";
/// Điều kiện để một ảnh được coi là đã đo màu.
const COLOR_KEY: AnalysisKey<'static> = (KIND_COLOR, COLOR_STAT_REF);

/// Số đo da phụ thuộc cả cách đo lẫn model nhận diện mặt: đổi một trong hai thì đo lại.
fn skin_ref() -> String {
    format!("{COLOR_STAT_REF}+{}", Analyzer::faces_model_ref())
}

/// Bộ lọc các ảnh được cân: mọi ảnh trừ ảnh đã loại (02-domain, bất biến 9).
pub fn usable_photos() -> PhotoFilter {
    PhotoFilter {
        exclude_flag: Some(Flag::Reject),
        ..PhotoFilter::default()
    }
}

/// Số đo màu đã lưu của một ảnh.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorRecord {
    /// Số serial thân máy, để tách hai máy cùng dòng; rỗng nếu file không ghi.
    pub body_serial: String,
    /// Số đo.
    pub stats: ColorStats,
}

/// Payload job [`JOB_MEASURE_PHOTO`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeasurePhotoPayload {
    /// Ảnh cần đo.
    pub photo_id: PhotoId,
}

/// Kết quả lệnh "đo dự án".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeasureStarted {
    /// Số ảnh còn phải đo, kể cả ảnh đã chờ sẵn (0 = đã đo hết).
    pub queued: usize,
}

/// Tiến độ đo của dự án, chỉ tính ảnh không bị loại.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeasureProgress {
    /// Số ảnh đã đo màu.
    pub measured: i64,
    /// Số ảnh đã nhận diện mặt. Ít hơn `total` thì kết quả cân kém chắc hơn.
    pub faces: i64,
    /// Tổng số ảnh.
    pub total: i64,
    /// Số ảnh đang chờ hoặc đang đo.
    pub pending: i64,
    /// Số ảnh đo lỗi.
    pub failed: i64,
    /// Một lỗi gần nhất (khi `failed > 0`).
    pub error: Option<String>,
}

/// Xếp hàng đo mọi ảnh chưa có số đo hoặc đã mất ảnh đo trong cache. Gọi lại nhiều lần không thêm
/// job trùng.
///
/// # Errors
/// Lỗi catalog hoặc hàng đợi, dạng chuỗi cho UI.
pub async fn enqueue_missing(catalog: &Catalog, runner: &JobRunner) -> Result<MeasureStarted, String> {
    let dir = catalog.paths().normalize.clone();
    let have = tokio::task::spawn_blocking(move || proxy::existing(&dir))
        .await
        .map_err(|e| e.to_string())?;
    let unmeasured: HashMap<PhotoId, String> = catalog
        .photos_missing_analysis(&[COLOR_KEY], &usable_photos())
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .collect();
    let photos = catalog.photos(&usable_photos()).await.map_err(|e| e.to_string())?;
    let jobs: Vec<NewJob> = photos
        .iter()
        .filter(|p| unmeasured.contains_key(&p.id) || !have.contains(&cache_name(p, Engine::V2)))
        .map(|p| {
            NewJob::new(
                JOB_MEASURE_PHOTO,
                ResourceClass::Cpu,
                serde_json::to_value(MeasurePhotoPayload { photo_id: p.id }).unwrap_or_default(),
            )
            .with_priority(MEASURE_PRIORITY)
            // Giữ số lượt mặc định: lỗi file là `fatal` nên vốn không được thử lại, còn app bị giết giữa
            // chừng thì ảnh đang đo dở cần thêm lượt để đo tiếp ở lần mở sau.
            .with_idempotency_key(format!("measure:{}:{}:{COLOR_STAT_REF}", p.id.0, p.file_hash))
            .with_rerun_done()
        })
        .collect();
    if !jobs.is_empty() {
        runner
            .enqueue_group(GROUP_MEASURE, &json!({ "photos": jobs.len() }), &jobs)
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(MeasureStarted { queued: jobs.len() })
}

/// Đọc tiến độ đo.
///
/// # Errors
/// Lỗi catalog, dạng chuỗi.
pub async fn progress(catalog: &Catalog) -> Result<MeasureProgress, String> {
    let faces_ref = Analyzer::faces_model_ref();
    let count = |key| async move {
        catalog
            .analysis_progress(&[key], &usable_photos())
            .await
            .map_err(|e| e.to_string())
    };
    let (measured, total) = count(COLOR_KEY).await?;
    let (faces, _) = count((KIND_FACES, faces_ref.as_str())).await?;
    let jobs = job_groups::state(catalog, GROUP_MEASURE).await?;
    // Lỗi của ảnh đã đo lại được, hoặc đã bị loại, không còn đáng báo.
    let failed = jobs.failed.min(total - measured);
    Ok(MeasureProgress {
        measured,
        faces,
        total,
        pending: jobs.pending,
        failed,
        error: jobs.error.filter(|_| failed > 0),
    })
}

/// Handler job [`JOB_MEASURE_PHOTO`]: giải mã, thu nhỏ, đo, ghi ảnh đo rồi ghi số đo. Ảnh đã nhận diện mặt thì
/// đo luôn da, vì số đo da cũ lấy từ ảnh đo cũ.
///
/// Ghi ảnh đo trước: nếu app tắt giữa chừng thì số đo chưa có, và lượt sau làm lại từ đầu.
///
/// # Errors
/// [`JobError::fatal`] khi không đọc được file gốc hoặc không ghi được cache; [`JobError::Cancelled`]
/// khi bị huỷ.
pub fn run_measure_photo(catalog: &Catalog, ctx: &JobContext) -> Result<(), JobError> {
    let id = ctx.payload::<MeasurePhotoPayload>()?.photo_id;
    let photo = ctx
        .block_on(catalog.photo(id))
        .map_err(|e| JobError::fatal(format!("Ảnh #{}: {e}", id.0)))?;
    let fail = |e: String| JobError::fatal(format!("{}: {e}", photo.source_path));

    let (image, white, body_serial) = open(&photo).map_err(fail)?;
    ctx.check_cancelled()?;
    let small = image.downscale(MEASURE_EDGE);
    // Trả ngay ảnh làm việc (~70 MB với RAW 24 MP) cho ảnh kế tiếp.
    drop(image);
    ctx.progress(0.7);

    let view = ImageView {
        width: small.width,
        height: small.height,
        rgb: &small.rgb,
    };
    let record = ColorRecord {
        body_serial,
        stats: measure_color(view, white),
    };
    Proxy::pack(&small)
        .write(&proxy::path(
            &catalog.paths().normalize,
            &cache_name(&photo, Engine::V2),
        ))
        .map_err(|e| fail(format!("không ghi được ảnh đo: {e}")))?;
    if ctx
        .block_on(baseline::of_photo(catalog, &photo))
        .map_err(fail)?
        .is_none()
    {
        let measured = [(photo.clone(), baseline::measure(&photo, catalog.paths(), &small))];
        ctx.block_on(baseline::remember(catalog, &measured)).map_err(fail)?;
    }

    let item = |kind: &str, model_ref: String, payload| NewAnalysis {
        photo_id: id,
        kind: kind.to_string(),
        model_ref,
        input_hash: photo.file_hash.clone(),
        payload,
        data: None,
    };
    let stats = serde_json::to_value(&record).map_err(|e| fail(e.to_string()))?;
    let mut items = vec![item(KIND_COLOR, COLOR_STAT_REF.to_string(), stats)];
    if let Some(faces) = ctx.block_on(faces_of(catalog, &photo)).map_err(fail)? {
        items.push(item(
            KIND_SKIN,
            skin_ref(),
            json!({ "samples": measure_skin(view, &faces) }),
        ));
    }
    ctx.block_on(catalog.save_analyses(&items))
        .map_err(|e| fail(format!("không ghi được số đo: {e}")))
}

/// Các khuôn mặt đã nhận diện được trên ảnh; `None` khi chưa phân tích AI.
async fn faces_of(catalog: &Catalog, photo: &Photo) -> Result<Option<Vec<Face>>, String> {
    let rows = catalog.analyses(photo.id).await.map_err(|e| e.to_string())?;
    let model = Analyzer::faces_model_ref();
    rows.into_iter()
        .find(|r| r.kind == KIND_FACES && r.model_ref == model && r.input_hash == photo.file_hash)
        .map(|mut r| parse(r.photo_id, r.payload["faces"].take()))
        .transpose()
}

/// Giải mã file gốc kèm thông tin WB và số serial của máy. File chỉ có JPEG thì không biết WB lúc chụp.
fn open(photo: &Photo) -> Result<(WorkingImage, CameraWhite, String), String> {
    if photo.decode_support == DecodeSupport::PreviewOnly {
        let image = load_working_image(photo, Engine::V2)?;
        return Ok((image, CameraWhite::SRGB, String::new()));
    }
    let mut raw = RawFile::open(Path::new(&photo.source_path)).map_err(|e| source_error(&e.into()))?;
    let color = raw.camera_color();
    let white = CameraWhite {
        as_shot: color.as_shot_wb,
        daylight: color.daylight_wb,
        cam_to_srgb: color.cam_to_srgb,
    };
    let body_serial = raw.metadata().body_serial;
    let image = WorkingImage::from_raw(&mut raw).map_err(|e| source_error(&e))?;
    Ok((image, white, body_serial))
}

/// Số đo màu còn hợp lệ của mọi ảnh.
///
/// # Errors
/// Lỗi catalog, hoặc số đo đã lưu không đọc được, dạng chuỗi.
pub async fn color_records(catalog: &Catalog) -> Result<HashMap<PhotoId, ColorRecord>, String> {
    let rows = rows(catalog, KIND_COLOR, COLOR_STAT_REF).await?;
    rows.into_iter()
        .map(|r| Ok((r.photo_id, parse(r.photo_id, r.payload)?)))
        .collect()
}

/// Số đo da của các ảnh đã nhận diện mặt trong `photos`. Ảnh chưa đo da thì đo ngay từ ảnh đo rồi lưu lại, nên
/// lần gọi đầu sau khi phân tích AI mất vài ms mỗi ảnh, các lần sau chỉ đọc catalog. Ảnh chưa có ảnh đo
/// thì không có trong kết quả.
///
/// # Errors
/// Lỗi catalog, hoặc kết quả đã lưu không đọc được, dạng chuỗi.
pub async fn skin_samples(catalog: &Catalog, photos: &[Photo]) -> Result<HashMap<PhotoId, Vec<SkinSample>>, String> {
    let model_ref = skin_ref();
    let mut samples = HashMap::new();
    for row in rows(catalog, KIND_SKIN, &model_ref).await? {
        let mut payload = row.payload;
        samples.insert(row.photo_id, parse(row.photo_id, payload["samples"].take())?);
    }
    let by_id: HashMap<PhotoId, &Photo> = photos.iter().map(|p| (p.id, p)).collect();
    let mut pending = Vec::new();
    for row in rows(catalog, KIND_FACES, &Analyzer::faces_model_ref()).await? {
        if let Some(photo) = by_id.get(&row.photo_id).filter(|p| !samples.contains_key(&p.id)) {
            let mut payload = row.payload;
            let faces: Vec<Face> = parse(row.photo_id, payload["faces"].take())?;
            pending.push(((*photo).clone(), faces));
        }
    }
    if pending.is_empty() {
        return Ok(samples);
    }

    let dir = catalog.paths().normalize.clone();
    let measured = tokio::task::spawn_blocking(move || measure_faces(&dir, pending))
        .await
        .map_err(|e| e.to_string())?;
    let items: Vec<NewAnalysis> = measured
        .iter()
        .map(|(photo, skin)| NewAnalysis {
            photo_id: photo.id,
            kind: KIND_SKIN.to_string(),
            model_ref: model_ref.clone(),
            input_hash: photo.file_hash.clone(),
            payload: json!({ "samples": skin }),
            data: None,
        })
        .collect();
    catalog.save_analyses(&items).await.map_err(|e| e.to_string())?;
    samples.extend(measured.into_iter().map(|(photo, skin)| (photo.id, skin)));
    Ok(samples)
}

/// Bỏ khỏi `samples` (số đo da của ảnh `id`) những mặt không phải chủ thể, như đầu khách mờ ở tiền cảnh, để
/// màu da chuẩn lấy đúng người mà ảnh đang nói tới. Không xác định được chủ thể thì giữ nguyên.
///
/// # Errors
/// Lỗi catalog, hoặc kết quả đã lưu không đọc được, dạng chuỗi.
pub async fn keep_subjects(catalog: &Catalog, id: PhotoId, samples: &mut Vec<SkinSample>) -> Result<(), String> {
    let stored = catalog.analyses(id).await.map_err(|e| e.to_string())?;
    let faces_ref = Analyzer::faces_model_ref();
    let row = stored
        .into_iter()
        .find(|a| a.kind == KIND_FACES && a.model_ref == faces_ref);
    let Some(mut row) = row else {
        return Ok(());
    };
    let faces: Vec<Face> = parse(id, row.payload["faces"].take())?;
    // Số đo da không lưu chỉ số của mặt, nhưng chép nguyên độ tin của nó nên dùng làm khoá được.
    let scores: Vec<f32> = subject_faces(&faces).iter().map(|f| f.score).collect();
    if samples.iter().any(|s| scores.contains(&s.score)) {
        samples.retain(|s| scores.contains(&s.score));
    }
    Ok(())
}

/// Đo da trên các ảnh đo trong `dir`, song song. Bỏ qua ảnh chưa có ảnh đo.
fn measure_faces(dir: &Path, photos: Vec<(Photo, Vec<Face>)>) -> Vec<(Photo, Vec<SkinSample>)> {
    photos
        .into_par_iter()
        .filter_map(|(photo, faces)| {
            if faces.is_empty() {
                return Some((photo, Vec::new()));
            }
            let proxy = Proxy::read(&proxy::path(dir, &cache_name(&photo, Engine::V2)))?;
            let rgb = proxy.unpack();
            let view = ImageView {
                width: proxy.width as usize,
                height: proxy.height as usize,
                rgb: &rgb,
            };
            Some((photo, measure_skin(view, &faces)))
        })
        .collect()
}

/// Các kết quả còn hợp lệ của một loại và phiên bản.
async fn rows(catalog: &Catalog, kind: &str, model_ref: &str) -> Result<Vec<StoredAnalysis>, String> {
    catalog
        .analyses_of_kind(kind, model_ref)
        .await
        .map_err(|e| e.to_string())
}

/// Đọc JSON đã lưu, báo lỗi kèm ảnh.
fn parse<T: serde::de::DeserializeOwned>(id: PhotoId, value: serde_json::Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|e| format!("Ảnh #{}: số đo đã lưu bị hỏng: {e}", id.0))
}

#[cfg(test)]
pub(crate) mod testutil {
    use super::*;

    /// Ghi số đo màu và da giả cho một ảnh, như thể nó đã được đo và đã nhận diện mặt.
    ///
    /// - `gray`: sắc độ `[ln(R/G), ln(B/G)]` của vật xám (cho biết màu ánh sáng);
    /// - `center`: luminance giữa khung;
    /// - `skin`: luminance da nếu có một khuôn mặt.
    pub async fn seed(cat: &Catalog, id: PhotoId, hash: &str, gray: [f32; 2], center: f32, skin: Option<f32>) {
        let record = ColorRecord {
            body_serial: "123".into(),
            stats: ColorStats {
                white: CameraWhite::SRGB,
                center,
                percentiles: [0.01, 0.05, 0.3, 1.0, 1.5, 2.0, 2.5].map(|k| k * center),
                clipped: 0.0,
                gray,
                gray_share: 0.6,
            },
        };
        let samples: Vec<SkinSample> = skin
            .map(|luminance| SkinSample {
                // Da chuẩn (Lab 62, 12, 17) dưới ánh sáng này.
                chroma: [0.32 + gray[0], -0.337 + gray[1]],
                luminance,
                size: 0.15,
                score: 0.9,
            })
            .into_iter()
            .collect();
        let item = |kind: &str, model_ref: String, payload| NewAnalysis {
            photo_id: id,
            kind: kind.into(),
            model_ref,
            input_hash: hash.into(),
            payload,
            data: None,
        };
        cat.save_analyses(&[
            item(
                KIND_COLOR,
                COLOR_STAT_REF.into(),
                serde_json::to_value(&record).expect("JSON"),
            ),
            item(KIND_SKIN, skin_ref(), json!({ "samples": samples })),
        ])
        .await
        .expect("ghi số đo");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::{AiConfig, AiService};
    use pa_catalog::{FlagSource, NewPhoto};
    use std::sync::Arc;

    /// Dự án có 3 ảnh JPEG thật trên đĩa (xám, 60×40) và 1 ảnh mà file đã mất.
    async fn project() -> (tempfile::TempDir, Catalog, JobRunner, Vec<PhotoId>) {
        let tmp = tempfile::tempdir().expect("tempdir");
        let folder = tmp.path().join("Ảnh cưới");
        std::fs::create_dir_all(&folder).expect("tạo thư mục");
        for i in 0..3u8 {
            image::RgbImage::from_pixel(60, 40, image::Rgb([100 + i * 20; 3]))
                .save(folder.join(format!("{i}.jpg")))
                .expect("ghi JPEG");
        }
        let cat = Catalog::create(&tmp.path().join("Dự án"), "đo").await.expect("catalog");
        let source = cat.add_source(&folder).await.expect("nguồn");
        let photos: Vec<NewPhoto> = (0..4)
            .map(|i| NewPhoto {
                source_path: folder.join(format!("{i}.jpg")).to_string_lossy().into_owned(),
                file_hash: format!("{i:016x}"),
                width: 60,
                height: 40,
                orientation: 1,
                decode_support: DecodeSupport::PreviewOnly,
                ..Default::default()
            })
            .collect();
        let ids = cat.upsert_photos(source, &photos).await.expect("ảnh");
        let ai = Arc::new(AiService::new(AiConfig::default()));
        let runner = crate::import::start_runner(cat.clone(), ai).await.expect("hàng đợi");
        (tmp, cat, runner, ids)
    }

    /// Đo xong thì có số đo và ảnh đo; file mất được báo lỗi; ảnh đo bị xoá thì đo lại đúng ảnh đó.
    #[tokio::test]
    async fn measures_what_is_missing_and_reports_failures() {
        let (_tmp, cat, runner, ids) = project().await;
        assert_eq!(enqueue_missing(&cat, &runner).await, Ok(MeasureStarted { queued: 4 }));
        runner.wait_idle().await.expect("chờ xong");

        let p = progress(&cat).await.expect("tiến độ");
        assert_eq!((p.measured, p.total, p.pending, p.failed, p.faces), (3, 4, 0, 1, 0));
        assert!(p.error.is_some_and(|e| e.contains("3.jpg")), "lỗi nêu tên file");
        let colors = color_records(&cat).await.expect("số đo");
        assert!((colors[&ids[0]].stats.gray[0]).abs() < 0.01, "ảnh xám ra trung tính");
        // Ảnh nguồn JPEG được đo trên ảnh làm việc của engine 2.
        let file = proxy::path(&cat.paths().normalize, "0000000000000001-film");
        assert_eq!(Proxy::read(&file).map(|p| (p.width, p.height)), Some((60, 40)));

        // Người dùng dọn cache: số đo còn nhưng ảnh đo mất, chỉ ảnh đó (và ảnh lỗi) được xếp lại.
        std::fs::remove_file(&file).expect("xoá");
        assert_eq!(enqueue_missing(&cat, &runner).await, Ok(MeasureStarted { queued: 2 }));
        runner.wait_idle().await.expect("chờ xong");
        assert!(file.exists());

        // Loại ảnh lỗi thì không còn gì phải đo, và lỗi cũ không còn hiện.
        cat.set_flag(&ids[3..], Flag::Reject, FlagSource::User)
            .await
            .expect("loại");
        let p = progress(&cat).await.expect("tiến độ");
        assert_eq!((p.measured, p.total, p.failed, p.error), (3, 3, 0, None));
        assert_eq!(enqueue_missing(&cat, &runner).await, Ok(MeasureStarted { queued: 0 }));
    }

    /// App bị giết giữa chừng: ảnh đang đo dở được đo tiếp ở lần mở sau, không bị ghi là lỗi.
    #[tokio::test]
    async fn measuring_resumes_after_the_app_was_killed() {
        let (_tmp, cat, killed, _ids) = project().await;
        killed.pause();
        enqueue_missing(&cat, &killed).await.expect("xếp hàng");
        // Nhận job rồi không bao giờ báo kết quả, như một tiến trình đã chết.
        let job = cat.claim_job(ResourceClass::Cpu, &[JOB_MEASURE_PHOTO]).await;
        assert!(job.expect("nhận job").is_some());

        let ai = Arc::new(AiService::new(AiConfig::default()));
        let reopened = crate::import::start_runner(cat.clone(), ai).await.expect("mở lại");
        reopened.wait_idle().await.expect("chờ xong");
        let p = progress(&cat).await.expect("tiến độ");
        assert_eq!((p.measured, p.pending, p.failed), (3, 0, 1), "{:?}", p.error);
    }

    /// Khuôn mặt tới sau khi đo màu: da được đo từ ảnh đo ở lần đọc đầu, rồi lưu lại.
    #[tokio::test]
    async fn skin_is_measured_once_faces_arrive() {
        let (_tmp, cat, runner, ids) = project().await;
        enqueue_missing(&cat, &runner).await.expect("xếp hàng");
        runner.wait_idle().await.expect("chờ xong");
        let photos = cat.photos(&PhotoFilter::default()).await.expect("ảnh");
        assert!(
            skin_samples(&cat, &photos).await.expect("da").is_empty(),
            "chưa có khuôn mặt"
        );

        let face = json!({ "score": 0.9, "bbox": [0.3, 0.2, 0.4, 0.6],
            "landmarks": [0.42, 0.42, 0.58, 0.42, 0.5, 0.52, 0.44, 0.65, 0.56, 0.65] });
        let faces = |i: usize, list: Vec<serde_json::Value>| NewAnalysis {
            photo_id: ids[i],
            kind: KIND_FACES.into(),
            model_ref: Analyzer::faces_model_ref(),
            input_hash: format!("{i:016x}"),
            payload: json!({ "count": list.len(), "faces": list }),
            data: None,
        };
        // Ảnh 3 không đo được nên không có ảnh đo: bị bỏ qua, không làm hỏng các ảnh khác.
        cat.save_analyses(&[faces(0, vec![face.clone()]), faces(1, vec![]), faces(3, vec![face])])
            .await
            .expect("ghi mặt");
        let first = skin_samples(&cat, &photos).await.expect("da");
        assert_eq!((first.len(), first[&ids[0]].len(), first[&ids[1]].len()), (2, 1, 0));
        // Vẽ lại vùng da này bằng nền mặc định của ảnh JPEG thì ra đúng mức 100 trong file.
        let film = pa_color::ToneMap::film(pa_color::NOMINAL_BASELINE_EV, 0.0);
        let lit = first[&ids[0]][0].luminance * pa_color::NOMINAL_BASELINE_EV.exp2();
        let expected = pa_color::srgb_to_linear(100.0 / 255.0);
        assert!(
            (film.eval(lit) - expected).abs() < 0.01,
            "{} so với {expected}",
            film.eval(lit)
        );

        // Lần sau đọc thẳng từ catalog, không cần ảnh đo nữa.
        std::fs::remove_dir_all(&cat.paths().normalize).expect("xoá cache");
        assert_eq!(skin_samples(&cat, &photos).await.expect("da"), first);
    }

    /// Khách mờ ở tiền cảnh to hơn cô dâu đứng nét phía sau: chỉ giữ da của cô dâu. Ảnh không rõ chủ thể
    /// thì giữ nguyên số đo.
    #[tokio::test]
    async fn a_blurry_foreground_face_is_not_the_subject() {
        let (_tmp, cat, _runner, ids) = project().await;
        let id = ids[0];
        let face = |width: f32, score: f32, sharpness: f32| {
            json!({
                "bbox": [0.1, 0.1, width, width], "landmarks": vec![0.2; 10], "score": score, "sharpness": sharpness
            })
        };
        let sample = |size: f32, score: f32| SkinSample {
            chroma: [0.3, -0.4],
            luminance: 0.1,
            size,
            score,
        };
        let all = vec![sample(0.14, 0.89), sample(0.066, 0.92)];

        let mut samples = all.clone();
        keep_subjects(&cat, id, &mut samples).await.expect("chưa nhận diện mặt");
        assert_eq!(samples, all);

        cat.save_analyses(&[NewAnalysis {
            photo_id: id,
            kind: KIND_FACES.into(),
            model_ref: Analyzer::faces_model_ref(),
            input_hash: "h".into(),
            payload: json!({ "faces": [face(0.14, 0.89, 21.0), face(0.066, 0.92, 135.0)] }),
            data: None,
        }])
        .await
        .expect("ghi khuôn mặt");
        keep_subjects(&cat, id, &mut samples).await.expect("chọn chủ thể");
        assert_eq!(samples, all[1..]);
    }
}
