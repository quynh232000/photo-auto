//! Schema `EditRecipe` (05-pipeline-spec §3): tham số chỉnh màu không phá huỷ.
//!
//! Mọi kiểu đều `Serialize`/`Deserialize` theo `snake_case` khớp tài liệu 05 §3 để lưu
//! trực tiếp vào bảng `recipe` của `pa-catalog` và file sidecar `.pa.json`.

use crate::local::MAX_LOCAL_AREAS;
use crate::tone::{Engine, engine_upgrade_offset, engine_upgrade_shift};
use serde::{Deserialize, Serialize};

/// Phiên bản schema recipe hiện tại.
pub const SCHEMA_VERSION: u32 = 1;

/// Khoảng nhiệt độ màu mà pipeline nhận (Kelvin).
pub(crate) const TEMP_RANGE: (f32, f32) = (2000.0, 25_000.0);

/// Phiên bản engine màu hiện tại (tăng major khi công thức làm đổi pixel). Recipe mới nhận bản này; recipe
/// đã lưu giữ bản cũ và vẫn vẽ như lúc lưu (xem [`Engine`]).
pub const ENGINE_VERSION: &str = "2.0.0";

/// Lớp chuẩn hoá tự động theo cụm cảnh (Phase 4), tách riêng khỏi chỉnh tay.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NormalizeAdjust {
    /// Bù phơi sáng chuẩn hoá (EV).
    pub ev: f32,
    /// Nhiệt độ màu chuẩn hoá (Kelvin, 2000–25000).
    pub temp: f32,
    /// Sắc độ xanh/hồng chuẩn hoá (-150..=150).
    pub tint: f32,
    /// Định danh cụm cảnh nếu có.
    pub scene_cluster_id: Option<String>,
    /// Độ mạnh áp dụng chuẩn hoá (0.0..=1.0).
    pub strength: f32,
    /// Định danh model/thuật toán sinh chuẩn hoá.
    pub model_ref: Option<String>,
}

impl Default for NormalizeAdjust {
    fn default() -> Self {
        Self {
            ev: 0.0,
            temp: 6500.0,
            tint: 0.0,
            scene_cluster_id: None,
            strength: 1.0,
            model_ref: None,
        }
    }
}

/// Nhóm thanh trượt cơ bản (chỉnh tay hoặc từ preset).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BasicAdjust {
    /// Phơi sáng tương đối (EV, thường -5..=5).
    pub exposure: f32,
    /// Độ lệch nhiệt độ màu tương đối (Kelvin).
    pub temp_offset: f32,
    /// Độ lệch sắc độ tương đối.
    pub tint_offset: f32,
    /// Tương phản (-100..=100).
    pub contrast: f32,
    /// Vùng sáng (-100..=100, bước 4).
    pub highlights: f32,
    /// Vùng tối (-100..=100, bước 4).
    pub shadows: f32,
    /// Điểm trắng (-100..=100, bước 4).
    pub whites: f32,
    /// Điểm đen (-100..=100, bước 4).
    pub blacks: f32,
    /// Độ rực bảo vệ tông da (-100..=100).
    pub vibrance: f32,
    /// Độ bão hoà toàn cục (-100..=100).
    pub saturation: f32,
}

/// 4 vùng tham số của Tone Curve (-100..=100).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ParametricCurve {
    /// Highlights (vùng sáng).
    pub h: f32,
    /// Lights (vùng trung sáng).
    pub l: f32,
    /// Darks (vùng trung tối).
    pub d: f32,
    /// Shadows (vùng tối).
    pub s: f32,
}

/// Đường cong tông màu (bước 7): các thanh trượt tham số, rồi đường cong chung, rồi đường cong riêng từng kênh.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToneCurve {
    /// 4 thanh trượt tham số.
    pub parametric: ParametricCurve,
    /// Đường cong chung cho cả ba kênh: các điểm `(x, y)` trong `[0, 1]`, sắp tăng dần theo `x`.
    pub points_rgb: Vec<[f32; 2]>,
    /// Đường cong riêng của kênh đỏ, áp sau đường cong chung; rỗng là không đổi.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub points_red: Vec<[f32; 2]>,
    /// Như `points_red`, cho kênh lục.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub points_green: Vec<[f32; 2]>,
    /// Như `points_red`, cho kênh lam.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub points_blue: Vec<[f32; 2]>,
}

impl Default for ToneCurve {
    fn default() -> Self {
        Self {
            parametric: ParametricCurve::default(),
            points_rgb: vec![[0.0, 0.0], [1.0, 1.0]],
            points_red: Vec::new(),
            points_green: Vec::new(),
            points_blue: Vec::new(),
        }
    }
}

/// Chỉnh H/S/L cho một dải màu (-100..=100).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HslBand {
    /// Dịch sắc độ (Hue, -100..=100 → khoảng ±30°).
    pub h: f32,
    /// Độ bão hoà (Saturation, -100..=100).
    pub s: f32,
    /// Độ sáng (Luminance, -100..=100).
    pub l: f32,
}

/// 8 dải màu HSL trong OkLCh (bước 8, thứ tự tăng dần theo góc hue).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HslAdjust {
    /// Đỏ (tâm ~20°).
    pub red: HslBand,
    /// Cam (tâm ~50°).
    pub orange: HslBand,
    /// Vàng (tâm ~95°).
    pub yellow: HslBand,
    /// Lục (tâm ~140°).
    pub green: HslBand,
    /// Lam ngọc (tâm ~195°).
    pub aqua: HslBand,
    /// Lam (tâm ~250°).
    pub blue: HslBand,
    /// Tím (tâm ~290°).
    pub purple: HslBand,
    /// Hồng/Đỏ tím (tâm ~330°).
    pub magenta: HslBand,
}

impl HslAdjust {
    /// Trả mảng 8 dải theo đúng thứ tự tâm hue `[20, 50, 95, 140, 195, 250, 290, 330]`.
    pub fn bands(&self) -> [HslBand; 8] {
        [
            self.red,
            self.orange,
            self.yellow,
            self.green,
            self.aqua,
            self.blue,
            self.purple,
            self.magenta,
        ]
    }

    /// `true` nếu mọi dải đều bằng 0.
    pub fn is_identity(&self) -> bool {
        self.bands().iter().all(|b| b.h == 0.0 && b.s == 0.0 && b.l == 0.0)
    }
}

/// Màu và độ sáng thêm vào một vùng sáng tối ([`ColorGrade`]).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GradeZone {
    /// Màu trên vòng màu (độ, 0..360): 0 đỏ, 60 vàng, 120 lục, 180 lam ngọc, 240 lam, 300 hồng tím.
    pub h: f32,
    /// Đậm nhạt (0..=100); 0 là không nhuộm màu.
    pub s: f32,
    /// Sáng hơn hoặc tối đi (-100..=100).
    pub l: f32,
}

/// Màu riêng cho vùng tối, vùng giữa, vùng sáng và cả ảnh (bước 9a, 05-pipeline-spec §2.3). Các số cùng nghĩa với Color
/// Grading của Lightroom.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ColorGrade {
    /// Vùng tối.
    pub shadows: GradeZone,
    /// Vùng giữa.
    pub midtones: GradeZone,
    /// Vùng sáng.
    pub highlights: GradeZone,
    /// Cả ảnh như nhau.
    pub global: GradeZone,
    /// Pha trộn (0..=100): các vùng lấn sang nhau nhiều hay ít.
    pub blending: f32,
    /// Cân bằng (-100..=100): âm thì vùng tối rộng ra, dương thì vùng sáng rộng ra.
    pub balance: f32,
}

impl Default for ColorGrade {
    fn default() -> Self {
        let none = GradeZone::default();
        Self {
            shadows: none,
            midtones: none,
            highlights: none,
            global: none,
            blending: 50.0,
            balance: 0.0,
        }
    }
}

impl ColorGrade {
    /// Bốn vùng theo thứ tự tối, giữa, sáng, cả ảnh.
    pub fn zones(&self) -> [GradeZone; 4] {
        [self.shadows, self.midtones, self.highlights, self.global]
    }

    /// `true` khi mọi số đang ở mặc định.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// `true` khi có làm đổi ảnh.
    pub fn is_active(&self) -> bool {
        self.zones().iter().any(|z| z.s > 0.0 || z.l != 0.0)
    }
}

/// Một mức chỉnh da.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SkinLevel {
    /// Làm mịn (0..=100): giảm nếp loang sáng tối và vết nhỏ, giữ đường nét của mặt.
    pub smooth: f32,
    /// Đều màu (0..=100): giảm mảng đỏ, vàng không đều trên da.
    pub even: f32,
}

impl SkinLevel {
    /// `true` khi mức này làm đổi ảnh.
    pub fn is_active(&self) -> bool {
        self.smooth > 0.0 || self.even > 0.0
    }
}

/// Mức chỉnh da riêng của một người, **thay cho** mức chung của ảnh.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SkinPerson {
    /// Tâm khuôn mặt `[x, y]`, 0..=1 theo chiều rộng và chiều cao ảnh đã xoay đúng chiều, chưa cắt. Áp cho khuôn mặt
    /// nằm ở đó; ảnh không có mặt nào ở đó thì mục này không làm gì.
    pub at: [f32; 2],
    /// Như [`SkinLevel::smooth`].
    pub smooth: f32,
    /// Như [`SkinLevel::even`].
    pub even: f32,
}

/// Chỉnh da (05-pipeline-spec §6.1). Chỉ tác động lên vùng da của những người có khuôn mặt trong ảnh.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SkinRetouch {
    /// Mức chung, như [`SkinLevel::smooth`].
    pub smooth: f32,
    /// Mức chung, như [`SkinLevel::even`].
    pub even: f32,
    /// Những người có mức riêng; rỗng thì mọi người theo mức chung.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<SkinPerson>,
}

impl SkinRetouch {
    /// `true` khi có chỉnh da cho ít nhất một người, tức cần bản đồ da của ảnh.
    pub fn is_active(&self) -> bool {
        self.level().is_active() || self.people.iter().any(|p| p.smooth > 0.0 || p.even > 0.0)
    }

    /// Mức chung của ảnh.
    pub fn level(&self) -> SkinLevel {
        SkinLevel {
            smooth: self.smooth,
            even: self.even,
        }
    }

    /// Đổi mức chung; mức riêng của từng người giữ nguyên.
    pub fn set_level(&mut self, SkinLevel { smooth, even }: SkinLevel) {
        (self.smooth, self.even) = (smooth, even);
    }
}

/// Một nét cọ trên ảnh gốc đã xoay đúng chiều, chưa cắt.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BrushStroke {
    /// Bán kính cọ, theo tỉ lệ cạnh dài của ảnh.
    pub radius: f32,
    /// Nét khoanh tròn quanh vật: phần bên trong cũng được chọn.
    pub fill: bool,
    /// Các điểm `[x, y]` nối tiếp nhau, 0..=1 theo chiều rộng và chiều cao ảnh.
    pub points: Vec<[f32; 2]>,
}

/// Một lần xoá vật thể (05-pipeline-spec §6.2): vùng được tô và cách dựng lại nó.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct InpaintOp {
    /// Định danh trong recipe, để giao diện nhận ra vùng nào.
    pub id: String,
    /// Các nét cọ tạo thành vùng cần xoá.
    pub strokes: Vec<BrushStroke>,
    /// Lần thử thứ mấy (từ 0); mỗi lần cho một kết quả khác.
    pub variant: u32,
}

/// Mức bóp eo lớn nhất (thanh trượt ở 100): eo hẹp đi chừng này phần bề ngang.
pub const MAX_WAIST_SQUEEZE: f32 = 0.12;

/// Một lần bóp eo cho một người (05-pipeline-spec §7). Người dùng kéo một đường ngang eo, từ mép này sang mép kia.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WaistOp {
    /// Định danh trong recipe, để giao diện nhận ra vùng nào.
    pub id: String,
    /// Một mép eo, 0..=1 theo chiều rộng và chiều cao ảnh đã xoay đúng chiều, chưa cắt.
    pub from: [f32; 2],
    /// Mép eo bên kia.
    pub to: [f32; 2],
    /// Ảnh hưởng tắt hẳn ở khoảng cách này phía trên và phía dưới đường eo, theo tỉ lệ độ dài đường eo.
    pub reach: f32,
    /// Mức bóp (0..=100); 100 là [`MAX_WAIST_SQUEEZE`].
    pub amount: f32,
}

impl Default for WaistOp {
    fn default() -> Self {
        Self {
            id: String::new(),
            from: [0.0; 2],
            to: [0.0; 2],
            reach: 0.8,
            amount: 0.0,
        }
    }
}

/// Một phép sửa điểm ảnh. Các phép áp lần lượt, phép sau thấy kết quả của phép trước.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RetouchOp {
    /// Xoá vật thể.
    Inpaint(InpaintOp),
    /// Bóp eo.
    Waist(WaistOp),
}

impl RetouchOp {
    /// `true` khi phép này có làm đổi ảnh: xoá vật thì luôn có, bóp eo ở mức 0 thì không.
    pub fn is_active(&self) -> bool {
        match self {
            Self::Inpaint(_) => true,
            Self::Waist(waist) => waist.amount > 0.0,
        }
    }
}

/// Một nét cọ thêm vào hoặc bớt khỏi vùng chỉnh, trên ảnh đã xoay đúng chiều, chưa cắt.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalStroke {
    /// `true` = bớt khỏi vùng, `false` = thêm vào.
    pub erase: bool,
    /// Bán kính cọ, theo tỉ lệ cạnh dài của ảnh; nửa ngoài tan dần.
    pub radius: f32,
    /// Các điểm `[x, y]` nối tiếp nhau, 0..=1 theo chiều rộng và chiều cao ảnh.
    pub points: Vec<[f32; 2]>,
}

/// Hình của một vùng chỉnh, trước khi đảo và tô thêm. Toạ độ 0..=1 theo ảnh đã xoay đúng chiều, chưa cắt.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LocalShape {
    /// Trống: vùng chỉ gồm những chỗ được tô cọ.
    #[default]
    Brush,
    /// Mọi người trong ảnh, do AI tìm. Đảo lại thành nền.
    Person,
    /// Dải chuyển: đậm hoàn toàn từ `from` trở ra sau, tắt hẳn từ `to` trở đi.
    Linear {
        /// Chỗ còn đậm hoàn toàn.
        from: [f32; 2],
        /// Chỗ tắt hẳn.
        to: [f32; 2],
    },
    /// Hình tròn hoặc bầu dục.
    Radial {
        /// Tâm.
        center: [f32; 2],
        /// Bán kính ngang và dọc, theo tỉ lệ **cạnh dài** của ảnh.
        radius: [f32; 2],
        /// Phần bán kính dùng để tan dần ra mép (0..=1).
        feather: f32,
    },
}

/// Một vùng chỉnh riêng (05-pipeline-spec §2.1).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalArea {
    /// Định danh trong recipe, để giao diện nhận ra vùng nào.
    pub id: String,
    /// Hình của vùng.
    pub shape: LocalShape,
    /// Chỉnh phần nằm **ngoài** hình.
    pub invert: bool,
    /// Các nét cọ thêm bớt, áp sau khi đảo, nét sau đè nét trước.
    pub strokes: Vec<LocalStroke>,
    /// Sáng hơn hoặc tối đi (EV).
    pub exposure: f32,
    /// Tương phản (-100..=100).
    pub contrast: f32,
    /// Ấm (dương) hoặc lạnh (âm), -100..=100.
    pub warmth: f32,
    /// Độ màu (-100..=100); -100 là đen trắng.
    pub saturation: f32,
}

impl LocalArea {
    /// `true` khi vùng có làm đổi ảnh.
    pub fn is_active(&self) -> bool {
        [self.exposure, self.contrast, self.warmth, self.saturation] != [0.0; 4]
    }
}

/// Hiệu ứng cả ảnh (05-pipeline-spec §2.2). Mọi số bằng 0 là tắt.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Effects {
    /// Độ trong (-100..=100): làm rõ hoặc làm mềm chi tiết nhỏ mà không đổi sáng tối của từng mảng lớn.
    pub clarity: f32,
    /// Viền ảnh (-100..=100): âm là tối dần ra bốn góc, dương là sáng dần. Theo khung đã cắt.
    pub vignette: f32,
    /// Hạt phim (0..=100).
    pub grain: f32,
    /// Khử nhiễu (0..=100). Tuỳ từng ảnh chụp nên không nằm trong preset.
    pub denoise: f32,
}

impl Effects {
    /// `true` khi không có hiệu ứng nào.
    pub fn is_off(&self) -> bool {
        *self == Self::default()
    }
}

/// Tham chiếu một file LUT 3D sáng tạo (`.cube`, bước 10).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LutRef {
    /// Băm SHA-256 hoặc định danh LUT.
    pub hash: String,
    /// Tên hiển thị của LUT.
    pub name: String,
    /// Độ mạnh pha trộn (0.0..=1.0).
    pub strength: f32,
    /// Không gian đầu vào (mặc định `rec709_g24`).
    pub input_space: String,
}

impl Default for LutRef {
    fn default() -> Self {
        Self {
            hash: String::new(),
            name: String::new(),
            strength: 1.0,
            input_space: "rec709_g24".to_string(),
        }
    }
}

/// Preset mà ảnh đang dùng. Chỉ để giao diện nhớ: các số của preset đã nằm sẵn trong recipe, pipeline màu không đọc
/// phần này.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PresetRef {
    /// Định danh preset.
    pub id: String,
    /// Độ đậm (0..=1): các số của preset trong recipe đã nhân với mức này.
    pub strength: f32,
}

impl Default for PresetRef {
    fn default() -> Self {
        Self {
            id: String::new(),
            strength: 1.0,
        }
    }
}

/// Vùng cắt và góc xoay chuẩn hoá theo kích thước ảnh (0..=1).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CropRect {
    /// Góc trái (0..=1).
    pub x: f32,
    /// Góc trên (0..=1).
    pub y: f32,
    /// Chiều rộng (0..=1).
    pub w: f32,
    /// Chiều cao (0..=1).
    pub h: f32,
    /// Góc xoay (độ).
    pub angle: f32,
}

impl Default for CropRect {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
            angle: 0.0,
        }
    }
}

/// Toàn bộ công thức chỉnh sửa không phá huỷ của một ảnh (05-pipeline-spec §3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditRecipe {
    /// Phiên bản schema (hiện tại = 1).
    pub schema_version: u32,
    /// Phiên bản engine màu mà các con số trong recipe được chỉnh trên đó (xem [`EditRecipe::engine`]).
    pub engine_version: String,
    /// Profile máy ảnh (`"auto"` hoặc định danh profile riêng).
    pub camera_profile: String,
    /// Lớp chuẩn hoá cảnh (Smart Normalize).
    pub normalize: NormalizeAdjust,
    /// Thanh trượt cơ bản.
    pub basic: BasicAdjust,
    /// Đường cong tông màu.
    pub tone_curve: ToneCurve,
    /// Chỉnh HSL 8 dải.
    pub hsl: HslAdjust,
    /// Màu riêng cho vùng tối, vùng giữa, vùng sáng.
    #[serde(skip_serializing_if = "ColorGrade::is_default")]
    pub grade: ColorGrade,
    /// LUT sáng tạo nếu có.
    pub lut_ref: Option<LutRef>,
    /// Preset đang dùng nếu có.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset_ref: Option<PresetRef>,
    /// Độ trong, viền ảnh, hạt phim, khử nhiễu.
    #[serde(skip_serializing_if = "Effects::is_off")]
    pub effects: Effects,
    /// Làm mịn da và đều màu da.
    pub skin: SkinRetouch,
    /// Các vật đã xoá và các lần bóp eo. Vị trí chỉ đúng với chính ảnh này nên không theo preset hay sao chép chỉnh sửa.
    pub retouch_ops: Vec<RetouchOp>,
    /// Các vùng chỉnh riêng. Chỉ đúng với chính ảnh này nên không theo preset; sao chép chỉnh sửa chỉ mang theo các vùng
    /// Người và Nền chưa tô cọ.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub local: Vec<LocalArea>,
    /// Vùng cắt/xoay nếu có.
    pub crop: Option<CropRect>,
}

impl Default for EditRecipe {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            engine_version: ENGINE_VERSION.to_string(),
            camera_profile: "auto".to_string(),
            normalize: NormalizeAdjust::default(),
            basic: BasicAdjust::default(),
            tone_curve: ToneCurve::default(),
            hsl: HslAdjust::default(),
            grade: ColorGrade::default(),
            lut_ref: None,
            preset_ref: None,
            effects: Effects::default(),
            skin: SkinRetouch::default(),
            retouch_ops: Vec::new(),
            local: Vec::new(),
            crop: None,
        }
    }
}

impl EditRecipe {
    /// Các vùng chỉnh riêng được dùng: [`MAX_LOCAL_AREAS`] vùng đầu.
    pub fn local_areas(&self) -> &[LocalArea] {
        &self.local[..self.local.len().min(MAX_LOCAL_AREAS)]
    }

    /// `true` khi có vùng đang chỉnh theo người hoặc nền, tức cần mask người của ảnh.
    pub fn needs_person_mask(&self) -> bool {
        self.local_areas()
            .iter()
            .any(|a| a.shape == LocalShape::Person && a.is_active())
    }

    /// `true` khi người dùng **đã chỉnh** ảnh (02-domain): có thanh trượt, preset, khung cắt, chỉnh da, vùng chỉnh hay vật
    /// đã xoá đang làm đổi ảnh.
    ///
    /// Phần cân tự động theo cảnh ([`NormalizeAdjust`]) không tính, vì nó có ở mọi ảnh của dự án. Recipe đã đưa về mặc định,
    /// và những mục còn nằm đó nhưng mọi mức bằng 0, cũng không tính.
    pub fn is_edited(&self) -> bool {
        self.basic != BasicAdjust::default()
            || self.tone_curve != ToneCurve::default()
            || !self.hsl.is_identity()
            || self.grade.is_active()
            || self.lut_ref.as_ref().is_some_and(|lut| lut.strength > 0.0)
            || !self.effects.is_off()
            || self.skin.is_active()
            || self.retouch_ops.iter().any(RetouchOp::is_active)
            || self.local.iter().any(LocalArea::is_active)
            || self.crop.is_some_and(|crop| crop != CropRect::default())
    }

    /// Nhiệt độ màu (Kelvin) của riêng lớp chuẩn hoá: nền mà chỉnh tay cộng thêm vào.
    pub fn normalized_temp(&self) -> f32 {
        6500.0 + (self.normalize.temp - 6500.0) * self.normalize.strength
    }

    /// Nhiệt độ màu hiệu dụng (Kelvin) sau khi cộng lớp chuẩn hoá và chỉnh tay.
    pub fn effective_temp(&self) -> f32 {
        let (low, high) = TEMP_RANGE;
        (self.normalized_temp() + self.basic.temp_offset).clamp(low, high)
    }

    /// Sắc độ hiệu dụng sau khi cộng lớp chuẩn hoá và chỉnh tay.
    pub fn effective_tint(&self) -> f32 {
        let norm_tint = self.normalize.tint * self.normalize.strength;
        (norm_tint + self.basic.tint_offset).clamp(-150.0, 150.0)
    }

    /// Phơi sáng hiệu dụng (EV) sau khi cộng lớp chuẩn hoá và chỉnh tay, chưa gồm nền phơi sáng.
    pub fn effective_ev(&self) -> f32 {
        self.normalize.ev * self.normalize.strength + self.basic.exposure
    }

    /// Engine màu của recipe này.
    pub fn engine(&self) -> Engine {
        Engine::of(&self.engine_version)
    }

    /// Tổng EV nhân vào ảnh làm việc: phơi sáng của recipe cộng **nền phơi sáng** `baseline_ev` của ảnh.
    ///
    /// Nền là lượng EV để ảnh chưa chỉnh gì sáng bằng JPEG của máy, đo riêng cho từng file. Recipe engine 1
    /// không có khái niệm này nên `baseline_ev` bị bỏ qua.
    pub fn exposure_with_baseline(&self, baseline_ev: f32) -> f32 {
        match self.engine() {
            Engine::V1 => self.effective_ev(),
            Engine::V2 => baseline_ev + self.effective_ev(),
        }
    }

    /// Chuyển recipe engine 1 sang engine hiện tại; recipe đã ở engine mới thì không đổi.
    ///
    /// - `baseline_ev`: nền phơi sáng của ảnh.
    /// - `display`: mức sáng hiển thị (tuyến tính 0..1) của chủ thể, thường là da, khi ảnh được cân đủ; với ảnh
    ///   chưa cân là mức mà phơi sáng chỉnh tay nhắm tới.
    ///
    /// Phần cân được quy đổi để chủ thể vẫn ở mức `display`. Ảnh có chỉnh tay phơi sáng thì chủ thể hiện ra
    /// **đúng như cũ**, nên con số chỉnh tay cũng đổi theo đường cong mới ([`engine_upgrade_offset`]).
    ///
    /// Phần còn lại đi theo nghĩa mới của thang phơi sáng, trong đó 0 là "sáng như JPEG của máy": ảnh chưa
    /// chỉnh phơi sáng lần nào thì sáng bằng JPEG; ảnh cân ở độ mạnh dưới 1 mà không chỉnh tay thì nằm giữa
    /// JPEG và mức cân. Các thanh trượt khác giữ nguyên số.
    pub fn upgrade_engine(&mut self, baseline_ev: f32, display: f32) {
        if self.engine() != Engine::V1 {
            return;
        }
        self.engine_version = ENGINE_VERSION.to_string();
        let tidy = |v: f32| (v * 100.0).round() / 100.0;
        let old_ev = self.effective_ev();
        let balanced = self.normalize.ev != 0.0 || self.normalize.scene_cluster_id.is_some();
        // Phơi sáng (EV) đưa chủ thể tới mức `display`, và ảnh đang lệch khỏi đó bao nhiêu.
        let on_target = if balanced { self.normalize.ev } else { old_ev };
        let offset = old_ev - on_target;
        let new_on_target = on_target + engine_upgrade_shift(baseline_ev, display);
        if balanced {
            self.normalize.ev = tidy(new_on_target);
        }
        if self.basic.exposure != 0.0 {
            let new_ev = new_on_target + engine_upgrade_offset(offset, display);
            self.basic.exposure = tidy(new_ev - self.normalize.ev * self.normalize.strength);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tone::ToneMap;

    /// Recipe engine 1 với phơi sáng cân sẵn và phơi sáng chỉnh tay cho trước.
    fn old(normalize: f32, exposure: f32) -> EditRecipe {
        let mut r = EditRecipe {
            engine_version: "1.0.0".to_owned(),
            ..EditRecipe::default()
        };
        r.normalize.ev = normalize;
        r.basic.exposure = exposure;
        r
    }

    #[test]
    fn baseline_counts_only_from_engine_two() {
        assert_eq!(old(0.5, 0.25).exposure_with_baseline(1.2), 0.75);
        let mut new = EditRecipe::default();
        new.basic.exposure = 0.25;
        assert!((new.exposure_with_baseline(1.2) - 1.45).abs() < 1e-6);
    }

    /// Sau khi chuyển engine, chủ thể hiện ra sáng như cũ, dù ảnh đang được chỉnh lệch khỏi mức cân.
    #[test]
    fn upgrade_keeps_the_brightness_of_the_subject() {
        let display = 0.366;
        for (normalize, strength, exposure, baseline) in [
            (2.3, 1.0, 0.0, 1.16),
            (2.3, 1.0, 1.05, 1.16),
            (2.3, 1.0, -0.7, 1.16),
            (0.0, 1.0, 1.8, 0.23),
            (3.9, 1.0, 0.0, 1.9),
            (2.4, 0.5, 0.6, 1.2),
            (2.4, 0.0, 1.5, 1.2),
        ] {
            let mut before = old(normalize, exposure);
            before.normalize.strength = strength;
            let mut after = before.clone();
            after.upgrade_engine(baseline, display);
            assert_eq!(after.engine(), Engine::V2);
            // Giá trị cảm biến của chủ thể: ở mức `display` khi cân đủ, hoặc khi chỉnh tay nếu chưa cân.
            let on_target = if normalize == 0.0 { exposure } else { normalize };
            let old_map = ToneMap::reinhard(0.0);
            let sensor = old_map.inverse(display) / on_target.exp2();
            let was = old_map.eval(sensor * before.effective_ev().exp2());
            let ev = after.exposure_with_baseline(baseline);
            let shown = ToneMap::film(ev, 0.0).eval(sensor * ev.exp2());
            assert!(
                (shown - was).abs() < 0.02,
                "{normalize} {strength} {exposure}: {was} → {shown}"
            );
        }
    }

    /// Đặt một phần của recipe mặc định.
    type Change = fn(&mut EditRecipe);

    /// Cân theo cảnh, recipe mặc định và những mục để ở mức 0 thì chưa phải là "đã chỉnh".
    #[test]
    fn automatic_or_idle_parts_are_not_edits() {
        assert!(!EditRecipe::default().is_edited());
        let idle: [(&str, Change); 8] = [
            ("cân theo cảnh", |r| {
                r.normalize.ev = 0.8;
                r.normalize.temp = 5200.0;
                r.normalize.scene_cluster_id = Some("12".into());
            }),
            ("engine cũ", |r| r.engine_version = "1.0.0".into()),
            ("preset ở độ đậm 0", |r| {
                r.preset_ref = Some(PresetRef {
                    id: "p".into(),
                    strength: 0.0,
                });
                r.lut_ref = Some(LutRef {
                    strength: 0.0,
                    ..LutRef::default()
                });
            }),
            ("độ pha trộn mà chưa nhuộm màu", |r| r.grade.blending = 80.0),
            ("người có mức da 0", |r| {
                r.skin.people = vec![SkinPerson::default()]
            }),
            ("vùng chưa chỉnh gì", |r| r.local = vec![LocalArea::default()]),
            ("bóp eo mức 0", |r| {
                r.retouch_ops = vec![RetouchOp::Waist(WaistOp::default())]
            }),
            ("khung cắt cả ảnh", |r| r.crop = Some(CropRect::default())),
        ];
        for (what, change) in idle {
            let mut recipe = EditRecipe::default();
            change(&mut recipe);
            assert!(!recipe.is_edited(), "{what}");
        }
    }

    /// Mỗi loại chỉnh tay đều đủ để ảnh được coi là "đã chỉnh".
    #[test]
    fn every_kind_of_hand_edit_counts() {
        let edits: [(&str, Change); 13] = [
            ("phơi sáng", |r| r.basic.exposure = -0.05),
            ("màu rực", |r| r.basic.vibrance = 5.0),
            ("đường cong", |r| {
                r.tone_curve.points_rgb = vec![[0.0, 0.05], [1.0, 1.0]]
            }),
            ("đường cong tham số", |r| r.tone_curve.parametric.s = 4.0),
            ("HSL", |r| r.hsl.orange.l = 3.0),
            ("màu theo vùng", |r| r.grade.shadows.s = 10.0),
            ("LUT", |r| r.lut_ref = Some(LutRef::default())),
            ("viền ảnh", |r| r.effects.vignette = -10.0),
            ("da của một người", |r| {
                r.skin.people = vec![SkinPerson {
                    smooth: 20.0,
                    ..SkinPerson::default()
                }];
            }),
            ("xoá vật", |r| {
                r.retouch_ops = vec![RetouchOp::Inpaint(InpaintOp::default())]
            }),
            ("bóp eo", |r| {
                r.retouch_ops = vec![RetouchOp::Waist(WaistOp {
                    amount: 10.0,
                    ..WaistOp::default()
                })];
            }),
            ("một vùng", |r| {
                r.local = vec![LocalArea {
                    warmth: 8.0,
                    ..LocalArea::default()
                }]
            }),
            ("xoay", |r| {
                r.crop = Some(CropRect {
                    angle: 1.5,
                    ..CropRect::default()
                })
            }),
        ];
        for (what, change) in edits {
            let mut recipe = EditRecipe::default();
            change(&mut recipe);
            assert!(recipe.is_edited(), "{what}");
        }
    }

    /// Recipe lưu trước khi có chỉnh da vẫn đọc được.
    #[test]
    fn skin_defaults_to_off() {
        let mut saved = serde_json::to_value(EditRecipe::default()).unwrap();
        saved.as_object_mut().unwrap().remove("skin");
        let mut recipe: EditRecipe = serde_json::from_value(saved).unwrap();
        assert!(!recipe.skin.is_active());
        recipe.skin.smooth = 40.0;
        assert!(recipe.skin.is_active());
    }

    /// Mức riêng từng người: không có thì JSON y như trước, có thì lưu và đọc lại đúng, và mức chung 0 vẫn cần bản đồ.
    #[test]
    fn skin_people_are_optional_and_roundtrip() {
        let mut skin = SkinRetouch::default();
        assert!(serde_json::to_value(&skin).unwrap().get("people").is_none());
        let person = SkinPerson {
            at: [0.41234, 0.3],
            ..SkinPerson::default()
        };
        skin.people = vec![person];
        assert!(!skin.is_active(), "mọi mức đều 0");
        skin.people.push(SkinPerson { smooth: 60.0, ..person });
        assert!(skin.is_active());
        let json = serde_json::to_string(&skin).unwrap();
        assert!(json.contains("0.41234"), "{json}");
        assert_eq!(serde_json::from_str::<SkinRetouch>(&json).unwrap(), skin);
        skin.set_level(SkinLevel {
            smooth: 10.0,
            even: 5.0,
        });
        assert_eq!((skin.level().even, skin.people.len()), (5.0, 2));
    }

    /// Recipe không dùng hiệu ứng lưu y như trước khi có phần này.
    #[test]
    fn effects_are_optional() {
        let mut recipe = EditRecipe::default();
        assert!(serde_json::to_value(&recipe).unwrap().get("effects").is_none());
        recipe.effects.denoise = 40.0;
        recipe.effects.grain = 10.0;
        let json = serde_json::to_string(&recipe).unwrap();
        assert_eq!(serde_json::from_str::<EditRecipe>(&json).unwrap(), recipe);
    }

    /// Recipe không có màu theo vùng hay đường cong từng kênh lưu y như trước; có thì lưu và đọc lại đúng.
    #[test]
    fn grade_and_channel_curves_are_optional() {
        let plain = serde_json::to_value(EditRecipe::default()).unwrap();
        assert!(plain.get("grade").is_none());
        assert!(plain["tone_curve"].get("points_red").is_none());
        // Chỉ ghi vài số: số thiếu là mặc định, gồm Pha trộn 50.
        let text =
            r#"{"grade": {"shadows": {"h": 220, "s": 15}}, "tone_curve": {"points_blue": [[0, 0.1], [1, 0.9]]}}"#;
        let preset: EditRecipe = serde_json::from_str(text).unwrap();
        assert_eq!((preset.grade.blending, preset.grade.shadows.s), (50.0, 15.0));
        assert!(preset.grade.is_active() && !EditRecipe::default().grade.is_active());
        assert_eq!(preset.tone_curve.points_rgb, ToneCurve::default().points_rgb);
        let json = serde_json::to_string(&preset).unwrap();
        assert_eq!(serde_json::from_str::<EditRecipe>(&json).unwrap(), preset);
    }

    /// Recipe không dùng preset lưu y như trước; có thì lưu và đọc lại đúng.
    #[test]
    fn preset_ref_is_optional() {
        assert!(
            serde_json::to_value(EditRecipe::default())
                .unwrap()
                .get("preset_ref")
                .is_none()
        );
        let text = r#"{"preset_ref":{"id":"builtin-am-nhe","strength":0.6},"basic":{"contrast":3.6}}"#;
        let faded: EditRecipe = serde_json::from_str(text).unwrap();
        assert_eq!(faded.preset_ref.as_ref().map(|p| p.strength), Some(0.6));
        let json = serde_json::to_string(&faded).unwrap();
        assert_eq!(serde_json::from_str::<EditRecipe>(&json).unwrap(), faded);
    }

    /// Các vật đã xoá lưu đúng dạng JSON của 05 §3, recipe cũ không có vẫn đọc được.
    #[test]
    fn retouch_ops_roundtrip() {
        let json = serde_json::json!({
            "retouch_ops": [{
                "kind": "inpaint", "id": "a1", "variant": 1,
                "strokes": [{ "radius": 0.01, "fill": true, "points": [[0.1, 0.2], [0.3, 0.4]] }],
            }],
        });
        let mut recipe: EditRecipe = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(recipe.retouch_ops.len(), 1);
        let waist = r#"{"kind":"waist","id":"b","from":[0.4,0.5],"to":[0.6,0.5],"amount":40}"#;
        recipe.retouch_ops.push(serde_json::from_str(waist).unwrap());
        assert!(matches!(&recipe.retouch_ops[1], RetouchOp::Waist(w) if w.amount == 40.0 && w.reach == 0.8));
        let back = serde_json::to_string(&recipe).unwrap();
        assert_eq!(serde_json::from_str::<EditRecipe>(&back).unwrap(), recipe);
        assert!(serde_json::from_str::<EditRecipe>("{}").unwrap().retouch_ops.is_empty());
    }

    #[test]
    fn upgrade_leaves_untouched_exposure_and_new_recipes_alone() {
        let mut plain = old(0.0, 0.0);
        plain.basic.contrast = 12.0;
        plain.upgrade_engine(1.2, 0.366);
        let mut wanted = EditRecipe::default();
        wanted.basic.contrast = 12.0;
        assert_eq!(plain, wanted, "ảnh chưa chỉnh phơi sáng nhận nền mới");

        // Cân ở độ mạnh 0,6, không chỉnh tay: độ mạnh giữ nguyên, không tự sinh ra phơi sáng chỉnh tay.
        let mut soft = old(2.3, 0.0);
        soft.normalize.strength = 0.6;
        soft.upgrade_engine(1.2, 0.366);
        assert_eq!((soft.normalize.strength, soft.basic.exposure), (0.6, 0.0));
        // Ảnh thuộc một cảnh có lượng cân đúng bằng 0 vẫn là ảnh đã cân.
        let mut zero = old(0.0, 0.0);
        zero.normalize.scene_cluster_id = Some("sc_1".to_owned());
        zero.upgrade_engine(1.2, 0.366);
        assert!(zero.normalize.ev < -1.5, "{}", zero.normalize.ev);

        let mut new = EditRecipe::default();
        new.basic.exposure = 0.7;
        let same = new.clone();
        new.upgrade_engine(1.2, 0.366);
        assert_eq!(new, same);
    }
}
