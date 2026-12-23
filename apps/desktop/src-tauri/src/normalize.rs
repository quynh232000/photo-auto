//! Smart Normalize trong app desktop (02-domain W3; 05 §5; ADR-07): đọc số đo từ catalog, chạy
//! `pa-normalize`, rồi ghi cảnh và `recipe.normalize` của từng ảnh.
//!
//! Ba phần được giữ riêng để chỉnh lại hay cân lại không bao giờ cộng dồn sai:
//! - `scene_photo`: giá trị **máy tính** cho từng ảnh;
//! - `scene.user_*`: phần **người dùng chỉnh cho cả cảnh**;
//! - `recipe.normalize`: tổng của hai phần trên ([`combine`]), là thứ mà preview và bản xuất đọc.
//!
//! Chỉnh tay từng ảnh (`recipe.basic`) không bị đụng tới, trừ khi người dùng yêu cầu chuyển nó thành
//! phần chỉnh của cả cảnh ([`apply_from_photo`]).
//!
//! | Thao tác | Cảnh chưa khoá | Cảnh đã khoá |
//! |---|---|---|
//! | [`run`] (cân lại) | chia lại từ đầu, bỏ phần chỉnh | giữ nguyên |
//! | [`set_settings`] (đổi mục tiêu) | giữ ảnh và phần chỉnh, tính lại giá trị | giữ nguyên |
//! | [`set_settings`] (đổi độ mạnh) | áp | áp |
//!
//! Chỉnh hoặc chia lại một cảnh bằng tay thì cảnh đó tự khoá, để lần cân sau không xoá công của người
//! dùng.
//!
//! Chạy ngay trong lệnh, không qua hàng đợi: bước giải mất ~10 ms cho 350 ảnh (đo trên i5-10300H), còn
//! lại là đọc và ghi catalog.

use crate::ai::KIND_EMBEDDING;
use crate::frame_server::{FrameServer, ProxyLinks};
use crate::measure;
use crate::sidecar;
use pa_ai::{CLIP_VIT_B32, from_f16_bytes};
use pa_catalog::{Catalog, Flag, NewRecipe, Photo, PhotoFilter, PhotoId, Scene, ScenePhoto};
use pa_color::{ENGINE_VERSION, EditRecipe, NEUTRAL_TEMP_RANGE, NormalizeAdjust, SCHEMA_VERSION};
use pa_normalize::{Issue, NormalizeTarget, Normalizer, PhotoInput, SOLVER_REF, SceneDetail, SceneSolution, ev100};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Duration;
use tokio::sync::Mutex;

/// Khoá thiết lập dự án: [`NormalizeSettings`].
const SETTING: &str = "normalize.settings";
/// Nhãn mục lịch sử của ảnh.
const LABEL: &str = "Cân theo cảnh";
/// Các lần cân liền nhau trong khoảng này chung một mục lịch sử, để kéo thanh trượt không đẩy các mốc
/// chỉnh tay của người dùng ra xa.
const MERGE_WITHIN: Duration = Duration::from_secs(10 * 60);
/// Biên của phần chỉnh cho cả cảnh: EV, độ ấm (mired) và tint.
const USER_LIMITS: Offsets = Offsets {
    ev: 5.0,
    warmth: 150.0,
    tint: 150.0,
};
/// Độ mạnh nhỏ hơn mức này coi như đã tắt cân theo cảnh cho ảnh.
const MIN_STRENGTH: f32 = 0.05;

/// Các thao tác đọc-sửa-ghi trên cảnh chạy lần lượt: hai lệnh của UI chồng nhau không ghi đè nhau.
static LOCK: Mutex<()> = Mutex::const_new(());

/// Thiết lập cân của dự án.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NormalizeSettings {
    /// Độ sáng da và độ ấm mong muốn.
    #[serde(flatten)]
    pub target: NormalizeTarget,
    /// Độ mạnh mặc định (0..1): 0 = không chỉnh, 1 = theo đúng kết quả cân.
    pub strength: f32,
}

impl Default for NormalizeSettings {
    fn default() -> Self {
        Self {
            target: NormalizeTarget::default(),
            strength: 1.0,
        }
    }
}

/// Phần người dùng chỉnh cho cả cảnh.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Offsets {
    ev: f64,
    warmth: f64,
    tint: f64,
}

impl Offsets {
    const NONE: Self = Self {
        ev: 0.0,
        warmth: 0.0,
        tint: 0.0,
    };

    fn of(s: &Scene) -> Self {
        Self {
            ev: s.user_ev,
            warmth: s.user_warmth,
            tint: s.user_tint,
        }
    }

    fn set(self, s: &mut Scene) {
        let limit = USER_LIMITS;
        s.user_ev = self.ev.clamp(-limit.ev, limit.ev);
        s.user_warmth = self.warmth.clamp(-limit.warmth, limit.warmth);
        s.user_tint = self.tint.clamp(-limit.tint, limit.tint);
    }
}

/// Phần JSON của cột `scene.detail`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Report {
    /// Điều người duyệt nên để ý.
    issues: Vec<Issue>,
    /// Số liệu chẩn đoán của thuật toán.
    stats: SceneDetail,
    /// Ảnh đại diện: ảnh có mặt người lớn nhất, hoặc ảnh giữa cảnh.
    cover: PhotoId,
}

/// Một ảnh để vẽ trong lưới cảnh.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenePhotoView {
    /// Thông tin ảnh.
    pub photo: Photo,
    /// Recipe hiện tại (mặc định nếu ảnh chưa chỉnh gì).
    pub recipe: EditRecipe,
    /// URL ảnh đo và mask của nó.
    #[serde(flatten)]
    pub proxy: ProxyLinks,
}

/// Ảnh của một cảnh, cùng phần chỉnh của cảnh **đã nằm sẵn** trong recipe của chúng: khi người dùng
/// đang kéo thanh trượt, UI chỉ cộng thêm phần chênh so với đây.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenePhotos {
    /// Phơi sáng thêm cho cả cảnh (EV).
    pub user_ev: f64,
    /// Ấm (dương) hoặc lạnh thêm (mired).
    pub user_warmth: f64,
    /// Tint thêm.
    pub user_tint: f64,
    /// Ảnh theo thứ tự chụp.
    pub photos: Vec<ScenePhotoView>,
}

/// Một cảnh trong danh sách duyệt.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneView {
    /// Định danh.
    pub id: i64,
    /// Nhiệt độ màu của ánh sáng trong cảnh (Kelvin).
    pub kelvin: f64,
    /// Tint của ánh sáng: âm là ngả lục, dương là ngả hồng.
    pub light_tint: f64,
    /// Bù sáng trung vị (EV), chưa cộng phần người dùng chỉnh.
    pub ev: f64,
    /// Độ tin 0..1; dưới 0,5 nên duyệt bằng mắt.
    pub confidence: f64,
    /// Lý do độ tin bị hạ.
    pub issues: Vec<Issue>,
    /// Khoá: cân lại hay đổi mục tiêu không đụng tới.
    pub locked: bool,
    /// Người dùng chỉnh thêm phơi sáng (EV).
    pub user_ev: f64,
    /// Người dùng chỉnh ấm (dương) hoặc lạnh (mired).
    pub user_warmth: f64,
    /// Người dùng chỉnh tint.
    pub user_tint: f64,
    /// Số ảnh.
    pub count: usize,
    /// Dòng máy của ảnh đại diện.
    pub camera: String,
    /// Giờ chụp ảnh đầu (Unix giây).
    pub start: Option<i64>,
    /// Giờ chụp ảnh cuối (Unix giây).
    pub end: Option<i64>,
    /// Ảnh đại diện.
    pub cover: ScenePhotoView,
}

/// Kết quả cân hiện có của dự án.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NormalizeOverview {
    /// Thiết lập đang dùng.
    pub settings: NormalizeSettings,
    /// Các cảnh theo thứ tự chụp; rỗng khi chưa cân lần nào.
    pub scenes: Vec<SceneView>,
    /// Số ảnh không bị loại mà chưa thuộc cảnh nào: mới nhập, vừa bỏ cờ loại, hoặc không đo được.
    pub unassigned: usize,
}

/// Kết quả một lần cân.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NormalizeSummary {
    /// Số cảnh vừa tính (không kể cảnh đã khoá).
    pub scenes: usize,
    /// Số ảnh trong các cảnh đó.
    pub photos: usize,
    /// Số ảnh bị bỏ qua vì chưa đo được.
    pub skipped: usize,
}

/// Thay đổi người dùng muốn trên một cảnh; trường `None` giữ nguyên.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScenePatch {
    /// Phơi sáng thêm cho cả cảnh (EV).
    pub user_ev: Option<f64>,
    /// Ấm thêm (dương) hoặc lạnh đi (mired).
    pub user_warmth: Option<f64>,
    /// Tint thêm.
    pub user_tint: Option<f64>,
    /// Khoá hoặc mở khoá. Không đặt mà có chỉnh giá trị thì cảnh tự khoá.
    pub locked: Option<bool>,
}

/// Mọi ảnh giải được của dự án, và vị trí của từng ảnh trong danh sách.
struct Inputs {
    photos: Vec<PhotoInput>,
    index: HashMap<PhotoId, usize>,
}

impl Inputs {
    /// Đọc số đo của mọi ảnh đã đo mà không bị loại, cùng các ảnh đang thuộc `scenes` (người dùng có
    /// thể vừa loại một ảnh của cảnh đã khoá).
    async fn load(catalog: &Catalog, scenes: &[Scene]) -> Result<Self, String> {
        let mut colors = measure::color_records(catalog).await?;
        let mut skins = measure::skin_samples(catalog).await?;
        let mut embeddings: HashMap<PhotoId, Vec<f32>> = catalog
            .analyses_of_kind(KIND_EMBEDDING, &CLIP_VIT_B32.model_ref())
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter_map(|r| Some((r.photo_id, from_f16_bytes(&r.data?))))
            .collect();
        let grouped: HashSet<PhotoId> = members(scenes).collect();
        let all = catalog
            .photos(&PhotoFilter::default())
            .await
            .map_err(|e| e.to_string())?;
        let photos: Vec<PhotoInput> = all
            .into_iter()
            .filter(|p| p.flag != Flag::Reject || grouped.contains(&p.id))
            .filter_map(|p| {
                let color = colors.remove(&p.id)?;
                let value = |v: Option<f64>| v.unwrap_or(0.0) as f32;
                Some(PhotoInput {
                    id: p.id.0,
                    camera: format!("{} {} {}", p.camera_make, p.camera_model, color.body_serial),
                    capture_time: p.capture_time,
                    ev100: ev100(value(p.aperture), value(p.shutter_s), value(p.iso)),
                    path: p.source_path,
                    color: color.stats,
                    skin: skins.remove(&p.id).unwrap_or_default(),
                    embedding: embeddings.remove(&p.id),
                })
            })
            .collect();
        let index = photos.iter().enumerate().map(|(i, p)| (PhotoId(p.id), i)).collect();
        Ok(Self { photos, index })
    }

    /// Vị trí của các ảnh `ids`; bỏ qua ảnh không còn số đo hợp lệ (file gốc vừa thay đổi).
    fn positions(&self, ids: impl IntoIterator<Item = PhotoId>) -> Vec<usize> {
        ids.into_iter().filter_map(|id| self.index.get(&id).copied()).collect()
    }
}

/// Id của mọi ảnh trong các cảnh.
fn members(scenes: &[Scene]) -> impl Iterator<Item = PhotoId> + '_ {
    scenes.iter().flat_map(|s| &s.photos).map(|p| p.photo_id)
}

/// Cảnh cần tính: các ảnh của nó (vị trí trong [`Inputs`]) và những gì phải giữ lại.
struct Plan {
    photos: Vec<usize>,
    offsets: Offsets,
    locked: bool,
}

/// Giải các cảnh `plans` trên thread blocking (vài chục ms với dự án lớn). Cảnh rỗng bị bỏ.
async fn solve(inputs: Inputs, target: NormalizeTarget, plans: Vec<Plan>) -> Result<Vec<Scene>, String> {
    tokio::task::spawn_blocking(move || {
        let normalizer = Normalizer::new(&inputs.photos, target);
        let solved = plans.iter().filter_map(|plan| {
            let solution = normalizer.solve(&plan.photos)?;
            Some(to_scene(&inputs.photos, plan, &solution))
        });
        solved.collect()
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Đổi lời giải thành hàng để ghi catalog.
///
/// Id của cảnh = id nhỏ nhất trong các ảnh của nó. Các cảnh không có ảnh chung nên id không bao giờ
/// trùng, và cân lại mà cảnh không đổi thì id cũng không đổi.
fn to_scene(inputs: &[PhotoInput], plan: &Plan, solution: &SceneSolution) -> Result<Scene, String> {
    let id = |i: usize| PhotoId(inputs[i].id);
    let face = |i: usize| inputs[i].skin.iter().map(|s| s.size * s.score).fold(0.0, f32::max);
    let middle = plan.photos[plan.photos.len() / 2];
    let cover = plan
        .photos
        .iter()
        .copied()
        .fold(middle, |best, i| if face(i) > face(best) { i } else { best });
    let report = Report {
        issues: solution.issues.clone(),
        stats: solution.detail.clone(),
        cover: id(cover),
    };
    let mut scene = Scene {
        id: plan.photos.iter().map(|&i| inputs[i].id).min().unwrap_or_default(),
        mired: f64::from(solution.light.mired),
        tint: f64::from(solution.light.tint),
        ev: f64::from(solution.ev),
        confidence: f64::from(solution.confidence),
        detail: serde_json::to_value(&report).map_err(|e| e.to_string())?,
        locked: plan.locked,
        user_ev: 0.0,
        user_warmth: 0.0,
        user_tint: 0.0,
        solver_ref: SOLVER_REF.to_string(),
        photos: plan
            .photos
            .iter()
            .zip(&solution.photos)
            .map(|(&i, a)| ScenePhoto {
                photo_id: id(i),
                ev: f64::from(a.ev),
                temp: f64::from(a.temp),
                tint: f64::from(a.tint),
            })
            .collect(),
    };
    plan.offsets.set(&mut scene);
    Ok(scene)
}

/// Làm tròn tới `1/steps`: recipe và sidecar dễ đọc, và so sánh "có đổi không" không vướng sai số.
fn round(v: f64, steps: f64) -> f32 {
    ((v * steps).round() / steps) as f32
}

/// Giá trị `recipe.normalize` của một ảnh: phần máy tính cộng phần người dùng chỉnh cho cả cảnh.
fn combine(scene: &Scene, photo: &ScenePhoto, strength: f32) -> NormalizeAdjust {
    let (low, high) = NEUTRAL_TEMP_RANGE;
    // Mired nhỏ hơn là ấm hơn; kẹp dưới bằng trần Kelvin để không chia cho số ≤ 0.
    let mired = (1e6 / photo.temp - scene.user_warmth).max(1e6 / f64::from(high));
    NormalizeAdjust {
        ev: round(photo.ev + scene.user_ev, 100.0),
        temp: round(1e6 / mired, 1.0).clamp(low, high),
        tint: round((photo.tint + scene.user_tint).clamp(-150.0, 150.0), 10.0),
        scene_cluster_id: Some(format!("sc_{}", scene.id)),
        strength,
        model_ref: Some(scene.solver_ref.clone()),
    }
}

/// Recipe của mọi ảnh đã chỉnh, ghi nhớ ảnh nào thật sự đổi.
struct Recipes {
    by_id: HashMap<PhotoId, EditRecipe>,
    changed: BTreeSet<PhotoId>,
}

impl Recipes {
    /// Đọc từ catalog. Recipe không đọc được là lỗi: coi nó như trống rồi ghi lại sẽ xoá mất phần
    /// người dùng đã chỉnh.
    async fn load(catalog: &Catalog) -> Result<Self, String> {
        let rows = catalog.recipes().await.map_err(|e| e.to_string())?;
        let by_id = rows
            .into_iter()
            .map(|(id, value)| match serde_json::from_value(value) {
                Ok(recipe) => Ok((id, recipe)),
                Err(e) => Err(format!("Ảnh #{}: recipe đã lưu bị hỏng: {e}", id.0)),
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            by_id,
            changed: BTreeSet::new(),
        })
    }

    /// Recipe hiện tại của ảnh; mặc định nếu ảnh chưa chỉnh gì.
    fn get(&self, id: PhotoId) -> EditRecipe {
        self.by_id.get(&id).cloned().unwrap_or_default()
    }

    /// Sửa recipe của một ảnh.
    fn edit(&mut self, id: PhotoId, f: impl FnOnce(&mut EditRecipe)) {
        let old = self.get(id);
        let mut new = old.clone();
        f(&mut new);
        if new != old {
            self.by_id.insert(id, new);
            self.changed.insert(id);
        }
    }

    /// Các recipe đã đổi, sẵn sàng để ghi.
    fn rows(&self) -> Result<Vec<NewRecipe>, String> {
        let row = |id: &PhotoId| {
            Ok(NewRecipe {
                photo_id: *id,
                schema_version: i64::from(SCHEMA_VERSION),
                engine_version: ENGINE_VERSION.to_string(),
                recipe: recipe_json(&self.by_id[id])?,
            })
        };
        self.changed.iter().map(row).collect()
    }
}

/// JSON của recipe với số thập phân gọn. Đi qua chuỗi vì `to_value` đổi f32 sang f64 trước, và 0,35
/// sẽ thành 0,3499999940395355 trong catalog, trong sidecar và trên thanh trượt.
fn recipe_json(recipe: &EditRecipe) -> Result<serde_json::Value, String> {
    let text = serde_json::to_string(recipe).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// Thay các cảnh `old` bằng `new` và cập nhật recipe của mọi ảnh liên quan, trong một giao dịch.
///
/// - Ảnh đã được cân giữ độ mạnh riêng của nó; ảnh mới nhận `strength`.
/// - Ảnh rời khỏi mọi cảnh trở về chưa cân.
async fn commit(
    catalog: &Catalog,
    recipes: &mut Recipes,
    old: &[Scene],
    new: &[Scene],
    strength: f32,
) -> Result<(), String> {
    for scene in new {
        for photo in &scene.photos {
            recipes.edit(photo.photo_id, |r| {
                let normalized = r.normalize.scene_cluster_id.is_some();
                let strength = if normalized { r.normalize.strength } else { strength };
                r.normalize = combine(scene, photo, strength);
            });
        }
    }
    let kept: HashSet<PhotoId> = members(new).collect();
    for id in members(old).filter(|id| !kept.contains(id)) {
        recipes.edit(id, |r| r.normalize = NormalizeAdjust::default());
    }
    save(catalog, recipes, old, new).await
}

/// Ghi cảnh và các recipe đã đổi, rồi cập nhật sidecar nếu dự án bật tự ghi.
async fn save(catalog: &Catalog, recipes: &Recipes, old: &[Scene], new: &[Scene]) -> Result<(), String> {
    let removed: Vec<i64> = old.iter().map(|s| s.id).collect();
    catalog
        .replace_scenes(&removed, new, &recipes.rows()?, LABEL, MERGE_WITHIN)
        .await
        .map_err(|e| e.to_string())?;
    let changed: Vec<PhotoId> = recipes.changed.iter().copied().collect();
    sidecar::auto_write(catalog, &changed).await;
    Ok(())
}

/// Mọi cảnh của dự án, theo thứ tự chụp.
async fn load_scenes(catalog: &Catalog) -> Result<Vec<Scene>, String> {
    catalog.scenes().await.map_err(|e| e.to_string())
}

/// Thiết lập cân của dự án; mặc định khi chưa đặt.
///
/// # Errors
/// Lỗi catalog, dạng chuỗi.
pub async fn settings(catalog: &Catalog) -> Result<NormalizeSettings, String> {
    let stored = catalog.setting(SETTING).await.map_err(|e| e.to_string())?;
    Ok(stored.unwrap_or_default())
}

/// Cân cả dự án: chia mọi ảnh đã đo thành cảnh rồi ước lượng EV và WB. Cảnh đã khoá đứng yên cùng các
/// ảnh của nó; ảnh bị loại không tham gia.
///
/// # Errors
/// Lỗi catalog hoặc dữ liệu đã lưu hỏng, dạng chuỗi cho UI.
pub async fn run(catalog: &Catalog) -> Result<NormalizeSummary, String> {
    let _guard = LOCK.lock().await;
    let settings = settings(catalog).await?;
    let (locked, old): (Vec<Scene>, Vec<Scene>) = load_scenes(catalog).await?.into_iter().partition(|s| s.locked);
    let fixed: HashSet<PhotoId> = members(&locked).collect();
    let free: Vec<PhotoId> = catalog
        .photos(&measure::usable_photos())
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|p| p.id)
        .filter(|id| !fixed.contains(id))
        .collect();
    let inputs = Inputs::load(catalog, &locked).await?;
    let positions = inputs.positions(free.iter().copied());

    let segments = Normalizer::new(&inputs.photos, settings.target).segment(&positions);
    let plans = segments
        .into_iter()
        .map(|photos| Plan {
            photos,
            offsets: Offsets::NONE,
            locked: false,
        })
        .collect();
    let new = solve(inputs, settings.target, plans).await?;
    let mut recipes = Recipes::load(catalog).await?;
    commit(catalog, &mut recipes, &old, &new, settings.strength).await?;
    Ok(NormalizeSummary {
        scenes: new.len(),
        photos: positions.len(),
        skipped: free.len() - positions.len(),
    })
}

/// Đổi thiết lập cân và áp ngay lên các cảnh đang có (xem bảng ở đầu file). Đổi độ mạnh không đụng tới
/// ảnh mà người dùng đã đặt độ mạnh riêng.
///
/// # Errors
/// Lỗi catalog hoặc dữ liệu đã lưu hỏng, dạng chuỗi.
pub async fn set_settings(catalog: &Catalog, new: NormalizeSettings) -> Result<(), String> {
    let _guard = LOCK.lock().await;
    let old = settings(catalog).await?;
    let new = NormalizeSettings {
        strength: new.strength.clamp(0.0, 1.0),
        ..new
    };
    catalog.set_setting(SETTING, &new).await.map_err(|e| e.to_string())?;

    let scenes = load_scenes(catalog).await?;
    let mut recipes = Recipes::load(catalog).await?;
    if new.strength != old.strength {
        for id in members(&scenes) {
            recipes.edit(id, |r| {
                if r.normalize.strength == old.strength {
                    r.normalize.strength = new.strength;
                }
            });
        }
    }
    if new.target == old.target {
        return save(catalog, &recipes, &[], &[]).await;
    }
    let inputs = Inputs::load(catalog, &scenes).await?;
    let follow: Vec<Scene> = scenes.into_iter().filter(|s| !s.locked).collect();
    let plans = follow
        .iter()
        .map(|s| Plan {
            photos: inputs.positions(s.photos.iter().map(|p| p.photo_id)),
            offsets: Offsets::of(s),
            locked: false,
        })
        .collect();
    let solved = solve(inputs, new.target, plans).await?;
    commit(catalog, &mut recipes, &follow, &solved, new.strength).await
}

/// Chỉnh một cảnh.
///
/// # Errors
/// Cảnh không tồn tại, hoặc lỗi catalog, dạng chuỗi.
pub async fn update_scene(catalog: &Catalog, id: i64, patch: ScenePatch) -> Result<(), String> {
    let _guard = LOCK.lock().await;
    let scenes = load_scenes(catalog).await?;
    let old = find(scenes, |s| s.id == id).ok_or(STALE_SCENE)?;
    let mut new = old.clone();
    let before = Offsets::of(&old);
    let edited = patch.user_ev.is_some() || patch.user_warmth.is_some() || patch.user_tint.is_some();
    Offsets {
        ev: patch.user_ev.unwrap_or(before.ev),
        warmth: patch.user_warmth.unwrap_or(before.warmth),
        tint: patch.user_tint.unwrap_or(before.tint),
    }
    .set(&mut new);
    new.locked = patch.locked.unwrap_or(old.locked || edited);
    let strength = settings(catalog).await?.strength;
    let mut recipes = Recipes::load(catalog).await?;
    commit(catalog, &mut recipes, &[old], &[new], strength).await
}

/// Gom các ảnh `photo_ids` thành một cảnh riêng, đã khoá, và tính lại các cảnh mà chúng rời đi. Một
/// thao tác này phủ cả tách (mọi ảnh từ một điểm trở đi), gộp (mọi ảnh của các cảnh) và rút vài ảnh ra
/// riêng. Cảnh mới giữ phần chỉnh của cảnh góp nhiều ảnh nhất. Trả id cảnh mới.
///
/// # Errors
/// Không có ảnh nào đo được trong `photo_ids`, hoặc lỗi catalog, dạng chuỗi.
pub async fn regroup(catalog: &Catalog, photo_ids: &[PhotoId]) -> Result<i64, String> {
    let _guard = LOCK.lock().await;
    let scenes = load_scenes(catalog).await?;
    let inputs = Inputs::load(catalog, &scenes).await?;
    let chosen: HashSet<PhotoId> = photo_ids.iter().copied().collect();
    // Theo thứ tự chụp, để ảnh đại diện của cảnh mới không tuỳ thuộc thứ tự người dùng bấm chọn.
    let mut photos = inputs.positions(chosen.iter().copied());
    photos.sort_unstable();
    if photos.is_empty() {
        return Err("Chưa chọn ảnh nào đã được đo".to_string());
    }

    let taken = |s: &Scene| s.photos.iter().filter(|p| chosen.contains(&p.photo_id)).count();
    let affected: Vec<Scene> = scenes.into_iter().filter(|s| taken(s) > 0).collect();
    // `max_by_key` lấy phần tử cuối khi bằng nhau; đi ngược để ưu tiên cảnh đứng trước.
    let main = affected.iter().rev().max_by_key(|s| taken(s));
    let mut plans = vec![Plan {
        photos,
        offsets: main.map_or(Offsets::NONE, Offsets::of),
        locked: true,
    }];
    for s in &affected {
        let rest = s.photos.iter().map(|p| p.photo_id).filter(|id| !chosen.contains(id));
        plans.push(Plan {
            photos: inputs.positions(rest),
            offsets: Offsets::of(s),
            locked: s.locked,
        });
    }
    let settings = settings(catalog).await?;
    let new = solve(inputs, settings.target, plans).await?;
    let id = new.first().map(|s| s.id).ok_or("Không tính được cảnh mới")?;
    let mut recipes = Recipes::load(catalog).await?;
    commit(catalog, &mut recipes, &affected, &new, settings.strength).await?;
    Ok(id)
}

/// Bỏ mọi cảnh và đưa mọi ảnh về chưa cân. Chỉnh tay của từng ảnh giữ nguyên.
///
/// # Errors
/// Lỗi catalog, dạng chuỗi.
pub async fn clear(catalog: &Catalog) -> Result<(), String> {
    let _guard = LOCK.lock().await;
    let scenes = load_scenes(catalog).await?;
    let mut recipes = Recipes::load(catalog).await?;
    let edited: Vec<PhotoId> = recipes.by_id.keys().copied().collect();
    for id in edited {
        recipes.edit(id, |r| r.normalize = NormalizeAdjust::default());
    }
    save(catalog, &recipes, &scenes, &[]).await
}

/// "Áp cho cả cảnh": đặt phần chỉnh của cảnh sao cho ảnh này trông y như hiện tại, rồi đưa phơi sáng,
/// nhiệt độ màu và tint chỉnh tay của nó về 0. Các ảnh khác trong cảnh nhận cùng phần chỉnh đó. Cảnh
/// được khoá. Trả recipe mới của ảnh.
///
/// # Errors
/// Ảnh chưa thuộc cảnh nào hoặc đang tắt cân (độ mạnh gần 0), hoặc lỗi catalog, dạng chuỗi.
pub async fn apply_from_photo(catalog: &Catalog, photo_id: PhotoId) -> Result<EditRecipe, String> {
    let _guard = LOCK.lock().await;
    let scenes = load_scenes(catalog).await?;
    let find_photo = |s: &Scene| s.photos.iter().find(|p| p.photo_id == photo_id).copied();
    let old = find(scenes, |s| find_photo(s).is_some()).ok_or("Ảnh này chưa thuộc cảnh nào")?;
    let computed = find_photo(&old).ok_or("Ảnh này chưa thuộc cảnh nào")?;
    let mut recipes = Recipes::load(catalog).await?;
    let recipe = recipes.get(photo_id);
    if recipe.normalize.strength < MIN_STRENGTH {
        return Err("Ảnh này đang tắt cân theo cảnh (độ mạnh bằng 0), nên không áp cho cả cảnh được".to_string());
    }

    // Giá trị `normalize` cho ra đúng hình hiện tại mà không cần chỉnh tay. Khi vẽ, `normalize` được
    // nhân với độ mạnh còn chỉnh tay thì không, nên phải chia lại.
    let moved = |normalize: f32, manual: f32| f64::from(normalize) + f64::from(manual / recipe.normalize.strength);
    let (low, high) = NEUTRAL_TEMP_RANGE;
    let temp = moved(recipe.normalize.temp, recipe.basic.temp_offset).clamp(f64::from(low), f64::from(high));
    let mut new = old.clone();
    Offsets {
        ev: moved(recipe.normalize.ev, recipe.basic.exposure) - computed.ev,
        warmth: 1e6 / computed.temp - 1e6 / temp,
        tint: moved(recipe.normalize.tint, recipe.basic.tint_offset) - computed.tint,
    }
    .set(&mut new);
    new.locked = true;
    recipes.edit(photo_id, |r| {
        r.basic.exposure = 0.0;
        r.basic.temp_offset = 0.0;
        r.basic.tint_offset = 0.0;
    });
    let strength = settings(catalog).await?.strength;
    commit(catalog, &mut recipes, &[old], &[new], strength).await?;
    Ok(recipes.get(photo_id))
}

/// Lỗi khi UI hỏi một cảnh không còn.
const STALE_SCENE: &str = "Không tìm thấy cảnh này, có thể dự án vừa được cân lại";

/// Cảnh đầu tiên thoả điều kiện.
fn find(scenes: Vec<Scene>, matches: impl Fn(&Scene) -> bool) -> Option<Scene> {
    scenes.into_iter().find(matches)
}

/// Kết quả cân hiện có, để UI dựng danh sách cảnh.
///
/// # Errors
/// Lỗi catalog hoặc dữ liệu đã lưu hỏng, dạng chuỗi.
pub async fn overview(catalog: &Catalog, server: &FrameServer) -> Result<NormalizeOverview, String> {
    let scenes = load_scenes(catalog).await?;
    let photos: HashMap<PhotoId, Photo> = catalog
        .photos(&PhotoFilter::default())
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|p| (p.id, p))
        .collect();
    let grouped: HashSet<PhotoId> = members(&scenes).collect();
    let unassigned = photos
        .values()
        .filter(|p| p.flag != Flag::Reject && !grouped.contains(&p.id))
        .count();

    let mut views = Vec::with_capacity(scenes.len());
    for s in &scenes {
        let report: Report =
            serde_json::from_value(s.detail.clone()).map_err(|e| format!("Cảnh #{}: dữ liệu hỏng: {e}", s.id))?;
        let time = |p: Option<&ScenePhoto>| photos.get(&p?.photo_id)?.capture_time;
        // Ảnh đại diện có thể đã bị xoá khỏi catalog; ảnh đầu cảnh thì luôn còn.
        let in_scene = |id: PhotoId| s.photos.iter().any(|p| p.photo_id == id);
        let cover = if in_scene(report.cover) {
            report.cover
        } else {
            s.photos[0].photo_id
        };
        let Some(photo) = photos.get(&cover) else {
            continue;
        };
        views.push(SceneView {
            id: s.id,
            kelvin: 1e6 / s.mired,
            light_tint: s.tint,
            ev: s.ev,
            confidence: s.confidence,
            issues: report.issues,
            locked: s.locked,
            user_ev: s.user_ev,
            user_warmth: s.user_warmth,
            user_tint: s.user_tint,
            count: s.photos.len(),
            camera: photo.camera_model.clone(),
            start: time(s.photos.first()),
            end: time(s.photos.last()),
            cover: view(catalog, server, photo.clone()).await?,
        });
    }
    Ok(NormalizeOverview {
        settings: settings(catalog).await?,
        scenes: views,
        unassigned,
    })
}

/// Các ảnh của một cảnh theo thứ tự chụp, kèm recipe và URL ảnh đo để vẽ lưới.
///
/// # Errors
/// Cảnh không còn, hoặc lỗi catalog, dạng chuỗi.
pub async fn scene_photos(catalog: &Catalog, server: &FrameServer, id: i64) -> Result<ScenePhotos, String> {
    let scene = find(load_scenes(catalog).await?, |s| s.id == id).ok_or(STALE_SCENE)?;
    let mut views = Vec::with_capacity(scene.photos.len());
    for p in &scene.photos {
        let photo = catalog.photo(p.photo_id).await.map_err(|e| e.to_string())?;
        views.push(view(catalog, server, photo).await?);
    }
    Ok(ScenePhotos {
        user_ev: scene.user_ev,
        user_warmth: scene.user_warmth,
        user_tint: scene.user_tint,
        photos: views,
    })
}

/// Ghép ảnh với recipe hiện tại và URL ảnh đo của nó.
async fn view(catalog: &Catalog, server: &FrameServer, photo: Photo) -> Result<ScenePhotoView, String> {
    let stored = catalog.recipe(photo.id).await.map_err(|e| e.to_string())?;
    let recipe = match stored {
        Some(r) => {
            serde_json::from_value(r.recipe).map_err(|e| format!("Ảnh #{}: recipe đã lưu bị hỏng: {e}", photo.id.0))?
        }
        None => EditRecipe::default(),
    };
    let proxy = server.proxy_links(&catalog.paths().normalize, &photo.file_hash);
    Ok(ScenePhotoView { photo, recipe, proxy })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::testutil::seed;
    use pa_catalog::{FlagSource, NewPhoto};

    /// Ánh sáng ban ngày và ánh sáng vàng, tính bằng sắc độ của vật xám.
    const DAY: [f32; 2] = [0.0, 0.0];
    const TUNGSTEN: [f32; 2] = [0.35, -0.6];

    struct Project {
        _tmp: tempfile::TempDir,
        cat: Catalog,
        ids: Vec<PhotoId>,
    }

    /// Hai cảnh cách nhau một giờ: ảnh 0–4 dưới ánh sáng ban ngày, ảnh 5–9 dưới đèn vàng và tối hơn.
    async fn project() -> Project {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cat = Catalog::create(&tmp.path().join("Dự án"), "cân")
            .await
            .expect("catalog");
        let source = cat.add_source(std::path::Path::new("E:/Ảnh")).await.expect("nguồn");
        let photos: Vec<NewPhoto> = (0..10)
            .map(|i| NewPhoto {
                source_path: format!("E:/Ảnh/{i:02}.ARW"),
                file_hash: format!("{i:016x}"),
                camera_model: "ILCE-7M3".into(),
                capture_time: Some(1_700_000_000 + i * 5 + if i >= 5 { 3600 } else { 0 }),
                aperture: Some(2.8),
                shutter_s: Some(0.005),
                iso: Some(400.0),
                ..Default::default()
            })
            .collect();
        let ids = cat.upsert_photos(source, &photos).await.expect("ảnh");
        for (i, &id) in ids.iter().enumerate() {
            let (gray, skin) = if i < 5 { (DAY, 0.2) } else { (TUNGSTEN, 0.08) };
            seed(&cat, id, &format!("{i:016x}"), gray, skin, Some(skin)).await;
        }
        Project { _tmp: tmp, cat, ids }
    }

    impl Project {
        /// Recipe hiện tại của ảnh thứ `i`.
        async fn recipe(&self, i: usize) -> EditRecipe {
            Recipes::load(&self.cat).await.expect("recipe").get(self.ids[i])
        }

        /// Ghi recipe như màn Develop.
        async fn save(&self, i: usize, r: &EditRecipe) {
            let value = recipe_json(r).expect("JSON");
            let saved = self
                .cat
                .save_recipe(self.ids[i], 1, ENGINE_VERSION, &value, "Chỉnh tay");
            saved.await.expect("ghi");
        }

        /// Vị trí ảnh của từng cảnh, và cảnh có khoá không.
        async fn groups(&self) -> Vec<(Vec<usize>, bool)> {
            let at = |id: PhotoId| self.ids.iter().position(|&x| x == id).expect("ảnh của dự án");
            let scenes = self.cat.scenes().await.expect("cảnh");
            scenes
                .iter()
                .map(|s| (s.photos.iter().map(|p| at(p.photo_id)).collect(), s.locked))
                .collect()
        }

        async fn scene_ids(&self) -> Vec<i64> {
            self.cat.scenes().await.expect("cảnh").iter().map(|s| s.id).collect()
        }
    }

    fn patch(ev: f64) -> ScenePatch {
        ScenePatch {
            user_ev: Some(ev),
            ..ScenePatch::default()
        }
    }

    /// Mỗi ánh sáng một cảnh; ảnh tối được nâng nhiều hơn, ảnh vàng bị kéo về lạnh; chỉnh tay còn
    /// nguyên; ảnh bị loại đứng ngoài. Cân lại không thêm mục lịch sử.
    #[tokio::test]
    async fn run_groups_photos_and_keeps_manual_edits() {
        let p = project().await;
        let mut manual = EditRecipe::default();
        manual.basic.exposure = 0.35;
        p.save(1, &manual).await;
        p.cat
            .set_flag(&p.ids[9..], Flag::Reject, FlagSource::User)
            .await
            .expect("loại");

        let summary = run(&p.cat).await.expect("cân");
        assert_eq!(
            summary,
            NormalizeSummary {
                scenes: 2,
                photos: 9,
                skipped: 0
            }
        );
        assert_eq!(
            p.groups().await,
            [(vec![0, 1, 2, 3, 4], false), (vec![5, 6, 7, 8], false)]
        );
        let (day, warm) = (p.recipe(0).await.normalize, p.recipe(5).await.normalize);
        assert!(warm.ev > day.ev + 1.0, "{} so với {}", warm.ev, day.ev);
        assert!(warm.temp < day.temp - 800.0, "{} so với {}", warm.temp, day.temp);
        assert_eq!(p.recipe(1).await.basic.exposure, 0.35);
        assert_eq!(
            p.recipe(1).await.normalize,
            day,
            "ảnh giống nhau nhận giá trị giống nhau"
        );
        assert_eq!(p.recipe(9).await, EditRecipe::default());

        run(&p.cat).await.expect("cân lại");
        let history = p.cat.history(p.ids[1]).await.expect("lịch sử");
        let labels: Vec<_> = history.iter().map(|h| h.label.as_str()).collect();
        assert_eq!(labels, ["Chỉnh tay", LABEL]);
    }

    /// Chỉnh một cảnh thì mọi ảnh của nó dịch theo và cảnh tự khoá; cân lại và đổi mục tiêu không
    /// đụng tới, cảnh kia thì theo mục tiêu mới.
    #[tokio::test]
    async fn edited_scenes_are_locked_and_survive() {
        let p = project().await;
        run(&p.cat).await.expect("cân");
        let [first, _] = p.scene_ids().await[..] else {
            panic!("phải có 2 cảnh")
        };
        let before = (p.recipe(0).await.normalize, p.recipe(5).await.normalize);
        update_scene(&p.cat, first, patch(0.5)).await.expect("chỉnh");
        let edited = p.recipe(0).await.normalize;
        assert!((edited.ev - before.0.ev - 0.5).abs() < 0.011);
        assert_eq!(p.recipe(5).await.normalize, before.1);

        // Chỉnh lần hai thay lần một, không cộng dồn.
        update_scene(&p.cat, first, patch(0.2)).await.expect("chỉnh lại");
        assert!((p.recipe(0).await.normalize.ev - before.0.ev - 0.2).abs() < 0.011);
        let edited = p.recipe(0).await.normalize;

        run(&p.cat).await.expect("cân lại");
        assert_eq!(p.recipe(0).await.normalize, edited);
        let brighter = NormalizeSettings {
            target: NormalizeTarget {
                skin_lightness: 74.0,
                ..NormalizeTarget::default()
            },
            ..NormalizeSettings::default()
        };
        set_settings(&p.cat, brighter).await.expect("đổi mục tiêu");
        assert_eq!(p.recipe(0).await.normalize, edited, "cảnh đã khoá đứng yên");
        assert!(p.recipe(5).await.normalize.ev > before.1.ev + 0.3);

        // Mở khoá rồi cân lại: về giá trị máy tính.
        let unlock = ScenePatch {
            locked: Some(false),
            ..ScenePatch::default()
        };
        update_scene(&p.cat, first, unlock).await.expect("mở khoá");
        assert_eq!(p.recipe(0).await.normalize, edited, "mở khoá chưa đổi ảnh");
        set_settings(&p.cat, NormalizeSettings::default())
            .await
            .expect("mục tiêu cũ");
        assert_eq!(p.recipe(0).await.normalize, edited, "đổi mục tiêu vẫn giữ phần chỉnh");
        run(&p.cat).await.expect("cân lại");
        assert_eq!(p.recipe(0).await.normalize, before.0);
        assert!(update_scene(&p.cat, 999_999, patch(1.0)).await.is_err());
    }

    /// Đổi độ mạnh của dự án áp cho mọi ảnh, trừ ảnh người dùng đã đặt riêng.
    #[tokio::test]
    async fn strength_keeps_per_photo_choices() {
        let p = project().await;
        run(&p.cat).await.expect("cân");
        let mut own = p.recipe(2).await;
        own.normalize.strength = 0.0;
        p.save(2, &own).await;
        let half = NormalizeSettings {
            strength: 0.6,
            ..NormalizeSettings::default()
        };
        set_settings(&p.cat, half).await.expect("đổi độ mạnh");
        let strengths = [p.recipe(1).await, p.recipe(2).await].map(|r| r.normalize.strength);
        assert_eq!(strengths, [0.6, 0.0]);
        run(&p.cat).await.expect("cân lại");
        let strengths = [p.recipe(1).await, p.recipe(2).await].map(|r| r.normalize.strength);
        assert_eq!(strengths, [0.6, 0.0]);
        assert_eq!(settings(&p.cat).await.expect("đọc"), half);
    }

    /// Tách, gộp và rút ảnh: mỗi ảnh luôn thuộc đúng một cảnh, cảnh mới được khoá và giữ phần chỉnh.
    #[tokio::test]
    async fn regrouping_covers_split_merge_and_extract() {
        let p = project().await;
        run(&p.cat).await.expect("cân");
        let first = p.scene_ids().await[0];
        update_scene(&p.cat, first, patch(0.4)).await.expect("chỉnh");

        // Tách cảnh đầu từ ảnh 3.
        let tail = regroup(&p.cat, &p.ids[3..5]).await.expect("tách");
        assert_eq!(
            p.groups().await,
            [(vec![0, 1, 2], true), (vec![3, 4], true), (vec![5, 6, 7, 8, 9], false)]
        );
        let scenes = p.cat.scenes().await.expect("cảnh");
        assert_eq!((scenes[1].id, scenes[1].user_ev, scenes[0].user_ev), (tail, 0.4, 0.4));

        // Rút ảnh đầu của cảnh đèn vàng: phần còn lại đổi id nhưng không khoá theo.
        regroup(&p.cat, &p.ids[5..6]).await.expect("rút");
        assert_eq!(p.groups().await[2..], [(vec![5], true), (vec![6, 7, 8, 9], false)]);

        // Gộp tất cả.
        regroup(&p.cat, &p.ids).await.expect("gộp");
        assert_eq!(p.groups().await, [((0..10).collect(), true)]);
        let merged = p.cat.scenes().await.expect("cảnh");
        assert_eq!(
            merged[0].detail["cover"], p.ids[5].0,
            "các mặt to như nhau: lấy ảnh giữa"
        );
        assert!(p.recipe(9).await.normalize.scene_cluster_id.is_some());
        assert!(regroup(&p.cat, &[]).await.is_err());
        assert!(regroup(&p.cat, &[PhotoId(999)]).await.is_err());
    }

    /// Loại một ảnh rồi cân lại thì ảnh đó về chưa cân; bỏ cân thì mọi ảnh về chưa cân, chỉnh tay còn.
    #[tokio::test]
    async fn photos_that_leave_every_scene_are_reset() {
        let p = project().await;
        run(&p.cat).await.expect("cân");
        let mut edited = p.recipe(4).await;
        edited.basic.contrast = 20.0;
        p.save(4, &edited).await;
        p.cat
            .set_flag(&p.ids[4..5], Flag::Reject, FlagSource::User)
            .await
            .expect("loại");
        run(&p.cat).await.expect("cân lại");
        let r = p.recipe(4).await;
        assert_eq!((r.normalize, r.basic.contrast), (NormalizeAdjust::default(), 20.0));

        clear(&p.cat).await.expect("bỏ cân");
        assert!(p.groups().await.is_empty());
        assert_eq!(p.recipe(0).await, EditRecipe::default());
        assert_eq!(p.recipe(4).await.basic.contrast, 20.0);
    }

    /// Áp chỉnh tay của một ảnh cho cả cảnh: ảnh đó trông y như cũ, ảnh khác dịch cùng một lượng.
    #[tokio::test]
    async fn a_photo_edit_can_be_applied_to_its_scene() {
        let p = project().await;
        run(&p.cat).await.expect("cân");
        let half = NormalizeSettings {
            strength: 0.5,
            ..NormalizeSettings::default()
        };
        set_settings(&p.cat, half).await.expect("độ mạnh");
        let look = |r: &EditRecipe| [r.effective_ev(), r.effective_temp() / 100.0, r.effective_tint()];
        let other = look(&p.recipe(6).await);

        let mut edited = p.recipe(5).await;
        edited.basic.exposure = 0.3;
        edited.basic.temp_offset = 250.0;
        edited.basic.tint_offset = -4.0;
        edited.basic.contrast = 10.0;
        p.save(5, &edited).await;
        let after = apply_from_photo(&p.cat, p.ids[5]).await.expect("áp cho cảnh");
        assert_eq!(after, p.recipe(5).await);
        assert_eq!((after.basic.exposure, after.basic.contrast), (0.0, 10.0));
        let (wanted, got) = (look(&edited), look(&after));
        for k in 0..3 {
            assert!((wanted[k] - got[k]).abs() < 0.06, "{wanted:?} → {got:?}");
        }
        let moved = look(&p.recipe(6).await);
        assert!((moved[0] - other[0] - 0.3).abs() < 0.02, "{other:?} → {moved:?}");
        assert!((moved[1] - other[1] - 2.5).abs() < 0.2, "{other:?} → {moved:?}");
        assert!((moved[2] - other[2] + 4.0).abs() < 0.2, "{other:?} → {moved:?}");
        assert!(p.groups().await[1].1, "cảnh được khoá");
        assert!(!p.groups().await[0].1);

        // Áp lần nữa khi không còn chỉnh tay: không đổi gì.
        assert_eq!(apply_from_photo(&p.cat, p.ids[5]).await.expect("áp lại"), after);
        let mut off = after.clone();
        off.normalize.strength = 0.0;
        p.save(5, &off).await;
        assert!(apply_from_photo(&p.cat, p.ids[5]).await.is_err());
    }

    /// Dữ liệu cho UI: cảnh theo thứ tự chụp, ảnh kèm recipe và URL, số ảnh chưa vào cảnh.
    #[tokio::test]
    async fn overview_describes_scenes() {
        let p = project().await;
        let server = FrameServer::start().await.expect("máy chủ");
        let o = overview(&p.cat, &server).await.expect("tổng quan");
        assert_eq!(
            (o.scenes.len(), o.unassigned, o.settings),
            (0, 10, NormalizeSettings::default())
        );

        p.cat
            .set_flag(&p.ids[..1], Flag::Reject, FlagSource::User)
            .await
            .expect("loại");
        run(&p.cat).await.expect("cân");
        let o = overview(&p.cat, &server).await.expect("tổng quan");
        assert_eq!((o.scenes.len(), o.unassigned), (2, 0));
        let [day, warm] = &o.scenes[..] else {
            panic!("phải có 2 cảnh")
        };
        assert_eq!((day.count, warm.count, day.camera.as_str()), (4, 5, "ILCE-7M3"));
        assert_eq!((day.start, day.end), (Some(1_700_000_005), Some(1_700_000_020)));
        assert!(day.kelvin > warm.kelvin + 1000.0, "{} {}", day.kelvin, warm.kelvin);
        assert!(day.confidence >= 0.5 && day.issues.is_empty(), "{day:?}");
        assert!(day.cover.recipe.normalize.scene_cluster_id.is_some());

        update_scene(&p.cat, warm.id, patch(0.3)).await.expect("chỉnh");
        let scene = scene_photos(&p.cat, &server, warm.id).await.expect("ảnh của cảnh");
        let photos = &scene.photos;
        assert_eq!((photos.len(), scene.user_ev), (5, 0.3));
        assert_eq!(photos[0].photo.id, p.ids[5]);
        assert!(photos[0].proxy.proxy_url.contains("/proxy/0000000000000005?token="));
        assert!(scene_photos(&p.cat, &server, 999_999).await.is_err());

        // JSON gửi UI phẳng và camelCase.
        let v = serde_json::to_value(&scene).expect("JSON");
        let first = &v["photos"][0];
        assert!(v["userWarmth"].is_number() && first["proxyMaskUrl"].is_string());
        assert!(first["recipe"]["normalize"]["ev"].is_number());
        let v = serde_json::to_value(o.settings).expect("JSON");
        assert_eq!(v["skinLightness"], 67.0);
    }
}
