//! Bản đồ làm mịn da của từng ảnh trong dự án (05-pipeline-spec §6.1).
//!
//! Màn Chỉnh màu và bản xuất dùng **cùng một file** `cache/skin/<tên>.<phiên bản>.png`; ai cần trước thì dựng
//! ([`ensure`]). Các bước: ảnh làm việc → thu về lưới 2048 điểm → vẽ thành ảnh thường để AI nhìn → tìm da →
//! `pa_retouch::build_skin_map`.
//!
//! Mặt lấy từ kết quả phân tích đã có. Ảnh chưa phân tích, hoặc JPEG của máy khác khung với RAW (chụp chế độ cắt
//! 16:9), thì tìm mặt lại ngay trên ảnh đang xét.

use crate::ai::AiService;
use crate::develop::{self, load_working_image};
use crate::retouch::{Retouched, layered_name};
use image::RgbImage;
use pa_ai::{Analyzer, Face, prepare};
use pa_catalog::{CatalogPaths, Photo};
use pa_color::{ColorPipeline, ENGINE_VERSION, EditRecipe, Engine, Patch, SkinMap, ToneMask};
use pa_retouch::{GRID_EDGE, LinearGrid, MAP_VERSION, build_skin_map, read_map, write_map};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// Dựng lần lượt từng ảnh: mỗi ảnh đã dùng hết các nhân CPU và ~200 MB, và hai nơi cùng cần một ảnh thì nơi sau
/// chỉ việc đọc lại.
static BUILDING: Mutex<()> = Mutex::new(());
/// JPEG xem trước lệch tỉ lệ khung quá mức này so với ảnh làm việc thì toạ độ mặt đo trên nó không dùng được.
const MAX_ASPECT_DIFF: f32 = 0.02;

/// File bản đồ da tên `name` ([`layered_name`]) trong thư mục `dir`.
pub fn path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.{MAP_VERSION}.png"))
}

/// Bản đồ da của ảnh cho recipe thuộc `engine`: đọc từ cache, chưa có thì dựng và lưu lại. **Chặn**: lần đầu mất
/// khoảng một giây, cộng vài giây nếu AI chưa chạy.
///
/// - `baseline_ev`: nền phơi sáng của ảnh (EV), để ảnh đưa cho AI sáng như JPEG của máy.
/// - `faces`: mặt đã tìm được trên JPEG xem trước; `None` khi ảnh chưa được phân tích.
/// - `retouched`: những vật đã xoá; bản đồ dựng trên ảnh đã dán miếng vá, để vết vừa xoá không còn được "làm mịn".
///
/// # Errors
/// Chuỗi hiện được cho người dùng: không đọc được file gốc, thiếu model, hoặc AI không chạy được.
pub fn ensure(
    photo: &Photo,
    paths: &CatalogPaths,
    engine: Engine,
    baseline_ev: f32,
    faces: Option<Vec<Face>>,
    retouched: &Retouched,
    ai: &AiService,
) -> Result<SkinMap, String> {
    let name = layered_name(&develop::cache_name(photo, engine), &retouched.tag);
    let file = path(&paths.skin, &name);
    if let Some(map) = read_map(&file) {
        return Ok(map);
    }
    let _turn = BUILDING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(map) = read_map(&file) {
        return Ok(map);
    }
    let grid = working_grid(photo, paths, engine, &retouched.patches)?;
    let preview = paths.previews.join(format!("{}.jpg", photo.file_hash));
    let faces = faces.filter(|_| same_frame(&preview, &grid));
    let map = match &faces {
        // Đã biết là không có ai trong ảnh: không cần khởi động AI.
        Some(faces) if faces.is_empty() => SkinMap::neutral(),
        _ => {
            let analyzer = ai.analyzer()?;
            let map = find_and_build(&analyzer, &grid, &shown(&grid, engine, baseline_ev), faces);
            ai.persist_blocklist(&analyzer);
            map?
        }
    };
    if let Err(e) = write_map(&file, &map) {
        // Không ghi được (hết chỗ, ổ chỉ đọc) thì lần sau dựng lại.
        tracing::warn!("không ghi được {}: {e}", file.display());
    }
    Ok(map)
}

/// Tìm mặt (nếu chưa biết), tìm da rồi dựng bản đồ. `shown` là `grid` ở dạng ảnh thường.
fn find_and_build(
    analyzer: &Analyzer,
    grid: &LinearGrid,
    shown: &RgbImage,
    faces: Option<Vec<Face>>,
) -> Result<SkinMap, String> {
    let faces = match faces {
        Some(faces) => faces,
        None => analyzer.analyze(prepare(shown)).map_err(|e| e.to_string())?.faces,
    };
    if faces.is_empty() {
        return Ok(SkinMap::neutral());
    }
    let coverage = analyzer.segment_skin(shown, &faces).map_err(|e| e.to_string())?;
    Ok(build_skin_map(grid, &faces, |u, v| coverage.at(u, v)))
}

/// Ảnh làm việc đã dán `patches`, thu về lưới của bản đồ: từ cache của màn Chỉnh màu, không có thì giải mã file gốc.
pub(crate) fn working_grid(
    photo: &Photo,
    paths: &CatalogPaths,
    engine: Engine,
    patches: &[Patch],
) -> Result<LinearGrid, String> {
    let patched = |x: usize, y: usize, (w, h): (usize, usize), mut rgb: [f32; 3]| {
        for patch in patches {
            patch.apply_scaled(x, y, w, h, &mut rgb);
        }
        rgb
    };
    if let Some(f) = develop::cached_frame(photo, paths, engine) {
        let (w, h) = (f.width as usize, f.height as usize);
        return Ok(LinearGrid::shrink(w, h, GRID_EDGE, |x, y| {
            patched(x, y, (w, h), f.pixel(x, y))
        }));
    }
    let img = load_working_image(photo, engine)?;
    Ok(LinearGrid::shrink(img.width, img.height, GRID_EDGE, |x, y| {
        patched(x, y, (img.width, img.height), img.pixel(x, y))
    }))
}

/// Ảnh sRGB 8-bit của lưới khi chưa chỉnh gì, tức gần như JPEG của máy.
fn shown(grid: &LinearGrid, engine: Engine, baseline_ev: f32) -> RgbImage {
    let recipe = EditRecipe {
        engine_version: match engine {
            Engine::V1 => "1.0.0".to_string(),
            Engine::V2 => ENGINE_VERSION.to_string(),
        },
        ..EditRecipe::default()
    };
    let mut out = vec![0u8; grid.rgb.len() * 3];
    ColorPipeline::build(&recipe, baseline_ev, None).process_image_u8(
        grid.width,
        grid.rgb.as_flattened(),
        &ToneMask::neutral(),
        None,
        None,
        &mut out,
    );
    RgbImage::from_raw(grid.width as u32, grid.height as u32, out).expect("đủ điểm ảnh")
}

/// JPEG xem trước có cùng khung hình với ảnh làm việc không.
pub(crate) fn same_frame(preview: &Path, grid: &LinearGrid) -> bool {
    image::image_dimensions(preview).is_ok_and(|(w, h)| {
        let ratio = (w as f32 * grid.height as f32) / (h as f32 * grid.width as f32);
        (ratio - 1.0).abs() <= MAX_ASPECT_DIFF
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ai::AiConfig;
    use pa_catalog::{Catalog, DecodeSupport, NewPhoto};

    /// Dự án tạm có một ảnh nguồn JPEG và JPEG xem trước cùng khung.
    pub(crate) async fn project(dir: &Path) -> (Catalog, Photo) {
        let catalog = Catalog::create(&dir.join("Dự án"), "p").await.expect("dự án");
        let source = dir.join("ảnh.jpg");
        let img = RgbImage::from_pixel(120, 80, image::Rgb([180, 140, 120]));
        img.save(&source).expect("ghi");
        img.save(catalog.paths().previews.join("ab12.jpg")).expect("ghi");
        let folder = catalog.add_source(dir).await.expect("nguồn");
        let photo = NewPhoto {
            source_path: source.to_string_lossy().into_owned(),
            file_hash: "ab12".into(),
            width: 120,
            height: 80,
            orientation: 1,
            decode_support: DecodeSupport::PreviewOnly,
            ..Default::default()
        };
        let id = catalog.upsert_photos(folder, &[photo]).await.expect("ảnh")[0];
        let photo = catalog.photo(id).await.expect("đọc ảnh");
        (catalog, photo)
    }

    pub(crate) fn broken_ai() -> AiService {
        AiService::new(AiConfig {
            worker_exe: Some(PathBuf::from("D:/không có/pa-ai-worker.exe")),
            ..AiConfig::default()
        })
    }

    /// Ảnh đã phân tích mà không có mặt nào: xong ngay, không đụng tới AI, và lần sau đọc từ cache.
    #[tokio::test]
    async fn photos_without_faces_need_no_ai() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (catalog, photo) = project(dir.path()).await;
        let ai = broken_ai();
        let map = ensure(
            &photo,
            catalog.paths(),
            Engine::V2,
            1.2,
            Some(Vec::new()),
            &Retouched::default(),
            &ai,
        );
        let map = map.expect("bản đồ");
        assert!(map.is_neutral());
        assert_eq!(ai.status().state, "idle");
        assert!(path(&catalog.paths().skin, "ab12-film").is_file());
        assert_eq!(
            ensure(
                &photo,
                catalog.paths(),
                Engine::V2,
                1.2,
                None,
                &Retouched::default(),
                &ai
            ),
            Ok(map)
        );
    }

    /// AI không chạy được thì báo lỗi, không lưu một bản đồ rỗng.
    #[tokio::test]
    async fn ai_failures_are_reported_and_not_cached() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (catalog, photo) = project(dir.path()).await;
        assert!(
            ensure(
                &photo,
                catalog.paths(),
                Engine::V2,
                1.2,
                None,
                &Retouched::default(),
                &broken_ai()
            )
            .is_err()
        );
        assert!(!path(&catalog.paths().skin, "ab12-film").exists());
    }

    /// Ảnh đưa cho AI sáng đúng bằng JPEG gốc ở cả hai thế hệ engine.
    #[tokio::test]
    async fn the_ai_sees_the_photo_as_shown() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (catalog, photo) = project(dir.path()).await;
        let grid = working_grid(&photo, catalog.paths(), Engine::V2, &[]).expect("lưới");
        let seen = shown(&grid, Engine::V2, pa_color::NOMINAL_BASELINE_EV);
        for (a, b) in seen.get_pixel(60, 40).0.iter().zip([180u8, 140, 120]) {
            assert!(a.abs_diff(b) <= 3, "{seen:?}", seen = seen.get_pixel(60, 40));
        }
    }

    /// Dựng bản đồ da cho vài ảnh thật rồi xuất mỗi ảnh ở ba mức (tắt, vừa, tối đa), in thời gian. Bản đồ ghi vào
    /// cache của dự án nên **chỉ trỏ vào bản sao**. Cần `pa-ai-worker` đã build cùng profile:
    /// `PA_SKIN_PROJECT=<bản sao> PA_SKIN_PHOTOS=84,86 PA_SKIN_OUT=<thư mục> cargo test -p pa-desktop --release --lib
    /// skin_report -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "cần PA_SKIN_PROJECT trỏ tới bản sao một dự án"]
    async fn skin_report() {
        let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("thiếu {name}"));
        let (dir, out) = (var("PA_SKIN_PROJECT"), PathBuf::from(var("PA_SKIN_OUT")));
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
        ai.analyzer().expect("AI");
        let catalog = Catalog::open(Path::new(&dir)).await.expect("catalog");
        for id in var("PA_SKIN_PHOTOS")
            .split(',')
            .map(|v| v.trim().parse().expect("số ảnh"))
        {
            let photo = catalog.photo(pa_catalog::PhotoId(id)).await.expect("ảnh");
            let known = crate::baseline::fill(&catalog, std::slice::from_ref(&photo), crate::baseline::Depth::Full);
            let ev = known.await.expect("nền").get(&photo).expect("nền của ảnh");
            let faces = crate::ai::photo_analysis(&catalog, photo.id)
                .await
                .expect("phân tích")
                .faces;
            let count = faces.as_ref().map(Vec::len);
            let _ = std::fs::remove_file(path(&catalog.paths().skin, &develop::cache_name(&photo, Engine::V2)));
            let clock = std::time::Instant::now();
            let map = ensure(
                &photo,
                catalog.paths(),
                Engine::V2,
                ev,
                faces,
                &Retouched::default(),
                &ai,
            )
            .expect("bản đồ");
            let built = clock.elapsed();
            let bytes = std::fs::metadata(path(&catalog.paths().skin, &develop::cache_name(&photo, Engine::V2)));
            println!(
                "#{id}: {count:?} mặt, bản đồ {}×{}, dựng {} ms, file {} KB",
                map.width(),
                map.height(),
                built.as_millis(),
                bytes.expect("file").len() / 1024
            );
            for (name, smooth, even) in [("0", 0.0, 0.0), ("1", 50.0, 50.0), ("2", 100.0, 100.0)] {
                let recipe = EditRecipe {
                    skin: pa_color::SkinRetouch {
                        smooth,
                        even,
                        ..Default::default()
                    },
                    ..EditRecipe::default()
                };
                let clock = std::time::Instant::now();
                let dest = out.join(format!("{id}-{name}.jpg"));
                let profile = pa_render::ExportProfile::default();
                let source = Path::new(&photo.source_path);
                let layers = pa_render::PhotoLayers {
                    skin: Some(&map),
                    ..Default::default()
                };
                pa_render::render_raw_to_file(source, &recipe, ev, None, layers, &dest, &profile).expect("xuất");
                println!("  mức {name}: xuất {} ms", clock.elapsed().as_millis());
            }
        }
    }
}
