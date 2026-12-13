//! Schema `EditRecipe` (05-pipeline-spec §3): tham số chỉnh màu không phá huỷ.
//!
//! Mọi kiểu đều `Serialize`/`Deserialize` theo `snake_case` khớp tài liệu 05 §3 để lưu
//! trực tiếp vào bảng `recipe` của `pa-catalog` và file sidecar `.pa.json`.

use serde::{Deserialize, Serialize};

/// Phiên bản schema recipe hiện tại.
pub const SCHEMA_VERSION: u32 = 1;

/// Phiên bản engine màu hiện tại (tăng major khi công thức làm đổi pixel).
pub const ENGINE_VERSION: &str = "1.0.0";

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

/// Đường cong tông màu (bước 7): kết hợp dạng tham số và các điểm điều khiển RGB.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToneCurve {
    /// 4 thanh trượt tham số.
    pub parametric: ParametricCurve,
    /// Danh sách điểm `(x, y)` trong `[0, 1]`, sắp tăng dần theo `x`.
    pub points_rgb: Vec<[f32; 2]>,
}

impl Default for ToneCurve {
    fn default() -> Self {
        Self {
            parametric: ParametricCurve::default(),
            points_rgb: vec![[0.0, 0.0], [1.0, 1.0]],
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
    /// Phiên bản engine màu (hiện tại = `"1.0.0"`).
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
    /// LUT sáng tạo nếu có.
    pub lut_ref: Option<LutRef>,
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
            lut_ref: None,
            crop: None,
        }
    }
}

impl EditRecipe {
    /// Nhiệt độ màu hiệu dụng (Kelvin) sau khi cộng lớp chuẩn hoá và chỉnh tay.
    pub fn effective_temp(&self) -> f32 {
        let norm_temp = 6500.0 + (self.normalize.temp - 6500.0) * self.normalize.strength;
        (norm_temp + self.basic.temp_offset).clamp(2000.0, 25000.0)
    }

    /// Sắc độ hiệu dụng sau khi cộng lớp chuẩn hoá và chỉnh tay.
    pub fn effective_tint(&self) -> f32 {
        let norm_tint = self.normalize.tint * self.normalize.strength;
        (norm_tint + self.basic.tint_offset).clamp(-150.0, 150.0)
    }

    /// Phơi sáng hiệu dụng (EV) sau khi cộng lớp chuẩn hoá và chỉnh tay.
    pub fn effective_ev(&self) -> f32 {
        self.normalize.ev * self.normalize.strength + self.basic.exposure
    }

    /// Áp một preset lên recipe hiện tại theo quy tắc 05 §3:
    /// không đụng `normalize` và `crop`; giữ `exposure`/`temp_offset`/`tint_offset`
    /// trừ khi `include_wb_exposure = true`.
    pub fn apply_preset(&mut self, preset: &EditRecipe, include_wb_exposure: bool) {
        let prev_exp = self.basic.exposure;
        let prev_temp = self.basic.temp_offset;
        let prev_tint = self.basic.tint_offset;

        self.basic = preset.basic.clone();
        if !include_wb_exposure {
            self.basic.exposure = prev_exp;
            self.basic.temp_offset = prev_temp;
            self.basic.tint_offset = prev_tint;
        }
        self.tone_curve = preset.tone_curve.clone();
        self.hsl = preset.hsl.clone();
        self.lut_ref = preset.lut_ref.clone();
    }
}
