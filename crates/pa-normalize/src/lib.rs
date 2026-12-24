//! `pa-normalize`: Smart Normalize (05 §5, ADR-07). Chia job thành **cảnh** rồi cho cả cảnh cùng một
//! độ sáng và một màu ánh sáng, để một preset áp lên mọi ảnh ra kết quả đồng đều.
//!
//! Tính toán thuần và tất định: không đọc file, không đọc catalog, không gọi model. Tầng app chạy hai
//! bước:
//!
//! 1. **Đo** mỗi ảnh một lần ([`measure_color`], [`measure_skin`]) trên bản thu nhỏ của ảnh làm việc,
//!    lưu kết quả vào bảng `analysis`.
//! 2. **Giải** cả dự án ([`Normalizer`]) từ các số đo đã lưu: chia cảnh, rồi ước lượng EV và WB cho
//!    từng ảnh. Chỉ mất vài chục ms cho vài trăm ảnh, nên đổi mục tiêu, tách hay gộp cảnh là thấy ngay.
//!
//! Embedding AI là **tuỳ chọn**: có thì ảnh giống nhau được làm mượt cùng nhau, không có thì chỉ dựa
//! vào thời gian chụp. Khuôn mặt cũng vậy: không có mặt thì ước lượng theo màu xám và độ sáng khung
//! hình, với độ tin thấp hơn.
//!
//! | Module | Nội dung |
//! |---|---|
//! | `light` | [`LightSource`] (mired, tint) tuyệt đối, [`CameraWhite`]: quy màu về một mốc chung, bất kể WB lúc chụp |
//! | `target` | [`NormalizeTarget`]: độ sáng da, độ ấm mong muốn |
//! | `measure` | [`measure_color`], [`measure_skin`]: số đo của một ảnh |
//! | `cues` | từ số đo ra bằng chứng về nguồn sáng và lượng sáng cần bù, kèm trọng số |
//! | `segment` | chia dãy ảnh thành cảnh bằng quy hoạch động |
//! | `reference` | [`SkinLook`], [`match_skin`]: suy mục tiêu của cả job từ một ảnh có màu da ưng ý |
//! | `solve` | giải một cảnh: nguồn sáng, mức sáng, phần chỉnh nhỏ của từng ảnh, độ tin |
//! | `stats` | phân vị và trung vị có trọng số |

mod cues;
mod light;
mod measure;
mod reference;
mod segment;
mod solve;
mod stats;
mod target;

pub use light::{CameraWhite, LightSource};
pub use measure::{ColorStats, ImageView, PERCENTILES, SkinSample, measure_color, measure_skin};
pub use reference::{SkinLook, match_skin};
pub use target::NormalizeTarget;

use cues::Cues;
use pa_color::Engine;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::BTreeMap;

/// Phiên bản phép đo, lưu cùng số đo trong `analysis`. Tăng khi [`measure_color`] hoặc
/// [`measure_skin`] cho số khác; số đo cũ khi đó tự được đo lại.
pub const COLOR_STAT_REF: &str = "color-stat@1";

/// Phiên bản bộ giải, ghi vào `normalize.model_ref` của recipe. Tăng khi kết quả đổi.
///
/// `@1` tính cho engine màu 1; `@2` tính cho engine 2, EV của nó cộng thêm vào nền phơi sáng của ảnh. Hai loại
/// giá trị không dùng lẫn được.
pub const SOLVER_REF: &str = "normalize-stat@2";

/// Engine màu mà các giá trị do bộ giải `solver_ref` tính ra dành cho. Bản lạ (app mới hơn ghi) coi như engine
/// mới nhất.
pub fn solver_engine(solver_ref: &str) -> Engine {
    if solver_ref == "normalize-stat@1" {
        Engine::V1
    } else {
        Engine::V2
    }
}

/// Cạnh dài của ảnh đo (px). Các ngưỡng của crate được hiệu chỉnh ở cỡ này.
pub const MEASURE_EDGE: usize = 512;

/// Lượng sáng tới cảm biến theo thông số chụp: `log2(N²/t) − log2(ISO/100)`. `aperture` là số f,
/// `shutter` tính bằng giây. `None` khi thiếu hoặc sai thông số nào (ví dụ ống kính cơ không ghi
/// khẩu độ).
pub fn ev100(aperture: f32, shutter: f32, iso: f32) -> Option<f32> {
    let valid = aperture > 0.0 && shutter > 0.0 && iso > 0.0;
    let ev = (aperture * aperture / shutter).log2() - (iso / 100.0).log2();
    (valid && ev.is_finite()).then_some(ev)
}

/// Mọi thứ về một ảnh mà bước giải cần.
#[derive(Debug, Clone)]
pub struct PhotoInput {
    /// Định danh ảnh do tầng gọi quy định, chỉ dùng để phân thứ tự khi mọi thứ khác bằng nhau.
    pub id: i64,
    /// Khoá thân máy: ảnh của hai máy không bao giờ vào chung một cảnh khi chia tự động.
    pub camera: String,
    /// Thời điểm chụp (Unix giây).
    pub capture_time: Option<i64>,
    /// Đường dẫn file: thứ tự chụp trong cùng một giây, và thứ tự cho ảnh thiếu giờ.
    pub path: String,
    /// Kết quả của [`ev100`].
    pub ev100: Option<f32>,
    /// Nền phơi sáng của ảnh (EV, 05 §2 bước 3): pipeline đã cộng sẵn, bộ giải trừ ra khỏi kết quả. Cũng cho
    /// biết máy dựng ảnh sáng cỡ nào, dùng khi cả job không có mặt người.
    pub baseline_ev: f32,
    /// Kết quả của [`measure_color`].
    pub color: ColorStats,
    /// Kết quả của [`measure_skin`]; rỗng khi ảnh không có mặt hoặc chưa phân tích AI.
    pub skin: Vec<SkinSample>,
    /// Embedding đã chuẩn hoá L2, nếu có.
    pub embedding: Option<Vec<f32>>,
}

/// Giá trị chuẩn hoá của một ảnh, đúng nghĩa của `recipe.normalize` (05 §3).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PhotoAdjust {
    /// Bù phơi sáng (EV) so với ảnh máy tự dựng, tức là chưa kể nền phơi sáng.
    pub ev: f32,
    /// Nhiệt độ màu của recipe (Kelvin; 6500 = giữ WB lúc chụp).
    pub temp: f32,
    /// Tint của recipe (0 = giữ WB lúc chụp).
    pub tint: f32,
}

/// Điều người duyệt nên để ý ở một cảnh.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Issue {
    /// Không có mặt người: EV và WB chỉ đoán từ màu xám và độ sáng khung hình.
    NoFaces,
    /// Rất ít ảnh có mặt người.
    FewFaces,
    /// Khung hình rực màu và không có mặt: gần như giữ WB lúc chụp.
    NoNeutral,
    /// Màu da và màu xám cho hai đáp án khác nhau về nguồn sáng.
    LightConflict,
    /// Độ sáng chủ thể trong cảnh chênh nhiều.
    UnevenExposure,
    /// Màu ánh sáng trong cảnh chênh nhiều (nhiều loại đèn).
    MixedLight,
    /// Kết quả chạm giới hạn EV hoặc nhiệt độ màu.
    OutOfRange,
}

/// Các con số phía sau độ tin của một cảnh, để hiển thị và để đánh giá thuật toán.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneDetail {
    /// Số ảnh của cảnh.
    pub photos: usize,
    /// Số ảnh có mặt đủ tin để đo sáng.
    pub face_photos: usize,
    /// Sai số ước lượng nguồn sáng `[mired, tint]`.
    pub sigma: [f32; 2],
    /// Da và màu xám lệch nhau bao nhiêu lần sai số mong đợi; `None` khi không có mặt.
    pub conflict: Option<f32>,
    /// Độ lệch trung vị của lượng sáng cần bù quanh giá trị cảnh (EV).
    pub ev_spread: f32,
    /// Độ lệch trung vị của nguồn sáng từng ảnh quanh cảnh `[mired, tint]`.
    pub light_spread: [f32; 2],
    /// `true` khi máy đo sáng tự bám theo ánh sáng nên không bù theo thông số chụp.
    pub metered: bool,
}

/// Lời giải của một cảnh.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneSolution {
    /// Nguồn sáng của cảnh.
    pub light: LightSource,
    /// Bù phơi sáng trung vị của các ảnh (EV).
    pub ev: f32,
    /// Độ tin 0..1; dưới 0,5 nên duyệt lại bằng mắt.
    pub confidence: f32,
    /// Lý do độ tin bị hạ.
    pub issues: Vec<Issue>,
    /// Giá trị từng ảnh, cùng thứ tự với danh sách ảnh đưa vào [`Normalizer::solve`].
    pub photos: Vec<PhotoAdjust>,
    /// Số liệu chẩn đoán.
    pub detail: SceneDetail,
}

/// Bộ giải cho một dự án. Dựng một lần từ **mọi** ảnh được chuẩn hoá, vì ảnh không có mặt học mức sáng
/// từ ảnh có mặt trong cùng job. Chỉ số ảnh trong các phương thức là vị trí trong danh sách đó.
pub struct Normalizer<'a> {
    photos: &'a [PhotoInput],
    cues: Vec<Cues>,
    target: NormalizeTarget,
}

impl<'a> Normalizer<'a> {
    /// Chuẩn bị bằng chứng cho mọi ảnh. Vài µs mỗi ảnh.
    pub fn new(photos: &'a [PhotoInput], target: NormalizeTarget) -> Self {
        Self {
            photos,
            cues: cues::gather(photos, &target),
            target,
        }
    }

    /// Thứ tự chụp: thời điểm, rồi đường dẫn (EXIF chỉ chính xác tới giây), rồi id.
    fn order(&self, a: usize, b: usize) -> Ordering {
        let (a, b) = (&self.photos[a], &self.photos[b]);
        (a.capture_time, &a.path, a.id).cmp(&(b.capture_time, &b.path, b.id))
    }

    /// Chia các ảnh `members` thành cảnh, mỗi cảnh là các ảnh liên tiếp của một máy. Mỗi ảnh vào đúng
    /// một cảnh; trong cảnh xếp theo thứ tự chụp, các cảnh xếp theo ảnh đầu của chúng.
    ///
    /// Ảnh thiếu giờ chụp được chia riêng, theo thứ tự đường dẫn. O(n²) theo số ảnh của một máy.
    ///
    /// # Panics
    /// Khi `members` có chỉ số ngoài danh sách ảnh.
    pub fn segment(&self, members: &[usize]) -> Vec<Vec<usize>> {
        let mut sequences: BTreeMap<(&str, bool), Vec<usize>> = BTreeMap::new();
        for &i in members {
            let p = &self.photos[i];
            sequences
                .entry((&p.camera, p.capture_time.is_some()))
                .or_default()
                .push(i);
        }
        let mut scenes = Vec::new();
        for mut sequence in sequences.into_values() {
            sequence.sort_by(|&a, &b| self.order(a, b));
            let times: Vec<_> = sequence.iter().map(|&i| self.photos[i].capture_time).collect();
            scenes.extend(segment::segment(&self.cues, &sequence, &times));
        }
        scenes.sort_by(|a, b| self.order(a[0], b[0]));
        scenes
    }

    /// Giải một cảnh gồm các ảnh `members` (thứ tự bất kỳ). `None` khi rỗng.
    ///
    /// # Panics
    /// Khi `members` có chỉ số ngoài danh sách ảnh.
    pub fn solve(&self, members: &[usize]) -> Option<SceneSolution> {
        if members.is_empty() {
            return None;
        }
        let mut order: Vec<usize> = (0..members.len()).collect();
        order.sort_by(|&a, &b| self.order(members[a], members[b]));
        let photos: Vec<&PhotoInput> = order.iter().map(|&k| &self.photos[members[k]]).collect();
        let cues: Vec<&Cues> = order.iter().map(|&k| &self.cues[members[k]]).collect();
        let mut solution = solve::solve_scene(&photos, &cues, &self.target);
        // Trả về theo thứ tự mà tầng gọi đưa vào.
        let mut restored = solution.photos.clone();
        for (&slot, &adjust) in order.iter().zip(&solution.photos) {
            restored[slot] = adjust;
        }
        solution.photos = restored;
        Some(solution)
    }
}

#[cfg(test)]
pub(crate) mod testutil {
    use super::*;
    use crate::target::skin_reference;
    use pa_color::{camera_to_rec2020, invert_mat, mul_vec};

    /// WB và ma trận của Sony A7 III.
    pub fn white() -> CameraWhite {
        CameraWhite {
            as_shot: [2.527, 1.0, 1.504],
            daylight: [2.6715, 1.0, 1.3469],
            cam_to_srgb: [[1.86, -0.72, -0.14], [-0.19, 1.62, -0.43], [0.02, -0.53, 1.51]],
        }
    }

    /// Màu Rec.2020 trong ảnh làm việc của một vật có màu `surface` dưới nguồn sáng `light`.
    fn seen(surface: [f32; 3], light: LightSource, white: &CameraWhite) -> [f32; 3] {
        let gray = light.gray();
        let common = std::array::from_fn(|i| surface[i] * gray[i]);
        // Mốc chung → ảnh làm việc: qua camera RGB, đổi hệ số WB ban ngày sang WB lúc chụp.
        let cam = camera_to_rec2020(&white.cam_to_srgb);
        let camera = mul_vec(&invert_mat(&cam).expect("ma trận máy"), common);
        mul_vec(
            &cam,
            std::array::from_fn(|i| camera[i] * white.as_shot[i] / white.daylight[i]),
        )
    }

    fn chroma(rgb: [f32; 3]) -> [f32; 2] {
        [(rgb[0] / rgb[1]).ln(), (rgb[2] / rgb[1]).ln()]
    }

    /// Màu của một vật xám thật trong ảnh làm việc.
    pub fn true_gray_under(light: LightSource, white: &CameraWhite) -> [f32; 3] {
        seen([1.0; 3], light, white)
    }

    /// Sắc độ màu xám **đo được**: cảnh thật trung bình hơi ấm hơn xám.
    pub fn gray_under(light: LightSource, white: &CameraWhite) -> [f32; 2] {
        chroma(seen([0.03f32.exp(), 1.0, (-0.12f32).exp()], light, white))
    }

    /// Ảnh không có mặt dưới `light`, giữa khung có luminance `center`.
    pub fn photo(id: i64, time: i64, light: LightSource, center: f32) -> PhotoInput {
        let white = white();
        PhotoInput {
            id,
            camera: "Sony A7".into(),
            capture_time: Some(1_700_000_000 + time),
            path: format!("D:/ảnh/A7_{id:05}.ARW"),
            ev100: ev100(2.8, 1.0 / 200.0, 800.0),
            baseline_ev: 1.16,
            color: ColorStats {
                white,
                center,
                percentiles: [0.01, 0.05, 0.3, 1.0, 1.5, 2.0, 2.5].map(|k| k * center),
                clipped: 0.0,
                gray: gray_under(light, &white),
                gray_share: 0.6,
            },
            skin: Vec::new(),
            embedding: None,
        }
    }

    /// Mẫu da chuẩn dưới `light` trong ảnh `p`, luminance `luminance`, mặt rộng `size`.
    pub fn skin_under(light: LightSource, p: &PhotoInput, luminance: f32, size: f32) -> SkinSample {
        SkinSample {
            chroma: chroma(seen(skin_reference(), light, &p.color.white)),
            luminance,
            size,
            score: 0.9,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testutil::photo;
    use super::*;

    const LIGHT: LightSource = LightSource {
        mired: 200.0,
        tint: 0.0,
    };

    #[test]
    fn solver_versions_map_to_engines() {
        assert_eq!(solver_engine("normalize-stat@1"), Engine::V1);
        assert_eq!(solver_engine(SOLVER_REF), Engine::V2);
        assert_eq!(solver_engine("normalize-net@7"), Engine::V2);
    }

    #[test]
    fn ev100_needs_every_setting() {
        assert!((ev100(2.8, 1.0 / 200.0, 800.0).expect("đủ") - 7.61).abs() < 0.01);
        assert_eq!(ev100(0.0, 0.005, 800.0), None);
        assert_eq!(ev100(2.8, 0.0, 800.0), None);
        assert_eq!(ev100(2.8, 0.005, f32::NAN), None);
    }

    /// Hai máy chụp xen kẽ và ảnh thiếu giờ được chia riêng; mỗi ảnh vào đúng một cảnh.
    #[test]
    fn cameras_and_untimed_photos_are_separate() {
        let mut photos: Vec<_> = (0..12).map(|i| photo(i, i * 4, LIGHT, 0.1)).collect();
        for p in photos.iter_mut().skip(1).step_by(2) {
            p.camera = "Canon R6".into();
        }
        photos[0].capture_time = None;
        let n = Normalizer::new(&photos, NormalizeTarget::default());
        let all: Vec<usize> = (0..photos.len()).collect();
        let scenes = n.segment(&all);
        assert_eq!(scenes, [vec![0], vec![1, 3, 5, 7, 9, 11], vec![2, 4, 6, 8, 10]]);
        assert_eq!(n.segment(&[]), Vec::<Vec<usize>>::new());
    }

    /// Kết quả theo đúng thứ tự đưa vào, và không phụ thuộc thứ tự đó.
    #[test]
    fn solutions_follow_the_requested_order() {
        let mut photos: Vec<_> = (0..6).map(|i| photo(i, i * 40, LIGHT, 0.05 * (i + 1) as f32)).collect();
        photos[2].ev100 = photos[2].ev100.map(|v| v + 1.0);
        let n = Normalizer::new(&photos, NormalizeTarget::default());
        let forward = n.solve(&[0, 1, 2, 3, 4, 5]).expect("có ảnh");
        let mixed = n.solve(&[3, 0, 5, 2, 4, 1]).expect("có ảnh");
        for (k, i) in [3usize, 0, 5, 2, 4, 1].into_iter().enumerate() {
            assert_eq!(mixed.photos[k], forward.photos[i]);
        }
        assert_eq!(n.solve(&[]), None);
    }
}
