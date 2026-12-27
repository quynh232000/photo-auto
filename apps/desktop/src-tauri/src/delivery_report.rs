//! Đo bước soát lỗi trước khi giao trên một dự án thật (chỉ biên dịch khi test): cài từng lỗi vào từng ảnh, đếm tỉ
//! lệ bắt được, và đếm ảnh bị báo khi chưa cài gì. Tiêu chí ở 06-feature-ideas §5: bắt ≥ 90%, báo nhầm ≤ 3%.
//!
//! Lỗi chỉ nằm trong bộ nhớ, không ghi vào catalog.

use crate::delivery::ToneSet;
use crate::delivery_tone::{ToneReport, find_outliers};
use crate::measure::usable_photos;
use pa_catalog::{Catalog, PhotoId};
use pa_color::EditRecipe;
use std::collections::HashSet;
use std::path::Path;
use std::time::Instant;

/// Mỗi lượt cài lỗi vào một trong `STEP` ảnh, đủ thưa để cách chỉnh chung của cảnh không đổi.
const STEP: usize = 8;
/// Số lượt cho mỗi kiểu lỗi; `STEP` lượt là đủ mọi ảnh. Ba lượt là khoảng 1/3 số ảnh, rải đều.
const PHASES: usize = 3;

/// Một kiểu lỗi: tên và cách sửa recipe.
type Fault = (&'static str, fn(&mut EditRecipe));

/// Các lỗi được cài. Hai mức đầu nhỏ hơn hẳn mức mắt thường thấy khó chịu, chỉ để biết giới hạn.
const FAULTS: [Fault; 12] = [
    ("sáng +0,2 EV", |r| r.basic.exposure += 0.2),
    ("tối −0,2 EV", |r| r.basic.exposure -= 0.2),
    ("sáng +0,4 EV", |r| r.basic.exposure += 0.4),
    ("tối −0,4 EV", |r| r.basic.exposure -= 0.4),
    ("sáng +0,7 EV", |r| r.basic.exposure += 0.7),
    ("tối −0,7 EV", |r| r.basic.exposure -= 0.7),
    ("ấm +1500 K", |r| r.basic.temp_offset += 1500.0),
    ("lạnh −1000 K", |r| r.basic.temp_offset -= 1000.0),
    ("hồng +25", |r| r.basic.tint_offset += 25.0),
    ("lục −25", |r| r.basic.tint_offset -= 25.0),
    ("rực +40", |r| r.basic.saturation += 40.0),
    ("tắt phần cân", |r| r.normalize.strength = 0.0),
];

fn run(set: &ToneSet) -> ToneReport {
    find_outliers(&set.scenes, &set.photos, &set.luts)
}

/// Mở catalog sẽ chạy migration, nên **chỉ trỏ vào bản sao** của một dự án đã cân:
/// `PA_NORMALIZE_PROJECT=<bản sao> cargo test -p pa-desktop --lib planted_faults -- --ignored --nocapture`
#[tokio::test]
#[ignore = "cần PA_NORMALIZE_PROJECT trỏ tới bản sao một dự án đã đo và đã cân"]
async fn planted_faults_on_project() {
    let dir = std::env::var("PA_NORMALIZE_PROJECT").expect("PA_NORMALIZE_PROJECT");
    let cat = Catalog::open(Path::new(&dir)).await.expect("catalog");
    let photos = cat.photos(&usable_photos()).await.expect("ảnh");
    let mut set = ToneSet::load(&cat, &photos).await.expect("dữ liệu");
    let t = Instant::now();
    let clean = run(&set);
    println!(
        "{} ảnh, so được {} trong {:.0} ms; chưa cài gì đã báo {}:",
        photos.len(),
        clean.judged,
        t.elapsed().as_secs_f64() * 1e3,
        clean.findings.len()
    );
    for f in &clean.findings {
        let basic = &set.photos[&f.photo].recipe.basic;
        println!("  #{} (so với #{}) {:?} {basic:?}", f.photo.0, f.reference.0, f.issues);
    }
    let noisy: HashSet<PhotoId> = clean.findings.iter().map(|f| f.photo).collect();
    // Chỉ cài vào ảnh so được: ảnh của những cảnh có từ 3 ảnh, chưa bị báo sẵn.
    let hosts: Vec<PhotoId> = set
        .scenes
        .iter()
        .map(|s| {
            s.photos
                .iter()
                .map(|p| p.photo_id)
                .filter(|id| set.photos.contains_key(id))
        })
        .map(|ids| ids.collect::<Vec<_>>())
        .filter(|ids| ids.len() >= 3)
        .flatten()
        .filter(|id| !noisy.contains(id))
        .collect();
    println!("cài lỗi vào {PHASES}/{STEP} của {} ảnh:", hosts.len());
    for (name, fault) in FAULTS {
        let (mut caught, mut extra, mut total) = (0, 0, 0);
        for phase in 0..PHASES {
            let planted: Vec<PhotoId> = hosts.iter().copied().skip(phase).step_by(STEP).collect();
            total += planted.len();
            let saved: Vec<EditRecipe> = planted.iter().map(|id| set.photos[id].recipe.clone()).collect();
            for id in &planted {
                fault(&mut set.photos.get_mut(id).expect("ảnh").recipe);
            }
            let found: HashSet<PhotoId> = run(&set).findings.iter().map(|f| f.photo).collect();
            caught += planted.iter().filter(|id| found.contains(id)).count();
            extra += found
                .iter()
                .filter(|id| !planted.contains(id) && !noisy.contains(id))
                .count();
            for (id, recipe) in planted.iter().zip(saved) {
                set.photos.get_mut(id).expect("ảnh").recipe = recipe;
            }
        }
        println!(
            "  {name:<14} bắt {caught}/{total} ({:.0}%), kéo theo báo nhầm {extra}",
            100.0 * caught as f32 / total as f32
        );
    }
}
