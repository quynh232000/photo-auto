//! Xoá vật thể và bóp eo trên từng ảnh của dự án (05-pipeline-spec §6.2, §7).
//!
//! Recipe chỉ lưu nét cọ hoặc đường eo. Miếng vá dựng từ đó nằm trong cache `cache/retouch/<tên ảnh>.<băm>.patch`, mất thì dựng
//! lại; màn Chỉnh màu và bản xuất dùng **cùng một file** ([`ensure`]). Băm gồm nét cọ, lần thử, model, cách dựng, và
//! những lần xoá trước đó ở gần: sửa một vùng thì các vùng ở xa không phải dựng lại.
//!
//! Bóp eo có thêm một file **lớp nền** cho mỗi vị trí (`<băm>.base.patch`, phần cần AI) và một file cho mức bóp đang
//! dùng (`<băm>-<mức>.patch`). Đổi mức chỉ tính lại file sau.

use crate::ai::AiService;
use crate::develop::{self, WorkingFrame};
use pa_ai::{INPAINT_EDGE, INPAINTER, PERSON_EDGE, SKIN_SEGMENTER};
use pa_catalog::{CatalogPaths, DecodeSupport, Photo};
use pa_color::{Engine, InpaintOp, Patch, RetouchOp, ToneMask, WaistOp, luminance_row};
use pa_raw::RawFile;
use pa_render::WorkingImage;
use pa_retouch::{
    PATCH_VERSION, WAIST_VERSION, affects, build_patches, build_waist_base, edge_is_unclear, read_patches, reshape,
    write_patches,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Đuôi file miếng vá.
const PATCH_EXT: &str = "patch";
/// Miếng vá của một dự án chiếm tối đa chừng này (byte).
const CACHE_LIMIT: u64 = 4 << 30;
/// Ảnh cỡ gốc không dùng tới sau chừng này thì bỏ khỏi RAM.
const KEEP_FULL: Duration = Duration::from_secs(60);

/// Dựng lần lượt: mỗi lần đã dùng hết CPU và GPU. Giữ luôn ảnh cỡ gốc vừa giải mã (~290 MB với ảnh 24 MP), vì người
/// dùng thường xoá vài vật liền nhau trên một ảnh.
static BUILDING: Mutex<Option<FullImage>> = Mutex::new(None);

/// Ảnh cỡ gốc giữ trong RAM.
struct FullImage {
    name: String,
    image: Arc<WorkingImage>,
    used: Instant,
}

/// Phép sửa đầu tiên không dựng được.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Failure {
    /// Vị trí trong danh sách.
    pub op: usize,
    /// Lý do, hiện được cho người dùng.
    pub message: String,
}

/// Miếng vá của một ảnh.
#[derive(Debug, Default)]
pub struct Retouched {
    /// Mọi miếng vá, theo thứ tự phải dán.
    pub patches: Vec<Patch>,
    /// Băm của những lần xoá đã có trong `patches`; rỗng khi không có gì.
    pub tag: String,
    /// Lần xoá không dựng được; những lần sau nó cũng chưa có trong `patches`.
    pub failed: Option<Failure>,
    /// Vị trí của những lần bóp eo mà mép người không rõ, nên xem kỹ.
    pub unclear: Vec<usize>,
}

/// Các miếng vá của `ops`: đọc từ cache, chưa có thì dựng và lưu lại. **Chặn**: mỗi vùng mới mất khoảng một tới vài
/// giây, lần đầu cộng thêm thời gian nạp model.
///
/// - `baseline_ev`: nền phơi sáng của ảnh (EV).
/// - `ai`: `None` thì chỉ lấy những gì có sẵn; thiếu thì báo ở [`Retouched::failed`].
pub fn ensure(
    photo: &Photo,
    paths: &CatalogPaths,
    engine: Engine,
    baseline_ev: f32,
    ops: &[RetouchOp],
    ai: Option<&AiService>,
) -> Retouched {
    let name = develop::cache_name(photo, engine);
    let mut out = Retouched::default();
    let hashes = hashes(ops, upright_size(photo));
    for (i, (op, hash)) in ops.iter().zip(&hashes).enumerate() {
        if matches!(op, RetouchOp::Waist(w) if w.amount <= 0.0) {
            continue;
        }
        let file = |part: &str| paths.retouch.join(format!("{name}.{part}.{PATCH_EXT}"));
        let (file, base) = match op {
            RetouchOp::Inpaint(_) => (file(hash), None),
            RetouchOp::Waist(_) => (file(hash), Some(file(&format!("{}.base", place_of(hash))))),
        };
        let patches = match read_cached(&file) {
            Some(patches) => Ok(patches),
            None => match ai {
                Some(ai) => {
                    let source = Source {
                        photo,
                        paths,
                        engine,
                        baseline_ev,
                        before: &out.patches,
                        ai,
                    };
                    source.build(op, &file, base.as_deref())
                }
                None => Err("chưa dựng".to_string()),
            },
        };
        if let (Ok(_), RetouchOp::Waist(op), Some(base)) = (&patches, op, &base)
            && read_cached(base).is_some_and(|b| b.first().is_some_and(|b| edge_is_unclear(op, b)))
        {
            out.unclear.push(i);
        }
        match patches {
            Ok(patches) => {
                out.patches.extend(patches);
                out.tag = digest(&[&out.tag, hash]);
            }
            Err(message) => {
                out.failed = Some(Failure { op: i, message });
                break;
            }
        }
    }
    out
}

/// Nạp sẵn những gì lần xoá đầu tiên phải chờ: ảnh cỡ gốc và model. **Chặn** vài giây; gọi lúc người dùng vừa mở công
/// cụ, trong lúc họ còn đang tô. Lỗi thì bỏ qua: lần xoá thật sẽ gặp lại và báo.
pub fn warm_up(photo: &Photo, engine: Engine, ai: &AiService) {
    let mut kept = BUILDING.lock().unwrap_or_else(PoisonError::into_inner);
    let name = develop::cache_name(photo, engine);
    std::thread::scope(|s| {
        s.spawn(|| {
            let Ok(analyzer) = ai.analyzer() else { return };
            // Chạy thử một ảnh xám: lần chạy đầu của model trên GPU chậm hơn hẳn các lần sau.
            let n = INPAINT_EDGE * INPAINT_EDGE;
            let hole: Vec<bool> = (0..n).map(|i| i % INPAINT_EDGE < 16).collect();
            if let Err(e) = analyzer.inpaint(&vec![[0.5; 3]; n], &hole) {
                tracing::warn!("không nạp sẵn được model xoá vật thể: {e}");
            }
            if let Err(e) = analyzer.segment_person(&vec![[0.5; 3]; PERSON_EDGE * PERSON_EDGE]) {
                tracing::warn!("không nạp sẵn được model tách người: {e}");
            }
            ai.persist_blocklist(&analyzer);
        });
        if kept.as_ref().is_none_or(|k| k.name != name) {
            *kept = None;
            *kept = load_full(photo, engine).ok().map(|image| FullImage {
                name,
                image: Arc::new(image),
                used: Instant::now(),
            });
        }
    });
}

/// Đọc miếng vá trong cache và đánh dấu là vừa dùng.
fn read_cached(file: &Path) -> Option<Vec<Patch>> {
    let patches = read_patches(file)?;
    develop::touch(file);
    Some(patches)
}

/// Ghi miếng vá vào cache. Không ghi được (hết chỗ, ổ chỉ đọc) thì lần sau dựng lại.
fn store(file: &Path, patches: &[Patch]) {
    if let Err(e) = write_patches(file, patches) {
        tracing::warn!("không ghi được {}: {e}", file.display());
    }
}

/// Mọi thứ cần để dựng một phép sửa trên một ảnh.
struct Source<'a> {
    photo: &'a Photo,
    paths: &'a CatalogPaths,
    engine: Engine,
    baseline_ev: f32,
    /// Miếng vá của các phép sửa đứng trước.
    before: &'a [Patch],
    ai: &'a AiService,
}

impl Source<'_> {
    /// Dựng miếng vá của `op` rồi ghi ra `file`; `base` là file lớp nền khi bóp eo.
    fn build(&self, op: &RetouchOp, file: &Path, base: Option<&Path>) -> Result<Vec<Patch>, String> {
        let mut kept = BUILDING.lock().unwrap_or_else(PoisonError::into_inner);
        // Nơi khác vừa dựng xong trong lúc chờ.
        if let Some(patches) = read_patches(file) {
            return Ok(patches);
        }
        let name = develop::cache_name(self.photo, self.engine);
        let image = match kept.take_if(|k| k.name == name) {
            Some(k) => k.image,
            None => {
                // Bỏ ảnh cũ trước khi giải mã ảnh mới, để không giữ hai ảnh cùng lúc.
                *kept = None;
                Arc::new(load_full(self.photo, self.engine)?)
            }
        };
        let pixel = |x: usize, y: usize| {
            let mut rgb = image.pixel(x, y);
            for patch in self.before {
                patch.apply(x, y, &mut rgb);
            }
            rgb
        };
        let size = (image.width, image.height);
        let built = match op {
            RetouchOp::Inpaint(op) => self.inpaint(op, size, pixel),
            RetouchOp::Waist(op) => self.waist(op, size, pixel, base),
        };
        *kept = Some(FullImage {
            name,
            image: Arc::clone(&image),
            used: Instant::now(),
        });
        let patches = built?;
        store(file, &patches);
        if let RetouchOp::Waist(_) = op {
            forget_other_amounts(file);
        }
        develop::trim_cache(&self.paths.retouch, PATCH_EXT, |_| CACHE_LIMIT);
        Ok(patches)
    }

    fn inpaint(
        &self,
        op: &InpaintOp,
        size: (usize, usize),
        pixel: impl Fn(usize, usize) -> [f32; 3] + Sync,
    ) -> Result<Vec<Patch>, String> {
        let analyzer = self.ai.analyzer()?;
        let built = build_patches(op, size, self.baseline_ev, pixel, |rgb, hole| {
            analyzer.inpaint(rgb, hole)
        });
        self.ai.persist_blocklist(&analyzer);
        built.map_err(|e| e.to_string())
    }

    fn waist(
        &self,
        op: &WaistOp,
        size: (usize, usize),
        pixel: impl Fn(usize, usize) -> [f32; 3] + Sync,
        base: Option<&Path>,
    ) -> Result<Vec<Patch>, String> {
        let layer = match base.and_then(read_cached).and_then(|b| b.into_iter().next()) {
            Some(layer) => layer,
            None => {
                let analyzer = self.ai.analyzer()?;
                let built = build_waist_base(
                    op,
                    size,
                    self.baseline_ev,
                    &pixel,
                    |rgb| analyzer.segment_person(rgb),
                    |rgb, hole| analyzer.inpaint(rgb, hole),
                );
                self.ai.persist_blocklist(&analyzer);
                let layer = built.map_err(|e| e.to_string())?;
                let layer = layer.ok_or("không thấy người ở đường vừa kéo. Hãy kéo từ mép eo này sang mép eo kia.")?;
                if let Some(base) = base {
                    store(base, std::slice::from_ref(&layer));
                }
                layer
            }
        };
        Ok(reshape(op, &layer, pixel).into_iter().collect())
    }
}

/// Phần băm chỉ phụ thuộc vị trí của một lần bóp eo, không phụ thuộc mức bóp.
fn place_of(hash: &str) -> &str {
    hash.split('-').next().unwrap_or(hash)
}

/// Xoá kết quả của các mức bóp khác ở cùng vị trí với `file`: kéo thanh trượt sinh ra rất nhiều, mà tính lại chỉ mất
/// vài trăm ms.
fn forget_other_amounts(file: &Path) {
    let name = file.file_name().and_then(|n| n.to_str());
    let (Some(folder), Some((place, _))) = (file.parent(), name.and_then(|n| n.rsplit_once('-'))) else {
        return;
    };
    let same_place = format!("{place}-");
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let other = entry.file_name();
        if other.to_str().is_some_and(|n| n.starts_with(&same_place)) && entry.path() != file {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Bỏ ảnh cỡ gốc khỏi RAM nếu đã [`KEEP_FULL`] không ai dùng; trả thời gian còn phải chờ khi chưa tới lúc, `None` khi
/// không còn gì để bỏ.
fn forget_idle() -> Option<Duration> {
    // Đang dựng thì chắc chắn còn cần.
    let Ok(mut kept) = BUILDING.try_lock() else {
        return Some(KEEP_FULL);
    };
    let idle = kept.as_ref()?.used.elapsed();
    if idle < KEEP_FULL {
        return Some(KEEP_FULL.saturating_sub(idle));
    }
    *kept = None;
    None
}

/// Chờ tới khi không ai dùng ảnh cỡ gốc nữa rồi bỏ nó khỏi RAM. Chạy nền sau mỗi lần dựng.
pub async fn release_when_idle() {
    while let Some(wait) = forget_idle() {
        tokio::time::sleep(wait + Duration::from_secs(1)).await;
    }
}

/// Giải mã ảnh cỡ gốc, đúng những điểm mà bản xuất dùng.
fn load_full(photo: &Photo, engine: Engine) -> Result<WorkingImage, String> {
    match photo.decode_support {
        DecodeSupport::Full => {
            let mut raw = RawFile::open(Path::new(&photo.source_path)).map_err(|e| develop::source_error(&e.into()))?;
            WorkingImage::full_from_raw(&mut raw).map_err(|e| develop::source_error(&e))
        }
        DecodeSupport::PreviewOnly => develop::load_working_image(photo, engine),
    }
}

/// Kích thước ảnh gốc đã xoay đúng chiều (px); `None` khi không đọc được metadata.
fn upright_size(photo: &Photo) -> Option<(usize, usize)> {
    let (w, h) = (usize::try_from(photo.width).ok()?, usize::try_from(photo.height).ok()?);
    let turned = (5..=8).contains(&photo.orientation);
    (w > 0 && h > 0).then_some(if turned { (h, w) } else { (w, h) })
}

/// Băm của từng phép sửa, gồm cả những phép trước mà nó phụ thuộc; bóp eo có thêm `-<mức>`. Không biết kích thước ảnh
/// thì coi như phụ thuộc hết.
fn hashes(ops: &[RetouchOp], size: Option<(usize, usize)>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(ops.len());
    for (i, op) in ops.iter().enumerate() {
        // Định danh chỉ để giao diện dùng.
        let mut key = op.clone();
        let (version, amount) = match &mut key {
            RetouchOp::Inpaint(op) => {
                op.id.clear();
                (format!("{}|{PATCH_VERSION}", INPAINTER.model_ref()), None)
            }
            RetouchOp::Waist(op) => {
                op.id.clear();
                let models = format!("{}|{}", INPAINTER.model_ref(), SKIN_SEGMENTER.model_ref());
                let amount = std::mem::take(&mut op.amount);
                (format!("{models}|waist{WAIST_VERSION}"), Some(amount))
            }
        };
        let json = match &key {
            RetouchOp::Inpaint(op) => serde_json::to_string(op),
            RetouchOp::Waist(op) => serde_json::to_string(op),
        }
        .unwrap_or_default();
        let mut parts: Vec<&str> = vec![&version, &json];
        for (j, earlier) in ops[..i].iter().enumerate() {
            if size.is_none_or(|(w, h)| affects(earlier, op, w, h)) {
                parts.push(&out[j]);
            }
        }
        let place = digest(&parts);
        out.push(match amount {
            Some(amount) => format!("{place}-{amount}"),
            None => place,
        });
    }
    out
}

/// 16 chữ số hex từ SHA-256 của các phần nối nhau.
fn digest(parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update(part.as_bytes());
        hasher.update([0]);
    }
    hasher.finalize()[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// Một vùng của ảnh làm việc bị miếng vá thay đổi (điểm ảnh).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Region {
    /// Cột đầu.
    pub x: usize,
    /// Hàng đầu.
    pub y: usize,
    /// Rộng.
    pub width: usize,
    /// Cao.
    pub height: usize,
}

/// Những gì màn Chỉnh màu cần để dán miếng vá lên ảnh đang có trên GPU.
pub struct FramePatches {
    /// Mỗi miếng vá một vùng; các vùng có thể chồng nhau.
    pub regions: Vec<Region>,
    /// `RGBA16F` của từng vùng theo thứ tự: ảnh gốc của mọi vùng, rồi ảnh đã dán của mọi vùng.
    pub pixels: Vec<u8>,
    /// Mask Highlights / Shadows của ảnh đã dán.
    pub mask: ToneMask,
}

impl FramePatches {
    /// Dán `patches` lên ảnh làm việc `frame`. Vài chục ms, chủ yếu là dựng lại mask.
    pub fn new(frame: &WorkingFrame, patches: &[Patch]) -> Self {
        let (w, h) = (frame.width as usize, frame.height as usize);
        let regions: Vec<Region> = patches
            .iter()
            .map(|p| {
                let [x, y, width, height] = p.region(w, h);
                Region { x, y, width, height }
            })
            .collect();
        let patched = |x: usize, y: usize| {
            let mut rgb = frame.pixel(x, y);
            for (patch, r) in patches.iter().zip(&regions) {
                if x.wrapping_sub(r.x) < r.width && y.wrapping_sub(r.y) < r.height {
                    patch.apply_scaled(x, y, w, h, &mut rgb);
                }
            }
            rgb
        };
        let one = develop::f32_to_f16(1.0).to_le_bytes();
        let mut pixels = Vec::new();
        for r in &regions {
            for y in r.y..r.y + r.height {
                pixels.extend_from_slice(&frame.rgba_f16[(y * w + r.x) * 8..][..r.width * 8]);
            }
        }
        for r in &regions {
            for (y, x) in (r.y..r.y + r.height).flat_map(|y| (r.x..r.x + r.width).map(move |x| (y, x))) {
                for v in patched(x, y) {
                    pixels.extend_from_slice(&develop::f32_to_f16(v).to_le_bytes());
                }
                pixels.extend_from_slice(&one);
            }
        }
        let luma = luminance_row(&[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
        let mask = ToneMask::build(w, h, |x, y| {
            let [r, g, b] = patched(x, y);
            luma[0] * r + luma[1] * g + luma[2] * b
        });
        Self { regions, pixels, mask }
    }
}

/// Tên bản đồ da dựng trên ảnh đã dán miếng vá: `<tên ảnh>.r<băm>`; chưa dán gì thì giữ tên cũ.
pub fn layered_name(name: &str, tag: &str) -> String {
    if tag.is_empty() {
        name.to_string()
    } else {
        format!("{name}{RETOUCH_MARK}{tag}")
    }
}

/// Phần ngăn giữa tên ảnh và băm của miếng vá trong [`layered_name`].
pub const RETOUCH_MARK: &str = ".r";

#[cfg(test)]
mod tests {
    use super::*;
    use half::f16;
    use pa_color::BrushStroke;

    fn op(x: f32, variant: u32) -> RetouchOp {
        RetouchOp::Inpaint(InpaintOp {
            id: format!("{x}"),
            strokes: vec![BrushStroke {
                radius: 0.005,
                fill: false,
                points: vec![[x, 0.5]],
            }],
            variant,
        })
    }

    /// Sửa một lần xoá chỉ làm mới những lần sau ở gần nó; định danh không tham gia.
    #[test]
    fn hashes_follow_nearby_edits_only() {
        let size = Some((6000, 4000));
        let before = hashes(&[op(0.1, 0), op(0.12, 0), op(0.9, 0)], size);
        let after = hashes(&[op(0.1, 1), op(0.12, 0), op(0.9, 0)], size);
        assert!(before[0] != after[0] && before[1] != after[1]);
        assert_eq!(before[2], after[2]);
        let unknown = hashes(&[op(0.1, 1), op(0.9, 0)], None);
        assert_ne!(unknown[1], after[2], "không biết cỡ ảnh thì phụ thuộc hết");
        let mut renamed = op(0.1, 0);
        if let RetouchOp::Inpaint(o) = &mut renamed {
            o.id = "khác".into();
        }
        assert_eq!(hashes(&[renamed], size)[0], before[0]);
    }

    /// Đổi mức bóp eo giữ nguyên lớp nền; đổi vị trí thì không. Kết quả của mức cũ bị dọn, lớp nền thì giữ.
    #[test]
    fn waist_amounts_share_one_base() {
        let waist = |x: f32, amount: f32| {
            RetouchOp::Waist(WaistOp {
                from: [x, 0.5],
                to: [x + 0.1, 0.5],
                amount,
                ..WaistOp::default()
            })
        };
        let hash = |x: f32, amount: f32| hashes(&[waist(x, amount)], Some((6000, 4000))).remove(0);
        assert_ne!(hash(0.2, 40.0), hash(0.2, 41.0));
        assert_eq!(place_of(&hash(0.2, 40.0)), place_of(&hash(0.2, 41.0)));
        assert_ne!(place_of(&hash(0.2, 40.0)), place_of(&hash(0.3, 40.0)));

        let dir = tempfile::tempdir().expect("tạm");
        let file = |name: &str| {
            let path = dir.path().join(name);
            std::fs::write(&path, "x").expect("ghi");
            path
        };
        let (base, old, other) = (file("a.12.base.patch"), file("a.12-40.patch"), file("a.99-40.patch"));
        let new = file("a.12-41.5.patch");
        forget_other_amounts(&new);
        assert!(base.exists() && other.exists() && new.exists() && !old.exists());
    }

    /// Dữ liệu gửi cho giao diện: ảnh gốc rồi ảnh đã dán của từng vùng; mask theo ảnh đã dán.
    #[test]
    fn frame_patches_hold_both_versions() {
        let (w, h) = (40u32, 20u32);
        let bytes = [0.2f32, 0.2, 0.2, 1.0].map(develop::f32_to_f16);
        let frame = WorkingFrame {
            width: w,
            height: h,
            rgba_f16: bytes
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect::<Vec<_>>()
                .repeat((w * h) as usize),
        };
        let texels = vec![[0.8, 0.8, 0.8, 1.0].map(f16::from_f32); 24 * 12];
        let patch = Patch::new([80, 40], [20, 10], [24, 12], texels).expect("vá");
        let out = FramePatches::new(&frame, &[patch]);
        let region = Region {
            x: 10,
            y: 5,
            width: 12,
            height: 6,
        };
        assert_eq!(out.regions, [region]);
        assert_eq!(out.pixels.len(), 2 * 12 * 6 * 8);
        let red = |i: usize| f16::from_le_bytes([out.pixels[i * 8], out.pixels[i * 8 + 1]]).to_f32();
        assert!((red(0) - 0.2).abs() < 1e-3 && (red(12 * 6) - 0.8).abs() < 1e-3);
        assert_ne!(out.mask.coeffs, frame.tone_mask().coeffs);
    }

    #[test]
    fn layered_names() {
        assert_eq!(layered_name("ab-film", ""), "ab-film");
        assert_eq!(layered_name("ab", "12"), "ab.r12");
    }

    /// Xoá vật trên vài ảnh thật, in thời gian và xuất ảnh trước, sau. Miếng vá ghi vào cache của dự án nên **chỉ trỏ
    /// vào bản sao**. Cần `pa-ai-worker` đã build cùng profile. `PA_RETOUCH_CASES`: file JSON
    /// `[{"photo": 1, "name": "tên", "ops": [...]}]`.
    /// `PA_RETOUCH_PROJECT=<bản sao> PA_RETOUCH_CASES=<json> PA_RETOUCH_OUT=<thư mục> cargo test -p pa-desktop
    /// --release --lib retouch_report -- --ignored --nocapture`
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "cần PA_RETOUCH_PROJECT trỏ tới bản sao một dự án"]
    async fn retouch_report() {
        #[derive(serde::Deserialize)]
        struct Case {
            photo: i64,
            name: String,
            ops: Vec<RetouchOp>,
        }
        let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("thiếu {name}"));
        let out = std::path::PathBuf::from(var("PA_RETOUCH_OUT"));
        let cases: Vec<Case> =
            serde_json::from_slice(&std::fs::read(var("PA_RETOUCH_CASES")).expect("đọc")).expect("json");
        let exe = std::env::current_exe().expect("exe");
        let worker = exe
            .ancestors()
            .map(|d| d.join(pa_ai::WORKER_EXE_NAME))
            .find(|p| p.is_file());
        let ai = AiService::new(crate::ai::AiConfig {
            worker_exe: Some(worker.expect("chưa build pa-ai-worker")),
            model_dirs: vec![std::path::PathBuf::from(var("PA_AI_MODELS"))],
            blocklist_path: None,
        });
        let clock = Instant::now();
        let analyzer = ai.analyzer().expect("AI");
        println!(
            "khởi động AI {} ms, {:?}",
            clock.elapsed().as_millis(),
            analyzer.models()[0].ep
        );
        let catalog = pa_catalog::Catalog::open(Path::new(&var("PA_RETOUCH_PROJECT")))
            .await
            .expect("catalog");
        for case in cases {
            let photo = catalog.photo(pa_catalog::PhotoId(case.photo)).await.expect("ảnh");
            let known = crate::baseline::fill(&catalog, std::slice::from_ref(&photo), crate::baseline::Depth::Full);
            let ev = known.await.expect("nền").get(&photo).expect("nền của ảnh");
            let clock = Instant::now();
            let done = ensure(&photo, catalog.paths(), Engine::V2, ev, &case.ops, Some(&ai));
            println!(
                "#{} {}: {} ms, {} miếng {:?}, lỗi {:?}",
                case.photo,
                case.name,
                clock.elapsed().as_millis(),
                done.patches.len(),
                done.patches.iter().map(|p| p.size).collect::<Vec<_>>(),
                done.failed
            );
            for (suffix, patches) in [("a", &[][..]), ("b", &done.patches)] {
                let dest = out.join(format!("{}-{}-{suffix}.jpg", case.photo, case.name));
                if suffix == "a" && dest.exists() {
                    continue;
                }
                let layers = pa_render::PhotoLayers {
                    patches,
                    ..Default::default()
                };
                let recipe = pa_color::EditRecipe::default();
                let profile = pa_render::ExportProfile::default();
                let source = Path::new(&photo.source_path);
                pa_render::render_raw_to_file(source, &recipe, ev, None, layers, &dest, &profile).expect("xuất");
            }
        }
    }
}
