//! Golden-image test ADR-03: so pipeline màu CPU (`pa-color`) với GPU (`@photo-auto/gl-pipeline`).
//!
//! Hai lệnh con, chạy xen kẽ với bước render GPU (`packages/gl-pipeline/golden/run-gpu.mjs`);
//! cả ba bước được điều phối bởi `pnpm test:golden` (`scripts/golden-color.mjs`):
//!
//! ```text
//! cargo run -p pa-color --release --example golden -- export  <dir>   # ảnh test + recipe + kết quả CPU
//! node packages/gl-pipeline/golden/run-gpu.mjs <dir>                 # kết quả GPU (WebGL2 headless)
//! cargo run -p pa-color --release --example golden -- compare <dir>   # ΔE2000, báo cáo, mã thoát
//! ```
//!
//! Ảnh test sinh bằng thuật toán (không cần RAW, không commit ảnh): dải xám từ −10 tới +6,5 EV,
//! vòng sắc độ × độ bão hoà × 4 mức phơi sáng (gồm màu ngoài gam Rec.709), mảng tông da,
//! và điểm màu giả ngẫu nhiên. Đầu vào được làm tròn về `f16` trước khi đưa cho CPU, đúng như
//! texture `RGBA16F` phía GPU, để chỉ đo sai lệch của pipeline.
//!
//! Mask của Highlights / Shadows (bước 4) dựng một lần bằng `pa-color` rồi đưa cho cả hai bên, đúng
//! như app: preview nhận mask từ Rust. Lưới mask ở đây ([`MASK_EDGE`]) nhỏ hơn ảnh để phép nội suy
//! giữa các nút lưới cũng được so.
//!
//! Bản đồ da cũng vậy: một bản đồ giả lập nhỏ hơn ảnh, dùng cho mọi ca; chỉ ca có chỉnh da mới thấy nó.
//!
//! Mask người của phần chỉnh từng vùng cũng là một mask giả lập nhỏ hơn ảnh, dùng chung cho mọi ca.
//!
//! Ngưỡng (ADR-03): ΔE2000 trung bình ≤ [`MAX_MEAN`] và P99 ≤ [`MAX_P99`] cho **từng** recipe.
//!
//! Định dạng thư mục:
//! - `manifest.json`: kích thước ảnh, kích thước lưới mask, bản đồ da và danh sách ca (`name`, `recipe`,
//!   `baselineEv`, `lut` tuỳ chọn)
//! - `input.f16`: `width × height × 4` số `u16` little-endian (RGBA half, hàng trên cùng trước)
//! - `skin.rgba`: `skinWidth × skinHeight × 4` byte, bản đồ làm mịn da (`SkinMap::to_rgba8`)
//! - `person.r8`: `personWidth × personHeight` byte, mask người (255 = người)
//! - `mask.f32`: `maskWidth × maskHeight × 2` số `f32` little-endian (hệ số `a, b`, hàng trên trước)
//! - `lut-<tên>.json`: LUT sáng tạo `{ size, data }` (`data` phẳng `size³ × 3`, R chạy nhanh nhất)
//! - `cpu/<ca>.rgb`: kết quả CPU sRGB 8-bit `width × height × 3`
//! - `gpu/<ca>.rgba`: kết quả GPU sRGB 8-bit `width × height × 4` (do bước GPU ghi)
//! - `report.json`: kết quả so sánh (do lệnh `compare` ghi)

use pa_color::{
    ColorGrade, ColorPipeline, Denoise, EditRecipe, Effects, GradeZone, Grain, HslBand, LocalAdjust, LocalArea,
    LocalShape, LocalStroke, Lut3D, LutRef, NOMINAL_BASELINE_EV, PersonMask, SRGB_TO_REC2020, SkinFace, SkinMap,
    SkinPerson, SkinTone, ToneMask, delta_e_srgb, luminance_row, mul_vec, srgb_to_linear,
};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use std::process::ExitCode;

/// Chiều rộng ảnh test (px).
const WIDTH: usize = 384;
/// Chiều cao ảnh test (px).
const HEIGHT: usize = 256;
/// Cạnh dài lưới mask của ảnh test (điểm).
const MASK_EDGE: usize = 96;
/// Kích thước bản đồ da của ảnh test (điểm).
const SKIN_SIZE: (usize, usize) = (150, 100);
/// Kích thước mask người của ảnh test (điểm).
const PERSON_SIZE: (usize, usize) = (120, 80);
/// Ngưỡng ΔE2000 trung bình của mỗi recipe (ADR-03).
const MAX_MEAN: f32 = 0.5;
/// Ngưỡng ΔE2000 bách phân vị 99 của mỗi recipe (ADR-03).
const MAX_P99: f32 = 1.5;

/// Một ca kiểm tra: tên, recipe, nền phơi sáng của ảnh và LUT sáng tạo tuỳ chọn.
#[derive(Clone)]
struct Case {
    /// Tên ca (dùng làm tên file).
    name: String,
    /// Công thức chỉnh màu.
    recipe: EditRecipe,
    /// Nền phơi sáng của ảnh (EV).
    baseline_ev: f32,
    /// LUT sáng tạo (tên file, dữ liệu) nếu có.
    lut: Option<(&'static str, Lut3D)>,
}

impl Case {
    /// Ca có nền phơi sáng thường gặp và không có LUT sáng tạo.
    fn new(name: &str, recipe: EditRecipe) -> Self {
        Self {
            name: name.to_owned(),
            recipe,
            baseline_ev: NOMINAL_BASELINE_EV,
            lut: None,
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match (args.first().map(String::as_str), args.get(1)) {
        (Some("export"), Some(dir)) => export(Path::new(dir)).map(|()| true),
        (Some("compare"), Some(dir)) => compare(Path::new(dir)),
        _ => Err("Cách dùng: golden <export|compare> <thư-mục>".to_owned()),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("golden: {e}");
            ExitCode::from(2)
        }
    }
}

// ─── export ─────────────────────────────────────────────────────────────────

/// Ghi ảnh test, recipe, LUT và kết quả CPU vào `dir`.
fn export(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir.join("cpu")).map_err(|e| e.to_string())?;
    let gpu_dir = dir.join("gpu");
    if gpu_dir.exists() {
        fs::remove_dir_all(&gpu_dir).map_err(|e| e.to_string())?;
    }

    let image = test_image();
    // Làm tròn về f16 như texture RGBA16F của GPU.
    let mut half_bytes = Vec::with_capacity(WIDTH * HEIGHT * 8);
    let mut input_f32 = Vec::with_capacity(WIDTH * HEIGHT * 3);
    for px in &image {
        for &v in px.iter().chain(std::iter::once(&1.0)) {
            let h = f32_to_f16(v);
            half_bytes.extend_from_slice(&h.to_le_bytes());
        }
        input_f32.extend(px.iter().map(|&v| f16_to_f32(f32_to_f16(v))));
    }
    write(&dir.join("input.f16"), &half_bytes)?;

    let luma = luminance_row(&[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
    let mask = ToneMask::build_with_edge(WIDTH, HEIGHT, MASK_EDGE, |x, y| {
        let px = &input_f32[(y * WIDTH + x) * 3..][..3];
        luma[0] * px[0] + luma[1] * px[1] + luma[2] * px[2]
    });
    write(&dir.join("mask.f32"), &mask.to_le_bytes())?;

    let skin = skin_map();
    write(&dir.join("skin.rgba"), &skin.to_rgba8())?;

    let person = person_mask();
    write(&dir.join("person.r8"), person.data())?;

    let mut manifest_cases = Vec::new();
    for case in cases() {
        let pipe = ColorPipeline::build(&case.recipe, case.baseline_ev, case.lut.as_ref().map(|(_, l)| l));
        let mut out = vec![0u8; input_f32.len()];
        let mut pixels = input_f32.clone();
        if let Some(denoise) = Denoise::new(&case.recipe, WIDTH.max(HEIGHT)) {
            let clean = denoise.run(WIDTH, HEIGHT, |x, y| {
                std::array::from_fn(|c| input_f32[(y * WIDTH + x) * 3 + c])
            });
            for (i, px) in pixels.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                *px = clean.at(i % WIDTH, i / WIDTH);
            }
        }
        if let Some(tone) = SkinTone::new(&case.recipe.skin, Some(&skin)) {
            for (i, px) in pixels.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let (x, y) = ((i % WIDTH) as f32 + 0.5, (i / WIDTH) as f32 + 0.5);
                tone.apply(px, [x / WIDTH as f32, y / HEIGHT as f32]);
            }
        }
        let areas = LocalAdjust::new(&case.recipe, case.baseline_ev, Some(&person), (WIDTH, HEIGHT));
        let grain = Grain::new(&case.recipe, (WIDTH, HEIGHT));
        pipe.process_image_u8(WIDTH, &pixels, &mask, areas.as_ref(), grain.as_ref(), &mut out);
        write(&dir.join("cpu").join(format!("{}.rgb", case.name)), &out)?;

        let lut_file = if let Some((lut_name, lut)) = &case.lut {
            let file = format!("lut-{lut_name}.json");
            let flat: Vec<f32> = lut.data.iter().flatten().copied().collect();
            let text = json!({ "size": lut.size, "data": flat }).to_string();
            write(&dir.join(&file), text.as_bytes())?;
            Some(file)
        } else {
            None
        };
        manifest_cases.push(json!({
            "name": case.name, "recipe": case.recipe, "baselineEv": case.baseline_ev, "lut": lut_file,
        }));
    }

    let manifest = json!({
        "width": WIDTH, "height": HEIGHT,
        "maskWidth": mask.width, "maskHeight": mask.height,
        "skinWidth": skin.width(), "skinHeight": skin.height(),
        "skinFaces": skin.faces().iter().map(|f| json!({ "at": f.at, "size": f.size })).collect::<Vec<_>>(),
        "personWidth": person.width(), "personHeight": person.height(),
        "cases": manifest_cases,
    });
    let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    write(&dir.join("manifest.json"), text.as_bytes())?;
    println!(
        "golden: đã ghi {} ca ({WIDTH}×{HEIGHT}) vào {}",
        manifest_cases.len(),
        dir.display()
    );
    Ok(())
}

/// Sinh ảnh test Rec.2020 tuyến tính (`HEIGHT` hàng × `WIDTH` cột, hàng trên cùng trước).
fn test_image() -> Vec<[f32; 3]> {
    let mut img = Vec::with_capacity(WIDTH * HEIGHT);
    let mut rng = Lcg(0x5eed_1234_abcd_0001);
    let skin_srgb: [[f32; 3]; 6] = [
        [0.96, 0.80, 0.69],
        [0.90, 0.72, 0.60],
        [0.80, 0.60, 0.48],
        [0.66, 0.46, 0.35],
        [0.50, 0.34, 0.25],
        [0.35, 0.23, 0.17],
    ];
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let fx = x as f32 / (WIDTH - 1) as f32;
            let px = match y {
                // Dải xám: −10 … +6,5 EV quanh 0.18 (quá điểm trắng của mọi tone map).
                0..=31 => {
                    let v = 0.18 * (-10.0 + 16.5 * fx).exp2();
                    [v, v, v]
                }
                // Vòng sắc độ × độ bão hoà × 4 mức phơi sáng. Coi là Rec.2020 nên có màu ngoài gam 709.
                32..=191 => {
                    let r = y - 32;
                    let ev = [-3.0f32, -1.0, 1.0, 3.0][r / 40];
                    let sat = 1.0 - (r % 40) as f32 / 39.0;
                    let rgb = hsv_to_rgb(fx * 360.0, sat, 1.0);
                    let k = 0.5 * ev.exp2();
                    [rgb[0].powf(2.2) * k, rgb[1].powf(2.2) * k, rgb[2].powf(2.2) * k]
                }
                // Tông da (sRGB → Rec.2020 tuyến tính), phơi sáng −2 … +2 EV theo chiều ngang.
                192..=223 => {
                    let skin = skin_srgb[(x * skin_srgb.len()) / WIDTH];
                    let lin = skin.map(srgb_to_linear);
                    let ev = -2.0 + 4.0 * ((x * skin_srgb.len()) % WIDTH) as f32 / WIDTH as f32;
                    mul_vec(&SRGB_TO_REC2020, lin).map(|v| v * ev.exp2())
                }
                // Điểm màu giả ngẫu nhiên, cường độ log-uniform 0.001 … 8.
                _ => {
                    let level = (-10.0 + 13.0 * rng.next()).exp2();
                    [rng.next() * level, rng.next() * level, rng.next() * level]
                }
            };
            img.push(px);
        }
    }
    img
}

/// Bản đồ da giả lập: phủ hết khoảng giá trị, đổi mượt như bản đồ thật, có vùng không đổi.
fn skin_map() -> SkinMap {
    let (w, h) = SKIN_SIZE;
    let texels = (0..w * h).map(|i| {
        let (x, y) = ((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
        if x > 0.8 {
            return SkinMap::encode([0.0; 3]);
        }
        let wave = |fx: f32, fy: f32| (std::f32::consts::TAU * (fx * x + fy * y)).sin();
        SkinMap::encode([0.7 * wave(3.0, 1.0), 0.4 * wave(1.0, 4.0), 0.5 * wave(2.0, -3.0)])
    });
    let face = |x, y, size| SkinFace { at: [x, y], size };
    SkinMap::new(w, h, texels.collect())
        .expect("đúng số điểm")
        .with_faces(vec![face(0.25, 0.3, 0.12), face(0.5, 0.35, 0.1), face(0.7, 0.6, 0.08)])
}

/// Danh sách ca kiểm tra: từng nhóm thông số và tổ hợp mạnh, ở cả hai thế hệ engine.
fn cases() -> Vec<Case> {
    let base = EditRecipe::default;
    let band = |h: f32, s: f32, l: f32| HslBand { h, s, l };
    let mut list = Vec::new();

    list.push(Case::new("identity", base()));

    let mut r = base();
    r.basic.exposure = 1.5;
    r.basic.contrast = 30.0;
    list.push(Case::new("bright-contrast", r));

    let mut r = base();
    r.basic.exposure = -2.0;
    r.basic.contrast = -40.0;
    list.push(Case::new("dark-flat", r));

    let mut r = base();
    r.basic.temp_offset = 2500.0;
    r.basic.tint_offset = 30.0;
    list.push(Case::new("warm-magenta", r));

    let mut r = base();
    r.basic.temp_offset = -2000.0;
    r.basic.tint_offset = -40.0;
    list.push(Case::new("cool-green", r));

    let mut r = base();
    r.basic.highlights = -80.0;
    r.basic.shadows = 70.0;
    list.push(Case::new("highlights-shadows", r));

    let mut r = base();
    r.basic.whites = 60.0;
    r.basic.blacks = -70.0;
    list.push(Case::new("whites-blacks", r));

    let mut r = base();
    r.basic.highlights = 60.0;
    r.basic.shadows = -80.0;
    r.basic.whites = -50.0;
    r.basic.blacks = 100.0;
    list.push(Case::new("zones-inverse", r));

    // Tổ hợp mạnh nhất, kèm WB, EV và lớp chuẩn hoá: nền sáng phải dịch theo EV hiệu dụng.
    let mut r = base();
    r.normalize.ev = 0.8;
    r.normalize.temp = 5200.0;
    r.normalize.strength = 0.5;
    r.basic.exposure = 0.6;
    r.basic.temp_offset = 900.0;
    r.basic.contrast = 25.0;
    r.basic.highlights = -100.0;
    r.basic.shadows = 100.0;
    r.basic.whites = 40.0;
    r.basic.blacks = -40.0;
    list.push(Case::new("zones-extreme", r));

    let mut r = base();
    r.tone_curve.points_rgb = vec![[0.0, 0.04], [0.25, 0.18], [0.5, 0.5], [0.75, 0.84], [1.0, 0.97]];
    r.tone_curve.parametric.h = -30.0;
    r.tone_curve.parametric.s = 25.0;
    list.push(Case::new("tone-curve", r));

    let mut r = base();
    r.hsl.red = band(10.0, -20.0, 5.0);
    r.hsl.orange = band(-8.0, -15.0, 12.0);
    r.hsl.yellow = band(-25.0, -40.0, 0.0);
    r.hsl.green = band(30.0, -60.0, -20.0);
    r.hsl.aqua = band(-20.0, 40.0, 10.0);
    r.hsl.blue = band(-15.0, -30.0, -25.0);
    r.hsl.purple = band(20.0, 20.0, 0.0);
    r.hsl.magenta = band(-10.0, -50.0, 15.0);
    list.push(Case::new("hsl", r));

    let mut r = base();
    r.basic.vibrance = 60.0;
    r.basic.saturation = -30.0;
    list.push(Case::new("vibrance-sat", r));

    let mut r = base();
    r.basic.exposure = 0.4;
    r.basic.temp_offset = 600.0;
    r.basic.tint_offset = 8.0;
    r.basic.contrast = -12.0;
    r.basic.highlights = -45.0;
    r.basic.shadows = 30.0;
    r.basic.whites = 10.0;
    r.basic.blacks = -8.0;
    r.basic.vibrance = 15.0;
    r.basic.saturation = -10.0;
    r.tone_curve.points_rgb = vec![[0.0, 0.06], [0.3, 0.32], [0.7, 0.74], [1.0, 0.96]];
    r.hsl.orange = band(-4.0, -12.0, 10.0);
    r.hsl.green = band(15.0, -35.0, -5.0);
    r.hsl.blue = band(-8.0, -20.0, 0.0);
    list.push(Case::new("wedding-preset", r));

    let mut r = base();
    r.basic.contrast = 10.0;
    r.lut_ref = Some(LutRef {
        hash: "golden:warm-film".to_owned(),
        name: "warm-film".to_owned(),
        strength: 0.8,
        ..LutRef::default()
    });
    list.push(Case {
        lut: Some(("warm-film", warm_film_lut())),
        ..Case::new("creative-lut", r)
    });

    let mut r = base();
    r.basic.exposure = 3.0;
    r.basic.contrast = 80.0;
    r.basic.saturation = 80.0;
    r.basic.vibrance = -50.0;
    r.basic.temp_offset = 4000.0;
    list.push(Case::new("extreme", r));

    let mut r = base();
    r.skin.smooth = 100.0;
    r.skin.even = 100.0;
    list.push(Case::new("skin-max", r));

    let mut r = base();
    r.skin.smooth = 45.0;
    r.skin.even = 30.0;
    r.basic.exposure = 0.5;
    r.basic.temp_offset = 800.0;
    r.basic.highlights = -40.0;
    r.basic.shadows = 35.0;
    list.push(Case::new("skin-with-zones", r));

    // Ba khuôn mặt: người đầu tắt, người thứ hai mức riêng, người thứ ba theo mức chung; mục cuối không trúng ai.
    let mut r = base();
    r.skin.smooth = 60.0;
    r.skin.even = 40.0;
    let person = |x, y, smooth, even| SkinPerson {
        at: [x, y],
        smooth,
        even,
    };
    r.skin.people = vec![
        person(0.26, 0.31, 0.0, 0.0),
        person(0.5, 0.35, 100.0, 90.0),
        person(0.05, 0.95, 100.0, 100.0),
    ];
    list.push(Case::new("skin-people", r));

    list.extend(grade_cases());
    list.extend(local_cases());
    list.extend(effect_cases());

    // Recipe đã lưu ở engine 1 phải vẽ như cũ ở cả hai bên.
    let old: Vec<Case> = list
        .iter()
        .map(|case| {
            let mut case = case.clone();
            case.name = format!("v1-{}", case.name);
            case.recipe.engine_version = "1.0.0".to_owned();
            case
        })
        .collect();

    // Nền thấp (ISO mở rộng) và điểm trắng chạm đáy khi giảm phơi sáng, tương phản thấp nhất.
    let mut r = base();
    r.basic.exposure = -2.5;
    r.basic.contrast = -100.0;
    r.basic.blacks = 100.0;
    list.push(Case {
        baseline_ev: 0.23,
        ..Case::new("low-baseline-dark", r)
    });
    let mut r = base();
    r.basic.exposure = 2.5;
    r.basic.contrast = 100.0;
    list.push(Case {
        baseline_ev: 1.9,
        ..Case::new("high-baseline-bright", r)
    });

    list.extend(old);
    list
}

/// Các ca của màu theo vùng sáng tối và đường cong từng kênh: mức hay dùng, mức mạnh nhất, rồi cùng các bước khác.
fn grade_cases() -> Vec<Case> {
    let case = |name: &str, grade: ColorGrade| {
        let recipe = EditRecipe {
            grade,
            ..EditRecipe::default()
        };
        Case::new(name, recipe)
    };
    let zone = |h, s, l| GradeZone { h, s, l };
    let split = ColorGrade {
        shadows: zone(215.0, 35.0, 0.0),
        highlights: zone(42.0, 30.0, 0.0),
        ..ColorGrade::default()
    };
    let extreme = ColorGrade {
        shadows: zone(265.0, 100.0, 100.0),
        midtones: zone(150.0, 100.0, -100.0),
        highlights: zone(15.0, 100.0, -100.0),
        global: zone(330.0, 60.0, 40.0),
        blending: 0.0,
        balance: -60.0,
    };
    let lightness = ColorGrade {
        shadows: zone(0.0, 0.0, 70.0),
        midtones: zone(0.0, 0.0, -50.0),
        highlights: zone(0.0, 0.0, 80.0),
        global: zone(0.0, 0.0, -20.0),
        blending: 100.0,
        balance: 45.0,
    };
    let mut curves = Case::new("curves-rgb", EditRecipe::default());
    let tone = &mut curves.recipe.tone_curve;
    tone.parametric.d = -30.0;
    tone.points_rgb = vec![[0.0, 0.05], [0.5, 0.55], [1.0, 1.0]];
    tone.points_red = vec![[0.0, 0.0], [0.3, 0.22], [0.75, 0.82], [1.0, 1.0]];
    tone.points_green = vec![[0.0, 0.06], [1.0, 0.95]];
    tone.points_blue = vec![[0.0, 0.18], [0.5, 0.47], [1.0, 0.86]];
    // Ảnh đen trắng nhuộm màu, kèm HSL và LUT sáng tạo: thứ tự các bước phải như nhau.
    let mut all = case(
        "grade-all",
        ColorGrade {
            midtones: zone(30.0, 20.0, 15.0),
            ..split
        },
    );
    let recipe = &mut all.recipe;
    recipe.tone_curve = curves.recipe.tone_curve.clone();
    recipe.hsl.orange.l = 30.0;
    recipe.basic.saturation = -60.0;
    recipe.lut_ref = Some(LutRef {
        hash: "golden:warm-film".to_owned(),
        name: "warm-film".to_owned(),
        strength: 0.6,
        ..LutRef::default()
    });
    all.lut = Some(("warm-film", warm_film_lut()));
    vec![
        case("grade-split", split),
        case("grade-max", extreme),
        case("grade-lightness", lightness),
        curves,
        all,
    ]
}

/// Mask người giả lập: một hình bầu dục mép mềm ở giữa ảnh.
fn person_mask() -> PersonMask {
    let (w, h) = PERSON_SIZE;
    let data = (0..w * h)
        .map(|i| {
            let x = ((i % w) as f32 + 0.5) / w as f32 - 0.5;
            let y = ((i / w) as f32 + 0.5) / h as f32 - 0.6;
            let r = (x / 0.3).hypot(y / 0.45);
            ((1.2 - r) / 0.4).clamp(0.0, 1.0).mul_add(255.0, 0.5) as u8
        })
        .collect();
    PersonMask::new(w, h, data).expect("mask đủ điểm")
}

/// Các ca của phần chỉnh từng vùng: mỗi loại hình một ca, rồi một ca gộp cả tám vùng với các bước khác.
fn local_cases() -> Vec<Case> {
    let case = |name: &str, local: Vec<LocalArea>| {
        let recipe = EditRecipe {
            local,
            ..EditRecipe::default()
        };
        Case::new(name, recipe)
    };
    let values = |exposure, contrast, warmth, saturation| LocalArea {
        exposure,
        contrast,
        warmth,
        saturation,
        ..LocalArea::default()
    };
    let stroke = |erase, radius, points: &[[f32; 2]]| LocalStroke {
        erase,
        radius,
        points: points.to_vec(),
    };
    let person = LocalArea {
        shape: LocalShape::Person,
        ..values(1.5, 20.0, 30.0, 15.0)
    };
    let background = LocalArea {
        shape: LocalShape::Person,
        invert: true,
        ..values(-1.2, -60.0, -50.0, -70.0)
    };
    let sky = LocalArea {
        shape: LocalShape::Linear {
            from: [0.45, 0.1],
            to: [0.6, 0.8],
        },
        strokes: vec![stroke(true, 0.08, &[[0.2, 0.3], [0.5, 0.35], [0.55, 0.6]])],
        ..values(-2.0, 50.0, -100.0, 60.0)
    };
    let round = LocalArea {
        shape: LocalShape::Radial {
            center: [0.35, 0.55],
            radius: [0.3, 0.18],
            feather: 0.6,
        },
        ..values(2.0, -30.0, 100.0, -100.0)
    };
    let brush = LocalArea {
        strokes: vec![
            stroke(false, 0.06, &[[0.1, 0.2], [0.9, 0.3], [0.8, 0.9]]),
            stroke(true, 0.03, &[[0.5, 0.1], [0.5, 0.9]]),
            stroke(false, 0.02, &[[0.5, 0.25]]),
        ],
        ..values(2.0, 100.0, 40.0, 100.0)
    };
    let mut all = case(
        "local-all",
        vec![
            person.clone(),
            background.clone(),
            sky.clone(),
            round.clone(),
            brush.clone(),
            values(3.0, 0.0, 0.0, 0.0),
            LocalArea {
                invert: true,
                ..round.clone()
            },
            values(0.0, 0.0, 0.0, 0.0),
            // Vùng thứ chín: cả hai bên phải bỏ qua.
            LocalArea {
                invert: true,
                ..values(4.0, 0.0, 0.0, 0.0)
            },
        ],
    );
    let basic = &mut all.recipe.basic;
    (basic.exposure, basic.temp_offset, basic.contrast) = (0.4, 700.0, 15.0);
    (basic.highlights, basic.shadows, basic.whites) = (-50.0, 40.0, 20.0);
    vec![
        case("local-person", vec![person]),
        case("local-background", vec![background]),
        case("local-linear", vec![sky]),
        case("local-radial", vec![round]),
        case("local-brush", vec![brush]),
        all,
    ]
}

/// Các ca của phần hiệu ứng: từng hiệu ứng ở mức mạnh nhất, rồi cả bốn cùng lúc với các bước khác.
fn effect_cases() -> Vec<Case> {
    let case = |name: &str, effects: Effects| {
        let recipe = EditRecipe {
            effects,
            ..EditRecipe::default()
        };
        Case::new(name, recipe)
    };
    let fx = |clarity, vignette, grain, denoise| Effects {
        clarity,
        vignette,
        grain,
        denoise,
    };
    let mut all = case("effects-all", fx(40.0, -60.0, 50.0, 50.0));
    let basic = &mut all.recipe.basic;
    (basic.exposure, basic.temp_offset, basic.contrast) = (0.5, 500.0, 15.0);
    (basic.highlights, basic.shadows) = (-40.0, 30.0);
    vec![
        case("clarity-max", fx(100.0, 0.0, 0.0, 0.0)),
        case("clarity-min", fx(-100.0, 0.0, 0.0, 0.0)),
        case("vignette-dark", fx(0.0, -100.0, 0.0, 0.0)),
        case("vignette-light", fx(0.0, 100.0, 0.0, 0.0)),
        case("grain", fx(0.0, 0.0, 100.0, 0.0)),
        case("denoise", fx(0.0, 0.0, 0.0, 100.0)),
        all,
    ]
}

/// LUT sáng tạo 17³ dựng bằng thuật toán: ấm, nâng đen, giảm bão hoà nhẹ (kiểu phim).
fn warm_film_lut() -> Lut3D {
    let mut lut = Lut3D::identity(17);
    for c in &mut lut.data {
        let [r, g, b] = *c;
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let desat = |v: f32| luma + (v - luma) * 0.85;
        let lift = |v: f32| 0.05 + v * 0.93;
        *c = [
            lift(desat(r).powf(0.95) * 1.03).clamp(0.0, 1.0),
            lift(desat(g)).clamp(0.0, 1.0),
            lift(desat(b).powf(1.08) * 0.94).clamp(0.0, 1.0),
        ];
    }
    lut
}

// ─── compare ────────────────────────────────────────────────────────────────

/// Thống kê ΔE2000 của một ca.
struct Stats {
    /// Trung bình.
    mean: f32,
    /// Bách phân vị 99.
    p99: f32,
    /// Lớn nhất.
    max: f32,
    /// Toạ độ `(x, y)` của điểm sai lệch lớn nhất.
    max_at: (usize, usize),
}

/// So kết quả CPU và GPU trong `dir`, in bảng, ghi `report.json`. Trả `Ok(true)` nếu mọi ca đạt.
fn compare(dir: &Path) -> Result<bool, String> {
    let manifest: Value = serde_json::from_slice(&read(&dir.join("manifest.json"))?).map_err(|e| e.to_string())?;
    let width = manifest["width"].as_u64().ok_or("manifest thiếu width")? as usize;
    let height = manifest["height"].as_u64().ok_or("manifest thiếu height")? as usize;
    let cases = manifest["cases"].as_array().ok_or("manifest thiếu cases")?;

    let renderer = fs::read_to_string(dir.join("gpu").join("renderer.txt")).unwrap_or_else(|_| "?".to_owned());
    println!("golden: GPU = {}", renderer.trim());
    println!(
        "{:<21} {:>8} {:>8} {:>8}  {:<12} kết quả",
        "ca", "mean", "p99", "max", "max tại"
    );

    let mut all_ok = true;
    let mut rows = Vec::new();
    for case in cases {
        let name = case["name"].as_str().ok_or("ca thiếu name")?;
        let cpu = read(&dir.join("cpu").join(format!("{name}.rgb")))?;
        let gpu = read(&dir.join("gpu").join(format!("{name}.rgba")))?;
        if cpu.len() != width * height * 3 || gpu.len() != width * height * 4 {
            return Err(format!("{name}: kích thước dữ liệu không khớp {width}×{height}"));
        }
        let s = stats(&cpu, &gpu, width);
        let ok = s.mean <= MAX_MEAN && s.p99 <= MAX_P99;
        all_ok &= ok;
        println!(
            "{name:<21} {:>8.3} {:>8.3} {:>8.3}  {:<12} {}",
            s.mean,
            s.p99,
            s.max,
            format!("({},{})", s.max_at.0, s.max_at.1),
            if ok { "ĐẠT" } else { "TRƯỢT" }
        );
        rows.push(json!({
            "name": name, "mean": s.mean, "p99": s.p99, "max": s.max,
            "maxAt": [s.max_at.0, s.max_at.1], "pass": ok,
        }));
    }

    let report = json!({
        "renderer": renderer.trim(),
        "width": width, "height": height,
        "thresholds": { "mean": MAX_MEAN, "p99": MAX_P99 },
        "pass": all_ok,
        "cases": rows,
    });
    let text = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    write(&dir.join("report.json"), text.as_bytes())?;
    println!(
        "golden: {} (ngưỡng ADR-03: mean ≤ {MAX_MEAN}, P99 ≤ {MAX_P99}); báo cáo: {}",
        if all_ok { "ĐẠT" } else { "TRƯỢT" },
        dir.join("report.json").display()
    );
    Ok(all_ok)
}

/// ΔE2000 từng điểm ảnh giữa CPU (RGB) và GPU (RGBA).
fn stats(cpu: &[u8], gpu: &[u8], width: usize) -> Stats {
    let to_f = |v: u8| f32::from(v) / 255.0;
    let mut des: Vec<f32> = cpu
        .as_chunks::<3>()
        .0
        .iter()
        .zip(gpu.as_chunks::<4>().0)
        .map(|(c, g)| {
            delta_e_srgb(
                [to_f(c[0]), to_f(c[1]), to_f(c[2])],
                [to_f(g[0]), to_f(g[1]), to_f(g[2])],
            )
        })
        .collect();
    let (max_idx, max) = des
        .iter()
        .copied()
        .enumerate()
        .fold((0, 0.0f32), |acc, (i, d)| if d > acc.1 { (i, d) } else { acc });
    let mean = des.iter().sum::<f32>() / des.len() as f32;
    des.sort_by(f32::total_cmp);
    let p99 = des[((des.len() as f32 * 0.99) as usize).min(des.len() - 1)];
    Stats {
        mean,
        p99,
        max,
        max_at: (max_idx % width, max_idx / width),
    }
}

// ─── tiện ích ───────────────────────────────────────────────────────────────

/// Bộ sinh số giả ngẫu nhiên LCG 64-bit (tất định, không cần crate ngoài).
struct Lcg(u64);

impl Lcg {
    /// Số thực đều trong `[0, 1)`.
    fn next(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// HSV (`h` độ, `s`, `v` trong `[0, 1]`) → RGB `[0, 1]`.
fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h6 = (h.rem_euclid(360.0)) / 60.0;
    let c = v * s;
    let x = c * (1.0 - ((h6 % 2.0) - 1.0).abs());
    let (r, g, b) = match h6 as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [r + m, g + m, b + m]
}

/// `f32` → bit `f16` (IEEE 754 binary16), làm tròn tới số chẵn gần nhất.
fn f32_to_f16(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let mant = bits & 0x007f_ffff;
    if exp == 0xff {
        return sign | 0x7c00 | if mant != 0 { 0x200 } else { 0 };
    }
    let e = exp - 127 + 15;
    if e >= 0x1f {
        return sign | 0x7c00;
    }
    if e <= 0 {
        if e < -10 {
            return sign;
        }
        let m = mant | 0x0080_0000;
        let shift = (14 - e) as u32;
        let half = 1u32 << (shift - 1);
        let rounded = (m + half - 1 + ((m >> shift) & 1)) >> shift;
        return sign | rounded as u16;
    }
    let rounded = mant + 0x0fff + ((mant >> 13) & 1);
    if rounded & 0x0080_0000 != 0 {
        let e2 = e + 1;
        if e2 >= 0x1f {
            return sign | 0x7c00;
        }
        return sign | ((e2 as u16) << 10);
    }
    sign | ((e as u16) << 10) | (rounded >> 13) as u16
}

/// Bit `f16` → `f32`.
fn f16_to_f32(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = i32::from((h >> 10) & 0x1f);
    let mant = f32::from(h & 0x3ff);
    match exp {
        0 => sign * mant * (-24f32).exp2(),
        0x1f => {
            if mant == 0.0 {
                sign * f32::INFINITY
            } else {
                f32::NAN
            }
        }
        _ => sign * (1.0 + mant / 1024.0) * ((exp - 15) as f32).exp2(),
    }
}

/// Ghi file, lỗi kèm đường dẫn.
fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::write(path, bytes).map_err(|e| format!("ghi {}: {e}", path.display()))
}

/// Đọc file, lỗi kèm đường dẫn.
fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("đọc {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f16_roundtrip_is_close() {
        for v in [0.0f32, 1e-6, 0.001, 0.18, 0.5, 1.0, 2.88, 16.3, 1000.0] {
            let back = f16_to_f32(f32_to_f16(v));
            assert!((back - v).abs() <= v * 1e-3 + 6e-8, "{v} → {back}");
        }
    }
}
