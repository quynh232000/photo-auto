//! Chuyển dự án sang nền màu mới, tức engine màu 2 (05-pipeline-spec §2; 02-domain, bất biến 5).
//!
//! Recipe luôn được vẽ bằng engine đã tạo ra nó, nên mở một dự án cũ thì ảnh không tự đổi màu. Muốn dùng nền
//! mới, người dùng chuyển **cả dự án** một lần: chuyển lẻ từng ảnh sẽ để lại một bộ ảnh nửa cũ nửa mới.
//!
//! Khi chuyển:
//! - da người giữ nguyên độ sáng, kể cả ở ảnh hay cảnh được chỉnh sáng hoặc tối thêm (con số chỉnh đổi theo
//!   đường cong mới); các vùng khác theo tương phản mới;
//! - ảnh chưa chỉnh sáng lần nào thì sáng bằng JPEG của máy; ảnh chỉ lấy một phần kết quả cân thì nằm giữa JPEG
//!   và mức cân;
//! - cảnh đã khoá cũng được quy đổi và vẫn khoá: giá trị của chúng tính cho engine cũ, để nguyên thì cả cảnh
//!   sẽ cháy sáng;
//! - mỗi ảnh thêm một mục lịch sử [`LABEL`], nên quay lại hình cũ của từng ảnh được bất cứ lúc nào.

use crate::baseline::{self, Depth};
use crate::normalize::{self, LOCK, Offsets, Recipes};
use pa_catalog::{Catalog, Photo, PhotoFilter, PhotoId, Scene};
use pa_color::Engine;
use pa_normalize::{SOLVER_REF, solver_engine};
use serde::Serialize;
use std::collections::HashSet;

/// Nhãn mục lịch sử của ảnh.
const LABEL: &str = "Chuyển sang nền màu mới";

/// Dự án còn dùng engine cũ hay không.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    /// Số ảnh có recipe của engine cũ.
    pub outdated: i64,
}

/// Đếm số ảnh còn dùng engine cũ.
///
/// # Errors
/// Lỗi catalog, dạng chuỗi.
pub async fn status(catalog: &Catalog) -> Result<EngineStatus, String> {
    let engines = catalog.recipe_engines().await.map_err(|e| e.to_string())?;
    let old = |version: &str| Engine::of(version) == Engine::V1;
    Ok(EngineStatus {
        outdated: engines.iter().filter(|(v, _)| old(v)).map(|(_, n)| n).sum(),
    })
}

/// Chuyển mọi recipe và mọi cảnh của dự án sang engine mới, trong một giao dịch. Trả số ảnh đã đổi (0 khi
/// không còn gì để chuyển).
///
/// Vài giây với một bộ ảnh cưới đã đo; ảnh chưa có trong cache phải giải mã RAW (~0,1–0,3 s mỗi ảnh).
///
/// # Errors
/// Lỗi catalog hoặc dữ liệu đã lưu hỏng, dạng chuỗi. Khi lỗi, mọi thứ giữ nguyên.
pub async fn upgrade(catalog: &Catalog) -> Result<usize, String> {
    let _guard = LOCK.lock().await;
    let scenes = normalize::load_scenes(catalog).await?;
    let is_old = |s: &Scene| solver_engine(&s.solver_ref) == Engine::V1;
    let in_old_scene: HashSet<PhotoId> = scenes.iter().filter(|s| is_old(s)).flat_map(photo_ids).collect();

    // Chỉ ảnh đã chỉnh sáng mới cần biết nền ngay; ảnh khác được đo khi mở hoặc xuất.
    let stored = Recipes::load(catalog).await?;
    let lit = |id| {
        let r = stored.get(id);
        r.engine() == Engine::V1 && (r.normalize.ev != 0.0 || r.basic.exposure != 0.0)
    };
    let photos: Vec<Photo> = catalog
        .photos(&PhotoFilter::default())
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|p| in_old_scene.contains(&p.id) || lit(p.id))
        .collect();
    baseline::fill(catalog, &photos, Depth::Full).await?;

    let mut recipes = Recipes::load(catalog).await?;
    let old_photos: HashSet<PhotoId> = recipes.with_engine(Engine::V1).collect();
    let display = normalize::settings(catalog).await?.target.skin_display();
    let (mut old, mut new) = (Vec::new(), Vec::new());
    let mut current = Vec::with_capacity(scenes.len());
    for scene in scenes {
        if !is_old(&scene) {
            current.push(scene);
            continue;
        }
        let mut moved = scene.clone();
        for p in &mut moved.photos {
            p.ev += f64::from(recipes.upgrade_shift(p.photo_id));
        }
        moved.ev = median(moved.photos.iter().map(|p| p.ev).collect());
        Offsets::current(&scene, display).set(&mut moved);
        moved.solver_ref = SOLVER_REF.to_string();
        current.push(moved.clone());
        old.push(scene);
        new.push(moved);
    }
    for &id in &old_photos {
        recipes.convert(id, Engine::V2);
    }
    // Phần cân của ảnh phải khớp lại với cảnh, kể cả ảnh vừa quay về một mốc lịch sử cũ trong một cảnh mới.
    for scene in &current {
        for photo in &scene.photos {
            if in_old_scene.contains(&photo.photo_id) || old_photos.contains(&photo.photo_id) {
                recipes.apply_scene(scene, photo, None);
            }
        }
    }
    normalize::save(catalog, &recipes, &old, &new, LABEL).await?;
    Ok(recipes.changed())
}

/// Id các ảnh của một cảnh.
fn photo_ids(scene: &Scene) -> impl Iterator<Item = PhotoId> + '_ {
    scene.photos.iter().map(|p| p.photo_id)
}

/// Trung vị của một dãy (0 khi rỗng).
fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::baseline::testutil::seed;
    use crate::normalize::testutil::{BASELINE, patch, project};
    use pa_catalog::{DecodeSupport, NewPhoto};
    use pa_color::{EditRecipe, NOMINAL_BASELINE_EV, ToneMap};
    use std::path::Path;

    /// Mức hiển thị (tuyến tính) của một vùng có luminance `skin` trong ảnh làm việc, dưới recipe `r`.
    fn shown(r: &EditRecipe, skin: f32, lift: f32) -> f32 {
        let ev = r.effective_ev();
        match r.engine() {
            Engine::V1 => ToneMap::reinhard(0.0).eval(skin * ev.exp2()),
            Engine::V2 => {
                let ev = ev + lift;
                ToneMap::film(ev, 0.0).eval(skin * ev.exp2())
            }
        }
    }

    /// Chuyển một dự án cân bằng bản cũ: da mọi ảnh giữ nguyên độ sáng, cảnh còn nguyên ảnh, khoá và phần
    /// chỉnh; mỗi ảnh thêm đúng một mục lịch sử; gọi lần nữa không đổi gì.
    #[tokio::test]
    async fn upgrading_keeps_skin_scenes_and_locks() {
        let p = project().await;
        p.balance_with_the_old_app().await;
        let first = p.scene_ids().await[0];
        normalize::update_scene(&p.cat, first, patch(0.3)).await.expect("chỉnh");
        // Một ảnh chỉnh thêm bằng tay, một ảnh chỉ lấy một phần kết quả cân.
        let mut manual = p.recipe(6).await;
        manual.basic.exposure = 0.4;
        manual.basic.contrast = 15.0;
        p.save(6, &manual).await;
        let mut half = p.recipe(7).await;
        half.normalize.strength = 0.5;
        p.save(7, &half).await;

        let mut before = Vec::new();
        for i in 0..10 {
            before.push((p.recipe(i).await, p.cat.history(p.ids[i]).await.expect("lịch sử").len()));
        }
        let groups = p.groups().await;
        assert_eq!(status(&p.cat).await, Ok(EngineStatus { outdated: 10 }));
        assert_eq!(upgrade(&p.cat).await, Ok(10));
        assert_eq!(status(&p.cat).await, Ok(EngineStatus { outdated: 0 }));
        assert_eq!(p.groups().await, groups);

        for (i, (old, entries)) in before.iter().enumerate() {
            let new = p.recipe(i).await;
            assert_eq!(new.engine(), Engine::V2);
            assert_eq!(new.normalize.model_ref.as_deref(), Some(SOLVER_REF));
            assert_eq!(new.basic.contrast, old.basic.contrast);
            assert_eq!(new.normalize.strength, old.normalize.strength);
            let history = p.cat.history(p.ids[i]).await.expect("lịch sử");
            assert_eq!(
                (history.len(), history.last().map(|h| h.label.as_str())),
                (entries + 1, Some(LABEL))
            );
            let skin = if i < 5 { 0.2 } else { 0.08 };
            let (was, now) = (shown(old, skin, BASELINE), shown(&new, skin, BASELINE));
            if i == 7 {
                assert!(
                    now > was + 0.03,
                    "cân một nửa: nửa còn lại giờ là JPEG, không còn là ảnh tối"
                );
                assert_eq!(new.basic.exposure, 0.0);
            } else {
                assert!((was - now).abs() < 0.015, "ảnh {i}: {was} → {now}");
            }
        }
        // Đường cong mới dốc hơn nên cùng độ sáng cần chỉnh ít hơn.
        let manual = p.recipe(6).await.basic.exposure;
        assert!((0.2..0.3).contains(&manual), "{manual}");

        // Giá trị của cảnh khớp với recipe: chỉnh tiếp cảnh không làm ảnh nhảy.
        let kept = p.recipe(1).await;
        let offset = p.cat.scenes().await.expect("cảnh")[0].user_ev;
        assert!((0.15..0.25).contains(&offset), "{offset}");
        normalize::update_scene(&p.cat, first, patch(offset))
            .await
            .expect("đặt lại y như cũ");
        assert_eq!(p.recipe(1).await, kept);
        assert_eq!(upgrade(&p.cat).await, Ok(0));
        assert_eq!(p.cat.history(p.ids[1]).await.expect("lịch sử").len(), before[1].1 + 1);
    }

    /// Ảnh ngoài mọi cảnh: đã chỉnh sáng thì giữ độ sáng, chưa chỉnh sáng thì chỉ đổi nền. Ảnh nguồn JPEG được
    /// quy đổi theo nền riêng của nó. Ảnh chưa đo mà không đọc được vẫn chuyển được, theo mức mặc định.
    #[tokio::test]
    async fn photos_outside_scenes_are_converted_by_what_was_edited() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cat = Catalog::create(&tmp.path().join("Dự án"), "cũ").await.expect("catalog");
        let source = cat.add_source(Path::new("E:/Ảnh")).await.expect("nguồn");
        let new: Vec<NewPhoto> = (0..4)
            .map(|i| NewPhoto {
                source_path: format!("E:/Ảnh/{i}.ARW"),
                file_hash: format!("{i:016x}"),
                decode_support: if i == 2 {
                    DecodeSupport::PreviewOnly
                } else {
                    DecodeSupport::Full
                },
                ..NewPhoto::default()
            })
            .collect();
        let ids = cat.upsert_photos(source, &new).await.expect("ảnh");
        seed(&cat, ids[0], 0.9).await;
        for (i, exposure) in [(0, 1.5), (1, 0.0), (2, 0.5), (3, 1.5)] {
            let mut r = EditRecipe {
                engine_version: "1.0.0".into(),
                ..EditRecipe::default()
            };
            r.basic.exposure = exposure;
            r.basic.shadows = 20.0;
            let json = serde_json::to_value(&r).expect("JSON");
            let saved = cat.save_recipe(ids[i], 1, &r.engine_version, &json, "Chỉnh tay");
            saved.await.expect("ghi");
        }
        assert_eq!(upgrade(&cat).await, Ok(4));

        let recipes = Recipes::load(&cat).await.expect("recipe");
        let shift = |lift| pa_color::engine_upgrade_shift(lift, normalize_display());
        let exposure = |i: usize| recipes.get(ids[i]).basic.exposure;
        assert!((exposure(0) - 1.5 - shift(0.9)).abs() < 0.01, "{}", exposure(0));
        assert_eq!(exposure(1), 0.0, "chưa chỉnh sáng: lấy nền mới");
        assert!((exposure(2) - 0.5 - shift(0.0)).abs() < 0.01, "{}", exposure(2));
        assert!(
            (exposure(3) - 1.5 - shift(NOMINAL_BASELINE_EV)).abs() < 0.01,
            "{}",
            exposure(3)
        );
        assert!((0..4).all(|i| recipes.get(ids[i]).basic.shadows == 20.0));
    }

    /// Mức da của thiết lập cân mặc định.
    fn normalize_display() -> f32 {
        pa_normalize::NormalizeTarget::default().skin_display()
    }
}
