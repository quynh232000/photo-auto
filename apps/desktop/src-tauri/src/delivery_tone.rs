//! Soát lỗi trước khi giao, phần "nhảy sáng, nhảy màu" ([`crate::delivery`]): tìm ảnh trông khác hẳn các ảnh cùng
//! cảnh được giao cùng nó.
//!
//! Không so độ sáng của ảnh này với ảnh khác, vì nội dung khung hình khác nhau (vest đen, áo dài trắng) sẽ báo sai
//! hàng loạt. Thay vào đó dựng **cùng một ảnh** hai lần: theo recipe của nó, và theo cách chỉnh chung của cảnh.
//! Hai bản khác nhau rõ thì ảnh bị chỉnh lệch: kéo nhầm thanh sáng, quên áp preset, tắt phần cân của riêng nó…
//!
//! - **Cách chỉnh chung** là cách chỉnh hợp với nhiều ảnh nhất trong cảnh. Cảnh mà không cách nào hợp với quá
//!   nửa số ảnh thì không phán xét.
//! - **Ảnh có mặt người** được xét thêm: nếu theo cách chung thì da lệch hẳn cảnh, còn chỉnh riêng làm da khớp cảnh, thì
//!   đó là sửa đúng, không phải lỗi.
//! - **Ảnh đen trắng** giữa cảnh màu là chủ ý.
//!
//! Vì vậy bước này không bắt được ảnh mà chính bộ cân đã tính sai; màn Cảnh báo việc đó bằng độ tin của cảnh.

use crate::normalize::combine;
use crate::proxy::Proxy;
use pa_catalog::{PhotoId, Scene, ScenePhoto};
use pa_color::{
    ColorPipeline, EditRecipe, Effects, Lut3D, Mat3, NormalizeAdjust, PipelineCache, REC2020_TO_XYZ, SkinRetouch,
    ToneMask, luminance_row, srgb_to_lab,
};
use pa_normalize::SkinSample;
use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;

/// Số ảnh được giao ít nhất của một cảnh để biết cách chỉnh chung.
const MIN_PHOTOS: usize = 3;
/// Số ảnh có mặt người ít nhất để biết da của cảnh.
const MIN_SKINS: usize = 3;
/// Chênh L* trung bình từ mức này là nhảy sáng (khoảng 0,3 EV với ảnh cưới thường gặp).
const LIGHTNESS: f32 = 4.0;
/// Khoảng cách a*b* trung bình từ mức này là nhảy màu.
const COLOR: f32 = 5.0;
/// Độ sáng lệch không đều giữa các vùng, trung bình từ mức này là khác tương phản.
const CONTRAST: f32 = 6.0;
/// Độ rực trung bình dưới mức này là ảnh đen trắng.
const MONOCHROME: f32 = 1.5;
/// Da phải lệch từ chừng này lần ngưỡng thì chỉnh riêng mới được coi là sửa cho đúng.
const CLEARLY_OFF: f32 = 2.0;
/// Lấy một điểm trong mỗi ô `STRIDE × STRIDE` của ảnh đo 512 px: ~5.000 điểm mỗi ảnh.
const STRIDE: usize = 6;

/// Ma trận đơn vị: điểm ảnh của ảnh đo đã ở Rec.2020 tuyến tính.
const IDENTITY: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// Ảnh khác cách chỉnh chung của cảnh ở điểm nào.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ToneIssue {
    /// Sáng hơn.
    Brighter,
    /// Tối hơn.
    Darker,
    /// Ngả vàng hơn.
    Warmer,
    /// Ngả xanh lam hơn.
    Cooler,
    /// Ngả hồng hơn.
    Pinker,
    /// Ngả lục hơn.
    Greener,
    /// Màu rực hơn.
    Stronger,
    /// Màu nhạt hơn.
    Duller,
    /// Màu khác nhưng không theo một hướng rõ rệt.
    OtherColor,
    /// Tương phản khác.
    Contrast,
}

/// Một ảnh cần xét, cùng mọi thứ để dựng nó ở cỡ nhỏ.
#[derive(Debug, Clone)]
pub struct ToneInput {
    /// Recipe hiện tại.
    pub recipe: EditRecipe,
    /// Nền phơi sáng (EV).
    pub baseline_ev: f32,
    /// File ảnh đo.
    pub proxy: PathBuf,
    /// Da của khuôn mặt nổi bật nhất, nếu có.
    pub skin: Option<SkinSample>,
}

/// Ảnh lệch so với cảnh.
#[derive(Debug, Clone, PartialEq)]
pub struct ToneFinding {
    /// Ảnh lệch.
    pub photo: PhotoId,
    /// Ảnh cùng cảnh, chụp gần nó nhất, theo đúng cách chỉnh chung: để đặt cạnh nhau mà so.
    pub reference: PhotoId,
    /// Lệch ở điểm nào.
    pub issues: Vec<ToneIssue>,
}

/// Kết quả xét các cảnh.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ToneReport {
    /// Ảnh lệch, theo thứ tự cảnh rồi thứ tự chụp.
    pub findings: Vec<ToneFinding>,
    /// Số ảnh thật sự đã được so với cảnh của nó.
    pub judged: usize,
}

/// Tìm ảnh lệch trong từng cảnh.
///
/// - `scenes`: các cảnh của dự án;
/// - `photos`: ảnh được giao. Ảnh không có trong đây không tham gia, kể cả để tính cách chỉnh chung;
/// - `luts`: LUT sáng tạo theo hash; LUT thiếu coi như không áp.
///
/// Chạy song song trên mọi nhân và đọc ảnh đo từ đĩa, nên gọi trên thread blocking. Ảnh đúng hệt cách chỉnh chung
/// thì không phải dựng, nên phần lớn dự án chỉ tốn công cho vài ảnh.
pub fn find_outliers(
    scenes: &[Scene],
    photos: &HashMap<PhotoId, ToneInput>,
    luts: &HashMap<String, Lut3D>,
) -> ToneReport {
    let cache = PipelineCache::default();
    let per_scene: Vec<ToneReport> = scenes
        .par_iter()
        .map(|s| scene_outliers(s, photos, &Renderer { luts, cache: &cache }))
        .collect();
    per_scene.into_iter().fold(ToneReport::default(), |mut all, s| {
        all.findings.extend(s.findings);
        all.judged += s.judged;
        all
    })
}

/// Dựng pipeline màu của một recipe; các ảnh cùng cách chỉnh dùng chung LUT hiển thị.
#[derive(Clone, Copy)]
struct Renderer<'a> {
    luts: &'a HashMap<String, Lut3D>,
    cache: &'a PipelineCache,
}

impl Renderer<'_> {
    fn pipeline(&self, recipe: &EditRecipe, baseline_ev: f32) -> ColorPipeline {
        let lut = recipe.lut_ref.as_ref().and_then(|l| self.luts.get(&l.hash));
        self.cache.build(recipe, baseline_ev, lut)
    }
}

/// Một ảnh được giao trong cảnh đang xét.
struct Member<'a> {
    slot: &'a ScenePhoto,
    input: &'a ToneInput,
}

/// Tìm ảnh lệch trong một cảnh.
fn scene_outliers(scene: &Scene, photos: &HashMap<PhotoId, ToneInput>, renderer: &Renderer) -> ToneReport {
    // Hai engine màu cho hai hình khác nhau từ cùng con số: ảnh khác engine với cảnh thì không so được.
    let engine = pa_normalize::solver_engine(&scene.solver_ref);
    let members: Vec<Member> = scene
        .photos
        .iter()
        .filter_map(|slot| {
            let input = photos.get(&slot.photo_id)?;
            (input.recipe.engine() == engine).then_some(Member { slot, input })
        })
        .collect();
    if members.len() < MIN_PHOTOS {
        return ToneReport::default();
    }
    let mut strengths: Vec<f32> = members.iter().map(|m| m.input.recipe.normalize.strength).collect();
    strengths.sort_by(f32::total_cmp);
    let strength = strengths[strengths.len() / 2];
    // Recipe của ảnh nếu nó được chỉnh theo cách `look`: phần cân của cảnh, phần còn lại của `look`.
    let shared = |m: &Member, look: &EditRecipe| EditRecipe {
        normalize: combine(scene, m.slot, strength),
        ..look.clone()
    };
    let Some(look) = common_look(&members, &shared, renderer) else {
        return ToneReport::default();
    };

    let compared: Vec<Option<Vec<ToneIssue>>> = members
        .par_iter()
        .map(|m| {
            let (own, expected) = (visible(&m.input.recipe), shared(m, &look));
            if same_look(&own, &expected) {
                return Some(Vec::new());
            }
            let sample = Sample::read(m.input)?;
            Some(difference(
                &sample.render(&own, renderer),
                &sample.render(&expected, renderer),
            ))
        })
        .collect();
    let judged = compared.iter().flatten().count();
    let fine: Vec<usize> = (0..members.len())
        .filter(|&i| compared[i].as_ref().is_some_and(Vec::is_empty))
        .collect();
    if fine.len() == judged || fine.is_empty() {
        return ToneReport {
            findings: Vec::new(),
            judged,
        };
    }

    let skin = |m: &Member, r: &EditRecipe| {
        Some(skin_lab(
            m.input.skin.as_ref()?,
            &renderer.pipeline(r, m.input.baseline_ev),
        ))
    };
    let usual: Vec<[f32; 3]> = fine
        .iter()
        .filter_map(|&i| skin(&members[i], &visible(&members[i].input.recipe)))
        .collect();
    let usual = (usual.len() >= MIN_SKINS).then(|| median(&usual));
    let mut findings = Vec::new();
    for (i, issues) in compared.into_iter().enumerate() {
        let (Some(mut issues), m) = (issues, &members[i]) else {
            continue;
        };
        if let Some((usual, own)) = usual.zip(skin(m, &visible(&m.input.recipe)))
            && let Some(expected) = skin(m, &shared(m, &look))
        {
            forgive_corrections(&mut issues, usual, own, expected);
        }
        if issues.is_empty() {
            continue;
        }
        let near = fine.iter().copied().min_by_key(|&j| j.abs_diff(i)).unwrap_or(i);
        findings.push(ToneFinding {
            photo: m.slot.photo_id,
            reference: members[near].slot.photo_id,
            issues,
        });
    }
    ToneReport { findings, judged }
}

/// Bỏ những điểm lệch mà nhờ đó da của ảnh mới khớp với da của cảnh: đó là người dùng sửa cho đúng. Da từng ảnh
/// vốn dao động theo góc mặt, nên "gần hơn một chút" chưa đủ: phải từ lệch rõ thành khớp.
fn forgive_corrections(issues: &mut Vec<ToneIssue>, usual: [f32; 3], own: [f32; 3], expected: [f32; 3]) {
    let light = |lab: [f32; 3]| (lab[0] - usual[0]).abs();
    let color = |lab: [f32; 3]| (lab[1] - usual[1]).hypot(lab[2] - usual[2]);
    let light_ok = light(expected) >= CLEARLY_OFF * LIGHTNESS && light(own) < LIGHTNESS;
    let color_ok = color(expected) >= CLEARLY_OFF * COLOR && color(own) < COLOR;
    issues.retain(|issue| match issue {
        ToneIssue::Brighter | ToneIssue::Darker => !light_ok,
        ToneIssue::Contrast => true,
        _ => !color_ok,
    });
}

/// Recipe chỉ còn phần làm đổi sáng và màu của cả ảnh: bỏ cắt, làm da, xoá vật thể, chỉnh từng vùng, tên preset.
fn visible(r: &EditRecipe) -> EditRecipe {
    EditRecipe {
        // Viền, hạt phim và khử nhiễu không làm lệch tông màu chung.
        effects: Effects {
            clarity: r.effects.clarity,
            ..Effects::default()
        },
        // Hai ảnh cùng các số là cùng một hình, dù một ảnh không ghi tên preset.
        preset_ref: None,
        skin: SkinRetouch::default(),
        retouch_ops: Vec::new(),
        local: Vec::new(),
        crop: None,
        ..r.clone()
    }
}

/// Hai recipe cho cùng một hình; bỏ qua các trường ghi chú của phần cân.
fn same_look(a: &EditRecipe, b: &EditRecipe) -> bool {
    let plain = |r: &EditRecipe| EditRecipe {
        normalize: NormalizeAdjust {
            scene_cluster_id: None,
            model_ref: None,
            ..r.normalize.clone()
        },
        ..r.clone()
    };
    plain(a) == plain(b)
}

/// Cách chỉnh hợp với nhiều ảnh nhất trong cảnh, không gồm phần cân. `None` khi không cách nào hợp với quá nửa.
///
/// "Hợp" xét bằng hình dựng ra trên một ảnh giữa cảnh, nên mỗi ảnh tinh chỉnh vài đơn vị vẫn là cùng một cách.
fn common_look(
    members: &[Member],
    shared: &(dyn Fn(&Member, &EditRecipe) -> EditRecipe + Sync),
    renderer: &Renderer,
) -> Option<EditRecipe> {
    let mut looks: Vec<(EditRecipe, usize)> = Vec::new();
    for m in members {
        let look = EditRecipe {
            normalize: NormalizeAdjust::default(),
            ..visible(&m.input.recipe)
        };
        match looks.iter_mut().find(|(known, _)| *known == look) {
            Some((_, count)) => *count += 1,
            None => looks.push((look, 1)),
        }
    }
    // Nhiều ảnh nhất đứng đầu, để khi bằng nhau thì cách chỉnh nguyên vẹn được chọn.
    looks.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    if looks[0].1 * 2 > members.len() {
        return Some(looks.swap_remove(0).0);
    }
    let (middle, sample) = members[members.len() / 2..]
        .iter()
        .chain(members)
        .find_map(|m| Some((m, Sample::read(m.input)?)))?;
    let rendered: Vec<Vec<[f32; 3]>> = looks
        .par_iter()
        .map(|(look, _)| {
            let recipe = shared(middle, look);
            sample.render(&recipe, renderer)
        })
        .collect();
    let mut best = (0, 0);
    for (k, own) in rendered.iter().enumerate() {
        let agree = |other: &Vec<[f32; 3]>| difference(other, own).is_empty();
        let count = rendered
            .iter()
            .zip(&looks)
            .filter(|(other, _)| agree(other))
            .map(|(_, l)| l.1)
            .sum();
        if count > best.1 {
            best = (k, count);
        }
    }
    (best.1 * 2 > members.len()).then(|| looks.swap_remove(best.0).0)
}

/// Các điểm ảnh rải đều của một ảnh đo, đủ để dựng nó theo bất kỳ recipe nào.
struct Sample {
    pixels: Vec<[f32; 3]>,
    /// Hệ số mask Highlights / Shadows tại các điểm đó.
    mask: Vec<[f32; 2]>,
    baseline_ev: f32,
}

impl Sample {
    /// Đọc từ đĩa; `None` khi ảnh đo đã mất.
    fn read(input: &ToneInput) -> Option<Self> {
        Some(Self::of(&Proxy::read(&input.proxy)?, input.baseline_ev))
    }

    fn of(proxy: &Proxy, baseline_ev: f32) -> Self {
        let (w, h) = (proxy.width as usize, proxy.height as usize);
        let all = proxy.unpack();
        let luma = luminance_row(&IDENTITY);
        let mask = ToneMask::build(w, h, |x, y| all[y * w + x].iter().zip(luma).map(|(v, k)| v * k).sum());
        let at = |x: usize, y: usize| {
            (
                all[y * w + x],
                [(x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32],
            )
        };
        // Lưới bắt đầu ở 0 để ảnh nhỏ tới đâu cũng có ít nhất một điểm.
        let (pixels, mask) = (0..h)
            .step_by(STRIDE)
            .flat_map(|y| (0..w).step_by(STRIDE).map(move |x| (x, y)))
            .map(|(x, y)| {
                let (rgb, [u, v]) = at(x, y);
                (rgb, mask.sample(u, v))
            })
            .unzip();
        Self {
            pixels,
            mask,
            baseline_ev,
        }
    }

    /// Màu CIELAB trên ảnh xuất của từng điểm khi áp `recipe`.
    fn render(&self, recipe: &EditRecipe, renderer: &Renderer) -> Vec<[f32; 3]> {
        let pipeline = renderer.pipeline(recipe, self.baseline_ev);
        let mut px = self.pixels.clone();
        if let Some(local) = pipeline.local_tone(&IDENTITY) {
            local.apply(&mut px, &self.mask);
        }
        pipeline.process_batch_with_matrix(pipeline.wb_exposure_matrix(), &mut px);
        px.into_iter().map(srgb_to_lab).collect()
    }
}

/// `own` khác `expected` ở điểm nào; hai dãy là cùng những điểm ảnh ở CIELAB. Rỗng khi không khác đáng kể.
fn difference(own: &[[f32; 3]], expected: &[[f32; 3]]) -> Vec<ToneIssue> {
    let n = own.len().max(1) as f32;
    let mean =
        |f: &dyn Fn(&[f32; 3], &[f32; 3]) -> f32| own.iter().zip(expected).map(|(a, b)| f(a, b)).sum::<f32>() / n;
    let mut issues = Vec::new();
    let light = mean(&|a, b| a[0] - b[0]);
    if light.abs() >= LIGHTNESS {
        issues.push(if light > 0.0 {
            ToneIssue::Brighter
        } else {
            ToneIssue::Darker
        });
    } else if mean(&|a, b| (a[0] - b[0] - light).abs()) >= CONTRAST {
        issues.push(ToneIssue::Contrast);
    }

    // Ảnh tối đi thì a*, b* cũng nhỏ theo dù màu không đổi: đưa về cùng độ sáng rồi mới so màu.
    let color = |a: &[f32; 3], b: &[f32; 3]| {
        let k = (b[0].max(1.0) / a[0].max(1.0)).clamp(0.5, 2.0);
        [a[1] * k, a[2] * k]
    };
    let shift = |a: &[f32; 3], b: &[f32; 3]| {
        let own = color(a, b);
        [own[0] - b[1], own[1] - b[2]]
    };
    let own_chroma = mean(&|a, b| color(a, b)[0].hypot(color(a, b)[1]));
    let chroma_shift = own_chroma - mean(&|_, b| b[1].hypot(b[2]));
    let distance = mean(&|a, b| shift(a, b)[0].hypot(shift(a, b)[1]));
    if distance >= COLOR && own_chroma >= MONOCHROME {
        let (da, db) = (mean(&|a, b| shift(a, b)[0]), mean(&|a, b| shift(a, b)[1]));
        issues.push(if da.hypot(db) >= 0.6 * distance {
            match (db.abs() >= da.abs(), da > 0.0, db > 0.0) {
                (true, _, true) => ToneIssue::Warmer,
                (true, _, false) => ToneIssue::Cooler,
                (false, true, _) => ToneIssue::Pinker,
                (false, false, _) => ToneIssue::Greener,
            }
        } else if chroma_shift.abs() >= 0.5 * distance {
            if chroma_shift > 0.0 {
                ToneIssue::Stronger
            } else {
                ToneIssue::Duller
            }
        } else {
            ToneIssue::OtherColor
        });
    }
    issues
}

/// Màu CIELAB của da trên ảnh xuất.
fn skin_lab(skin: &SkinSample, pipeline: &ColorPipeline) -> [f32; 3] {
    let ratio = [skin.chroma[0].exp(), 1.0, skin.chroma[1].exp()];
    let luminance: f32 = REC2020_TO_XYZ[1].iter().zip(ratio).map(|(k, v)| k * v).sum();
    let rgb = ratio.map(|v| v * skin.luminance / luminance);
    srgb_to_lab(pipeline.process_pixel(rgb))
}

/// Trung vị từng kênh của một dãy khác rỗng.
fn median(values: &[[f32; 3]]) -> [f32; 3] {
    std::array::from_fn(|c| {
        let mut v: Vec<f32> = values.iter().map(|lab| lab[c]).collect();
        v.sort_by(f32::total_cmp);
        v[v.len() / 2]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pa_color::{HslAdjust, PresetRef};
    use pa_render::LinearImage;

    /// Ảnh đo có đủ dải sáng và vài màu, ghi vào `dir`.
    fn proxy(dir: &std::path::Path) -> PathBuf {
        let (width, height) = (120usize, 80usize);
        let rgb = (0..width * height)
            .map(|i| {
                let level = ((i % width) as f32 / 20.0 - 6.0).exp2();
                let tint = (i / width) as f32 / height as f32;
                [level * (0.7 + 0.6 * tint), level, level * (1.3 - 0.6 * tint)]
            })
            .collect();
        let file = crate::proxy::path(dir, "ảnh");
        Proxy::pack(&LinearImage { width, height, rgb })
            .write(&file)
            .expect("ghi");
        file
    }

    /// Cảnh 6 ảnh giống nhau, mọi ảnh đã theo đúng phần cân của cảnh.
    fn scene(dir: &std::path::Path) -> (Scene, HashMap<PhotoId, ToneInput>) {
        let scene = Scene {
            id: 1,
            mired: 200.0,
            tint: 0.0,
            ev: 0.3,
            confidence: 0.9,
            detail: serde_json::Value::Null,
            locked: false,
            user_ev: 0.1,
            user_warmth: 0.0,
            user_tint: 0.0,
            solver_ref: pa_normalize::SOLVER_REF.into(),
            photos: (1..=6)
                .map(|i| ScenePhoto {
                    photo_id: PhotoId(i),
                    ev: 0.3,
                    temp: 6000.0,
                    tint: 2.0,
                })
                .collect(),
        };
        let proxy = proxy(dir);
        let photos = scene
            .photos
            .iter()
            .map(|p| {
                let recipe = EditRecipe {
                    normalize: combine(&scene, p, 1.0),
                    ..EditRecipe::default()
                };
                let skin = SkinSample {
                    chroma: [0.32, -0.337],
                    luminance: 0.18,
                    size: 0.2,
                    score: 0.9,
                };
                let input = ToneInput {
                    recipe,
                    baseline_ev: 1.0,
                    proxy: proxy.clone(),
                    skin: Some(skin),
                };
                (p.photo_id, input)
            })
            .collect();
        (scene, photos)
    }

    /// Kết quả của cảnh sau khi sửa recipe từng ảnh.
    fn found(edit: impl Fn(i64, &mut ToneInput)) -> Vec<(i64, i64, Vec<ToneIssue>)> {
        let dir = tempfile::tempdir().expect("tempdir");
        let (scene, mut photos) = scene(dir.path());
        for (id, input) in &mut photos {
            edit(id.0, input);
        }
        let report = find_outliers(&[scene], &photos, &HashMap::new());
        let row = |f: ToneFinding| (f.photo.0, f.reference.0, f.issues);
        report.findings.into_iter().map(row).collect()
    }

    /// Áp preset ở Chỉnh màu thì recipe ghi tên preset, chép số bằng tay thì không: vẫn là cùng một hình.
    #[test]
    fn preset_names_do_not_make_photos_differ() {
        let named = EditRecipe {
            preset_ref: Some(PresetRef::default()),
            ..EditRecipe::default()
        };
        assert!(same_look(&visible(&named), &visible(&EditRecipe::default())));
    }

    /// Mỗi kiểu chỉnh lệch của một ảnh được gọi đúng tên, và ảnh so sánh là ảnh đúng gần nhất.
    #[test]
    fn single_odd_edits_are_named() {
        type Edit = fn(&mut EditRecipe);
        let cases: [(Edit, ToneIssue); 7] = [
            (|r| r.basic.exposure = 0.6, ToneIssue::Brighter),
            (|r| r.basic.exposure = -0.6, ToneIssue::Darker),
            (|r| r.normalize.strength = 0.0, ToneIssue::Darker),
            (|r| r.basic.temp_offset = 2500.0, ToneIssue::Warmer),
            (|r| r.basic.temp_offset = -1500.0, ToneIssue::Cooler),
            (|r| r.basic.tint_offset = 40.0, ToneIssue::Pinker),
            (|r| r.basic.saturation = 100.0, ToneIssue::Stronger),
        ];
        for (k, (edit, issue)) in cases.into_iter().enumerate() {
            let rows = found(|id, input| {
                if id == 3 {
                    edit(&mut input.recipe);
                    input.skin = None;
                }
            });
            assert_eq!(rows.len(), 1, "trường hợp {k}: {rows:?}");
            assert_eq!((rows[0].0, rows[0].1), (3, 2), "trường hợp {k}");
            assert!(rows[0].2.contains(&issue), "trường hợp {k}: {rows:?}");
        }
    }

    /// Chỉnh cả cảnh như nhau, chỉnh nhẹ, cắt ảnh, ảnh đen trắng: không phải lỗi.
    #[test]
    fn deliberate_edits_are_left_alone() {
        assert!(found(|_, _| {}).is_empty());
        assert!(found(|_, i| i.recipe.basic.exposure = 1.0).is_empty());
        assert!(found(|id, i| i.recipe.basic.exposure = id as f32 * 0.03).is_empty());
        let one = |edit: fn(&mut EditRecipe)| {
            found(move |id, i| {
                if id == 4 {
                    edit(&mut i.recipe);
                }
            })
        };
        assert!(one(|r| r.basic.saturation = -100.0).is_empty());
        assert!(
            one(|r| r.crop = Some(pa_color::CropRect {
                w: 0.5,
                ..Default::default()
            }))
            .is_empty()
        );
    }

    /// Quên áp preset cho một ảnh trong cảnh đã áp preset; và cảnh mỗi ảnh một kiểu thì không phán xét.
    #[test]
    fn a_missing_preset_is_found() {
        let preset = |r: &mut EditRecipe| {
            r.basic.exposure = 0.5;
            r.basic.contrast = 30.0;
            r.hsl = HslAdjust::default();
        };
        let rows = found(|id, i| {
            if id != 6 {
                preset(&mut i.recipe);
            }
        });
        assert_eq!(rows.iter().map(|r| (r.0, r.1)).collect::<Vec<_>>(), [(6, 5)]);
        assert!(found(|id, i| i.recipe.basic.exposure = id as f32 * 0.8).is_empty());
    }

    /// Ảnh vốn tối hơn cảnh được kéo sáng lên cho da khớp cảnh: đó là sửa đúng. Kéo ngược chiều thì vẫn là lỗi.
    #[test]
    fn corrections_that_match_the_skin_are_forgiven() {
        let dark = |ev: f32| {
            found(move |id, i| {
                if id == 2 {
                    i.recipe.basic.exposure = ev;
                    if let Some(skin) = &mut i.skin {
                        skin.luminance *= 0.6;
                    }
                }
            })
        };
        assert!(dark(0.7).is_empty());
        assert_eq!(dark(-0.6).len(), 1);
    }

    /// Mất ảnh đo thì ảnh đó không được tính là đã xét.
    #[test]
    fn photos_without_a_proxy_are_not_judged() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (scene, mut photos) = scene(dir.path());
        let odd = photos.get_mut(&PhotoId(3)).expect("ảnh");
        odd.recipe.basic.exposure = 2.0;
        odd.proxy = dir.path().join("không có");
        let report = find_outliers(&[scene], &photos, &HashMap::new());
        assert_eq!(
            report,
            ToneReport {
                findings: vec![],
                judged: 5
            }
        );
    }
}
