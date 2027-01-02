//! Mask người của từng ảnh trong dự án, cho phần chỉnh riêng Người và Nền (05-pipeline-spec §2.1).
//!
//! Như bản đồ da ([`crate::skin`]): màn Chỉnh màu và bản xuất dùng **cùng một file** `cache/person/<tên>.<phiên bản>.png`, ai
//! cần trước thì dựng ([`ensure`]).

use crate::ai::AiService;
use crate::develop;
use crate::retouch::{Retouched, layered_name};
use crate::skin::{same_frame, working_grid};
use pa_ai::Face;
use pa_catalog::{CatalogPaths, Photo};
use pa_color::{Engine, PersonMask, SkinFace};
use pa_retouch::{LinearGrid, PERSON_VERSION, build_person_mask, read_person, write_person};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// Dựng lần lượt từng ảnh: hai nơi cùng cần một ảnh thì nơi sau chỉ việc đọc lại.
static BUILDING: Mutex<()> = Mutex::new(());

/// File mask tên `name` ([`layered_name`]) trong thư mục `dir`.
pub fn path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.{PERSON_VERSION}.png"))
}

/// Mask người của ảnh cho recipe thuộc `engine`: đọc từ cache, chưa có thì dựng và lưu lại. **Chặn**: lần đầu mất một tới
/// vài giây, cộng vài giây nếu AI chưa chạy.
///
/// - `baseline_ev`: nền phơi sáng của ảnh (EV), để ảnh đưa cho AI sáng như JPEG của máy.
/// - `faces`: mặt đã tìm được trên JPEG xem trước; `None` khi ảnh chưa được phân tích (mask vẫn dựng được, chỉ kém nét với
///   người nhỏ trong ảnh).
/// - `retouched`: những vật đã xoá và eo đã bóp; mask dựng trên ảnh đã dán miếng vá, để khớp với dáng người mới.
///
/// # Errors
/// Chuỗi hiện được cho người dùng: không đọc được file gốc, thiếu model, hoặc AI không chạy được.
pub fn ensure(
    photo: &Photo,
    paths: &CatalogPaths,
    engine: Engine,
    baseline_ev: f32,
    faces: Option<&[Face]>,
    retouched: &Retouched,
    ai: &AiService,
) -> Result<PersonMask, String> {
    let name = layered_name(&develop::cache_name(photo, engine), &retouched.tag);
    let file = path(&paths.person, &name);
    if let Some(mask) = read_person(&file) {
        return Ok(mask);
    }
    let _turn = BUILDING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(mask) = read_person(&file) {
        return Ok(mask);
    }
    let analyzer = ai.analyzer()?;
    let grid = working_grid(photo, paths, engine, &retouched.patches)?;
    let preview = paths.previews.join(format!("{}.jpg", photo.file_hash));
    let faces = faces.filter(|_| same_frame(&preview, &grid)).unwrap_or_default();
    let mask = build_person_mask(&grid, baseline_ev, &places(faces, &grid), |rgb| {
        analyzer.segment_person(rgb)
    });
    ai.persist_blocklist(&analyzer);
    let mask = mask.map_err(|e| e.to_string())?;
    if let Err(e) = write_person(&file, &mask) {
        // Không ghi được (hết chỗ, ổ chỉ đọc) thì lần sau dựng lại.
        tracing::warn!("không ghi được {}: {e}", file.display());
    }
    Ok(mask)
}

/// Tâm và cỡ các khuôn mặt trên `grid`, mặt lớn trước.
fn places(faces: &[Face], grid: &LinearGrid) -> Vec<SkinFace> {
    let (w, h) = (grid.width as f32, grid.height as f32);
    let mut found: Vec<SkinFace> = faces
        .iter()
        .map(|f| {
            let [x, y, fw, fh] = f.bbox;
            SkinFace {
                at: [x + fw / 2.0, y + fh / 2.0],
                size: (fw * w * fh * h).max(0.0).sqrt() / w.max(h),
            }
        })
        .collect();
    found.sort_by(|a, b| b.size.total_cmp(&a.size));
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::AiConfig;
    use crate::skin::tests::{broken_ai, project};
    use pa_color::SRGB_TO_REC2020;

    /// AI không chạy được thì báo lỗi, không lưu mask rỗng; mask có sẵn thì đọc lại mà không cần AI.
    #[tokio::test]
    async fn masks_come_from_the_cache_or_the_ai() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (catalog, photo) = project(dir.path()).await;
        let ai = broken_ai();
        let run = || {
            ensure(
                &photo,
                catalog.paths(),
                Engine::V2,
                1.2,
                None,
                &Retouched::default(),
                &ai,
            )
        };
        assert!(run().is_err());
        let file = path(&catalog.paths().person, "ab12-film");
        assert!(!file.exists());
        let mask = PersonMask::new(2, 1, vec![0, 255]).expect("mask");
        write_person(&file, &mask).expect("ghi");
        assert_eq!(run(), Ok(mask));
    }

    /// Dựng mask cho mọi JPEG trong một thư mục và ghi ảnh tô đỏ phần người, in thời gian. Cần `pa-ai-worker` đã build:
    /// `PA_PERSON_IN=<thư mục> PA_PERSON_OUT=<thư mục> PA_AI_MODELS=<thư mục> cargo test -p pa-desktop --release --lib
    /// person_report -- --ignored --nocapture`
    #[test]
    #[ignore = "cần PA_PERSON_IN trỏ tới một thư mục JPEG"]
    fn person_report() {
        let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("thiếu {name}"));
        let out = PathBuf::from(var("PA_PERSON_OUT"));
        let exe = std::env::current_exe().expect("exe");
        let worker = exe
            .ancestors()
            .map(|d| d.join(pa_ai::WORKER_EXE_NAME))
            .find(|p| p.is_file());
        let ai = AiService::new(AiConfig {
            worker_exe: Some(worker.expect("chưa build pa-ai-worker")),
            model_dirs: vec![PathBuf::from(var("PA_AI_MODELS"))],
            blocklist_path: None,
        });
        let analyzer = ai.analyzer().expect("AI");
        let mut files: Vec<PathBuf> = std::fs::read_dir(var("PA_PERSON_IN"))
            .expect("thư mục")
            .map(|f| f.expect("file").path())
            .filter(|p| p.extension().is_some_and(|e| e == "jpg"))
            .collect();
        files.sort();
        for file in files {
            let img = image::open(&file).expect("ảnh").to_rgb8();
            let (w, h) = (img.width() as usize, img.height() as usize);
            let faces = analyzer.analyze(pa_ai::prepare(&img)).expect("mặt").faces;
            // Ngược đúng phép hiển thị của nền 0 EV là đủ: model chỉ cần ảnh sáng như bình thường.
            let map = pa_color::ToneMap::film(0.0, 0.0);
            let grid = LinearGrid::shrink(w, h, pa_retouch::GRID_EDGE, |x, y| {
                let p = img.get_pixel(x as u32, y as u32).0;
                let linear = p.map(|v| pa_color::srgb_to_linear(f32::from(v) / 255.0).min(0.98));
                pa_color::mul_vec(&SRGB_TO_REC2020, linear).map(|v| map.inverse(v))
            });
            let clock = std::time::Instant::now();
            let mut runs = 0;
            let mask = build_person_mask(&grid, 0.0, &places(&faces, &grid), |rgb| {
                runs += 1;
                analyzer.segment_person(rgb)
            });
            let mask = mask.expect("mask");
            let took = clock.elapsed().as_millis();
            let name = file.file_stem().expect("tên").to_string_lossy();
            println!(
                "{name}: {w}×{h}, {} mặt, {runs} lượt, {took} ms, người chiếm {:.0} %",
                faces.len(),
                pa_retouch::person_share(&mask) * 100.0
            );
            let shown = image::RgbImage::from_fn(mask.width() as u32, mask.height() as u32, |x, y| {
                let a = f32::from(mask.data()[y as usize * mask.width() + x as usize]) / 255.0 * 0.6;
                let p = img.get_pixel(
                    x * img.width() / mask.width() as u32,
                    y * img.height() / mask.height() as u32,
                );
                let tint = |v: u8, t: f32| (f32::from(v) * (1.0 - a) + t * a) as u8;
                image::Rgb([tint(p[0], 255.0), tint(p[1], 30.0), tint(p[2], 40.0)])
            });
            shown.save(out.join(format!("{name}.jpg"))).expect("ghi");
        }
    }
}
