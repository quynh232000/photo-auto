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
//! | [`set_reference`] (chọn ảnh màu da chuẩn) | như đổi mục tiêu; cảnh của ảnh đó thì khoá | giữ nguyên |
//!
//! Chỉnh hoặc chia lại một cảnh bằng tay thì cảnh đó tự khoá, để lần cân sau không xoá công của người
//! dùng.
//!
//! Chạy ngay trong lệnh, không qua hàng đợi: bước giải mất ~10 ms cho 350 ảnh (đo trên i5-10300H), còn
//! lại là đọc và ghi catalog.
//!
//! EV của cảnh cộng thêm vào nền phơi sáng của ảnh ([`crate::baseline`]), nên 0 là "sáng như JPEG của máy".
//! Cảnh cân bằng bản app cũ (`normalize-stat@1`) mang giá trị của engine màu 1 và recipe của chúng giữ engine
//! đó cho tới khi cảnh được tính lại hoặc cả dự án được chuyển ([`crate::engine`]): ghi giá trị của cảnh nào
//! thì recipe nhận engine của cảnh đó ([`Recipes::apply_scene`]).

use crate::ai::KIND_EMBEDDING;
use crate::baseline::{self, Baselines, Depth};
use crate::develop::cache_name;
use crate::frame_server::{FrameServer, ProxyLinks};
use crate::measure;
use crate::sidecar;
use pa_ai::{IMAGE_EMBEDDING, from_f16_bytes};
use pa_catalog::{Catalog, DecodeSupport, Flag, NewRecipe, Photo, PhotoFilter, PhotoId, Scene, ScenePhoto};
use pa_color::{
    EditRecipe, Engine, NEUTRAL_TEMP_RANGE, NOMINAL_BASELINE_EV, NormalizeAdjust, SCHEMA_VERSION, ToneMap,
    engine_upgrade_offset, engine_upgrade_shift,
};
use pa_normalize::{
    Issue, NormalizeTarget, Normalizer, PhotoInput, SOLVER_REF, SceneDetail, SceneSolution, SkinLook, ev100,
    match_skin, solver_engine,
};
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
pub(crate) static LOCK: Mutex<()> = Mutex::const_new(());

/// Thiết lập cân của dự án.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NormalizeSettings {
    /// Độ sáng da và độ ấm mong muốn.
    #[serde(flatten)]
    pub target: NormalizeTarget,
    /// Độ mạnh mặc định (0..1): 0 = không chỉnh, 1 = theo đúng kết quả cân.
    pub strength: f32,
    /// Ảnh màu da chuẩn đang dùng. Chỉ [`set_reference`] và [`clear_reference`] đổi được.
    pub reference: Option<SkinReference>,
}

/// Ảnh mà người dùng chọn làm màu da chuẩn, và mục tiêu suy ra từ nó.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinReference {
    /// Ảnh được chọn.
    pub photo_id: PhotoId,
    /// Mục tiêu suy ra lúc chọn; người dùng có thể đã kéo thanh trượt đi khỏi đây.
    pub target: NormalizeTarget,
    /// Mục tiêu trước khi chọn ảnh chuẩn, để trả lại khi bỏ.
    pub previous: NormalizeTarget,
    /// Da của ảnh nằm ngoài dải app cho phép, nên các cảnh khác chỉ tới gần.
    pub clamped: bool,
}

impl Default for NormalizeSettings {
    fn default() -> Self {
        Self {
            target: NormalizeTarget::default(),
            strength: 1.0,
            reference: None,
        }
    }
}

/// Phần người dùng chỉnh cho cả cảnh.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Offsets {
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

    /// Phần chỉnh của cảnh ở thang phơi sáng hiện tại. Cảnh cân bằng app cũ được quy đổi để da vẫn sáng như cũ;
    /// `display` là mức da đích (`NormalizeTarget::skin_display`).
    pub(crate) fn current(s: &Scene, display: f32) -> Self {
        let mut offsets = Self::of(s);
        if solver_engine(&s.solver_ref) == Engine::V1 {
            offsets.ev = f64::from(engine_upgrade_offset(offsets.ev as f32, display));
            offsets.ev = (offsets.ev * 100.0).round() / 100.0;
        }
        offsets
    }

    pub(crate) fn set(self, s: &mut Scene) {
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
    /// Nền phơi sáng của ảnh (EV).
    pub baseline_ev: f32,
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
    /// Tint của ánh sáng: dương là ngả lục, âm là ngả hồng.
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
    /// Ảnh màu da chuẩn để vẽ; `None` khi chưa chọn hoặc ảnh không còn trong dự án.
    pub reference: Option<ReferenceView>,
}

/// Ảnh màu da chuẩn trên giao diện.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceView {
    /// Ảnh.
    #[serde(flatten)]
    pub view: ScenePhotoView,
    /// Cảnh đang chứa ảnh; `None` khi ảnh đã rời khỏi mọi cảnh.
    pub scene_id: Option<i64>,
}

/// Kết quả của việc chọn ảnh màu da chuẩn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceSummary {
    /// Số cảnh vừa được cân theo ảnh chuẩn.
    pub scenes: usize,
    /// Số cảnh đã khoá từ trước nên đứng yên, không kể cảnh của ảnh chuẩn.
    pub locked: usize,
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
        let grouped: HashSet<PhotoId> = members(scenes).collect();
        let mut photos = catalog
            .photos(&PhotoFilter::default())
            .await
            .map_err(|e| e.to_string())?;
        let mut colors = measure::color_records(catalog).await?;
        photos.retain(|p| colors.contains_key(&p.id) && (p.flag != Flag::Reject || grouped.contains(&p.id)));
        let mut skins = measure::skin_samples(catalog, &photos).await?;
        // Dự án cũ chưa có nền phơi sáng: đo từ ảnh đo đã lưu, một lần.
        let baselines = baseline::fill(catalog, &photos, Depth::Cache).await?;
        let mut embeddings: HashMap<PhotoId, Vec<f32>> = catalog
            .analyses_of_kind(KIND_EMBEDDING, &IMAGE_EMBEDDING.model_ref())
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter_map(|r| Some((r.photo_id, from_f16_bytes(&r.data?))))
            .collect();
        let photos: Vec<PhotoInput> = photos
            .into_iter()
            .filter_map(|p| {
                let baseline_ev = baselines.get(&p)?;
                let color = colors.remove(&p.id)?;
                let value = |v: Option<f64>| v.unwrap_or(0.0) as f32;
                Some(PhotoInput {
                    id: p.id.0,
                    camera: p.camera_key(),
                    capture_time: p.capture_time,
                    ev100: ev100(value(p.aperture), value(p.shutter_s), value(p.iso)),
                    baseline_ev,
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
pub(crate) fn combine(scene: &Scene, photo: &ScenePhoto, strength: f32) -> NormalizeAdjust {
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
pub(crate) struct Recipes {
    by_id: HashMap<PhotoId, EditRecipe>,
    changed: BTreeSet<PhotoId>,
    old: OldEngine,
}

/// Những gì cần để quy đổi phơi sáng của recipe engine 1 sang engine 2. Rỗng khi dự án không còn recipe cũ.
#[derive(Default)]
struct OldEngine {
    /// Ảnh làm việc sau khi cộng nền phơi sáng sáng hơn ảnh làm việc của engine 1 bao nhiêu (EV).
    lift: HashMap<PhotoId, f32>,
    /// Mức hiển thị của da người (tuyến tính) mà bộ cân nhắm tới.
    target: f32,
    /// Mức đó ở những ảnh mà cả cảnh đã được người dùng chỉnh sáng hoặc tối thêm.
    moved: HashMap<PhotoId, f32>,
}

impl OldEngine {
    async fn load(catalog: &Catalog) -> Result<Self, String> {
        let baselines = Baselines::load(catalog).await?;
        let photos = catalog.photos(&PhotoFilter::default()).await;
        let lift = |p: &Photo| match p.decode_support {
            DecodeSupport::Full => baselines.get(p).unwrap_or(NOMINAL_BASELINE_EV),
            // Ảnh nguồn JPEG: engine 2 gỡ tone map rồi cộng lại đúng nền, nên quanh xám giữa không sáng hơn.
            DecodeSupport::PreviewOnly => 0.0,
        };
        let target = settings(catalog).await?.target.skin_display();
        let old = ToneMap::reinhard(0.0);
        let mut moved = HashMap::new();
        for scene in load_scenes(catalog).await? {
            if scene.user_ev != 0.0 && solver_engine(&scene.solver_ref) == Engine::V1 {
                let level = old.eval(old.inverse(target) * (scene.user_ev as f32).exp2());
                moved.extend(scene.photos.iter().map(|p| (p.photo_id, level)));
            }
        }
        Ok(Self {
            lift: photos
                .map_err(|e| e.to_string())?
                .iter()
                .map(|p| (p.id, lift(p)))
                .collect(),
            target,
            moved,
        })
    }
}

impl Recipes {
    /// Đọc từ catalog. Recipe không đọc được là lỗi: coi nó như trống rồi ghi lại sẽ xoá mất phần
    /// người dùng đã chỉnh.
    pub(crate) async fn load(catalog: &Catalog) -> Result<Self, String> {
        let rows = catalog.recipes().await.map_err(|e| e.to_string())?;
        let by_id: HashMap<PhotoId, EditRecipe> = rows
            .into_iter()
            .map(|(id, value)| match serde_json::from_value(value) {
                Ok(recipe) => Ok((id, recipe)),
                Err(e) => Err(format!("Ảnh #{}: recipe đã lưu bị hỏng: {e}", id.0)),
            })
            .collect::<Result<_, _>>()?;
        let old = if by_id.values().any(|r| r.engine() == Engine::V1) {
            OldEngine::load(catalog).await?
        } else {
            OldEngine::default()
        };
        Ok(Self {
            by_id,
            changed: BTreeSet::new(),
            old,
        })
    }

    /// Recipe hiện tại của ảnh; mặc định nếu ảnh chưa chỉnh gì.
    pub(crate) fn get(&self, id: PhotoId) -> EditRecipe {
        self.by_id.get(&id).cloned().unwrap_or_default()
    }

    /// Recipe của mọi ảnh đã có recipe, không theo thứ tự nào.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (PhotoId, &EditRecipe)> + '_ {
        self.by_id.iter().map(|(id, r)| (*id, r))
    }

    /// Các ảnh đã đổi, theo id tăng dần.
    pub(crate) fn changed_ids(&self) -> Vec<PhotoId> {
        self.changed.iter().copied().collect()
    }

    /// Số ảnh đã đổi.
    pub(crate) fn changed(&self) -> usize {
        self.changed.len()
    }

    /// Các ảnh có recipe thuộc `engine`.
    pub(crate) fn with_engine(&self, engine: Engine) -> impl Iterator<Item = PhotoId> + '_ {
        self.by_id
            .iter()
            .filter(move |(_, r)| r.engine() == engine)
            .map(|(id, _)| *id)
    }

    /// EV cộng vào giá trị mà bộ cân engine 1 tính cho ảnh, để thành giá trị engine 2 cho cùng độ sáng da.
    pub(crate) fn upgrade_shift(&self, id: PhotoId) -> f32 {
        engine_upgrade_shift(self.lift(id), self.old.target)
    }

    fn lift(&self, id: PhotoId) -> f32 {
        self.old.lift.get(&id).copied().unwrap_or(NOMINAL_BASELINE_EV)
    }

    /// Đưa recipe của ảnh về `engine`, giữ độ sáng da khi lên engine 2 ([`EditRecipe::upgrade_engine`]).
    /// Chiều ngược lại chỉ gặp khi recipe của máy khác được khôi phục vào một cảnh cân bằng app cũ: phần cân
    /// sắp được ghi đè bằng giá trị của cảnh, nên chỉ đổi tên engine.
    pub(crate) fn convert(&mut self, id: PhotoId, engine: Engine) {
        let lift = self.lift(id);
        let display = self.old.moved.get(&id).copied().unwrap_or(self.old.target);
        self.edit(id, |r| match engine {
            Engine::V2 => r.upgrade_engine(lift, display),
            Engine::V1 if r.engine() != engine => r.engine_version = engine.version().to_string(),
            Engine::V1 => {}
        });
    }

    /// Đặt phần cân của ảnh theo cảnh của nó, và engine theo engine mà cảnh được tính cho. Ảnh đã được cân giữ
    /// độ mạnh riêng; ảnh mới nhận `strength` (hoặc giữ nguyên khi `None`).
    pub(crate) fn apply_scene(&mut self, scene: &Scene, photo: &ScenePhoto, strength: Option<f32>) {
        self.convert(photo.photo_id, solver_engine(&scene.solver_ref));
        self.edit(photo.photo_id, |r| {
            let normalized = r.normalize.scene_cluster_id.is_some();
            let strength = strength.filter(|_| !normalized).unwrap_or(r.normalize.strength);
            r.normalize = combine(scene, photo, strength);
        });
    }

    /// Sửa recipe của một ảnh.
    pub(crate) fn edit(&mut self, id: PhotoId, f: impl FnOnce(&mut EditRecipe)) {
        let old = self.get(id);
        let mut new = old.clone();
        f(&mut new);
        if new != old {
            self.by_id.insert(id, new);
            self.changed.insert(id);
        }
    }

    /// Ghi các recipe đã đổi trong một giao dịch, mỗi ảnh một mục lịch sử nhãn `label`, rồi cập nhật sidecar nếu dự án
    /// bật tự ghi. Trả ảnh và `seq` của các mục vừa thêm.
    pub(crate) async fn write(&self, catalog: &Catalog, label: &str) -> Result<Vec<(PhotoId, i64)>, String> {
        let photos = self.changed_ids();
        let entries = catalog.save_recipes(&self.rows()?, label, None).await;
        let entries = entries.map_err(|e| e.to_string())?;
        sidecar::auto_write(catalog, &photos).await;
        Ok(photos.into_iter().zip(entries).collect())
    }

    /// Các recipe đã đổi, theo thứ tự của [`Self::changed_ids`], sẵn sàng để ghi.
    fn rows(&self) -> Result<Vec<NewRecipe>, String> {
        let row = |id: &PhotoId| {
            Ok(NewRecipe {
                photo_id: *id,
                schema_version: i64::from(SCHEMA_VERSION),
                engine_version: self.by_id[id].engine_version.clone(),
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
            recipes.apply_scene(scene, photo, Some(strength));
        }
    }
    let kept: HashSet<PhotoId> = members(new).collect();
    for id in members(old).filter(|id| !kept.contains(id)) {
        recipes.edit(id, |r| r.normalize = NormalizeAdjust::default());
    }
    save(catalog, recipes, old, new, LABEL).await
}

/// Ghi cảnh và các recipe đã đổi (mục lịch sử nhãn `label`), rồi cập nhật sidecar nếu dự án bật tự ghi.
pub(crate) async fn save(
    catalog: &Catalog,
    recipes: &Recipes,
    old: &[Scene],
    new: &[Scene],
    label: &str,
) -> Result<(), String> {
    let removed: Vec<i64> = old.iter().map(|s| s.id).collect();
    catalog
        .replace_scenes(&removed, new, &recipes.rows()?, label, MERGE_WITHIN)
        .await
        .map_err(|e| e.to_string())?;
    sidecar::auto_write(catalog, &recipes.changed_ids()).await;
    Ok(())
}

/// Mọi cảnh của dự án, theo thứ tự chụp.
pub(crate) async fn load_scenes(catalog: &Catalog) -> Result<Vec<Scene>, String> {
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
        reference: old.reference,
        ..new
    };
    apply_settings(catalog, old, new).await
}

/// Ghi thiết lập `new` thay cho `old` và áp lên các cảnh. Tầng gọi đang giữ [`LOCK`].
async fn apply_settings(catalog: &Catalog, old: NormalizeSettings, new: NormalizeSettings) -> Result<(), String> {
    let scenes = load_scenes(catalog).await?;
    // Theo đúng thứ tự này: quy đổi recipe engine cũ cần nền phơi sáng mà `Inputs::load` đo, và mức da đích mà
    // các cảnh hiện tại được cân theo.
    let inputs = if new.target == old.target {
        None
    } else {
        Some(Inputs::load(catalog, &scenes).await?)
    };
    let mut recipes = Recipes::load(catalog).await?;
    catalog.set_setting(SETTING, &new).await.map_err(|e| e.to_string())?;
    if new.strength != old.strength {
        for id in members(&scenes) {
            recipes.edit(id, |r| {
                if r.normalize.strength == old.strength {
                    r.normalize.strength = new.strength;
                }
            });
        }
    }
    let Some(inputs) = inputs else {
        return save(catalog, &recipes, &[], &[], LABEL).await;
    };
    let follow: Vec<Scene> = scenes.into_iter().filter(|s| !s.locked).collect();
    let plans = follow_plans(&inputs, &follow, old.target);
    let solved = solve(inputs, new.target, plans).await?;
    commit(catalog, &mut recipes, &follow, &solved, new.strength).await
}

/// Kế hoạch tính lại các cảnh `follow` cho mục tiêu mới, giữ ảnh và phần chỉnh của chúng. `target` là mục
/// tiêu mà chúng đang được cân theo.
fn follow_plans(inputs: &Inputs, follow: &[Scene], target: NormalizeTarget) -> Vec<Plan> {
    let display = target.skin_display();
    follow
        .iter()
        .map(|s| Plan {
            photos: inputs.positions(s.photos.iter().map(|p| p.photo_id)),
            offsets: Offsets::current(s, display),
            locked: false,
        })
        .collect()
}

/// Lấy da của một ảnh, **đúng như nó đang hiện ra** (kể cả phần chỉnh tay phơi sáng và cân bằng trắng), làm
/// màu da chuẩn: suy ra mục tiêu cho cả dự án rồi cân mọi cảnh chưa khoá theo.
///
/// Ảnh nhiều người thì lấy mặt lớn nhất trong vùng nét. Ảnh chuẩn không đổi hình. Cảnh của nó được khoá; nếu ảnh có chỉnh tay thì phần đó chuyển thành phần chỉnh
/// của cả cảnh, như [`apply_from_photo`], để các ảnh cùng cảnh giống nó.
///
/// # Errors
/// Ảnh không thuộc cảnh nào, không có khuôn mặt đủ rõ, còn dùng nền màu cũ, hoặc không còn cảnh nào khác để
/// cân theo; hoặc lỗi catalog, dạng chuỗi.
pub async fn set_reference(catalog: &Catalog, photo_id: PhotoId) -> Result<ReferenceSummary, String> {
    let _guard = LOCK.lock().await;
    let old = settings(catalog).await?;
    let scenes = load_scenes(catalog).await?;
    let holds = |s: &Scene| s.photos.iter().any(|p| p.photo_id == photo_id);
    let inputs = Inputs::load(catalog, &scenes).await?;
    let mut recipes = Recipes::load(catalog).await?;
    let recipe = recipes.get(photo_id);
    let (own, others): (Vec<Scene>, Vec<Scene>) = scenes.into_iter().partition(holds);
    let own = own.into_iter().next().ok_or(NO_SCENE)?;
    if recipe.engine() != Engine::V2 || solver_engine(&own.solver_ref) != Engine::V2 {
        return Err(OLD_ENGINE.to_string());
    }
    let adjusted = recipe.basic.exposure != 0.0 || recipe.basic.temp_offset != 0.0 || recipe.basic.tint_offset != 0.0;
    let mut kept = if adjusted {
        adopt(&mut recipes, &own, photo_id)?
    } else {
        own.clone()
    };
    kept.locked = true;

    let mut photo = inputs.positions([photo_id]).first().map(|&i| inputs.photos[i].clone());
    if let Some(p) = &mut photo {
        measure::keep_subjects(catalog, photo_id, &mut p.skin).await?;
    }
    let look = photo
        .as_ref()
        .and_then(|p| {
            let ev = recipe.effective_ev() + p.baseline_ev;
            SkinLook::of(p, ev, recipe.effective_temp(), recipe.effective_tint())
        })
        .ok_or(
            "Ảnh này không có khuôn mặt đủ lớn và rõ để lấy màu da. Hãy chọn ảnh cận mặt hơn, hoặc Phân tích AI \
             trước nếu chưa chạy",
        )?;

    let (locked, follow): (Vec<Scene>, Vec<Scene>) = others.into_iter().partition(|s| s.locked);
    if follow.is_empty() {
        return Err("Không còn cảnh nào khác chưa khoá để cân theo ảnh này".to_string());
    }
    let plans = follow_plans(&inputs, &follow, old.target);
    let members: Vec<Vec<usize>> = plans.iter().map(|p| p.photos.clone()).collect();
    let (inputs, matched) = tokio::task::spawn_blocking(move || {
        let matched = match_skin(&inputs.photos, &members, look);
        (inputs, matched)
    })
    .await
    .map_err(|e| e.to_string())?;
    let (target, clamped) = matched.ok_or("Các cảnh chưa khoá khác không có khuôn mặt nào đủ rõ để so màu da")?;

    let new = NormalizeSettings {
        target,
        reference: Some(SkinReference {
            photo_id,
            target,
            previous: old.reference.map_or(old.target, |r| r.previous),
            clamped,
        }),
        ..old
    };
    let mut solved = solve(inputs, target, plans).await?;
    let summary = ReferenceSummary {
        scenes: solved.len(),
        locked: locked.len(),
    };
    catalog.set_setting(SETTING, &new).await.map_err(|e| e.to_string())?;
    let mut replaced = follow;
    replaced.push(own);
    solved.push(kept);
    commit(catalog, &mut recipes, &replaced, &solved, new.strength).await?;
    Ok(summary)
}

/// Bỏ ảnh màu da chuẩn: mục tiêu trở về như trước khi chọn, các cảnh chưa khoá được cân lại theo. Cảnh của ảnh
/// chuẩn vẫn khoá, vì người dùng đã ưng nó.
///
/// # Errors
/// Lỗi catalog hoặc dữ liệu đã lưu hỏng, dạng chuỗi.
pub async fn clear_reference(catalog: &Catalog) -> Result<(), String> {
    let _guard = LOCK.lock().await;
    let old = settings(catalog).await?;
    let Some(reference) = old.reference else {
        return Ok(());
    };
    let new = NormalizeSettings {
        target: reference.previous,
        reference: None,
        ..old
    };
    apply_settings(catalog, old, new).await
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

    let settings = settings(catalog).await?;
    let offsets = |s: &Scene| Offsets::current(s, settings.target.skin_display());
    let taken = |s: &Scene| s.photos.iter().filter(|p| chosen.contains(&p.photo_id)).count();
    let affected: Vec<Scene> = scenes.into_iter().filter(|s| taken(s) > 0).collect();
    // `max_by_key` lấy phần tử cuối khi bằng nhau; đi ngược để ưu tiên cảnh đứng trước.
    let main = affected.iter().rev().max_by_key(|s| taken(s));
    let mut plans = vec![Plan {
        photos,
        offsets: main.map_or(Offsets::NONE, offsets),
        locked: true,
    }];
    for s in &affected {
        let rest = s.photos.iter().map(|p| p.photo_id).filter(|id| !chosen.contains(id));
        plans.push(Plan {
            photos: inputs.positions(rest),
            offsets: offsets(s),
            locked: s.locked,
        });
    }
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
    save(catalog, &recipes, &scenes, &[], LABEL).await
}

/// "Áp cho cả cảnh": đặt phần chỉnh của cảnh sao cho ảnh này trông y như hiện tại, rồi đưa phơi sáng,
/// nhiệt độ màu và tint chỉnh tay của nó về 0. Các ảnh khác trong cảnh nhận cùng phần chỉnh đó. Cảnh
/// được khoá. Trả recipe mới của ảnh.
///
/// # Errors
/// Ảnh chưa thuộc cảnh nào, đang tắt cân (độ mạnh gần 0), hoặc khác engine màu với cảnh; hoặc lỗi catalog, dạng
/// chuỗi.
pub async fn apply_from_photo(catalog: &Catalog, photo_id: PhotoId) -> Result<EditRecipe, String> {
    let _guard = LOCK.lock().await;
    let scenes = load_scenes(catalog).await?;
    let old = find(scenes, |s| s.photos.iter().any(|p| p.photo_id == photo_id)).ok_or(NO_SCENE)?;
    let mut recipes = Recipes::load(catalog).await?;
    let new = adopt(&mut recipes, &old, photo_id)?;
    let strength = settings(catalog).await?.strength;
    commit(catalog, &mut recipes, &[old], &[new], strength).await?;
    Ok(recipes.get(photo_id))
}

/// Cảnh `old` với phần chỉnh tay của ảnh `photo_id` chuyển thành phần chỉnh của cả cảnh, đã khoá; phần chỉnh
/// tay trong `recipes` về 0. Ảnh đó trông không đổi. Chưa ghi gì vào catalog.
fn adopt(recipes: &mut Recipes, old: &Scene, photo_id: PhotoId) -> Result<Scene, String> {
    let computed = old.photos.iter().find(|p| p.photo_id == photo_id).ok_or(NO_SCENE)?;
    let recipe = recipes.get(photo_id);
    if recipe.normalize.strength < MIN_STRENGTH {
        return Err("Ảnh này đang tắt cân theo cảnh (độ mạnh bằng 0), nên không áp cho cả cảnh được".to_string());
    }
    // Ảnh vừa quay về một mốc lịch sử của engine cũ: hai loại giá trị EV không trừ cho nhau được.
    if recipe.engine() != solver_engine(&old.solver_ref) {
        return Err(OLD_ENGINE.to_string());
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
    Ok(new)
}

/// Lỗi khi ảnh được chọn không nằm trong cảnh nào.
const NO_SCENE: &str = "Ảnh này chưa thuộc cảnh nào";
/// Lỗi khi ảnh hoặc cảnh còn dùng engine màu cũ.
const OLD_ENGINE: &str = "Ảnh này hoặc cảnh của nó còn dùng nền màu cũ. Hãy chuyển cả dự án sang nền màu mới trước";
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

    let baselines = Baselines::load(catalog).await?;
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
            cover: view(catalog, server, &baselines, photo.clone()).await?,
        });
    }
    let settings = settings(catalog).await?;
    let reference = match settings.reference.and_then(|r| photos.get(&r.photo_id)) {
        Some(photo) => Some(ReferenceView {
            scene_id: scenes
                .iter()
                .find(|s| s.photos.iter().any(|p| p.photo_id == photo.id))
                .map(|s| s.id),
            view: view(catalog, server, &baselines, photo.clone()).await?,
        }),
        None => None,
    };
    Ok(NormalizeOverview {
        settings,
        scenes: views,
        unassigned,
        reference,
    })
}

/// Các ảnh của một cảnh theo thứ tự chụp, kèm recipe và URL ảnh đo để vẽ lưới.
///
/// # Errors
/// Cảnh không còn, hoặc lỗi catalog, dạng chuỗi.
pub async fn scene_photos(catalog: &Catalog, server: &FrameServer, id: i64) -> Result<ScenePhotos, String> {
    let scene = find(load_scenes(catalog).await?, |s| s.id == id).ok_or(STALE_SCENE)?;
    let baselines = Baselines::load(catalog).await?;
    let mut views = Vec::with_capacity(scene.photos.len());
    for p in &scene.photos {
        let photo = catalog.photo(p.photo_id).await.map_err(|e| e.to_string())?;
        views.push(view(catalog, server, &baselines, photo).await?);
    }
    Ok(ScenePhotos {
        user_ev: scene.user_ev,
        user_warmth: scene.user_warmth,
        user_tint: scene.user_tint,
        photos: views,
    })
}

/// Ghép ảnh với recipe hiện tại, nền phơi sáng và URL ảnh đo của nó.
///
/// Ảnh có recipe engine 2 luôn đã được đo nền trước khi cân. Ảnh chưa đo chỉ gặp với recipe engine 1, vốn không
/// dùng tới nền.
pub(crate) async fn view(
    catalog: &Catalog,
    server: &FrameServer,
    baselines: &Baselines,
    photo: Photo,
) -> Result<ScenePhotoView, String> {
    let stored = catalog.recipe(photo.id).await.map_err(|e| e.to_string())?;
    let recipe: EditRecipe = match stored {
        Some(r) => {
            serde_json::from_value(r.recipe).map_err(|e| format!("Ảnh #{}: recipe đã lưu bị hỏng: {e}", photo.id.0))?
        }
        None => EditRecipe::default(),
    };
    let name = cache_name(&photo, recipe.engine());
    Ok(ScenePhotoView {
        baseline_ev: baselines.get(&photo).unwrap_or(NOMINAL_BASELINE_EV),
        proxy: server.proxy_links(&catalog.paths().normalize, &name),
        photo,
        recipe,
    })
}

#[cfg(test)]
pub(crate) mod testutil {
    use super::*;
    use crate::{baseline, measure};
    use pa_catalog::NewPhoto;

    /// Ánh sáng ban ngày và ánh sáng vàng, tính bằng sắc độ của vật xám.
    const DAY: [f32; 2] = [0.0, 0.0];
    const TUNGSTEN: [f32; 2] = [0.35, -0.6];
    /// Nền phơi sáng của mọi ảnh thử (EV).
    pub const BASELINE: f32 = 1.1;

    /// Dự án thử đã đo xong, chưa cân.
    pub struct Project {
        _tmp: tempfile::TempDir,
        pub cat: Catalog,
        pub ids: Vec<PhotoId>,
    }

    /// Hai cảnh cách nhau một giờ: ảnh 0–4 dưới ánh sáng ban ngày, ảnh 5–9 dưới đèn vàng và tối hơn.
    pub async fn project() -> Project {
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
            measure::testutil::seed(&cat, id, &format!("{i:016x}"), gray, skin, Some(skin)).await;
            baseline::testutil::seed(&cat, id, BASELINE).await;
        }
        Project { _tmp: tmp, cat, ids }
    }

    impl Project {
        /// Recipe hiện tại của ảnh thứ `i`.
        pub async fn recipe(&self, i: usize) -> EditRecipe {
            Recipes::load(&self.cat).await.expect("recipe").get(self.ids[i])
        }

        /// Ghi recipe như màn Develop.
        pub async fn save(&self, i: usize, r: &EditRecipe) {
            let value = recipe_json(r).expect("JSON");
            let saved = self
                .cat
                .save_recipe(self.ids[i], 1, &r.engine_version, &value, "Chỉnh tay");
            saved.await.expect("ghi");
        }

        /// Cân dự án rồi đưa kết quả về đúng thứ mà bản app dùng engine màu 1 đã lưu cho cùng độ sáng da:
        /// mọi cảnh có solver `@1`, mọi recipe có engine `1.0.0`.
        pub async fn balance_with_the_old_app(&self) {
            run(&self.cat).await.expect("cân");
            let shift = engine_upgrade_shift(BASELINE, NormalizeTarget::default().skin_display());
            let scenes = self.cat.scenes().await.expect("cảnh");
            let mut recipes = Recipes::load(&self.cat).await.expect("recipe");
            let mut aged = scenes.clone();
            for scene in &mut aged {
                scene.solver_ref = "normalize-stat@1".to_string();
                scene.ev -= f64::from(shift);
                for photo in &mut scene.photos {
                    photo.ev -= f64::from(shift);
                }
                for photo in &scene.photos {
                    recipes.apply_scene(scene, photo, None);
                }
            }
            save(&self.cat, &recipes, &scenes, &aged, LABEL).await.expect("ghi");
        }

        /// Vị trí ảnh của từng cảnh, và cảnh có khoá không.
        pub async fn groups(&self) -> Vec<(Vec<usize>, bool)> {
            let at = |id: PhotoId| self.ids.iter().position(|&x| x == id).expect("ảnh của dự án");
            let scenes = self.cat.scenes().await.expect("cảnh");
            scenes
                .iter()
                .map(|s| (s.photos.iter().map(|p| at(p.photo_id)).collect(), s.locked))
                .collect()
        }

        /// Id các cảnh theo thứ tự chụp.
        pub async fn scene_ids(&self) -> Vec<i64> {
            self.cat.scenes().await.expect("cảnh").iter().map(|s| s.id).collect()
        }
    }

    /// Chỉnh phơi sáng của một cảnh.
    pub fn patch(ev: f64) -> ScenePatch {
        ScenePatch {
            user_ev: Some(ev),
            ..ScenePatch::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testutil::{BASELINE, patch, project};
    use super::*;
    use pa_catalog::{FlagSource, NewPhoto};
    use pa_color::ENGINE_VERSION;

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

    /// Da của ảnh thứ `i` như đang hiện ra.
    async fn look(p: &super::testutil::Project, i: usize) -> SkinLook {
        let inputs = Inputs::load(&p.cat, &[]).await.expect("số đo");
        let at = inputs.positions([p.ids[i]])[0];
        let r = p.recipe(i).await;
        let ev = r.effective_ev() + BASELINE;
        SkinLook::of(&inputs.photos[at], ev, r.effective_temp(), r.effective_tint()).expect("có mặt")
    }

    /// Chỉnh tay một ảnh rồi lấy làm chuẩn: ảnh đó giữ nguyên hình, ảnh cùng cảnh giống nó, cảnh khác có da
    /// như nó. Kéo thanh trượt không làm mất ảnh chuẩn. Bỏ ảnh chuẩn thì cảnh khác trở về như cũ.
    #[tokio::test]
    async fn a_reference_photo_sets_the_skin_of_every_scene() {
        let p = project().await;
        run(&p.cat).await.expect("cân");
        let before = p.recipe(5).await.normalize;
        let mut manual = p.recipe(1).await;
        manual.basic.exposure = 0.3;
        manual.basic.temp_offset = 400.0;
        manual.basic.tint_offset = 5.0;
        p.save(1, &manual).await;
        let wanted = look(&p, 1).await;
        assert!((look(&p, 5).await.lightness - wanted.lightness).abs() > 2.0);

        let summary = set_reference(&p.cat, p.ids[1]).await.expect("chọn");
        assert_eq!(summary, ReferenceSummary { scenes: 1, locked: 0 });
        assert_eq!(
            p.groups().await,
            [(vec![0, 1, 2, 3, 4], true), (vec![5, 6, 7, 8, 9], false)]
        );
        let close = |a: SkinLook, b: SkinLook| {
            (a.lightness - b.lightness).abs() < 0.6
                && (a.warmth - b.warmth).abs() < 1.0
                && (a.tint - b.tint).abs() < 1.0
        };
        for i in [1, 0, 5, 9] {
            let now = look(&p, i).await;
            assert!(close(now, wanted), "ảnh {i}: {now:?} so với {wanted:?}");
        }
        assert_eq!(p.recipe(1).await.basic.exposure, 0.0);

        let current = settings(&p.cat).await.expect("thiết lập");
        assert_eq!(current.reference.map(|r| r.photo_id), Some(p.ids[1]));
        let warmer = NormalizeSettings {
            target: NormalizeTarget {
                warmth: current.target.warmth + 5.0,
                ..current.target
            },
            reference: None,
            ..current
        };
        set_settings(&p.cat, warmer).await.expect("kéo thanh trượt");
        let after = settings(&p.cat).await.expect("thiết lập");
        assert_eq!(after.reference, current.reference);

        clear_reference(&p.cat).await.expect("bỏ");
        assert_eq!(settings(&p.cat).await.expect("thiết lập"), NormalizeSettings::default());
        assert_eq!(p.recipe(5).await.normalize, before);
        assert!(close(look(&p, 1).await, wanted), "cảnh của ảnh chuẩn vẫn khoá");
        clear_reference(&p.cat).await.expect("bỏ lần hai không làm gì");
    }

    /// Không chọn được ảnh thì không có gì thay đổi.
    #[tokio::test]
    async fn an_unusable_reference_changes_nothing() {
        let p = project().await;
        assert!(set_reference(&p.cat, p.ids[0]).await.is_err(), "chưa cân");
        run(&p.cat).await.expect("cân");
        let second = p.scene_ids().await[1];
        let lock = ScenePatch {
            locked: Some(true),
            ..ScenePatch::default()
        };
        update_scene(&p.cat, second, lock).await.expect("khoá");
        let before = (p.recipe(0).await, p.groups().await);
        assert!(set_reference(&p.cat, p.ids[0]).await.is_err(), "mọi cảnh khác đã khoá");
        assert_eq!((p.recipe(0).await, p.groups().await), before);
        assert_eq!(settings(&p.cat).await.expect("thiết lập"), NormalizeSettings::default());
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

    /// Dự án cân bằng bản app cũ: chỉnh cảnh, đổi độ mạnh vẫn tính trên engine cũ, nên hình chỉ đổi đúng phần
    /// vừa chỉnh. Cảnh được tính lại thì sang engine mới; cảnh khoá đứng yên ở engine cũ.
    #[tokio::test]
    async fn scenes_of_the_old_engine_stay_there_until_solved_again() {
        let p = project().await;
        p.balance_with_the_old_app().await;
        let engines = async |i: usize, j: usize| (p.recipe(i).await.engine(), p.recipe(j).await.engine());
        assert_eq!(engines(0, 5).await, (Engine::V1, Engine::V1));
        let before = p.recipe(0).await;
        let [first, _] = p.scene_ids().await[..] else {
            panic!("phải có 2 cảnh")
        };
        update_scene(&p.cat, first, patch(0.5)).await.expect("chỉnh");
        let edited = p.recipe(0).await;
        assert!((edited.normalize.ev - before.normalize.ev - 0.5).abs() < 0.011);
        let softer = NormalizeSettings {
            strength: 0.8,
            ..NormalizeSettings::default()
        };
        set_settings(&p.cat, softer).await.expect("đổi độ mạnh");
        assert_eq!(engines(0, 5).await, (Engine::V1, Engine::V1));

        // Cảnh đầu đã khoá vì vừa được chỉnh; cảnh sau được chia lại và tính lại.
        let old = p.recipe(5).await;
        run(&p.cat).await.expect("cân lại");
        assert_eq!(engines(0, 5).await, (Engine::V1, Engine::V2));
        assert_eq!(p.recipe(0).await.normalize.ev, edited.normalize.ev);
        let new = p.recipe(5).await;
        assert_eq!(new.normalize.model_ref.as_deref(), Some(SOLVER_REF));
        assert_eq!(new.engine_version, ENGINE_VERSION);
        // Cùng mức da: phần cân bớt đúng lượng mà nền đã làm sáng sẵn. Độ mạnh riêng của ảnh còn nguyên.
        let shift = engine_upgrade_shift(BASELINE, NormalizeTarget::default().skin_display());
        let moved = new.normalize.ev - old.normalize.ev;
        assert!((moved - shift).abs() < 0.03, "{moved} so với {shift}");
        assert_eq!((new.normalize.strength, new.basic.exposure), (0.8, 0.0));
        let stored = p.cat.recipe(p.ids[5]).await.expect("đọc").expect("có recipe");
        assert_eq!(stored.engine_version, ENGINE_VERSION, "cột trong catalog theo recipe");
    }

    /// Ảnh vừa quay về mốc lịch sử của engine cũ trong một cảnh mới: không áp cho cả cảnh được.
    #[tokio::test]
    async fn a_photo_of_the_other_engine_cannot_drive_its_scene() {
        let p = project().await;
        run(&p.cat).await.expect("cân");
        let mut old = p.recipe(0).await;
        old.engine_version = "1.0.0".into();
        p.save(0, &old).await;
        let error = apply_from_photo(&p.cat, p.ids[0]).await.expect_err("phải từ chối");
        assert!(error.contains("nền màu"), "{error}");
        assert_eq!(p.recipe(0).await, old);
        assert!(p.groups().await.iter().all(|(_, locked)| !locked));
    }

    /// Ảnh chưa có nền phơi sáng và cũng không còn gì trong cache để đo thì chưa cân được.
    #[tokio::test]
    async fn photos_without_a_baseline_are_skipped() {
        let p = project().await;
        let source = p.cat.add_source(std::path::Path::new("E:/Ảnh")).await.expect("nguồn");
        let new = NewPhoto {
            source_path: "E:/Ảnh/10.ARW".into(),
            file_hash: "000000000000000a".into(),
            capture_time: Some(1_700_000_002),
            ..NewPhoto::default()
        };
        let id = p.cat.upsert_photos(source, &[new]).await.expect("ảnh")[0];
        measure::testutil::seed(&p.cat, id, "000000000000000a", [0.0; 2], 0.2, None).await;
        let summary = run(&p.cat).await.expect("cân");
        assert_eq!((summary.photos, summary.skipped), (10, 1));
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
        assert_eq!((photos[0].photo.id, photos[0].baseline_ev), (p.ids[5], BASELINE));
        assert!(photos[0].proxy.proxy_url.contains("/proxy/0000000000000005?token="));
        assert!(scene_photos(&p.cat, &server, 999_999).await.is_err());

        // JSON gửi UI phẳng và camelCase.
        let v = serde_json::to_value(&scene).expect("JSON");
        let first = &v["photos"][0];
        assert!(v["userWarmth"].is_number() && first["proxyMaskUrl"].is_string());
        assert!(first["recipe"]["normalize"]["ev"].is_number() && first["baselineEv"].is_number());
        let v = serde_json::to_value(o.settings).expect("JSON");
        assert_eq!(v["skinLightness"], 67.0);
    }
}
