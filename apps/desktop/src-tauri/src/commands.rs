//! Lệnh Tauri (`#[tauri::command]`) mà UI gọi qua `core/ipc`.
//!
//! Quy ước: lệnh chỉ nhận/trả JSON nhỏ; lỗi trả về dạng `String` (UI bọc thành `IpcError`).
//! Ảnh lớn không đi qua lệnh (ADR-09).

use crate::ai::{self, AiStatus, AnalysisProgress, AnalysisStarted, PhotoAnalysisView};
use crate::baseline;
use crate::batch_edit::{self, BatchEditReport, BatchEditResult, BatchEditUndone, EditSource, PhotoRecipe};
use crate::ceremony::{self, Ceremony, CeremonyFolder, CeremonyOverview};
use crate::culling::{self, BurstView, CullingOverview, CullingSummary};
use crate::delivery::{self, DeliveryReport, IgnoredFinding};
use crate::develop;
use crate::engine::{self, EngineStatus};
use crate::export::{self, ExportBatchReport};
use crate::find_by_image::{self, ClientFiles, ImageMatch};
use crate::frame_server::{ArrayLink, FrameLinks};
use crate::import;
use crate::job_groups;
use crate::luts;
use crate::measure::{self, MeasureProgress, MeasureStarted};
use crate::normalize::{
    self, NormalizeOverview, NormalizeSettings, NormalizeSummary, ReferenceSummary, ScenePatch, ScenePhotos,
};
use crate::people::{self, FaceAt, PeopleStatus, PersonFound};
use crate::person;
use crate::photo_codes::{self, CodeReport};
use crate::preset_upload;
use crate::presets::{self, PresetItem, XmpImport};
use crate::project_settings::{self, ProjectSettings, ProjectSettingsPatch};
use crate::retouch::{self, FramePatches, Region, Retouched};
use crate::sidecar::{self, RestoreReport, SidecarCandidate};
use crate::skin;
use crate::skin_batch::{self, SkinBatchReport, SkinTargets};
use crate::state::{AppState, OpenProjectInfo};
use pa_catalog::{
    CameraBody, CameraId, CatalogError, Collection, CollectionId, ColorLabel, Flag, FlagSource, HistoryEntry,
    JobCounts, JobGroupId, Page, Photo, PhotoFilter, PhotoId, Source, SourceId, StoredRecipe,
};
use pa_color::{EditPart, EditRecipe, Engine, Lut3D, RetouchOp, SCHEMA_VERSION, SkinLevel};
use pa_render::ExportProfile;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

/// Thông tin về bản app đang chạy (khớp kiểu `AppInfo` ở `modules/settings/types`).
#[derive(Debug, Serialize)]
pub struct AppInfo {
    /// Phiên bản app (semver, từ `tauri.conf.json`).
    pub version: String,
    /// Hệ điều hành: `windows`, `macos`, `linux`.
    pub os: &'static str,
    /// Kiến trúc CPU: `x86_64`, `aarch64`.
    pub arch: &'static str,
    /// Kiểu build: `debug` hoặc `release`.
    pub profile: &'static str,
}

/// Kết quả một trang ảnh kèm tổng số ảnh khớp bộ lọc (cho lưới ảo hoá).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoPage {
    /// Danh sách ảnh trong trang hiện tại.
    pub items: Vec<Photo>,
    /// Tổng số ảnh khớp bộ lọc.
    pub total: i64,
}

/// Thông tin trả về sau khi xếp hàng job nhập một thư mục nguồn.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportQueued {
    /// Định danh thư mục nguồn trong catalog.
    pub source_id: SourceId,
    /// Định danh job nhập nền.
    pub job_id: i64,
}

/// Trả về thông tin bản app. Không lỗi, không I/O.
#[tauri::command]
pub fn app_info(app: AppHandle) -> AppInfo {
    AppInfo {
        version: app.package_info().version.to_string(),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        profile: if cfg!(debug_assertions) { "debug" } else { "release" },
    }
}

/// Mở một thư mục trong trình quản lý file của hệ điều hành (Explorer / Finder / xdg-open).
///
/// Dùng sau khi xuất ảnh ("Mở thư mục"). Chỉ nhận thư mục đã tồn tại; không chạy file.
///
/// # Errors
/// Khi `path` không phải thư mục hoặc không khởi chạy được trình quản lý file.
#[tauri::command]
pub async fn reveal_folder(path: String) -> Result<(), String> {
    let dir = PathBuf::from(&path);
    if !dir.is_dir() {
        return Err(format!("Không tìm thấy thư mục: {path}"));
    }
    let program = if cfg!(target_os = "windows") {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(&dir)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Không mở được thư mục: {e}"))
}

/// Mở hộp thoại chọn thư mục gốc của hệ điều hành. Trả `None` nếu người dùng bấm Huỷ.
#[tauri::command]
pub async fn pick_folder(app: AppHandle, title: Option<String>) -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(move || {
        let mut builder = app.dialog().file();
        if let Some(t) = title {
            builder = builder.set_title(t);
        }
        builder.blocking_pick_folder().map(|p| p.to_string())
    })
    .await
    .map_err(|e| e.to_string())
}

/// Lấy thông tin dự án đang mở (`None` nếu chưa mở dự án nào).
#[tauri::command]
pub async fn project_current(state: State<'_, AppState>) -> Result<Option<OpenProjectInfo>, String> {
    state.current_project().await
}

/// Tạo dự án mới tại thư mục `root` với tên `name` và mở ngay.
#[tauri::command]
pub async fn project_create(
    app: AppHandle,
    state: State<'_, AppState>,
    root: String,
    name: String,
) -> Result<OpenProjectInfo, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Tên dự án không được để trống".to_string());
    }
    state.create_project(app, &PathBuf::from(root), trimmed).await
}

/// Mở dự án đã có `catalog.db` tại thư mục `root`.
#[tauri::command]
pub async fn project_open(app: AppHandle, state: State<'_, AppState>, root: String) -> Result<OpenProjectInfo, String> {
    state.open_project(app, &PathBuf::from(root)).await
}

/// Đóng dự án hiện tại.
#[tauri::command]
pub async fn project_close(state: State<'_, AppState>) -> Result<(), String> {
    state.close_project().await;
    Ok(())
}

/// Danh sách thư mục nguồn đã nhập trong dự án hiện tại.
#[tauri::command]
pub async fn project_sources(state: State<'_, AppState>) -> Result<Vec<Source>, String> {
    let catalog = state.catalog().await?;
    catalog.sources().await.map_err(|e| e.to_string())
}

/// Thiết lập của dự án đang mở (tự ghi sidecar…).
#[tauri::command]
pub async fn project_settings_get(state: State<'_, AppState>) -> Result<ProjectSettings, String> {
    let catalog = state.catalog().await?;
    project_settings::load(&catalog).await
}

/// Sửa một phần thiết lập dự án; trả thiết lập sau khi ghi.
#[tauri::command]
pub async fn project_settings_set(
    state: State<'_, AppState>,
    patch: ProjectSettingsPatch,
) -> Result<ProjectSettings, String> {
    let catalog = state.catalog().await?;
    project_settings::apply(&catalog, patch).await
}

/// Ảnh chưa có recipe trong catalog mà có sidecar `.pa.json` đọc được (hỏi khôi phục sau khi nhập).
#[tauri::command]
pub async fn library_sidecar_candidates(state: State<'_, AppState>) -> Result<Vec<SidecarCandidate>, String> {
    let catalog = state.catalog().await?;
    sidecar::find_candidates(&catalog).await
}

/// Khôi phục recipe từ sidecar cho các ảnh đã chọn (ảnh đã có recipe được bỏ qua).
#[tauri::command]
pub async fn library_restore_sidecars(
    state: State<'_, AppState>,
    photo_ids: Vec<PhotoId>,
) -> Result<RestoreReport, String> {
    let catalog = state.catalog().await?;
    sidecar::restore(&catalog, &photo_ids).await
}

/// Đăng ký thư mục nguồn `path` và xếp job nhập ảnh + sinh thumbnail vào `pa-jobs`.
#[tauri::command]
pub async fn library_import_source(state: State<'_, AppState>, path: String) -> Result<ImportQueued, String> {
    let (catalog, runner) = state.catalog_and_runner().await?;
    let root = PathBuf::from(&path);
    if !root.is_dir() {
        return Err(format!("Không phải thư mục hợp lệ: {path}"));
    }
    let source_id = catalog.add_source(&root).await.map_err(|e| e.to_string())?;
    let enqueued = import::enqueue_import_source(&runner, source_id, &root)
        .await
        .map_err(|e| e.to_string())?;
    Ok(ImportQueued {
        source_id,
        job_id: enqueued.id.0,
    })
}

/// Liệt kê một trang ảnh và tổng số ảnh khớp bộ lọc.
#[tauri::command]
pub async fn library_list_photos(
    state: State<'_, AppState>,
    filter: PhotoFilter,
    page: Page,
) -> Result<PhotoPage, String> {
    let catalog = state.catalog().await?;
    let total = catalog.count_photos(&filter).await.map_err(|e| e.to_string())?;
    let items = catalog.list_photos(&filter, page).await.map_err(|e| e.to_string())?;
    Ok(PhotoPage { items, total })
}

/// Đặt cờ Pick/Reject/None cho danh sách ảnh (nguồn người dùng).
#[tauri::command]
pub async fn library_set_flag(state: State<'_, AppState>, ids: Vec<PhotoId>, flag: Flag) -> Result<u64, String> {
    let catalog = state.catalog().await?;
    catalog
        .set_flag(&ids, flag, FlagSource::User)
        .await
        .map_err(|e| e.to_string())
}

/// Đặt số sao (0–5) cho danh sách ảnh.
#[tauri::command]
pub async fn library_set_rating(state: State<'_, AppState>, ids: Vec<PhotoId>, rating: i64) -> Result<u64, String> {
    let catalog = state.catalog().await?;
    catalog.set_rating(&ids, rating).await.map_err(|e| e.to_string())
}

/// Đặt nhãn màu cho danh sách ảnh.
#[tauri::command]
pub async fn library_set_color_label(
    state: State<'_, AppState>,
    ids: Vec<PhotoId>,
    label: ColorLabel,
) -> Result<u64, String> {
    let catalog = state.catalog().await?;
    catalog.set_color_label(&ids, label).await.map_err(|e| e.to_string())
}

/// Tìm ảnh theo danh sách mã khách gửi (`text`), so theo tên file của mọi ảnh trong dự án.
#[tauri::command]
pub async fn library_match_codes(state: State<'_, AppState>, text: String) -> Result<CodeReport, String> {
    let catalog = state.catalog().await?;
    let photos = catalog
        .photos(&PhotoFilter::default())
        .await
        .map_err(|e| e.to_string())?;
    Ok(photo_codes::match_codes(&text, &photos))
}

/// Mở hộp thoại chọn các ảnh khách gửi; danh sách rỗng khi người dùng bấm Huỷ.
#[tauri::command]
pub async fn library_pick_client_photos(app: AppHandle) -> Result<Vec<String>, String> {
    tokio::task::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Chọn ảnh khách gửi")
            .add_filter("Ảnh", &find_by_image::EXTENSIONS)
            .blocking_pick_files()
            .map(|files| files.into_iter().map(|f| f.to_string()).collect())
            .unwrap_or_default()
    })
    .await
    .map_err(|e| e.to_string())
}

/// Tách các file và thư mục người dùng thả vào cửa sổ thành ảnh đọc được và file bỏ qua.
#[tauri::command]
pub async fn library_client_files(paths: Vec<String>) -> Result<ClientFiles, String> {
    tokio::task::spawn_blocking(move || find_by_image::client_files(&paths))
        .await
        .map_err(|e| e.to_string())
}

/// Tìm ảnh gốc của ảnh khách gửi ở `path` theo nội dung. Nặng CPU: UI gọi lần lượt từng ảnh.
#[tauri::command]
pub async fn library_find_by_image(state: State<'_, AppState>, path: String) -> Result<ImageMatch, String> {
    let catalog = state.catalog().await?;
    find_by_image::find(&catalog, state.ai(), path).await
}

/// Độ lệch giờ cần đặt cho một thân máy.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CameraClock {
    /// Máy cần chỉnh.
    #[serde(flatten)]
    pub camera: CameraId,
    /// Số giây cộng vào giờ ghi trong file; 0 = bỏ chỉnh.
    pub offset_s: i64,
}

/// Các thân máy của dự án và độ lệch giờ đang áp, nhiều ảnh nhất trước.
#[tauri::command]
pub async fn library_cameras(state: State<'_, AppState>) -> Result<Vec<CameraBody>, String> {
    let catalog = state.catalog().await?;
    catalog.cameras().await.map_err(|e| e.to_string())
}

/// Chỉnh lệch giờ cho các thân máy (chỉ trong catalog, file gốc không đổi); trả số ảnh đã đổi giờ.
#[tauri::command]
pub async fn library_set_camera_clocks(state: State<'_, AppState>, clocks: Vec<CameraClock>) -> Result<u64, String> {
    let catalog = state.catalog().await?;
    let clocks: Vec<_> = clocks.into_iter().map(|c| (c.camera, c.offset_s)).collect();
    catalog.set_camera_clocks(&clocks).await.map_err(|e| e.to_string())
}

/// Các bộ sưu tập của dự án kèm số ảnh, cũ nhất trước.
#[tauri::command]
pub async fn library_collections(state: State<'_, AppState>) -> Result<Vec<Collection>, String> {
    let catalog = state.catalog().await?;
    catalog.collections().await.map_err(|e| e.to_string())
}

/// Tạo bộ sưu tập `name` gồm các ảnh `ids`; trả id. Lỗi khi tên rỗng hoặc đã dùng.
#[tauri::command]
pub async fn library_create_collection(
    state: State<'_, AppState>,
    name: String,
    ids: Vec<PhotoId>,
) -> Result<CollectionId, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Chưa đặt tên bộ sưu tập".to_string());
    }
    let catalog = state.catalog().await?;
    catalog.create_collection(name, &ids).await.map_err(|e| match e {
        CatalogError::DuplicateName(name) => format!("Đã có bộ sưu tập \"{name}\""),
        e => e.to_string(),
    })
}

/// Thêm ảnh vào bộ sưu tập; trả số ảnh mới thêm.
#[tauri::command]
pub async fn library_add_to_collection(
    state: State<'_, AppState>,
    id: CollectionId,
    ids: Vec<PhotoId>,
) -> Result<u64, String> {
    let catalog = state.catalog().await?;
    catalog.add_to_collection(id, &ids).await.map_err(|e| e.to_string())
}

/// Bỏ ảnh khỏi bộ sưu tập (ảnh vẫn ở trong dự án); trả số ảnh đã bỏ.
#[tauri::command]
pub async fn library_remove_from_collection(
    state: State<'_, AppState>,
    id: CollectionId,
    ids: Vec<PhotoId>,
) -> Result<u64, String> {
    let catalog = state.catalog().await?;
    catalog
        .remove_from_collection(id, &ids)
        .await
        .map_err(|e| e.to_string())
}

/// Xoá bộ sưu tập, ảnh giữ nguyên; trả `false` nếu không có.
#[tauri::command]
pub async fn library_delete_collection(state: State<'_, AppState>, id: CollectionId) -> Result<bool, String> {
    let catalog = state.catalog().await?;
    catalog.delete_collection(id).await.map_err(|e| e.to_string())
}

/// Thống kê số job theo trạng thái trong dự án đang mở.
#[tauri::command]
pub async fn jobs_counts(state: State<'_, AppState>) -> Result<JobCounts, String> {
    let catalog = state.catalog().await?;
    catalog.job_counts().await.map_err(|e| e.to_string())
}

/// Thông tin một khung ảnh làm việc đã sẵn sàng tải từ `FrameServer` (ADR-09).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameDescriptor {
    /// Thông tin ảnh tương ứng từ catalog.
    pub photo: Photo,
    /// Nền phơi sáng của ảnh (EV), đưa vào pipeline màu cùng recipe.
    pub baseline_ev: f32,
    /// Ảnh làm việc `RGBA16F` (đã xoay): kích thước px và URL.
    #[serde(flatten)]
    pub frame: ArrayLink,
    /// Mask Highlights / Shadows `RG32F` của ảnh: kích thước lưới và URL.
    pub mask: ArrayLink,
}

impl FrameDescriptor {
    /// Ghép thông tin ảnh với các URL của `FrameServer`.
    fn new(photo: Photo, baseline_ev: f32, links: FrameLinks) -> Self {
        Self {
            photo,
            baseline_ev,
            frame: links.frame,
            mask: links.mask,
        }
    }
}

/// LUT 3D `.cube` đã đọc và gửi lên UI để nạp vào `GlColorPipeline`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedCubeLut {
    /// Hash nội dung `sha256:<hex>` trong kho LUT của dự án (ghi vào `lut_ref.hash`).
    pub hash: String,
    /// Tên hiển thị (tên file không kèm đường dẫn).
    pub name: String,
    /// Kích thước cạnh LUT (vd. 33 hoặc 65).
    pub size: usize,
    /// Mảng float phẳng dài `size³ * 3` (R nhanh nhất).
    pub data: Vec<f32>,
}

/// Chuẩn bị ảnh làm việc (`WorkingImage` RGBA16F) cho `photo_id` và trả URL tải từ `FrameServer`, kèm nền phơi
/// sáng của ảnh (đo và lưu ở lần mở đầu).
///
/// `engine_version`: của recipe sắp vẽ. Chỉ ảnh nguồn JPEG cần tới nó ([`develop::cache_name`]).
#[tauri::command]
pub async fn develop_prepare_frame(
    state: State<'_, AppState>,
    photo_id: PhotoId,
    engine_version: String,
) -> Result<FrameDescriptor, String> {
    let catalog = state.catalog().await?;
    let photo = catalog.photo(photo_id).await.map_err(|e| e.to_string())?;
    let server = state.frame_server().await?;
    let engine = Engine::of(&engine_version);
    let name = develop::cache_name(&photo, engine);
    let known = baseline::of_photo(&catalog, &photo).await?;
    if let (Some(ev), Some(links)) = (known, server.links(&name)) {
        return Ok(FrameDescriptor::new(photo, ev, links));
    }

    let paths = catalog.paths().clone();
    let work = photo.clone();
    let (frame, mask, measured) = tokio::task::spawn_blocking(move || {
        let frame = develop::prepare_working_frame(&work, &paths, engine)?;
        let mask = frame.tone_mask();
        let measured = known
            .is_none()
            .then(|| baseline::measure(&work, &paths, &baseline::shrink(&frame)));
        Ok::<_, String>((frame, mask, measured))
    })
    .await
    .map_err(|e| e.to_string())??;
    let ev = match (known, measured) {
        (Some(ev), _) => ev,
        (None, Some(b)) => {
            let saved = baseline::remember(&catalog, &[(photo.clone(), b)]).await?;
            saved.get(&photo).unwrap_or(b.ev)
        }
        (None, None) => unreachable!("chưa biết nền thì luôn đo"),
    };
    Ok(FrameDescriptor::new(photo, ev, server.put(&name, frame, &mask)))
}

/// Một khuôn mặt chỉnh da riêng được; khớp kiểu `SkinFace` của `@photo-auto/gl-pipeline`.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct SkinFaceReply {
    /// Tâm mặt, 0..1 theo chiều rộng và chiều cao ảnh.
    pub at: [f32; 2],
    /// Cỡ mặt, theo tỉ lệ cạnh dài.
    pub size: f32,
}

/// Bản đồ làm mịn da của một ảnh; khớp kiểu `SkinMapReply` ở `modules/develop/types`.
#[derive(Debug, Serialize)]
pub struct SkinMapReply {
    /// Nơi tải bản đồ (`RGBA8`).
    pub map: ArrayLink,
    /// Các khuôn mặt, mặt lớn trước.
    pub faces: Vec<SkinFaceReply>,
}

/// Chuẩn bị bản đồ làm mịn da của một ảnh, trả nơi tải và các khuôn mặt; `None` khi ảnh không có khuôn mặt nào để
/// chỉnh. Lần đầu mất khoảng một giây, cộng vài giây nếu AI chưa chạy; sau đó đọc từ cache.
///
/// - `engine_version`: của recipe sắp vẽ, như [`develop_prepare_frame`].
/// - `ops`: những vật đã xoá, để bản đồ dựng trên ảnh đã xoá.
///
/// # Errors
/// Không đọc được file gốc, thiếu model tách da, hoặc AI không chạy được; hiện được cho người dùng.
#[tauri::command]
pub async fn develop_skin_map(
    state: State<'_, AppState>,
    photo_id: PhotoId,
    engine_version: String,
    ops: Vec<RetouchOp>,
) -> Result<Option<SkinMapReply>, String> {
    let catalog = state.catalog().await?;
    let photo = catalog.photo(photo_id).await.map_err(|e| e.to_string())?;
    let known = baseline::fill(&catalog, std::slice::from_ref(&photo), baseline::Depth::Full).await?;
    let baseline_ev = known.get(&photo).unwrap_or(pa_color::NOMINAL_BASELINE_EV);
    let faces = ai::photo_analysis(&catalog, photo_id).await?.faces;
    let (service, paths) = (state.ai(), catalog.paths().clone());
    // Người dùng có thể vừa bổ sung model rồi bấm Thử lại.
    service.allow_retry();
    let (map, name) = tokio::task::spawn_blocking(move || {
        let engine = Engine::of(&engine_version);
        // Chỉ dùng miếng vá có sẵn: giao diện dựng chúng trước rồi mới hỏi bản đồ da.
        let retouched = retouch::ensure(&photo, &paths, engine, baseline_ev, &ops, None);
        let name = retouch::layered_name(&develop::cache_name(&photo, engine), &retouched.tag);
        skin::ensure(&photo, &paths, engine, baseline_ev, faces, &retouched, &service).map(|map| (map, name))
    })
    .await
    .map_err(|e| e.to_string())??;
    if map.is_neutral() {
        return Ok(None);
    }
    let server = state.frame_server().await?;
    let face = |f: &pa_color::SkinFace| SkinFaceReply { at: f.at, size: f.size };
    Ok(Some(SkinMapReply {
        map: server.skin_link(&catalog.paths().skin, &name, &map),
        faces: map.faces().iter().map(face).collect(),
    }))
}

/// Mask người của một ảnh; khớp kiểu `PersonMaskReply` ở `modules/develop/types`.
#[derive(Debug, Serialize)]
pub struct PersonMaskReply {
    /// Nơi tải mask (`R8`, 255 = người), tải được một lần.
    pub mask: ArrayLink,
    /// Trong ảnh có người. Không có ai thì mask gần như trống: Nền là cả ảnh.
    pub found: bool,
}

/// Dưới mức này (phần diện tích ảnh) coi như không có ai: chỉ là vài điểm model nhìn nhầm.
const NO_ONE: f32 = 0.001;

/// Chuẩn bị mask người của một ảnh, cho phần chỉnh riêng Người và Nền. Lần đầu mất một tới vài giây, cộng vài giây nếu AI
/// chưa chạy; sau đó đọc từ cache.
///
/// - `engine_version`, `ops`: như [`develop_skin_map`].
///
/// # Errors
/// Không đọc được file gốc, thiếu model tách người, hoặc AI không chạy được; hiện được cho người dùng.
#[tauri::command]
pub async fn develop_person_mask(
    state: State<'_, AppState>,
    photo_id: PhotoId,
    engine_version: String,
    ops: Vec<RetouchOp>,
) -> Result<PersonMaskReply, String> {
    let catalog = state.catalog().await?;
    let photo = catalog.photo(photo_id).await.map_err(|e| e.to_string())?;
    let known = baseline::fill(&catalog, std::slice::from_ref(&photo), baseline::Depth::Full).await?;
    let baseline_ev = known.get(&photo).unwrap_or(pa_color::NOMINAL_BASELINE_EV);
    let faces = ai::photo_analysis(&catalog, photo_id).await?.faces;
    let (service, paths) = (state.ai(), catalog.paths().clone());
    service.allow_retry();
    let mask = tokio::task::spawn_blocking(move || {
        let engine = Engine::of(&engine_version);
        let retouched = retouch::ensure(&photo, &paths, engine, baseline_ev, &ops, None);
        person::ensure(
            &photo,
            &paths,
            engine,
            baseline_ev,
            faces.as_deref(),
            &retouched,
            &service,
        )
    })
    .await
    .map_err(|e| e.to_string())??;
    let found = pa_retouch::person_share(&mask) >= NO_ONE;
    let server = state.frame_server().await?;
    let (width, height) = (mask.width() as u32, mask.height() as u32);
    Ok(PersonMaskReply {
        mask: server.put_blob(width, height, mask.data().to_vec()),
        found,
    })
}

/// Ảnh đang mở sau khi xoá các vật và bóp eo; khớp kiểu `RetouchReply` ở `modules/develop/types`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RetouchReply {
    /// Các vùng của ảnh làm việc đã thay đổi.
    pub regions: Vec<Region>,
    /// `RGBA16F` của mọi vùng khi chưa xoá, rồi của mọi vùng sau khi xoá; `None` khi không có vùng nào.
    pub pixels: Option<ArrayLink>,
    /// Mask Highlights / Shadows của ảnh đã xoá, `RG32F`.
    pub mask: Option<ArrayLink>,
    /// Lần xoá không dựng được; những lần đứng sau nó cũng chưa có trong kết quả.
    pub failed: Option<retouch::Failure>,
    /// Vị trí những lần bóp eo có mép người không rõ, nên xem kỹ.
    pub unclear: Vec<usize>,
}

/// Áp các phép sửa `ops` (xoá vật thể, bóp eo) lên ảnh đang mở và trả các vùng phải vẽ lại. Mỗi vùng mới mất khoảng một tới vài giây, lần
/// đầu cộng thêm thời gian nạp model; vùng đã xoá trước đó đọc từ cache.
///
/// - `engine_version`: của recipe sắp vẽ, như [`develop_prepare_frame`].
/// - `cached_only`: chỉ lấy những gì có sẵn, không chờ AI (dùng lúc mở ảnh); thiếu thì báo ở `failed`.
///
/// # Errors
/// Không đọc được file gốc hoặc catalog. Lỗi của AI nằm ở `failed`, để những vật đã xoá được vẫn hiện.
#[tauri::command]
pub async fn develop_retouch(
    state: State<'_, AppState>,
    photo_id: PhotoId,
    engine_version: String,
    ops: Vec<RetouchOp>,
    cached_only: bool,
) -> Result<RetouchReply, String> {
    let catalog = state.catalog().await?;
    let photo = catalog.photo(photo_id).await.map_err(|e| e.to_string())?;
    let known = baseline::fill(&catalog, std::slice::from_ref(&photo), baseline::Depth::Full).await?;
    let baseline_ev = known.get(&photo).unwrap_or(pa_color::NOMINAL_BASELINE_EV);
    let (service, paths) = (state.ai(), catalog.paths().clone());
    if !cached_only {
        // Người dùng có thể vừa bổ sung model rồi bấm Thử lại.
        service.allow_retry();
    }
    let server = state.frame_server().await?.clone();
    let reply = tokio::task::spawn_blocking(move || {
        let engine = Engine::of(&engine_version);
        let ai = (!cached_only).then_some(&*service);
        let Retouched {
            patches,
            failed,
            unclear,
            ..
        } = retouch::ensure(&photo, &paths, engine, baseline_ev, &ops, ai);
        if patches.is_empty() {
            return Ok(RetouchReply {
                regions: Vec::new(),
                pixels: None,
                mask: None,
                failed,
                unclear,
            });
        }
        let read = |frame: &develop::WorkingFrame| FramePatches::new(frame, &patches);
        let shown = match server.with_frame(&develop::cache_name(&photo, engine), read) {
            Some(shown) => shown,
            None => read(&develop::prepare_working_frame(&photo, &paths, engine)?),
        };
        let mask = &shown.mask;
        Ok::<_, String>(RetouchReply {
            mask: Some(server.put_blob(mask.width as u32, mask.height as u32, mask.to_le_bytes())),
            pixels: Some(server.put_blob((shown.pixels.len() / 8) as u32, 1, shown.pixels)),
            regions: shown.regions,
            failed,
            unclear,
        })
    })
    .await
    .map_err(|e| e.to_string())?;
    if !cached_only {
        tokio::spawn(retouch::release_when_idle());
    }
    reply
}

/// Nạp sẵn ảnh cỡ gốc và model để lần xoá vật thể đầu tiên không phải chờ. Trả khi nạp xong.
///
/// - `engine_version`: của recipe sắp vẽ, như [`develop_prepare_frame`].
///
/// # Errors
/// Lỗi catalog. Không nạp được thì chỉ ghi log: lần xoá thật sẽ báo.
#[tauri::command]
pub async fn develop_retouch_prepare(
    state: State<'_, AppState>,
    photo_id: PhotoId,
    engine_version: String,
) -> Result<(), String> {
    let photo = state
        .catalog()
        .await?
        .photo(photo_id)
        .await
        .map_err(|e| e.to_string())?;
    let service = state.ai();
    tokio::task::spawn_blocking(move || retouch::warm_up(&photo, Engine::of(&engine_version), &service))
        .await
        .map_err(|e| e.to_string())?;
    tokio::spawn(retouch::release_when_idle());
    Ok(())
}

/// Recipe đã lưu của các ảnh, theo đúng thứ tự của `photo_ids` (`None` với ảnh chưa chỉnh).
#[tauri::command]
pub async fn develop_get_recipes(
    state: State<'_, AppState>,
    photo_ids: Vec<PhotoId>,
) -> Result<Vec<Option<StoredRecipe>>, String> {
    let catalog = state.catalog().await?;
    let mut found = catalog.recipes_of(&photo_ids).await.map_err(|e| e.to_string())?;
    Ok(photo_ids.iter().map(|id| found.remove(id)).collect())
}

/// Lưu recipe chỉnh sửa và ghi thêm một mục lịch sử vào `pa-catalog`; ghi lại sidecar nếu dự án
/// bật tự ghi (lỗi sidecar chỉ log, không làm hỏng việc lưu).
///
/// # Errors
/// Recipe không đọc được, ảnh không tồn tại, hoặc lỗi catalog.
#[tauri::command]
pub async fn develop_save_recipe(
    state: State<'_, AppState>,
    photo_id: PhotoId,
    recipe: serde_json::Value,
    label: String,
) -> Result<i64, String> {
    let catalog = state.catalog().await?;
    // Recipe giữ engine của chính nó: ảnh của dự án cũ chỉnh tiếp vẫn vẽ bằng engine cũ.
    let engine = EditRecipe::deserialize(&recipe)
        .map_err(|e| e.to_string())?
        .engine_version;
    let seq = catalog
        .save_recipe(photo_id, i64::from(SCHEMA_VERSION), &engine, &recipe, &label)
        .await
        .map_err(|e| e.to_string())?;
    sidecar::auto_write(&catalog, &[photo_id]).await;
    Ok(seq)
}

/// Ghi recipe của các ảnh đang chỉnh cùng ảnh đang mở, trong một giao dịch ([`batch_edit::save_followers`]).
#[tauri::command]
pub async fn develop_save_followers(state: State<'_, AppState>, photos: Vec<PhotoRecipe>) -> Result<(), String> {
    batch_edit::save_followers(&state.catalog().await?, photos).await
}

/// Những ảnh cùng cảnh với một ảnh, trừ ảnh đã loại; rỗng khi ảnh chưa thuộc cảnh nào.
#[tauri::command]
pub async fn develop_scene_photos(state: State<'_, AppState>, photo_id: PhotoId) -> Result<Vec<PhotoId>, String> {
    let catalog = state.catalog().await?;
    catalog.scene_members(photo_id).await.map_err(|e| e.to_string())
}

/// Số ảnh trong dự án còn dùng nền màu cũ (engine 1), để UI mời chuyển.
#[tauri::command]
pub async fn engine_status(state: State<'_, AppState>) -> Result<EngineStatus, String> {
    engine::status(&state.catalog().await?).await
}

/// Chuyển cả dự án sang nền màu mới (xem [`engine`]). Trả số ảnh đã đổi.
#[tauri::command]
pub async fn engine_upgrade(state: State<'_, AppState>) -> Result<usize, String> {
    engine::upgrade(&state.catalog().await?).await
}

/// Danh sách mục lịch sử chỉnh của một ảnh (cũ → mới).
#[tauri::command]
pub async fn develop_history(state: State<'_, AppState>, photo_id: PhotoId) -> Result<Vec<HistoryEntry>, String> {
    let catalog = state.catalog().await?;
    catalog.history(photo_id).await.map_err(|e| e.to_string())
}

/// Lấy nội dung recipe tại một mốc lịch sử `seq`.
#[tauri::command]
pub async fn develop_load_history(
    state: State<'_, AppState>,
    photo_id: PhotoId,
    seq: i64,
) -> Result<serde_json::Value, String> {
    let catalog = state.catalog().await?;
    catalog.history_recipe(photo_id, seq).await.map_err(|e| e.to_string())
}

/// Đổi LUT đã đọc sang dữ liệu gửi UI (mảng float phẳng, R nhanh nhất).
fn to_loaded(hash: String, name: String, lut: Lut3D) -> LoadedCubeLut {
    let mut flat = Vec::with_capacity(lut.data.len() * 3);
    for rgb in lut.data {
        flat.extend_from_slice(&rgb);
    }
    LoadedCubeLut {
        hash,
        name,
        size: lut.size,
        data: flat,
    }
}

/// Mở hộp thoại chọn file `.cube`, nhập vào kho LUT của dự án (`luts::import_cube`) và trả dữ
/// liệu LUT 3D cho GPU kèm hash `sha256:<hex>` để ghi vào `lut_ref`.
#[tauri::command]
pub async fn develop_pick_cube_lut(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<LoadedCubeLut>, String> {
    let root = state.catalog().await?.paths().root.clone();
    let picked = tokio::task::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_title("Chọn file LUT 3D (.cube)")
            .add_filter("3D LUT", &["cube"])
            .blocking_pick_file()
            .map(|p| PathBuf::from(p.to_string()))
    })
    .await
    .map_err(|e| e.to_string())?;

    let Some(path) = picked else {
        return Ok(None);
    };

    tokio::task::spawn_blocking(move || {
        let (hash, lut) = luts::import_cube(&root, &path)?;
        let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("LUT").to_string();
        Ok(Some(to_loaded(hash, name, lut)))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Đọc một LUT trong kho của dự án theo `lut_ref.hash` để nạp lên GPU (mở ảnh, áp preset,
/// hoàn tác, dán recipe có LUT).
///
/// - `hash`: dạng `sha256:<hex>`.
/// - `name`: tên hiển thị lấy từ `lut_ref.name`, trả lại nguyên vẹn.
///
/// # Errors
/// Hash sai định dạng (recipe cũ `local:<tên>`) hoặc LUT không có trong kho.
#[tauri::command]
pub async fn develop_load_lut(state: State<'_, AppState>, hash: String, name: String) -> Result<LoadedCubeLut, String> {
    let root = state.catalog().await?.paths().root.clone();
    tokio::task::spawn_blocking(move || {
        let lut = luts::load_lut(&root, &hash)?;
        Ok(to_loaded(hash, name, lut))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Liệt kê toàn bộ preset đã lưu trong dự án đang mở.
#[tauri::command]
pub async fn presets_list(state: State<'_, AppState>) -> Result<Vec<PresetItem>, String> {
    let catalog = state.catalog().await?;
    let root = catalog.paths().root.clone();
    tokio::task::spawn_blocking(move || presets::list_presets(&root))
        .await
        .map_err(|e| e.to_string())?
}

/// Lưu một preset mới vào thư mục dự án hiện tại.
#[tauri::command]
pub async fn presets_save(
    state: State<'_, AppState>,
    name: String,
    include_wb_exposure: bool,
    recipe: EditRecipe,
) -> Result<PresetItem, String> {
    let catalog = state.catalog().await?;
    let root = catalog.paths().root.clone();
    tokio::task::spawn_blocking(move || presets::save_preset(&root, &name, include_wb_exposure, recipe))
        .await
        .map_err(|e| e.to_string())?
}

/// Xoá một preset theo `id`.
#[tauri::command]
pub async fn presets_delete(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let catalog = state.catalog().await?;
    let root = catalog.paths().root.clone();
    tokio::task::spawn_blocking(move || presets::delete_preset(&root, &id))
        .await
        .map_err(|e| e.to_string())?
}

/// Áp một preset cho nhiều ảnh theo quy tắc 05 §3. Hoàn tác bằng [`batch_edit_undo`].
#[tauri::command]
pub async fn presets_apply(
    state: State<'_, AppState>,
    photo_ids: Vec<PhotoId>,
    id: String,
) -> Result<BatchEditResult, String> {
    presets::apply(&state.catalog().await?, &photo_ids, &id).await
}

/// Xuất file sidecar `<ảnh>.pa.json` bên cạnh file RAW gốc (không đụng file gốc).
#[tauri::command]
pub async fn develop_write_sidecar(state: State<'_, AppState>, photo_id: PhotoId) -> Result<String, String> {
    let catalog = state.catalog().await?;
    sidecar::write_sidecar(&catalog, photo_id).await
}

/// Mở hộp thoại chọn 1 hoặc nhiều file preset Lightroom (`.xmp`) hoặc cả thư mục `.xmp`
/// và nhập vào dự án hiện tại; `None` khi đóng hộp thoại mà không chọn gì. Trừ khi tắt bằng `PA_PRESET_UPLOAD=0`, các
/// file đã nhập được gửi lên server ở nền (`crate::preset_upload`).
#[tauri::command]
pub async fn presets_import_xmp(
    app: AppHandle,
    state: State<'_, AppState>,
    folder_mode: bool,
) -> Result<Option<XmpImport>, String> {
    let catalog = state.catalog().await?;
    let root = catalog.paths().root.clone();
    let upload_app = app.clone();

    let paths: Vec<PathBuf> = tokio::task::spawn_blocking(move || {
        if folder_mode {
            app.dialog()
                .file()
                .set_title("Chọn thư mục chứa preset Lightroom (.xmp)")
                .blocking_pick_folder()
                .map(|p| vec![PathBuf::from(p.to_string())])
                .unwrap_or_default()
        } else {
            app.dialog()
                .file()
                .set_title("Chọn file preset Lightroom (.xmp)")
                .add_filter("Lightroom Preset", &["xmp"])
                .blocking_pick_files()
                .map(|list| list.into_iter().map(|p| PathBuf::from(p.to_string())).collect())
                .unwrap_or_default()
        }
    })
    .await
    .map_err(|e| e.to_string())?;

    if paths.is_empty() {
        return Ok(None);
    }

    let imported = tokio::task::spawn_blocking(move || presets::import_xmp_paths(&root, &paths))
        .await
        .map_err(|e| e.to_string())??;
    preset_upload::spawn_if_enabled(upload_app, imported.files.clone());
    Ok(Some(imported))
}

/// Xếp một lô xuất ảnh hàng loạt (mỗi ảnh một job `pa-render` trên `pa-jobs`). Trả id lô.
/// `by_ceremony`: chia ảnh vào thư mục con theo phần lễ.
/// Điền `profile.metadata.software` = tên + phiên bản app (từ `package_info`, ADR-11).
#[tauri::command]
pub async fn export_start_batch(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    photo_ids: Vec<PhotoId>,
    dest_dir: String,
    mut profile: ExportProfile,
    by_ceremony: bool,
) -> Result<i64, String> {
    // Thẻ EXIF `Software`: tên sản phẩm lấy từ cấu hình thương hiệu (ADR-11), không viết cứng.
    let info = app.package_info();
    profile.metadata.software = format!("{} {}", info.name, info.version);
    if photo_ids.is_empty() {
        return Err("Chưa có ảnh nào để xuất".to_string());
    }
    if dest_dir.trim().is_empty() {
        return Err("Chưa chọn thư mục xuất".to_string());
    }
    let (catalog, runner) = state.catalog_and_runner().await?;
    let group = export::enqueue_export_batch(&runner, &catalog, photo_ids, dest_dir, profile, by_ceremony).await?;
    Ok(group.0)
}

/// Các thư mục con sẽ có khi xuất `photo_ids` chia theo phần lễ, kèm số ảnh. Chỉ đọc, không tạo thư mục nào.
#[tauri::command]
pub async fn export_ceremony_folders(
    state: State<'_, AppState>,
    photo_ids: Vec<PhotoId>,
) -> Result<Vec<CeremonyFolder>, String> {
    let catalog = state.catalog().await?;
    ceremony::folder_preview(&catalog, &photo_ids).await
}

/// Soát bộ ảnh khớp `filter` trước khi giao: ảnh lệch cảnh, ảnh gần trùng, và (khi `check_collections`) ảnh khách
/// chọn bị thiếu. Chỉ đọc, không sửa ảnh nào.
#[tauri::command]
pub async fn delivery_check(
    state: State<'_, AppState>,
    filter: PhotoFilter,
    check_collections: bool,
) -> Result<DeliveryReport, String> {
    let catalog = state.catalog().await?;
    delivery::check(&catalog, state.frame_server().await?, &filter, check_collections).await
}

/// Đánh dấu một mục soát lỗi là "cố ý" để lần sau không báo lại.
#[tauri::command]
pub async fn delivery_ignore(state: State<'_, AppState>, finding: IgnoredFinding) -> Result<(), String> {
    let catalog = state.catalog().await?;
    delivery::ignore(&catalog, &finding).await
}

/// Bỏ mọi dấu "cố ý" của dự án; trả số dấu đã bỏ.
#[tauri::command]
pub async fn delivery_restore(state: State<'_, AppState>) -> Result<u64, String> {
    let catalog = state.catalog().await?;
    catalog.clear_delivery_exceptions().await.map_err(|e| e.to_string())
}

/// Tạm dừng một lô xuất (ảnh đang render chạy nốt, ảnh còn lại chờ). Bền qua lần mở app.
#[tauri::command]
pub async fn export_pause(state: State<'_, AppState>, batch_id: i64) -> Result<(), String> {
    let (_catalog, runner) = state.catalog_and_runner().await?;
    runner
        .pause_group(JobGroupId(batch_id))
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Chạy tiếp một lô xuất đã tạm dừng.
#[tauri::command]
pub async fn export_resume(state: State<'_, AppState>, batch_id: i64) -> Result<(), String> {
    let (_catalog, runner) = state.catalog_and_runner().await?;
    runner
        .resume_group(JobGroupId(batch_id))
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Huỷ một lô xuất: ảnh chưa xuất bị huỷ, ảnh đang render dừng ở lần kiểm tra kế tiếp. File đã
/// xuất được giữ nguyên.
#[tauri::command]
pub async fn export_cancel(state: State<'_, AppState>, batch_id: i64) -> Result<(), String> {
    let (_catalog, runner) = state.catalog_and_runner().await?;
    runner
        .cancel_group(JobGroupId(batch_id))
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Xếp lại các ảnh lỗi của một lô (vd. sau khi chọn lại LUT bị thiếu). Trả số ảnh.
#[tauri::command]
pub async fn export_retry_failed(state: State<'_, AppState>, batch_id: i64) -> Result<u64, String> {
    let (_catalog, runner) = state.catalog_and_runner().await?;
    runner
        .retry_failed_in_group(JobGroupId(batch_id))
        .await
        .map_err(|e| e.to_string())
}

/// Báo cáo các lô xuất gần nhất (tối đa 20), mới nhất trước.
#[tauri::command]
pub async fn export_batches(state: State<'_, AppState>) -> Result<Vec<ExportBatchReport>, String> {
    let catalog = state.catalog().await?;
    export::list_export_batches(&catalog, 20).await
}

/// Xoá các lô đã kết thúc khỏi lịch sử xuất (không xoá file đã xuất). Trả số lô đã xoá.
#[tauri::command]
pub async fn export_clear_finished(state: State<'_, AppState>) -> Result<usize, String> {
    let catalog = state.catalog().await?;
    export::clear_finished_batches(&catalog).await
}

/// Trạng thái AI: GPU đang dùng, model đã nạp, các lần worker sập (không khởi động AI).
#[tauri::command(async)]
pub fn ai_status(state: State<'_, AppState>) -> AiStatus {
    state.ai().status()
}

/// Bỏ worker hiện tại, lỗi khởi động đã giữ và danh sách GPU bị chặn; job phân tích kế tiếp khởi
/// động AI lại từ đầu (thử lại cả GPU từng làm sập worker).
#[tauri::command(async)]
pub fn ai_restart(state: State<'_, AppState>) {
    let ai = state.ai();
    ai.clear_blocklist();
    ai.restart();
}

/// Xếp hàng phân tích AI mọi ảnh của dự án còn thiếu kết quả (mặt, embedding, độ nét).
#[tauri::command]
pub async fn analysis_start(state: State<'_, AppState>) -> Result<AnalysisStarted, String> {
    let (catalog, runner) = state.catalog_and_runner().await?;
    state.ai().allow_retry();
    ai::enqueue_missing(&catalog, &runner).await
}

/// Dừng phân tích: huỷ ảnh đang chờ, giữ kết quả đã có.
#[tauri::command]
pub async fn analysis_cancel(state: State<'_, AppState>) -> Result<(), String> {
    let (catalog, runner) = state.catalog_and_runner().await?;
    ai::cancel_all(&catalog, &runner).await
}

/// Tiến độ phân tích của dự án: đã xong, tổng, đang chờ, lỗi.
#[tauri::command]
pub async fn analysis_progress(state: State<'_, AppState>) -> Result<AnalysisProgress, String> {
    let catalog = state.catalog().await?;
    ai::progress(&catalog).await
}

/// Kết quả phân tích của một ảnh (mặt + chỉ số chất lượng), rỗng nếu chưa phân tích.
#[tauri::command]
pub async fn analysis_photo(state: State<'_, AppState>, photo_id: i64) -> Result<PhotoAnalysisView, String> {
    let catalog = state.catalog().await?;
    ai::photo_analysis(&catalog, PhotoId(photo_id)).await
}

/// Lọc tự động: gom nhóm chụp liên tiếp, chấm điểm và áp đề xuất Pick/Reject cho các ảnh đã phân
/// tích. `strictness` 0..1 (0,5 = mặc định).
#[tauri::command]
pub async fn culling_run(state: State<'_, AppState>, strictness: f32) -> Result<CullingSummary, String> {
    let catalog = state.catalog().await?;
    culling::run(&catalog, strictness).await
}

/// Gỡ mọi cờ do AI đặt, giữ điểm và nhóm. Trả số ảnh bị gỡ cờ.
#[tauri::command]
pub async fn culling_clear(state: State<'_, AppState>) -> Result<u64, String> {
    let catalog = state.catalog().await?;
    catalog.clear_ai_flags().await.map_err(|e| e.to_string())
}

/// Điểm, đề xuất và nhóm của mọi ảnh đã chấm, kèm độ nghiêm đang dùng.
#[tauri::command]
pub async fn culling_overview(state: State<'_, AppState>) -> Result<CullingOverview, String> {
    let catalog = state.catalog().await?;
    culling::overview(&catalog).await
}

/// Ảnh của một nhóm chụp liên tiếp, theo thứ tự chụp.
#[tauri::command]
pub async fn culling_burst(state: State<'_, AppState>, burst_id: i64) -> Result<BurstView, String> {
    let catalog = state.catalog().await?;
    culling::burst(&catalog, burst_id).await
}

/// Xếp hàng đo mọi ảnh chưa đo cho Smart Normalize (mở từng RAW một lần, chạy nền).
#[tauri::command]
pub async fn normalize_measure_start(state: State<'_, AppState>) -> Result<MeasureStarted, String> {
    let (catalog, runner) = state.catalog_and_runner().await?;
    measure::enqueue_missing(&catalog, &runner).await
}

/// Dừng đo: huỷ ảnh đang chờ, giữ số đo đã có.
#[tauri::command]
pub async fn normalize_measure_cancel(state: State<'_, AppState>) -> Result<(), String> {
    let (catalog, runner) = state.catalog_and_runner().await?;
    job_groups::cancel(&catalog, &runner, measure::GROUP_MEASURE).await
}

/// Tiến độ đo ảnh, và số ảnh đã nhận diện mặt.
#[tauri::command]
pub async fn normalize_measure_progress(state: State<'_, AppState>) -> Result<MeasureProgress, String> {
    let catalog = state.catalog().await?;
    measure::progress(&catalog).await
}

/// Thiết lập cân và mọi cảnh hiện có.
#[tauri::command]
pub async fn normalize_overview(state: State<'_, AppState>) -> Result<NormalizeOverview, String> {
    let catalog = state.catalog().await?;
    normalize::overview(&catalog, state.frame_server().await?).await
}

/// Ảnh của một cảnh theo thứ tự chụp, kèm recipe, URL ảnh đo và phần chỉnh đang áp cho cảnh.
#[tauri::command]
pub async fn normalize_scene(state: State<'_, AppState>, scene_id: i64) -> Result<ScenePhotos, String> {
    let catalog = state.catalog().await?;
    normalize::scene_photos(&catalog, state.frame_server().await?, scene_id).await
}

/// Cân cả dự án theo cảnh từ số đo đã có; cảnh đã khoá giữ nguyên.
#[tauri::command]
pub async fn normalize_run(state: State<'_, AppState>) -> Result<NormalizeSummary, String> {
    let catalog = state.catalog().await?;
    normalize::run(&catalog).await
}

/// Đổi độ sáng da, độ ấm và độ mạnh của dự án, áp ngay lên các cảnh đang có.
#[tauri::command]
pub async fn normalize_settings_set(state: State<'_, AppState>, settings: NormalizeSettings) -> Result<(), String> {
    let catalog = state.catalog().await?;
    normalize::set_settings(&catalog, settings).await
}

/// Lấy da của một ảnh, đúng như đang hiện ra, làm màu da chuẩn rồi cân mọi cảnh chưa khoá theo.
#[tauri::command]
pub async fn normalize_reference_set(
    state: State<'_, AppState>,
    photo_id: PhotoId,
) -> Result<ReferenceSummary, String> {
    let catalog = state.catalog().await?;
    normalize::set_reference(&catalog, photo_id).await
}

/// Bỏ ảnh màu da chuẩn, trả mục tiêu về như trước khi chọn.
#[tauri::command]
pub async fn normalize_reference_clear(state: State<'_, AppState>) -> Result<(), String> {
    let catalog = state.catalog().await?;
    normalize::clear_reference(&catalog).await
}

/// Chỉnh phơi sáng, độ ấm, tint của cả cảnh, hoặc khoá / mở khoá.
#[tauri::command]
pub async fn normalize_scene_update(
    state: State<'_, AppState>,
    scene_id: i64,
    patch: ScenePatch,
) -> Result<(), String> {
    let catalog = state.catalog().await?;
    normalize::update_scene(&catalog, scene_id, patch).await
}

/// Gom các ảnh thành một cảnh riêng (tách, gộp hoặc rút ảnh ra). Trả id cảnh mới.
#[tauri::command]
pub async fn normalize_regroup(state: State<'_, AppState>, photo_ids: Vec<PhotoId>) -> Result<i64, String> {
    let catalog = state.catalog().await?;
    normalize::regroup(&catalog, &photo_ids).await
}

/// Danh sách phần lễ, số ảnh từng phần, và phần của từng cảnh.
#[tauri::command]
pub async fn ceremony_overview(state: State<'_, AppState>) -> Result<CeremonyOverview, String> {
    let catalog = state.catalog().await?;
    ceremony::overview(&catalog).await
}

/// Đặt phần lễ cho mọi ảnh của một cảnh; `ceremony_id = None` là bỏ.
#[tauri::command]
pub async fn ceremony_assign(
    state: State<'_, AppState>,
    scene_id: i64,
    ceremony_id: Option<String>,
) -> Result<(), String> {
    let catalog = state.catalog().await?;
    ceremony::assign(&catalog, scene_id, ceremony_id.as_deref()).await
}

/// Thay danh sách phần lễ của dự án; phần có `id` rỗng là phần mới.
#[tauri::command]
pub async fn ceremony_save_list(state: State<'_, AppState>, items: Vec<Ceremony>) -> Result<(), String> {
    let catalog = state.catalog().await?;
    ceremony::save_list(&catalog, items).await
}

/// Bỏ mọi cảnh, đưa mọi ảnh về chưa cân. Chỉnh tay giữ nguyên.
#[tauri::command]
pub async fn normalize_clear(state: State<'_, AppState>) -> Result<(), String> {
    let catalog = state.catalog().await?;
    normalize::clear(&catalog).await
}

/// Áp phơi sáng, nhiệt độ màu và tint chỉnh tay của một ảnh cho cả cảnh. Trả recipe mới của ảnh.
#[tauri::command]
pub async fn normalize_apply_from_photo(state: State<'_, AppState>, photo_id: PhotoId) -> Result<EditRecipe, String> {
    let catalog = state.catalog().await?;
    normalize::apply_from_photo(&catalog, photo_id).await
}

/// Mang các phần chỉnh sửa `parts` của một ảnh sang nhiều ảnh, trong một giao dịch. `label` ghi vào lịch sử của từng ảnh.
#[tauri::command]
pub async fn batch_edit_apply(
    state: State<'_, AppState>,
    photo_ids: Vec<PhotoId>,
    source: EditSource,
    parts: Vec<EditPart>,
    label: String,
) -> Result<BatchEditResult, String> {
    batch_edit::apply(&state.catalog().await?, &photo_ids, &source, &parts, &label).await
}

/// Trả các ảnh của một lượt áp về như trước lượt đó.
#[tauri::command]
pub async fn batch_edit_undo(state: State<'_, AppState>, batch_id: i64) -> Result<BatchEditUndone, String> {
    batch_edit::undo(&state.catalog().await?, JobGroupId(batch_id)).await
}

/// Các lượt áp chỉnh sửa gần nhất, mới nhất trước.
#[tauri::command]
pub async fn batch_edit_reports(state: State<'_, AppState>) -> Result<Vec<BatchEditReport>, String> {
    batch_edit::reports(&state.catalog().await?).await
}

/// Những ảnh có thể áp mức da (cùng cảnh với `photo_id`, ảnh Giữ, cả dự án) và mức hiện có của chúng.
#[tauri::command]
pub async fn skin_batch_targets(state: State<'_, AppState>, photo_id: Option<PhotoId>) -> Result<SkinTargets, String> {
    skin_batch::targets(&state.catalog().await?, photo_id).await
}

/// Đặt mức da cho nhiều ảnh rồi dựng sẵn bản đồ da ở nền. Trả `null` khi mọi ảnh đã đúng mức đó.
#[tauri::command]
pub async fn skin_batch_apply(
    state: State<'_, AppState>,
    photo_ids: Vec<PhotoId>,
    skin: SkinLevel,
) -> Result<Option<SkinBatchReport>, String> {
    let (catalog, runner) = state.catalog_and_runner().await?;
    state.ai().allow_retry();
    skin_batch::apply(&catalog, &runner, &photo_ids, skin).await
}

/// Trả các ảnh của một lượt áp về mức da trước đó. Trả số ảnh đã trả về.
#[tauri::command]
pub async fn skin_batch_undo(state: State<'_, AppState>, batch_id: i64) -> Result<usize, String> {
    let (catalog, runner) = state.catalog_and_runner().await?;
    skin_batch::undo(&catalog, &runner, JobGroupId(batch_id)).await
}

/// Dừng dựng sẵn bản đồ da của một lượt áp; mức da đã áp giữ nguyên.
#[tauri::command]
pub async fn skin_batch_cancel(state: State<'_, AppState>, batch_id: i64) -> Result<(), String> {
    let (_catalog, runner) = state.catalog_and_runner().await?;
    let cancelled = runner.cancel_group(JobGroupId(batch_id)).await;
    cancelled.map(|_| ()).map_err(|e| e.to_string())
}

/// Dựng lại bản đồ da của những ảnh bị lỗi trong một lượt áp. Trả số ảnh.
#[tauri::command]
pub async fn skin_batch_retry(state: State<'_, AppState>, batch_id: i64) -> Result<u64, String> {
    let (_catalog, runner) = state.catalog_and_runner().await?;
    // Người dùng có thể vừa bổ sung model rồi bấm Thử lại.
    state.ai().allow_retry();
    let retried = runner.retry_failed_in_group(JobGroupId(batch_id)).await;
    retried.map_err(|e| e.to_string())
}

/// Các lượt áp mức da gần nhất, mới nhất trước.
#[tauri::command]
pub async fn skin_batch_reports(state: State<'_, AppState>) -> Result<Vec<SkinBatchReport>, String> {
    skin_batch::reports(&state.catalog().await?).await
}

/// Tiến độ nhận diện khuôn mặt của dự án (phục vụ tìm một người ở mọi ảnh).
#[tauri::command]
pub async fn people_status(state: State<'_, AppState>, photo_id: PhotoId) -> Result<PeopleStatus, String> {
    people::status(&state.catalog().await?, photo_id).await
}

/// Nhận diện khuôn mặt các ảnh chưa làm, gồm cả ảnh `photo_id` đang mở. Trả số ảnh đã xếp hàng.
#[tauri::command]
pub async fn people_identify(state: State<'_, AppState>, photo_id: PhotoId) -> Result<usize, String> {
    let (catalog, runner) = state.catalog_and_runner().await?;
    // Người dùng có thể vừa bổ sung model rồi bấm Thử lại.
    state.ai().allow_retry();
    people::identify(&catalog, &runner, photo_id).await
}

/// Dừng nhận diện khuôn mặt; phần đã xong được giữ.
#[tauri::command]
pub async fn people_stop(state: State<'_, AppState>) -> Result<(), String> {
    let (catalog, runner) = state.catalog_and_runner().await?;
    people::stop(&catalog, &runner).await
}

/// Tìm mọi khuôn mặt của một người trong dự án.
#[tauri::command]
pub async fn people_find(state: State<'_, AppState>, of: FaceAt) -> Result<PersonFound, String> {
    people::find(&state.catalog().await?, of).await
}

/// Đặt mức da riêng cho một người ở nhiều ảnh, và nhớ những khuôn mặt đã chọn hoặc bỏ ra. Trả `null` khi mọi khuôn mặt đã
/// đúng mức đó. Hoàn tác bằng [`skin_batch_undo`].
#[tauri::command]
pub async fn people_apply(
    state: State<'_, AppState>,
    of: FaceAt,
    faces: Vec<FaceAt>,
    not: Vec<FaceAt>,
    skin: SkinLevel,
) -> Result<Option<SkinBatchReport>, String> {
    let (catalog, runner) = state.catalog_and_runner().await?;
    state.ai().allow_retry();
    people::apply(&catalog, &runner, of, &faces, &not, skin).await
}

/// Xoá mọi dữ liệu nhận diện khuôn mặt của dự án; mức da đã áp giữ nguyên.
#[tauri::command]
pub async fn people_forget(state: State<'_, AppState>) -> Result<(), String> {
    let (catalog, runner) = state.catalog_and_runner().await?;
    people::forget(&catalog, &runner).await
}
