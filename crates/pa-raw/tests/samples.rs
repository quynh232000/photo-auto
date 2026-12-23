//! Test tích hợp trên RAW mẫu thật (không nằm trong git).
//!
//! Thư mục mẫu: biến môi trường `PA_RAW_SAMPLES`, mặc định `D:\dev\raw-samples`. Không có thư
//! mục thì test tự bỏ qua (CI không có ảnh khách hàng). Mỗi thư mục con lấy tối đa 2 file để
//! phủ nhiều dòng máy mà vẫn nhanh. Bộ mẫu phải có thư mục tên có dấu tiếng Việt để kiểm tra
//! API đường dẫn UTF-16.

use pa_raw::{CfaPattern, RawError, RawFile, bin_cfa, bin_factor};
use std::path::{Path, PathBuf};

/// Đuôi file RAW được thử.
const RAW_EXT: &[&str] = &["arw", "cr2", "cr3", "nef", "raf", "dng", "orf", "rw2", "pef"];

/// Thư mục mẫu, hoặc `None` nếu máy này không có.
fn samples_dir() -> Option<PathBuf> {
    let dir = std::env::var_os("PA_RAW_SAMPLES")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"D:\dev\raw-samples".into());
    dir.is_dir().then_some(dir)
}

/// Gom tối đa `per_dir` file RAW trong mỗi thư mục (đệ quy).
fn collect(dir: &Path, per_dir: usize, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    let mut taken = 0;
    for p in entries {
        if p.is_dir() {
            collect(&p, per_dir, out);
        } else if taken < per_dir
            && p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| RAW_EXT.contains(&e.to_ascii_lowercase().as_str()))
        {
            out.push(p);
            taken += 1;
        }
    }
}

#[test]
fn decodes_sample_files() {
    let Some(dir) = samples_dir() else {
        eprintln!("bỏ qua: không có thư mục RAW mẫu (đặt PA_RAW_SAMPLES)");
        return;
    };
    let mut files = Vec::new();
    collect(&dir, 2, &mut files);
    assert!(!files.is_empty(), "thư mục mẫu không có file RAW");
    assert!(
        files.iter().any(|p| !p.to_string_lossy().is_ascii()),
        "bộ mẫu cần ít nhất một đường dẫn có dấu (kiểm tra API UTF-16)"
    );
    eprintln!("LibRaw {}; {} file", pa_raw::libraw_version(), files.len());

    for path in &files {
        let name = path.strip_prefix(&dir).unwrap_or(path).display().to_string();
        let mut f = RawFile::open(path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let meta = f.metadata();
        assert!(
            !meta.make.is_empty() && meta.width > 0 && meta.height > 0,
            "{name}: metadata {meta:?}"
        );

        let wb = f.camera_color().as_shot_wb;
        assert!(wb.iter().all(|v| v.is_finite() && *v > 0.0), "{name}: WB {wb:?}");

        assert_eq!(f.missing_bytes(), 0, "{name}: file lành bị coi là cụt");

        match f.preview(1024) {
            Ok(p) => {
                let mut dec = jpeg_decoder::Decoder::new(p.jpeg.as_slice());
                dec.read_info()
                    .unwrap_or_else(|e| panic!("{name}: JPEG nhúng hỏng: {e}"));
            }
            Err(RawError::NoPreview) => eprintln!("{name}: không có JPEG nhúng"),
            Err(e) => panic!("{name}: {e}"),
        }

        match f.unpack() {
            Ok(cfa) => {
                let rgb = bin_cfa(&cfa);
                let k = bin_factor(&cfa.pattern);
                assert_eq!((rgb.width, rgb.height), (cfa.width / k, cfa.height / k));
                let mean = rgb.data.iter().map(|&v| f64::from(v)).sum::<f64>() / rgb.data.len() as f64;
                assert!(mean > 0.0 && mean < 1.5, "{name}: trung bình {mean}");
                let kind = if matches!(cfa.pattern, CfaPattern::XTrans(_)) {
                    "X-Trans"
                } else {
                    "Bayer"
                };
                eprintln!(
                    "{name}: {} {} {kind} {}x{} → {}x{} mean {mean:.3}",
                    meta.make, meta.model, cfa.width, cfa.height, rgb.width, rgb.height
                );
            }
            Err(RawError::NotCfa(why)) => eprintln!("{name}: không phải CFA ({why}), dùng ảnh nhúng"),
            Err(e) => panic!("{name}: {e}"),
        }
    }
}

/// File bị cụt không bao giờ cho ra ảnh sai trong im lặng: hoặc báo lỗi, hoặc phần mất nằm ngoài dữ
/// liệu cảm biến (Pentax PEF để ảnh nhúng ở cuối file) và kết quả y hệt file gốc. Mỗi đuôi file thử
/// một mẫu, cắt còn 97% và 60%.
#[test]
fn truncated_files_never_decode_to_garbage() {
    let Some(dir) = samples_dir() else {
        eprintln!("bỏ qua: không có thư mục RAW mẫu (đặt PA_RAW_SAMPLES)");
        return;
    };
    let mut files = Vec::new();
    collect(&dir, 1, &mut files);
    // Nằm trong thư mục build của cargo, không phải thư mục tạm của hệ thống.
    let tmp = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("cụt-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).expect("thư mục tạm");
    let mut seen = Vec::new();
    for path in &files {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if seen.contains(&ext) {
            continue;
        }
        let bytes = std::fs::read(path).expect("đọc RAW mẫu");
        for keep in [97, 60] {
            let cut = tmp.join(format!("{keep}.{ext}"));
            std::fs::write(&cut, &bytes[..bytes.len() / 100 * keep]).expect("ghi file cụt");
            // Vài định dạng không mở nổi khi cụt: cũng là một lỗi rõ ràng.
            if let Ok(mut f) = RawFile::open(&cut) {
                match f.unpack() {
                    Err(e) => eprintln!("{ext} còn {keep}%: {e}"),
                    Ok(cfa) => {
                        let whole = RawFile::open(path).and_then(|mut f| f.unpack()).expect("file gốc");
                        assert!(cfa.data == whole.data, "{ext} còn {keep}%: ảnh sai mà không báo lỗi");
                        eprintln!("{ext} còn {keep}%: dữ liệu cảm biến còn đủ");
                    }
                }
            }
            std::fs::remove_file(&cut).expect("xoá file cụt");
        }
        seen.push(ext);
    }
    let _ = std::fs::remove_dir(&tmp);
}
