//! Tìm mọi ảnh có một người trong dự án, để áp mức da của người đó một lần (05-pipeline-spec §6.1).
//!
//! 1. **Nhận diện** ([`identify`]): mỗi ảnh một job [`JOB_IDENTIFY`] tính vector cho từng khuôn mặt. Chỉ chạy khi người
//!    dùng yêu cầu tìm người, không chạy cùng phân tích AI.
//! 2. **Tìm** ([`find`]): `pa_ai::find_person` gom các mặt; UI hiện ra để người dùng thêm hoặc bỏ.
//! 3. **Áp** ([`apply`]): nhớ các mặt người dùng đã xác nhận, rồi đặt mức riêng cho chúng qua [`crate::skin_batch`].
//!
//! **Dữ liệu khuôn mặt** (vector ở bảng `analysis`, ảnh nhỏ ở `cache/faces/`, các mặt đã xác nhận ở thiết lập dự án) chỉ
//! nằm trong thư mục dự án trên máy; [`forget`] xoá hết. Mức da đã áp thì nằm trong recipe nên vẫn còn.

use crate::ai::{self, AiService, KIND_FACES};
use crate::job_groups;
use crate::measure::usable_photos;
use crate::skin_batch::{self, PersonFace, SkinBatchReport};
use image::RgbImage;
use pa_ai::{
    AiError, AnalyzeError, Analyzer, FACE_IDENTITY, Face, FaceVector, KnownPerson, clearly_seen, find_person,
    from_f16_bytes, identifiable, to_f16_bytes,
};
use pa_catalog::{Catalog, Flag, JobGroupId, JobStatus, NewAnalysis, NewJob, Photo, PhotoId, ResourceClass};
use pa_color::{SkinFace, SkinLevel};
use pa_jobs::{JobContext, JobError, JobRunner};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

/// Loại job nhận diện các khuôn mặt của một ảnh.
pub const JOB_IDENTIFY: &str = "identify_faces";
/// Hai ảnh cùng lúc: ảnh sau giải mã trong khi ảnh trước đang suy luận, như job phân tích.
pub const IDENTIFY_CONCURRENCY: usize = 2;
/// Loại nhóm job của một lượt nhận diện.
const GROUP_PEOPLE: &str = "people";
/// Người dùng đang chờ, nên đứng trước phân tích.
const IDENTIFY_PRIORITY: i64 = 9;
/// `kind` của kết quả trong bảng `analysis`.
const KIND_IDENTITY: &str = "identity";
/// Khoá thiết lập dự án: những người đã xác nhận.
const KEY_KNOWN: &str = "people.known";
/// Cài đặt dự án: lượt nhận diện mới nhất lúc xoá dữ liệu khuôn mặt. Lỗi của lượt đó và các lượt trước không báo nữa.
const KEY_FORGOTTEN: &str = "people.forgotten";
/// JPEG xem trước lệch tỉ lệ khung quá mức này so với ảnh thì vị trí mặt trên nó không dùng được.
const MAX_ASPECT_DIFF: f32 = 0.02;
/// Số mặt tối đa mỗi ảnh: số thứ tự nằm trong hai ký tự hex của tên file ảnh nhỏ.
const MAX_FACES: usize = 256;
/// Ảnh nhỏ rộng chừng này lần cỡ mặt: thấy cả tóc và cằm.
const PORTRAIT: f32 = 1.7;
/// Cạnh ảnh nhỏ (px): nét trên màn hình 150% ở ô 76 px.
const PORTRAIT_EDGE: u32 = 116;
/// Chờ job đang chạy dừng hẳn trước khi xoá dữ liệu.
const STOP_TIMEOUT: Duration = Duration::from_secs(10);

/// `model_ref` của vector: đổi model tìm mặt thì thứ tự và vị trí mặt đổi, nên cũng phải tính lại.
fn identity_ref() -> String {
    format!("{}+{}", FACE_IDENTITY.model_ref(), Analyzer::faces_model_ref())
}

/// Một khuôn mặt, chỉ bằng ảnh và tâm `[x, y]` (0..1 theo ảnh đã xoay đúng chiều).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceAt {
    /// Ảnh.
    pub photo_id: PhotoId,
    /// Tâm khuôn mặt.
    pub at: [f32; 2],
}

/// Tiến độ nhận diện; khớp kiểu `PeopleStatus` ở `modules/skin-batch/types`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeopleStatus {
    /// Số ảnh cần nhận diện: mọi ảnh trừ ảnh đã loại, cộng ảnh đang mở.
    pub total: i64,
    /// Số ảnh đã nhận diện.
    pub ready: i64,
    /// Số ảnh đang chờ hoặc đang nhận diện.
    pub pending: i64,
    /// Số ảnh lỗi ở lượt gần nhất.
    pub failed: i64,
    /// Một lỗi của lượt gần nhất.
    pub error: Option<String>,
}

/// Một khuôn mặt trong kết quả tìm.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundFace {
    /// Ảnh.
    pub photo_id: PhotoId,
    /// Tâm khuôn mặt, để gửi lại khi áp.
    pub at: [f32; 2],
    /// Tên ảnh nhỏ cho `pa://localhost/faces/`.
    pub chip: String,
    /// Tên file ảnh.
    pub file_name: String,
    /// Độ giống người cần tìm (cosine).
    pub score: f32,
}

/// Kết quả [`find`]; khớp kiểu `PersonFound` ở `modules/skin-batch/types`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonFound {
    /// Khuôn mặt đem hỏi.
    pub face: FoundFace,
    /// Các mặt khác được coi là cùng người, **kém chắc nhất trước** để người dùng soát phần đáng soát; mặt đã xác nhận ở
    /// lần trước đứng sau cùng.
    pub sure: Vec<FoundFace>,
    /// Các mặt hơi giống, giống nhất trước.
    pub maybe: Vec<FoundFace>,
}

/// Một người đã xác nhận, lưu trong thiết lập dự án.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct SavedPerson {
    faces: Vec<FaceAt>,
    not: Vec<FaceAt>,
}

/// `payload` của kết quả nhận diện một ảnh; vector nằm ở `data`, nối liền theo thứ tự `faces`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct StoredFaces {
    faces: Vec<StoredFace>,
}

/// Một mặt đã nhận diện.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredFace {
    /// Số thứ tự trong tên ảnh nhỏ.
    index: u8,
    at: [f32; 2],
    /// Như [`SkinFace::size`].
    size: f32,
    clear: bool,
}

/// Payload của job [`JOB_IDENTIFY`]; cùng dạng với job phân tích, vì ảnh chưa phân tích thì phân tích luôn.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IdentifyPayload {
    photo_id: PhotoId,
}

/// Đọc tiến độ nhận diện.
///
/// - `photo_id`: ảnh đang mở, được tính cả khi đã loại.
///
/// # Errors
/// Lỗi catalog, dạng chuỗi.
pub async fn status(catalog: &Catalog, photo_id: PhotoId) -> Result<PeopleStatus, String> {
    let model = identity_ref();
    let (mut ready, mut total) = catalog
        .analysis_progress(&[(KIND_IDENTITY, &model)], &usable_photos())
        .await
        .map_err(|e| e.to_string())?;
    let open = catalog.photo(photo_id).await.map_err(|e| e.to_string())?;
    if open.flag == Flag::Reject {
        total += 1;
        ready += i64::from(is_ready(catalog, photo_id).await?);
    }
    let pending = job_groups::state(catalog, GROUP_PEOPLE).await?.pending;
    let forgotten: Option<i64> = catalog.setting(KEY_FORGOTTEN).await.map_err(|e| e.to_string())?;
    let latest = latest_group(catalog).await?.filter(|g| Some(g.0) > forgotten);
    let (mut failed, mut error) = (0, None);
    if let Some(group) = latest {
        let counts = catalog.job_group_counts(group).await.map_err(|e| e.to_string())?;
        failed = counts.counts.failed;
        if failed > 0 {
            let jobs = catalog.list_group_jobs(group, &[JobStatus::Failed], 1).await;
            error = jobs.map_err(|e| e.to_string())?.pop().and_then(|j| j.error);
        }
    }
    Ok(PeopleStatus {
        total,
        ready,
        pending,
        failed,
        error,
    })
}

/// Lượt nhận diện mới nhất của dự án.
async fn latest_group(catalog: &Catalog) -> Result<Option<JobGroupId>, String> {
    let mut groups = catalog
        .list_job_groups(GROUP_PEOPLE, 1)
        .await
        .map_err(|e| e.to_string())?;
    Ok(groups.pop().map(|g| g.id))
}

/// Xếp hàng nhận diện các ảnh chưa có kết quả: mọi ảnh trừ ảnh đã loại, cộng `photo_id`. Đang có lượt chạy dở thì không
/// thêm gì. Trả số ảnh đã xếp hàng.
///
/// # Errors
/// Lỗi catalog hoặc hàng đợi, dạng chuỗi.
pub async fn identify(catalog: &Catalog, runner: &JobRunner, photo_id: PhotoId) -> Result<usize, String> {
    if job_groups::state(catalog, GROUP_PEOPLE).await?.pending > 0 {
        return Ok(0);
    }
    let model = identity_ref();
    let mut missing: Vec<PhotoId> = catalog
        .photos_missing_analysis(&[(KIND_IDENTITY, &model)], &usable_photos())
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|p| p.0)
        .collect();
    if !missing.contains(&photo_id) && !is_ready(catalog, photo_id).await? {
        missing.push(photo_id);
    }
    if missing.is_empty() {
        return Ok(0);
    }
    let jobs: Vec<NewJob> = missing
        .iter()
        .map(|&photo_id| {
            let payload = serde_json::to_value(IdentifyPayload { photo_id }).unwrap_or_default();
            NewJob::new(JOB_IDENTIFY, ResourceClass::Cpu, payload).with_priority(IDENTIFY_PRIORITY)
        })
        .collect();
    let meta = json!({ "photos": jobs.len() });
    let queued = runner.enqueue_group(GROUP_PEOPLE, &meta, &jobs).await;
    queued.map_err(|e| e.to_string())?;
    Ok(jobs.len())
}

/// Ảnh đã nhận diện và kết quả còn hợp lệ.
async fn is_ready(catalog: &Catalog, id: PhotoId) -> Result<bool, String> {
    let photo = catalog.photo(id).await.map_err(|e| e.to_string())?;
    let rows = catalog.analyses(id).await.map_err(|e| e.to_string())?;
    let model = identity_ref();
    let done = |r: &pa_catalog::StoredAnalysis| {
        r.kind == KIND_IDENTITY && r.model_ref == model && r.input_hash == photo.file_hash
    };
    Ok(rows.iter().any(done))
}

/// Dừng nhận diện; ảnh đã xong giữ kết quả, lần sau làm tiếp phần còn lại.
///
/// # Errors
/// Lỗi catalog hoặc hàng đợi, dạng chuỗi.
pub async fn stop(catalog: &Catalog, runner: &JobRunner) -> Result<(), String> {
    job_groups::cancel(catalog, runner, GROUP_PEOPLE).await
}

/// Handler job [`JOB_IDENTIFY`]: ảnh xem trước → vector từng mặt → ghi vào bảng `analysis`, kèm ảnh nhỏ từng mặt. Ảnh chưa
/// phân tích thì phân tích trước.
///
/// Ảnh mà JPEG xem trước khác khung với file gốc (máy tự cắt 16:9) được ghi là không có mặt, vì không biết mặt nằm đâu
/// trên ảnh gốc.
///
/// # Errors
/// - [`JobError::fatal`]: thiếu ảnh xem trước, thiếu model, đầu ra model sai.
/// - [`JobError::retryable`]: worker AI sập.
pub fn run_identify(catalog: &Catalog, ai: &AiService, ctx: &JobContext) -> Result<(), JobError> {
    let id = ctx.payload::<IdentifyPayload>()?.photo_id;
    let photo = ctx
        .block_on(catalog.photo(id))
        .map_err(|e| JobError::fatal(format!("Ảnh #{}: {e}", id.0)))?;
    let fail = |e: String| JobError::fatal(format!("{}: {e}", photo.source_path));
    let analyzed = || ctx.block_on(ai::photo_analysis(catalog, id)).map(|a| a.faces);
    let faces = match analyzed().map_err(fail)? {
        Some(faces) => faces,
        None => {
            ai::run_analyze_photo(catalog, ai, ctx)?;
            let faces = analyzed().map_err(fail)?;
            faces.ok_or_else(|| fail(format!("không đọc được kết quả {KIND_FACES}")))?
        }
    };
    ctx.check_cancelled()?;
    let preview = catalog.paths().previews.join(format!("{}.jpg", photo.file_hash));
    let img = image::open(&preview).map_err(|e| fail(format!("không đọc được ảnh xem trước: {e}")))?;
    let img = img.into_rgb8();
    let dims = img.dimensions();
    let chosen: Vec<(u8, &Face)> = if same_frame(&photo, dims) {
        let numbered = faces.iter().take(MAX_FACES).enumerate();
        numbered
            .filter(|(_, f)| identifiable(f, dims))
            .map(|(i, f)| (i as u8, f))
            .collect()
    } else {
        Vec::new()
    };
    let vectors = if chosen.is_empty() {
        Vec::new()
    } else {
        let analyzer = ai
            .analyzer()
            .map_err(|e| JobError::fatal(format!("AI chưa sẵn sàng: {e}")))?;
        let refs: Vec<&Face> = chosen.iter().map(|c| c.1).collect();
        let vectors = analyzer.identify(&img, &refs);
        ai.persist_blocklist(&analyzer);
        vectors.map_err(|e| match e {
            AnalyzeError::Ai(AiError::Crashed { .. }) => JobError::retryable(e),
            other => JobError::fatal(other),
        })?
    };
    ctx.check_cancelled()?;

    let mut stored = StoredFaces::default();
    for &(index, face) in &chosen {
        let at = place(face, dims);
        write_portrait(
            &img,
            &at,
            &catalog.paths().faces.join(chip_file(&photo.file_hash, index)),
        )
        .map_err(|e| fail(format!("không ghi được ảnh khuôn mặt: {e}")))?;
        stored.faces.push(StoredFace {
            index,
            at: at.at,
            size: at.size,
            clear: clearly_seen(face, dims),
        });
    }
    ctx.set_result(json!({ "faces": stored.faces.len() }));
    let item = NewAnalysis {
        photo_id: id,
        kind: KIND_IDENTITY.to_string(),
        model_ref: identity_ref(),
        input_hash: photo.file_hash.clone(),
        payload: serde_json::to_value(stored).map_err(|e| fail(e.to_string()))?,
        data: Some(vectors.iter().flat_map(|v| to_f16_bytes(v)).collect()),
    };
    ctx.block_on(catalog.save_analyses(&[item]))
        .map_err(|e| fail(format!("ghi kết quả: {e}")))
}

/// Tìm mọi khuôn mặt của người ở `of`.
///
/// # Errors
/// Mặt này quá nhỏ hoặc ảnh chưa nhận diện, lỗi catalog; dạng chuỗi hiện được cho người dùng.
pub async fn find(catalog: &Catalog, of: FaceAt) -> Result<PersonFound, String> {
    let library = Library::load(catalog, of.photo_id).await?;
    let me = library
        .at(&of)
        .ok_or("Khuôn mặt này quá nhỏ hoặc bị che nên không nhận ra được là ai.")?;
    let saved = saved_people(catalog).await?;
    let confirmed: HashSet<usize> = saved
        .iter()
        .flat_map(|p| &p.faces)
        .filter_map(|f| library.at(f))
        .collect();
    let search = move || {
        let mut taken = HashSet::new();
        let known: Vec<KnownPerson> = saved
            .iter()
            .map(|p| KnownPerson {
                faces: p
                    .faces
                    .iter()
                    .filter_map(|f| library.at(f))
                    .filter(|&i| taken.insert(i))
                    .collect(),
                not: p.not.iter().filter_map(|f| library.at(f)).collect(),
            })
            .collect();
        let vectors: Vec<FaceVector<'_>> = library
            .faces
            .iter()
            .map(|f| FaceVector {
                photo: f.photo_id.0,
                clear: f.clear,
                vector: &f.vector,
            })
            .collect();
        let found = find_person(&vectors, &known, me);
        (found, library)
    };
    let (found, library) = tokio::task::spawn_blocking(search).await.map_err(|e| e.to_string())?;
    let view = |&(i, score): &(usize, f32)| library.view(i, score);
    let mut sure: Vec<(usize, f32)> = found.sure.iter().copied().filter(|&(i, _)| i != me).collect();
    sure.reverse();
    sure.sort_by_key(|(i, _)| confirmed.contains(i));
    Ok(PersonFound {
        face: library.view(me, 1.0),
        sure: sure.iter().map(view).collect(),
        maybe: found.maybe.iter().map(view).collect(),
    })
}

/// Đặt mức riêng `skin` cho người ở `of` tại các khuôn mặt `faces`, và nhớ lựa chọn này cho lần tìm sau.
///
/// - `faces`: các mặt người dùng xác nhận là người đó, không cần gồm `of`.
/// - `not`: các mặt app đoán là người đó mà người dùng bỏ ra.
///
/// Trả lượt áp để hoàn tác, hoặc `None` khi mọi mặt đã đúng mức đó.
///
/// # Errors
/// Như [`find`] và [`skin_batch::apply_person`]; khi đó không ảnh nào bị đổi.
pub async fn apply(
    catalog: &Catalog,
    runner: &JobRunner,
    of: FaceAt,
    faces: &[FaceAt],
    not: &[FaceAt],
    skin: SkinLevel,
) -> Result<Option<SkinBatchReport>, String> {
    let library = Library::load(catalog, of.photo_id).await?;
    let mut chosen: Vec<usize> = Vec::new();
    for face in std::iter::once(&of).chain(faces) {
        let i = library
            .at(face)
            .ok_or("Danh sách khuôn mặt đã thay đổi. Hãy đóng hộp thoại rồi tìm lại.")?;
        if !chosen.contains(&i) {
            chosen.push(i);
        }
    }
    let targets: Vec<PersonFace> = chosen.iter().map(|&i| library.target(i)).collect();
    let report = skin_batch::apply_person(catalog, runner, &targets, skin).await?;
    let faces: Vec<FaceAt> = chosen.iter().map(|&i| library.key(i)).collect();
    let mut people = saved_people(catalog).await?;
    remember(&mut people, &faces, not);
    catalog
        .set_setting(KEY_KNOWN, &people)
        .await
        .map_err(|e| e.to_string())?;
    Ok(report)
}

/// Xoá mọi dữ liệu khuôn mặt của dự án: vector, ảnh nhỏ và các mặt đã xác nhận. Mức da đã áp giữ nguyên.
///
/// # Errors
/// Lỗi catalog hoặc không xoá được file, dạng chuỗi.
pub async fn forget(catalog: &Catalog, runner: &JobRunner) -> Result<(), String> {
    stop(catalog, runner).await?;
    // Job đang chạy dở sẽ ghi thêm nếu xoá ngay.
    let stopped = async {
        while job_groups::state(catalog, GROUP_PEOPLE).await?.pending > 0 {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        Ok::<(), String>(())
    };
    let stopped = tokio::time::timeout(STOP_TIMEOUT, stopped).await;
    stopped.map_err(|_| "AI đang bận, hãy thử lại sau ít giây.")??;
    let empty: [SavedPerson; 0] = [];
    let cleared = catalog.set_setting(KEY_KNOWN, &empty[..]).await;
    cleared.map_err(|e| e.to_string())?;
    if let Some(group) = latest_group(catalog).await? {
        let saved = catalog.set_setting(KEY_FORGOTTEN, &group.0).await;
        saved.map_err(|e| e.to_string())?;
    }
    let erased = catalog.erase_analyses(KIND_IDENTITY).await;
    erased.map_err(|e| e.to_string())?;
    let entries = std::fs::read_dir(&catalog.paths().faces).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        std::fs::remove_file(entry.path()).map_err(|e| format!("{}: {e}", entry.path().display()))?;
    }
    Ok(())
}

/// Những người đã xác nhận của dự án.
async fn saved_people(catalog: &Catalog) -> Result<Vec<SavedPerson>, String> {
    let saved = catalog.setting(KEY_KNOWN).await.map_err(|e| e.to_string())?;
    Ok(saved.unwrap_or_default())
}

/// Ghi nhận `faces` là một người (mặt đem hỏi đứng đầu) và `not` không phải người đó. Phần đã nhớ của các mặt không nhắc tới thì giữ nguyên.
fn remember(people: &mut Vec<SavedPerson>, faces: &[FaceAt], not: &[FaceAt]) {
    let mentioned = |f: &FaceAt| faces.contains(f) || not.contains(f);
    // Cập nhật người đang giữ mặt đem hỏi, không có thì người có nhiều mặt chung nhất; mặt chung với người khác nữa thì
    // chuyển hẳn sang đây.
    let shared = |p: &SavedPerson| p.faces.iter().filter(|f| faces.contains(f)).count();
    let asked = |p: &SavedPerson| faces.first().is_some_and(|f| p.faces.contains(f));
    let same = (0..people.len())
        .filter(|&i| shared(&people[i]) > 0)
        .max_by_key(|&i| (asked(&people[i]), shared(&people[i])));
    let mut person = same.map(|i| people.remove(i)).unwrap_or_default();
    people.iter_mut().for_each(|p| p.faces.retain(|f| !faces.contains(f)));
    people.retain(|p| !p.faces.is_empty());
    person.faces.retain(|f| !mentioned(f));
    person.faces.extend_from_slice(faces);
    person.not.retain(|f| !mentioned(f));
    person.not.extend(not.iter().filter(|f| !faces.contains(f)));
    people.push(person);
}

/// Một khuôn mặt đã nhận diện của dự án.
struct LibraryFace {
    photo_id: PhotoId,
    place: SkinFace,
    clear: bool,
    index: u8,
    vector: Vec<f32>,
}

/// Thông tin ảnh cần để hiện và để áp.
struct LibraryPhoto {
    file_name: String,
    file_hash: String,
    aspect: [f32; 2],
    /// Các mặt của ảnh trong [`Library::faces`].
    faces: std::ops::Range<usize>,
}

/// Mọi khuôn mặt đã nhận diện của các ảnh dùng được.
struct Library {
    faces: Vec<LibraryFace>,
    photos: HashMap<PhotoId, LibraryPhoto>,
}

impl Library {
    /// Đọc từ catalog: ảnh đã loại không được tính, trừ `also`.
    async fn load(catalog: &Catalog, also: PhotoId) -> Result<Self, String> {
        let text = |e: pa_catalog::CatalogError| e.to_string();
        let mut usable = catalog.photos(&usable_photos()).await.map_err(text)?;
        if !usable.iter().any(|p| p.id == also) {
            usable.push(catalog.photo(also).await.map_err(text)?);
        }
        let mut rows: HashMap<PhotoId, _> = catalog
            .analyses_of_kind(KIND_IDENTITY, &identity_ref())
            .await
            .map_err(text)?
            .into_iter()
            .map(|r| (r.photo_id, r))
            .collect();
        let mut library = Self {
            faces: Vec::new(),
            photos: HashMap::new(),
        };
        for photo in usable {
            let Some(row) = rows.remove(&photo.id) else { continue };
            let bad = |e: String| format!("Kết quả nhận diện của {} bị hỏng: {e}", photo.source_path);
            let stored: StoredFaces = serde_json::from_value(row.payload).map_err(|e| bad(e.to_string()))?;
            let vectors = from_f16_bytes(&row.data.unwrap_or_default());
            let start = library.faces.len();
            if !stored.faces.is_empty() {
                let dim = vectors.len() / stored.faces.len();
                if dim == 0 || vectors.len() != dim * stored.faces.len() {
                    return Err(bad("thiếu vector".to_string()));
                }
                let faces = stored.faces.into_iter().zip(vectors.chunks_exact(dim));
                library.faces.extend(faces.map(|(f, vector)| LibraryFace {
                    photo_id: photo.id,
                    place: SkinFace { at: f.at, size: f.size },
                    clear: f.clear,
                    index: f.index,
                    vector: vector.to_vec(),
                }));
            }
            let (w, h) = upright(&photo);
            let long = w.max(h);
            let path = Path::new(&photo.source_path);
            let info = LibraryPhoto {
                file_name: path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                file_hash: photo.file_hash,
                aspect: [w / long, h / long],
                faces: start..library.faces.len(),
            };
            library.photos.insert(photo.id, info);
        }
        Ok(library)
    }

    /// Mặt gần vị trí `face` nhất, trong nửa cỡ mặt (như quy tắc khớp mức riêng của recipe).
    fn at(&self, face: &FaceAt) -> Option<usize> {
        let photo = self.photos.get(&face.photo_id)?;
        let distance = |i: usize| {
            let SkinFace { at, size } = self.faces[i].place;
            let [dx, dy] = [0, 1].map(|k| (at[k] - face.at[k]) * photo.aspect[k]);
            dx.hypot(dy) / size.max(1e-6)
        };
        let near = photo.faces.clone().map(|i| (distance(i), i)).filter(|d| d.0 < 0.5);
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|d| d.1)
    }

    fn key(&self, i: usize) -> FaceAt {
        FaceAt {
            photo_id: self.faces[i].photo_id,
            at: self.faces[i].place.at,
        }
    }

    fn target(&self, i: usize) -> PersonFace {
        let photo_id = self.faces[i].photo_id;
        PersonFace {
            photo_id,
            face: self.faces[i].place,
            aspect: self.photos[&photo_id].aspect,
        }
    }

    fn view(&self, i: usize, score: f32) -> FoundFace {
        let FaceAt { photo_id, at } = self.key(i);
        let photo = &self.photos[&photo_id];
        FoundFace {
            photo_id,
            at,
            chip: chip_name(&photo.file_hash, self.faces[i].index),
            file_name: photo.file_name.clone(),
            score,
        }
    }
}

/// Kích thước ảnh sau khi xoay theo EXIF (px).
fn upright(photo: &Photo) -> (f32, f32) {
    let (w, h) = (photo.width.max(1) as f32, photo.height.max(1) as f32);
    // EXIF 5–8 xoay 90°.
    if photo.orientation >= 5 { (h, w) } else { (w, h) }
}

/// Ảnh xem trước có cùng khung hình với file gốc không.
fn same_frame(photo: &Photo, (w, h): (u32, u32)) -> bool {
    let (pw, ph) = upright(photo);
    ((w as f32 * ph) / (h as f32 * pw) - 1.0).abs() <= MAX_ASPECT_DIFF
}

/// Tâm và cỡ mặt, cùng công thức với bản đồ da (`pa-retouch`).
fn place(face: &Face, (w, h): (u32, u32)) -> SkinFace {
    let [x, y, fw, fh] = face.bbox;
    SkinFace {
        at: [x + fw / 2.0, y + fh / 2.0],
        size: (fw * w as f32 * fh * h as f32).sqrt() / w.max(h) as f32,
    }
}

/// Tên ảnh nhỏ của một mặt: băm của ảnh rồi hai ký tự hex.
fn chip_name(file_hash: &str, index: u8) -> String {
    format!("{file_hash}{index:02x}")
}

fn chip_file(file_hash: &str, index: u8) -> String {
    format!("{}.jpg", chip_name(file_hash, index))
}

/// Cắt ô vuông quanh khuôn mặt, không ra khỏi ảnh, rồi lưu JPEG cạnh [`PORTRAIT_EDGE`].
fn write_portrait(img: &RgbImage, face: &SkinFace, dest: &Path) -> image::ImageResult<()> {
    let (w, h) = img.dimensions();
    let side = (PORTRAIT * face.size * w.max(h) as f32)
        .round()
        .clamp(1.0, w.min(h) as f32) as u32;
    let from = |center: f32, length: u32| {
        let start = center * length as f32 - side as f32 / 2.0;
        start.round().clamp(0.0, (length - side) as f32) as u32
    };
    let crop = image::imageops::crop_imm(img, from(face.at[0], w), from(face.at[1], h), side, side);
    let filter = image::imageops::FilterType::Triangle;
    let small = image::imageops::resize(&*crop, PORTRAIT_EDGE, PORTRAIT_EDGE, filter);
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 85).encode_image(&small)?;
    std::fs::write(dest, bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::AiConfig;
    use crate::import::start_runner;
    use pa_catalog::{FlagSource, NewPhoto};
    use pa_color::{EditRecipe, SkinPerson};
    use std::path::PathBuf;
    use std::sync::Arc;

    const SKIN: SkinLevel = SkinLevel {
        smooth: 40.0,
        even: 30.0,
    };

    fn ai() -> Arc<AiService> {
        Arc::new(AiService::new(AiConfig {
            worker_exe: Some(PathBuf::from("D:/không có/pa-ai-worker.exe")),
            ..AiConfig::default()
        }))
    }

    /// Vector 32 chiều: phần lớn nằm trên trục của người đó.
    fn vector(person: usize, same: f32, noise: usize) -> Vec<f32> {
        let mut v = vec![0.0; 32];
        v[person] = same;
        v[4 + noise % 28] = (1.0 - same * same).sqrt();
        v
    }

    /// Dự án có bốn ảnh, mỗi ảnh hai người đã nhận diện: người 0 ở `x = 0,3`, người 1 ở `x = 0,7`.
    async fn project(dir: &Path) -> (Catalog, Vec<PhotoId>, JobRunner) {
        let catalog = Catalog::create(&dir.join("Dự án"), "p").await.expect("dự án");
        let folder = catalog.add_source(dir).await.expect("nguồn");
        let photos: Vec<NewPhoto> = (0..4)
            .map(|i| NewPhoto {
                source_path: dir.join(format!("ảnh {i}.ARW")).to_string_lossy().into_owned(),
                file_hash: format!("ab{i}"),
                width: 6000,
                height: 4000,
                orientation: 1,
                ..Default::default()
            })
            .collect();
        let ids = catalog.upsert_photos(folder, &photos).await.expect("ảnh");
        for (n, &photo_id) in ids.iter().enumerate() {
            let face = |index: u8, x: f32| StoredFace {
                index,
                at: [x, 0.4],
                size: 0.08,
                clear: true,
            };
            let faces = StoredFaces {
                faces: vec![face(0, 0.3), face(1, 0.7)],
            };
            let data = [vector(0, 0.9, n), vector(1, 0.9, n + 4)];
            let row = NewAnalysis {
                photo_id,
                kind: KIND_IDENTITY.into(),
                model_ref: identity_ref(),
                input_hash: format!("ab{n}"),
                payload: serde_json::to_value(faces).expect("JSON"),
                data: Some(data.iter().flat_map(|v| to_f16_bytes(v)).collect()),
            };
            catalog.save_analyses(&[row]).await.expect("ghi");
        }
        let runner = start_runner(catalog.clone(), ai()).await.expect("hàng đợi");
        (catalog, ids, runner)
    }

    async fn recipe(catalog: &Catalog, id: PhotoId) -> EditRecipe {
        let stored = catalog.recipe(id).await.expect("đọc");
        stored.map_or_else(EditRecipe::default, |r| {
            serde_json::from_value(r.recipe).expect("recipe")
        })
    }

    fn at(photo_id: PhotoId, x: f32) -> FaceAt {
        FaceAt { photo_id, at: [x, 0.4] }
    }

    fn photos(faces: &[FoundFace]) -> Vec<PhotoId> {
        let mut ids: Vec<PhotoId> = faces.iter().map(|f| f.photo_id).collect();
        ids.sort();
        ids
    }

    /// Áp cho một người: chỉ khuôn mặt đó có mức riêng, mặt bỏ ra không bị đụng và không bị đoán lại; hoàn tác trả đúng
    /// như cũ, kể cả ảnh đã có mức riêng từ trước.
    #[tokio::test(flavor = "multi_thread")]
    async fn one_person_is_found_applied_remembered_and_undone() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (catalog, ids, runner) = project(dir.path()).await;
        let mut edited = EditRecipe::default();
        edited.skin.smooth = 10.0;
        edited.skin.people = vec![SkinPerson {
            at: [0.31, 0.41],
            smooth: 80.0,
            even: 0.0,
        }];
        let value = serde_json::to_value(&edited).expect("JSON");
        let saved = catalog.save_recipe(ids[1], 1, &edited.engine_version, &value, "Tay");
        saved.await.expect("ghi");

        // Tâm mặt trên màn Chỉnh màu có thể lệch chút ít so với lúc nhận diện.
        let of = at(ids[0], 0.302);
        let found = find(&catalog, of).await.expect("tìm");
        assert_eq!(photos(&found.sure), ids[1..], "{found:?}");
        assert_eq!((found.face.chip.as_str(), found.face.at), ("ab000", [0.3, 0.4]));
        assert!(found.sure.iter().all(|f| f.at == [0.3, 0.4]));

        let (chosen, removed) = ([at(ids[1], 0.3), at(ids[2], 0.3)], [at(ids[3], 0.3)]);
        let report = apply(&catalog, &runner, of, &chosen, &removed, SKIN)
            .await
            .expect("áp")
            .expect("có đổi");
        assert_eq!((report.changed, report.person, report.total), (3, true, 3));
        let first = recipe(&catalog, ids[0]).await.skin;
        assert_eq!((first.level(), first.people.len()), (SkinLevel::default(), 1));
        let second = recipe(&catalog, ids[1]).await.skin;
        assert_eq!(
            (second.smooth, second.people[0].at, second.people[0].smooth),
            (10.0, [0.31, 0.41], 40.0)
        );
        assert_eq!(recipe(&catalog, ids[3]).await, EditRecipe::default());

        let again = find(&catalog, at(ids[2], 0.3)).await.expect("tìm lại");
        assert_eq!((photos(&again.sure), again.maybe.len()), (ids[..2].to_vec(), 0));
        assert_eq!(
            apply(&catalog, &runner, of, &chosen, &removed, SKIN).await,
            Ok(None),
            "đã đúng mức"
        );

        let mut changed = recipe(&catalog, ids[2]).await;
        changed.skin.people[0].smooth = 55.0;
        let value = serde_json::to_value(&changed).expect("JSON");
        let saved = catalog.save_recipe(ids[2], 1, &changed.engine_version, &value, "Tay");
        saved.await.expect("ghi");
        assert_eq!(skin_batch::undo(&catalog, &runner, report.batch_id).await, Ok(2));
        assert!(recipe(&catalog, ids[0]).await.skin.people.is_empty());
        assert_eq!(recipe(&catalog, ids[1]).await, edited);
        assert_eq!(recipe(&catalog, ids[2]).await, changed, "đã chỉnh tay sau lượt áp");
        runner.shutdown(Duration::from_secs(5)).await;
    }

    /// Ảnh đã loại không được tìm tới, trừ khi chính nó đang mở; mặt không có trong dữ liệu thì báo lỗi.
    #[tokio::test(flavor = "multi_thread")]
    async fn rejected_photos_are_left_out() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (catalog, ids, runner) = project(dir.path()).await;
        catalog
            .set_flag(&ids[3..], Flag::Reject, FlagSource::User)
            .await
            .expect("cờ");
        assert_eq!(status(&catalog, ids[0]).await.expect("tiến độ").total, 3);
        assert_eq!(status(&catalog, ids[3]).await.expect("tiến độ").total, 4);
        let found = find(&catalog, at(ids[0], 0.7)).await.expect("tìm");
        assert_eq!(photos(&found.sure), ids[1..3]);
        let found = find(&catalog, at(ids[3], 0.7)).await.expect("tìm");
        assert_eq!(photos(&found.sure), ids[..3]);
        assert!(find(&catalog, at(ids[0], 0.5)).await.is_err());
        runner.shutdown(Duration::from_secs(5)).await;
    }

    /// Xoá dữ liệu khuôn mặt thì không còn gì để tìm, ảnh nhỏ cũng mất, còn mức da đã áp vẫn giữ.
    #[tokio::test(flavor = "multi_thread")]
    async fn forgetting_erases_faces_but_keeps_edits() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (catalog, ids, runner) = project(dir.path()).await;
        let chip = catalog.paths().faces.join(chip_file("ab0", 0));
        let img = RgbImage::from_pixel(300, 200, image::Rgb([180, 140, 120]));
        let face = SkinFace {
            at: [0.02, 0.9],
            size: 0.2,
        };
        write_portrait(&img, &face, &chip).expect("ảnh nhỏ");
        assert_eq!(
            image::image_dimensions(&chip).expect("đọc"),
            (PORTRAIT_EDGE, PORTRAIT_EDGE)
        );
        let of = at(ids[0], 0.3);
        apply(&catalog, &runner, of, &[], &[], SKIN).await.expect("áp");
        forget(&catalog, &runner).await.expect("xoá");
        assert!(!chip.exists());
        assert!(saved_people(&catalog).await.expect("đọc").is_empty());
        assert_eq!(status(&catalog, ids[0]).await.expect("tiến độ").ready, 0);
        assert!(find(&catalog, of).await.is_err());
        assert_eq!(recipe(&catalog, ids[0]).await.skin.people.len(), 1);
        runner.shutdown(Duration::from_secs(5)).await;
    }

    /// Ảnh không có mặt đủ lớn thì xong ngay mà không cần AI; ảnh có mặt mà AI hỏng thì báo lỗi, không ghi kết quả rỗng.
    #[tokio::test(flavor = "multi_thread")]
    async fn failures_are_reported_and_not_saved() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (catalog, ids, runner) = project(dir.path()).await;
        catalog.erase_analyses(KIND_IDENTITY).await.expect("xoá");
        let tiny = json!([]);
        let big = json!([{ "score": 0.9, "bbox": [0.3, 0.3, 0.2, 0.3], "landmarks": vec![0.4; 10] }]);
        for (n, faces) in [&tiny, &big, &tiny, &tiny].into_iter().enumerate() {
            let img = RgbImage::from_pixel(600, 400, image::Rgb([180, 140, 120]));
            let preview = catalog.paths().previews.join(format!("ab{n}.jpg"));
            img.save(preview).expect("ghi");
            let row = NewAnalysis {
                photo_id: ids[n],
                kind: KIND_FACES.into(),
                model_ref: Analyzer::faces_model_ref(),
                input_hash: format!("ab{n}"),
                payload: json!({ "faces": faces }),
                data: None,
            };
            catalog.save_analyses(&[row]).await.expect("ghi");
        }
        assert_eq!(identify(&catalog, &runner, ids[0]).await, Ok(4));
        runner.wait_idle().await.expect("chạy xong");
        let s = status(&catalog, ids[0]).await.expect("tiến độ");
        assert_eq!((s.ready, s.pending, s.failed), (3, 0, 1));
        assert!(s.error.expect("lỗi").contains("AI"));
        assert_eq!(identify(&catalog, &runner, ids[0]).await, Ok(1), "chỉ làm lại ảnh lỗi");
        runner.wait_idle().await.expect("chạy xong");
        forget(&catalog, &runner).await.expect("xoá");
        let s = status(&catalog, ids[0]).await.expect("tiến độ");
        assert_eq!(
            (s.ready, s.failed, s.error),
            (0, 0, None),
            "xoá rồi thì không báo lỗi cũ"
        );
        runner.shutdown(Duration::from_secs(5)).await;
    }

    #[test]
    fn remembering_moves_faces_between_people() {
        let f = |id| at(PhotoId(id), 0.5);
        let mut people = Vec::new();
        remember(&mut people, &[f(1), f(2)], &[f(3)]);
        remember(&mut people, &[f(3), f(4)], &[]);
        assert_eq!(people.len(), 2);
        // Mặt 4 hoá ra là người đầu; mặt 2 không nhắc tới nên vẫn được nhớ.
        remember(&mut people, &[f(1), f(4)], &[f(5)]);
        let first = people.last().expect("người");
        assert_eq!((&first.faces, &first.not), (&vec![f(2), f(1), f(4)], &vec![f(3), f(5)]));
        assert_eq!(people[0].faces, [f(3)]);
    }

    /// Nhận diện một dự án thật rồi tìm người có nhiều ảnh nhất, in thời gian và số mặt. Ghi vào catalog nên **chỉ trỏ
    /// vào bản sao**. Cần `pa-ai-worker` đã build cùng profile:
    /// `PA_PEOPLE_PROJECT=<bản sao> cargo test -p pa-desktop --release --lib people_report -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "cần PA_PEOPLE_PROJECT trỏ tới bản sao một dự án"]
    async fn people_report() {
        let dir = std::env::var("PA_PEOPLE_PROJECT").expect("PA_PEOPLE_PROJECT");
        let exe = std::env::current_exe().expect("exe");
        let worker = exe
            .ancestors()
            .map(|d| d.join(pa_ai::WORKER_EXE_NAME))
            .find(|p| p.is_file());
        let ai = Arc::new(AiService::new(AiConfig {
            worker_exe: Some(worker.expect("chưa build pa-ai-worker")),
            model_dirs: vec![PathBuf::from(std::env::var("PA_AI_MODELS").expect("PA_AI_MODELS"))],
            blocklist_path: None,
        }));
        let catalog = Catalog::open(Path::new(&dir)).await.expect("catalog");
        let runner = start_runner(catalog.clone(), ai.clone()).await.expect("hàng đợi");
        let first = catalog.photos(&usable_photos()).await.expect("ảnh")[0].id;
        let clock = std::time::Instant::now();
        let queued = identify(&catalog, &runner, first).await.expect("xếp hàng");
        while status(&catalog, first).await.expect("tiến độ").pending > 0 {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        println!(
            "{queued} ảnh, {:.1} s, {:?}",
            clock.elapsed().as_secs_f32(),
            status(&catalog, first).await
        );
        println!("EP {:?}", ai.status().current_ep);
        let library = Library::load(&catalog, first).await.expect("đọc");
        let clear = library.faces.iter().filter(|f| f.clear).count();
        println!("{} mặt, {clear} mặt rõ", library.faces.len());
        // Lần lượt tìm từng người chưa gặp, từ mặt rõ to nhất.
        let mut order: Vec<usize> = (0..library.faces.len()).filter(|&i| library.faces[i].clear).collect();
        order.sort_by(|&a, &b| library.faces[b].place.size.total_cmp(&library.faces[a].place.size));
        let mut seen = HashSet::new();
        for i in order {
            let of = library.key(i);
            if seen.contains(&(of.photo_id, library.faces[i].index)) || seen.len() > 700 {
                continue;
            }
            let clock = std::time::Instant::now();
            let found = find(&catalog, of).await.expect("tìm");
            let ms = clock.elapsed().as_millis();
            for f in std::iter::once(&found.face).chain(&found.sure) {
                let j = library
                    .at(&FaceAt {
                        photo_id: f.photo_id,
                        at: f.at,
                    })
                    .expect("mặt");
                seen.insert((f.photo_id, library.faces[j].index));
            }
            if found.sure.len() >= 10 {
                println!(
                    "{}: {} mặt, {} gợi ý, {ms} ms",
                    found.face.chip,
                    found.sure.len() + 1,
                    found.maybe.len()
                );
            }
        }
        runner.shutdown(Duration::from_secs(10)).await;
    }
}
