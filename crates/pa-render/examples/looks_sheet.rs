//! Xuất mỗi RAW theo từng preset có sẵn (`pa_color::builtin_looks`), để so màu bằng mắt khi chỉnh các preset.
//!
//! ```text
//! cargo run -p pa-render --release --example looks_sheet -- <thư-mục-ra> <RAW>...
//! ```
//!
//! Mỗi bản là một JPEG cạnh dài 900 px, tên `<ảnh>-<số>-<preset>.jpg`. Chỉ ghi ra ngoài repo: ảnh không được commit.

use pa_color::builtin_looks;
use pa_render::{ExportFormat, ExportProfile, PhotoLayers, render_raw_to_file_timed};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((out, files)) = args.split_first().filter(|(_, files)| !files.is_empty()) else {
        eprintln!("Cách dùng: looks_sheet <thư-mục-ra> <RAW>...");
        std::process::exit(2);
    };
    let profile = ExportProfile {
        format: ExportFormat::Jpeg { quality: 90 },
        max_long_edge: Some(900),
        ..ExportProfile::default()
    };
    for file in files {
        let path = Path::new(file);
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        for (i, look) in builtin_looks().iter().enumerate() {
            let dest = Path::new(out).join(format!("{stem}-{i}-{}.jpg", look.id));
            let layers = PhotoLayers::default();
            if let Err(e) = render_raw_to_file_timed(path, &look.recipe, 1.16, None, layers, &dest, &profile) {
                eprintln!("{stem} {}: {e}", look.id);
            }
        }
    }
}
