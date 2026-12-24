//! Đo chất lượng Smart Normalize trên một dự án thật (chỉ biên dịch khi test).
//!
//! Đo ở **đầu mũi**, vùng mà thuật toán không dùng (nó lấy hai má và trán), nên đây không phải là tự
//! chấm điểm trên chính số liệu đầu vào. Con số trả lời câu "ảnh trong cùng một cảnh có đều nhau
//! không"; còn "có đúng gu không" thì chỉ người chụp trả lời được.
//!
//! Mũi bóng và nhỏ nên tự nó đã dao động so với má dù ánh sáng không đổi. Báo cáo in kèm mức dao động
//! đó: độ lệch đo ở mũi không thể xuống thấp hơn, kể cả khi cân hoàn hảo.

use crate::ai::KIND_FACES;
use crate::baseline::Baselines;
use crate::normalize;
use crate::proxy::{self, Proxy};
use pa_ai::{Analyzer, Face};
use pa_catalog::{Catalog, PhotoId};
use pa_color::{ColorPipeline, EditRecipe, NormalizeAdjust, REC2020_TO_XYZ, mul_vec, srgb_to_lab, wb_exposure_matrix};
use pa_culling::subject_faces;
use pa_normalize::{ImageView, measure_skin};
use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

/// Số ảnh có mặt ít nhất để tính độ lệch trong một cảnh.
const MIN_PHOTOS: usize = 3;
/// Các cách cân được so sánh, theo thứ tự của [`variants`].
const VARIANTS: [&str; 4] = ["chưa cân", "chỉ cân sáng", "màu chung cả cảnh", "cân đầy đủ"];

/// Một vùng da: màu Rec.2020 tuyến tính và trọng số theo diện tích mặt.
type Patch = ([f32; 3], f32);

/// Cách lấy một vùng da (mũi, hoặc má và trán) từ một ảnh.
type Area = fn(&Photo) -> &[Patch];

/// Hai vùng da của mọi mặt trong một ảnh, cùng nền phơi sáng (EV) và kết quả cân của ảnh.
struct Photo {
    nose: Vec<Patch>,
    cheeks: Vec<Patch>,
    baseline_ev: f32,
    adjust: NormalizeAdjust,
}

/// Da của một ảnh sau khi áp một recipe.
#[derive(Clone, Copy)]
struct Skin {
    /// log₂ luminance tuyến tính (EV).
    ev: f32,
    /// CIELAB trên ảnh hiển thị.
    lab: [f32; 3],
}

/// Luminance của một màu Rec.2020 tuyến tính.
fn luminance(rgb: [f32; 3]) -> f32 {
    REC2020_TO_XYZ[1].iter().zip(rgb).map(|(a, b)| a * b).sum()
}

/// Màu trung bình ở đầu mũi của một mặt. `None` khi mặt quá nhỏ hoặc nằm ngoài khung.
fn nose(view: &ImageView<'_>, face: &Face) -> Option<[f32; 3]> {
    let (w, h) = (view.width as f32, view.height as f32);
    let radius = (0.1 * face.bbox[2] * w).max(1.0);
    let (cx, cy) = (face.landmarks[4] * w, face.landmarks[5] * h);
    let (mut sum, mut n) = ([0.0f32; 3], 0.0f32);
    for (i, p) in view.rgb.iter().enumerate() {
        let (dx, dy) = ((i % view.width) as f32 + 0.5 - cx, (i / view.width) as f32 + 0.5 - cy);
        if dx * dx + dy * dy <= radius * radius {
            sum = std::array::from_fn(|c| sum[c] + p[c]);
            n += 1.0;
        }
    }
    let mean = sum.map(|v| v / n);
    (n >= 3.0 && mean.iter().all(|&v| v > 0.0)).then_some(mean)
}

/// Màu ở hai má và trán, đúng vùng thuật toán đo.
fn cheeks(view: ImageView<'_>, face: &Face) -> Option<[f32; 3]> {
    let sample = measure_skin(view, std::slice::from_ref(face)).into_iter().next()?;
    let ratio = [sample.chroma[0].exp(), 1.0, sample.chroma[1].exp()];
    Some(ratio.map(|v| v * sample.luminance / luminance(ratio)))
}

/// Da của ảnh có nền `baseline_ev` sau khi áp `recipe`: trung bình các mặt theo diện tích mặt.
fn skin_after(patches: &[Patch], baseline_ev: f32, recipe: &EditRecipe) -> Skin {
    let ev = recipe.exposure_with_baseline(baseline_ev);
    let wb = wb_exposure_matrix(recipe.effective_temp(), recipe.effective_tint(), ev);
    let pipeline = ColorPipeline::build(recipe, baseline_ev, None);
    let total: f32 = patches.iter().map(|&(_, weight)| weight).sum();
    let mut out = Skin { ev: 0.0, lab: [0.0; 3] };
    for &(rgb, weight) in patches {
        let k = weight / total;
        out.ev += k * luminance(mul_vec(&wb, rgb)).max(1e-6).log2();
        let lab = srgb_to_lab(pipeline.process_pixel(rgb));
        out.lab = std::array::from_fn(|c| out.lab[c] + k * lab[c]);
    }
    out
}

/// Recipe của bốn cách cân ([`VARIANTS`]) cho một ảnh.
/// `shared` là nhiệt độ (K) và tint chung của cả cảnh.
fn variants(adjust: &NormalizeAdjust, shared: (f32, f32)) -> [EditRecipe; 4] {
    let plain = NormalizeAdjust::default();
    let with = |ev: f32, temp: f32, tint: f32| EditRecipe {
        normalize: NormalizeAdjust {
            ev,
            temp,
            tint,
            strength: 1.0,
            ..plain.clone()
        },
        ..EditRecipe::default()
    };
    [
        with(0.0, plain.temp, plain.tint),
        with(adjust.ev, plain.temp, plain.tint),
        with(adjust.ev, shared.0, shared.1),
        with(adjust.ev, adjust.temp, adjust.tint),
    ]
}

/// Phân vị `p` (0..1) của một dãy khác rỗng.
fn quantile(mut v: Vec<f32>, p: f32) -> f32 {
    v.sort_by(f32::total_cmp);
    v[((v.len() - 1) as f32 * p).round() as usize]
}

/// Độ lệch của từng giá trị so với trung vị của cả dãy.
fn deviations(values: &[f32]) -> Vec<f32> {
    let center = quantile(values.to_vec(), 0.5);
    values.iter().map(|v| (v - center).abs()).collect()
}

/// Độ lệch màu (khoảng cách trên mặt phẳng a*b*) của từng ảnh so với trung vị của cảnh.
fn color_deviations(skins: &[Skin]) -> Vec<f32> {
    let center = |c: usize| quantile(skins.iter().map(|s| s.lab[c]).collect(), 0.5);
    let (a, b) = (center(1), center(2));
    skins.iter().map(|s| (s.lab[1] - a).hypot(s.lab[2] - b)).collect()
}

/// `trung vị / P80 / P95` của một dãy.
fn spread(values: &[f32]) -> String {
    let q = |p| quantile(values.to_vec(), p);
    format!("{:.3} / {:.3} / {:.3}", q(0.5), q(0.8), q(0.95))
}

/// Đọc hai vùng da của các ảnh trong một cảnh; ảnh không có mặt đủ lớn bị bỏ qua.
async fn photos_of(cat: &Catalog, ids: &[PhotoId], faces: &HashMap<PhotoId, Vec<Face>>) -> Vec<Photo> {
    let baselines = Baselines::load(cat).await.expect("nền phơi sáng");
    let mut out = Vec::new();
    for id in ids {
        let photo = cat.photo(*id).await.expect("ảnh");
        let Some(proxy) = Proxy::read(&proxy::path(&cat.paths().normalize, &photo.file_hash)) else {
            continue;
        };
        let rgb = proxy.unpack();
        let view = ImageView {
            width: proxy.width as usize,
            height: proxy.height as usize,
            rgb: &rgb,
        };
        let (mut noses, mut cheek) = (Vec::new(), Vec::new());
        for face in faces.get(id).into_iter().flatten() {
            let weight = face.bbox[2] * face.bbox[3] * face.score;
            // Chỉ lấy mặt đo được cả hai vùng, để so mũi với má trên cùng những mặt.
            if let (Some(n), Some(c)) = (nose(&view, face), cheeks(view, face)) {
                noses.push((n, weight));
                cheek.push((c, weight));
            }
        }
        if noses.is_empty() {
            continue;
        }
        let stored = cat.recipe(*id).await.expect("recipe").expect("ảnh đã cân");
        let recipe: EditRecipe = serde_json::from_value(stored.recipe).expect("JSON recipe");
        out.push(Photo {
            nose: noses,
            cheeks: cheek,
            baseline_ev: baselines.get(&photo).expect("ảnh đã cân thì đã có nền"),
            adjust: recipe.normalize,
        });
    }
    out
}

/// Cân dự án rồi in từng cảnh và độ đều của da trong cảnh, theo từng cách cân.
///
/// "Chưa cân" là hình mặc định của engine 2: đã có nền phơi sáng của máy, chưa có phần cân.
///
/// Mở catalog sẽ chạy migration và cân sẽ ghi recipe, nên **chỉ trỏ vào bản sao** đã đo và đã Phân
/// tích AI: `PA_NORMALIZE_PROJECT=<bản sao> cargo test -p pa-desktop --lib normalize_report -- --ignored --nocapture`
#[tokio::test]
#[ignore = "cần PA_NORMALIZE_PROJECT trỏ tới bản sao một dự án đã đo và đã phân tích AI"]
async fn report_on_project() {
    let dir = std::env::var("PA_NORMALIZE_PROJECT").expect("PA_NORMALIZE_PROJECT");
    let cat = Catalog::open(Path::new(&dir)).await.expect("catalog");
    let t = Instant::now();
    let summary = normalize::run(&cat).await.expect("cân");
    println!("{summary:?} trong {:.0} ms", t.elapsed().as_secs_f64() * 1e3);

    let mut faces: HashMap<PhotoId, Vec<Face>> = HashMap::new();
    for row in cat
        .analyses_of_kind(KIND_FACES, &Analyzer::faces_model_ref())
        .await
        .expect("khuôn mặt")
    {
        faces.insert(
            row.photo_id,
            serde_json::from_value(row.payload["faces"].clone()).expect("JSON khuôn mặt"),
        );
    }

    let mut nose_ev: [Vec<f32>; 4] = Default::default();
    let mut nose_color: [Vec<f32>; 4] = Default::default();
    let mut cheek_ev: [Vec<f32>; 4] = Default::default();
    let mut cheek_color: [Vec<f32>; 4] = Default::default();
    let (mut floor_ev, mut floor_color) = (Vec::new(), Vec::new());
    let mut lightness = Vec::new();
    for scene in cat.scenes().await.expect("cảnh") {
        let ids: Vec<PhotoId> = scene.photos.iter().map(|p| p.photo_id).collect();
        let photos = photos_of(&cat, &ids, &faces).await;
        println!(
            "cảnh {:>4}: {:>3} ảnh ({:>2} có mặt), {:.0} K, tint {:+.0}, {:+.2} EV, độ tin {:.2} {}",
            scene.id,
            ids.len(),
            photos.len(),
            1e6 / scene.mired,
            scene.tint,
            scene.ev,
            scene.confidence,
            scene.detail["issues"]
        );
        if photos.len() < MIN_PHOTOS {
            continue;
        }
        let median = |f: fn(&Photo) -> f32| quantile(photos.iter().map(f).collect(), 0.5);
        let shared = (1e6 / median(|p| 1e6 / p.adjust.temp), median(|p| p.adjust.tint));
        let recipes: Vec<[EditRecipe; 4]> = photos.iter().map(|p| variants(&p.adjust, shared)).collect();
        for k in 0..VARIANTS.len() {
            let skins = |patches: fn(&Photo) -> &[Patch]| -> Vec<Skin> {
                photos
                    .iter()
                    .zip(&recipes)
                    .map(|(p, r)| skin_after(patches(p), p.baseline_ev, &r[k]))
                    .collect()
            };
            let (nose, cheek) = (skins(|p| &p.nose), skins(|p| &p.cheeks));
            let evs = |s: &[Skin]| s.iter().map(|s| s.ev).collect::<Vec<_>>();
            nose_ev[k].extend(deviations(&evs(&nose)));
            cheek_ev[k].extend(deviations(&evs(&cheek)));
            nose_color[k].extend(color_deviations(&nose));
            cheek_color[k].extend(color_deviations(&cheek));
            if k == VARIANTS.len() - 1 {
                let apart: Vec<Skin> = nose
                    .iter()
                    .zip(&cheek)
                    .map(|(n, c)| Skin {
                        ev: n.ev - c.ev,
                        lab: std::array::from_fn(|i| n.lab[i] - c.lab[i]),
                    })
                    .collect();
                floor_ev.extend(deviations(&evs(&apart)));
                floor_color.extend(color_deviations(&apart));
                lightness.extend(cheek.iter().map(|s| s.lab[0]));
            }
        }
    }
    println!(
        "\nĐộ lệch quanh trung vị của cảnh (trung vị / P80 / P95), {} ảnh trong các cảnh có từ {MIN_PHOTOS} ảnh có mặt:",
        floor_ev.len()
    );
    for (k, name) in VARIANTS.iter().enumerate() {
        println!("{name}");
        println!(
            "    mũi:      sáng {} EV, màu {} ΔE ab",
            spread(&nose_ev[k]),
            spread(&nose_color[k])
        );
        println!(
            "    má, trán: sáng {} EV, màu {} ΔE ab",
            spread(&cheek_ev[k]),
            spread(&cheek_color[k])
        );
    }
    println!(
        "mũi so với má (dao động của chính phép đo): sáng {} EV, màu {} ΔE ab",
        spread(&floor_ev),
        spread(&floor_color)
    );
    let q = |p| quantile(lightness.clone(), p);
    println!(
        "L* của má và trán sau khi cân: P10 {:.0}, trung vị {:.0}, P90 {:.0}",
        q(0.1),
        q(0.5),
        q(0.9)
    );
}

/// Chỉ giữ mặt nổi bật nhất (lớn và rõ), đúng mặt mà ảnh màu da chuẩn dùng.
fn keep_main_face(photo: &mut Photo) {
    let main = (0..photo.nose.len()).max_by(|&a, &b| photo.nose[a].1.total_cmp(&photo.nose[b].1));
    if let Some(i) = main {
        photo.nose = vec![photo.nose[i]];
        photo.cheeks = vec![photo.cheeks[i]];
    }
}

/// Đọc lại kết quả cân đang lưu của các ảnh; vùng da không đổi nên không phải đọc lại ảnh đo.
async fn refresh(cat: &Catalog, photos: &mut HashMap<PhotoId, Photo>) {
    for (id, photo) in photos {
        let stored = cat.recipe(*id).await.expect("recipe").expect("ảnh đã cân");
        let recipe: EditRecipe = serde_json::from_value(stored.recipe).expect("JSON recipe");
        photo.adjust = recipe.normalize;
    }
}

/// Trung vị `[L*, a*, b*]` của da ở các ảnh `ids`, theo kết quả cân đang có trong `photos`.
fn median_lab(photos: &HashMap<PhotoId, Photo>, ids: &[PhotoId], patches: Area) -> [f32; 3] {
    let skins: Vec<Skin> = ids
        .iter()
        .map(|id| {
            let p = &photos[id];
            let recipe = EditRecipe {
                normalize: p.adjust.clone(),
                ..EditRecipe::default()
            };
            skin_after(patches(p), p.baseline_ev, &recipe)
        })
        .collect();
    std::array::from_fn(|c| quantile(skins.iter().map(|s| s.lab[c]).collect(), 0.5))
}

/// Chọn lần lượt vài ảnh rải đều trong job làm màu da chuẩn, in da của ảnh đó cạnh da của các cảnh còn lại
/// trước và sau khi cân theo. Đo ở mũi (vùng thuật toán không dùng) và ở má, trán.
///
/// Ghi vào dự án, nên **chỉ trỏ vào bản sao**: `PA_NORMALIZE_PROJECT=<bản sao> cargo test -p pa-desktop
/// --lib reference_on_project -- --ignored --nocapture`
#[tokio::test]
#[ignore = "cần PA_NORMALIZE_PROJECT trỏ tới bản sao một dự án đã đo và đã phân tích AI"]
async fn reference_on_project() {
    /// Số ảnh đem thử.
    const TRIES: usize = 8;
    let dir = std::env::var("PA_NORMALIZE_PROJECT").expect("PA_NORMALIZE_PROJECT");
    let cat = Catalog::open(Path::new(&dir)).await.expect("catalog");
    normalize::run(&cat).await.expect("cân");
    let mut faces: HashMap<PhotoId, Vec<Face>> = HashMap::new();
    for row in cat
        .analyses_of_kind(KIND_FACES, &Analyzer::faces_model_ref())
        .await
        .expect("khuôn mặt")
    {
        let found: Vec<Face> = serde_json::from_value(row.payload["faces"].clone()).expect("JSON khuôn mặt");
        // Cùng luật chọn chủ thể với ảnh chuẩn: bỏ khách mờ ở tiền cảnh.
        faces.insert(row.photo_id, subject_faces(&found).into_iter().cloned().collect());
    }
    let mut photos: HashMap<PhotoId, Photo> = HashMap::new();
    let mut candidates = Vec::new();
    for scene in cat.scenes().await.expect("cảnh").iter().filter(|s| !s.locked) {
        for p in &scene.photos {
            if let Some(mut photo) = photos_of(&cat, &[p.photo_id], &faces).await.pop() {
                keep_main_face(&mut photo);
                photos.insert(p.photo_id, photo);
                candidates.push(p.photo_id);
            }
        }
    }
    let show = |lab: [f32; 3]| format!("({:5.1} {:5.1} {:5.1})", lab[0], lab[1], lab[2]);
    for k in 0..TRIES.min(candidates.len()) {
        let id = candidates[(2 * k + 1) * candidates.len() / (2 * TRIES)];
        let scenes = cat.scenes().await.expect("cảnh");
        let own = scenes
            .iter()
            .find(|s| s.photos.iter().any(|p| p.photo_id == id))
            .expect("cảnh của ảnh")
            .id;
        let others: Vec<PhotoId> = scenes
            .iter()
            .filter(|s| !s.locked && s.id != own)
            .flat_map(|s| s.photos.iter().map(|p| p.photo_id))
            .filter(|id| photos.contains_key(id))
            .collect();
        let areas: [(&str, Area); 2] = [("mũi", |p| &p.nose), ("má, trán", |p| &p.cheeks)];
        let before = areas.map(|(_, area)| median_lab(&photos, &others, area));
        let ev_before: Vec<f32> = others.iter().map(|id| photos[id].adjust.ev).collect();
        let t = Instant::now();
        let summary = match normalize::set_reference(&cat, id).await {
            Ok(s) => s,
            Err(e) => {
                println!("ảnh {id:?}: từ chối: {e}");
                continue;
            }
        };
        let took = t.elapsed().as_secs_f64() * 1e3;
        refresh(&cat, &mut photos).await;
        let used = normalize::settings(&cat).await.expect("thiết lập");
        println!("ảnh {id:?}: {summary:?} trong {took:.0} ms; {:?}", used.reference);
        for ((name, area), before) in areas.into_iter().zip(before) {
            println!(
                "    {name:<9} ảnh chuẩn {}  job trước {}  job sau {}",
                show(median_lab(&photos, &[id], area)),
                show(before),
                show(median_lab(&photos, &others, area))
            );
        }
        normalize::clear_reference(&cat).await.expect("bỏ ảnh chuẩn");
        let unlock = normalize::ScenePatch {
            user_ev: None,
            user_warmth: None,
            user_tint: None,
            locked: Some(false),
        };
        normalize::update_scene(&cat, own, unlock).await.expect("mở khoá");
        // Bỏ ảnh chuẩn phải trả các cảnh về đúng như trước.
        refresh(&cat, &mut photos).await;
        let gaps = others
            .iter()
            .zip(&ev_before)
            .map(|(id, ev)| (photos[id].adjust.ev - ev).abs());
        let worst = gaps.fold(0.0f32, f32::max);
        println!("    bỏ ảnh chuẩn: lệch xa nhất so với trước {worst:.4} EV");
    }
}
