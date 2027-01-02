//! Soi hiệu ứng cả ảnh (05-pipeline-spec §2.2) trên RAW thật: xuất mỗi file ở vài mức Độ trong, Khử nhiễu, Viền ảnh, Hạt
//! phim, đủ cỡ, và in ISO cùng thời gian khâu màu của từng bản.
//!
//! ```text
//! cargo run -p pa-render --release --example effects_look -- <thư-mục-ra> <RAW>...
//! cargo run -p pa-render --release --example effects_look -- --iso <RAW>...      # chỉ in ISO
//! ```
//!
//! File không phải RAW (JPEG) cũng đọc được, không in thời gian.
//!
//! Chỉ ghi ra ngoài repo: ảnh không được commit.

use pa_color::{EditRecipe, Effects};
use pa_raw::RawFile;
use pa_render::{ExportFormat, ExportProfile, PhotoLayers, render_jpeg_to_file, render_raw_to_file_timed};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((out, files)) = args.split_first().filter(|(_, files)| !files.is_empty()) else {
        eprintln!("Cách dùng: effects_look <thư-mục-ra> <RAW>...");
        std::process::exit(2);
    };
    let fx = |clarity, vignette, grain, denoise| Effects {
        clarity,
        vignette,
        grain,
        denoise,
    };
    let looks = [
        ("0-goc", fx(0.0, 0.0, 0.0, 0.0)),
        ("1-nhieu50", fx(0.0, 0.0, 0.0, 50.0)),
        ("2-nhieu100", fx(0.0, 0.0, 0.0, 100.0)),
        ("3-trong60", fx(60.0, 0.0, 0.0, 0.0)),
        ("4-trong-60", fx(-60.0, 0.0, 0.0, 0.0)),
        ("5-vien-hat", fx(0.0, -50.0, 40.0, 0.0)),
    ];
    let profile = ExportProfile {
        format: ExportFormat::Jpeg { quality: 95 },
        ..ExportProfile::default()
    };
    for file in files {
        let path = Path::new(file);
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let iso = RawFile::open(path).map(|raw| raw.metadata().iso);
        println!("{stem}: ISO {iso:?}");
        if out == "--iso" {
            continue;
        }
        for (name, effects) in looks {
            let recipe = EditRecipe {
                effects,
                ..EditRecipe::default()
            };
            let dest = Path::new(out).join(format!("{stem}-{name}.jpg"));
            if iso.is_err() {
                if let Err(e) = render_jpeg_to_file(path, &recipe, None, PhotoLayers::default(), &dest, &profile) {
                    eprintln!("  {name}: {e}");
                }
                continue;
            }
            match render_raw_to_file_timed(path, &recipe, 1.16, None, PhotoLayers::default(), &dest, &profile) {
                Ok((_, t)) => println!("  {name}: khâu màu {} ms", t.color.as_millis()),
                Err(e) => eprintln!("  {name}: {e}"),
            }
        }
    }
}
