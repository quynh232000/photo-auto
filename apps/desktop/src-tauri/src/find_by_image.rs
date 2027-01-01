//! Tìm ảnh gốc từ **ảnh khách gửi** (ảnh Zalo đã nén, ảnh chụp màn hình, ảnh đã cắt hay đổi màu): 02-domain W6b.
//!
//! Embedding chọn danh sách ứng viên, `pa-match` căn khớp và chấm điểm trên ảnh nhỏ và ảnh xem trước đã có trong
//! cache. Lượt đầu chỉ thử ít ứng viên; chưa chắc chắn thì mở rộng (nhiều ứng viên hơn, thử ảnh bị xoay vài độ).
//! Chỉ đọc: không ghi gì vào dự án, không lưu ảnh khách gửi.
//!
//! Chỉ tìm được trong những ảnh đã Phân tích AI, nên kết quả luôn kèm số ảnh đó để UI nhắc.

use crate::ai::{AiService, KIND_EMBEDDING};
use crate::photo_codes::MatchStatus;
use base64::Engine;
use image::{GrayImage, ImageDecoder, ImageReader, RgbImage};
use pa_ai::{IMAGE_EMBEDDING, cosine, embedding_input, from_f16_bytes};
use pa_catalog::{Catalog, CatalogPaths, Photo, PhotoFilter, PhotoId};
use pa_match::{Decision, Query, decide, trim_border};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use walkdir::WalkDir;

/// Phần mở rộng của ảnh khách gửi mà app đọc được.
pub const EXTENSIONS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];
/// Số ảnh tối đa nhận trong một lần thả.
const MAX_FILES: usize = 1000;
/// Số ứng viên của lượt đầu. Ảnh đúng nằm trong 16 hạng đầu ở mọi kiểu trừ ảnh cắt mạnh (`spikes/find-by-image`).
const FIRST_CANDIDATES: usize = 16;
/// Số ứng viên khi mở rộng, đủ cho ảnh chỉ còn 60% mỗi cạnh.
const MORE_CANDIDATES: usize = 64;
/// Góc xoay thử thêm khi mở rộng (độ), chỉ trên các ứng viên của lượt đầu.
const ANGLES: [f64; 4] = [-4.0, -2.0, 2.0, 4.0];
/// Mỗi lượt chỉ chấm điểm kỹ chừng này ảnh khớp thô tốt nhất.
const VERIFY: usize = 6;
/// Cạnh dài ảnh khách gửi trả về cho UI (px).
const THUMB_EDGE: u32 = 240;

/// Các file người dùng thả vào, đã tách ảnh đọc được.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientFiles {
    /// Đường dẫn ảnh đọc được, theo thứ tự thả; thư mục được mở ra các ảnh bên trong.
    pub photos: Vec<String>,
    /// Tên các file bị bỏ qua (HEIC, video…).
    pub skipped: Vec<String>,
}

/// Kết quả tìm của một ảnh khách gửi.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageMatch {
    /// Đường dẫn ảnh khách gửi.
    pub path: String,
    /// Ảnh nhỏ của ảnh khách gửi (`data:image/jpeg;base64,…`) để hiện cạnh kết quả.
    pub thumb: String,
    /// Mức chắc chắn.
    pub status: MatchStatus,
    /// Một ảnh khi chắc chắn, hoặc các ảnh để người dùng chọn, giống nhất trước.
    pub photos: Vec<Photo>,
    /// Lý do riêng ảnh này không tìm được (file hỏng, quá nhỏ…); khi đó `status` là `missing`.
    pub error: Option<String>,
    /// Số ảnh của dự án đã Phân tích AI nên tìm được.
    pub searchable: usize,
    /// Tổng số ảnh của dự án.
    pub total: usize,
}

/// Một ảnh trong dự án có thể tìm.
struct LibraryPhoto {
    id: PhotoId,
    file_hash: String,
    embedding: Vec<f32>,
}

/// Tách các đường dẫn thả vào thành ảnh đọc được và file bỏ qua. Thư mục thì lấy mọi ảnh bên trong, theo tên.
pub fn client_files(paths: &[String]) -> ClientFiles {
    let mut out = ClientFiles {
        photos: Vec::new(),
        skipped: Vec::new(),
    };
    for path in paths {
        for entry in WalkDir::new(path).sort_by_file_name().into_iter().flatten() {
            if !entry.file_type().is_file() {
                continue;
            }
            let ext = entry.path().extension().and_then(|e| e.to_str()).unwrap_or_default();
            if EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()) {
                let found = entry.path().to_string_lossy().into_owned();
                if out.photos.len() < MAX_FILES && !out.photos.contains(&found) {
                    out.photos.push(found);
                }
            } else if out.skipped.len() < MAX_FILES {
                out.skipped.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
    }
    out
}

/// Đọc ảnh khách gửi, xoay theo thẻ EXIF.
fn read_photo(path: &Path) -> Result<RgbImage, String> {
    let open = || -> image::ImageResult<RgbImage> {
        let mut decoder = ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
        let orientation = decoder.orientation()?;
        let mut img = image::DynamicImage::from_decoder(decoder)?;
        img.apply_orientation(orientation);
        Ok(img.into_rgb8())
    };
    let img = open().map_err(|e| format!("Không đọc được ảnh: {e}"))?;
    match img.width().min(img.height()) {
        0..32 => Err("Ảnh quá nhỏ để tìm".to_string()),
        _ => Ok(img),
    }
}

/// Ảnh nhỏ dạng `data:` URL.
fn thumb_url(img: &RgbImage) -> String {
    let (w, h) = img.dimensions();
    let s = (f64::from(THUMB_EDGE) / f64::from(w.max(h))).min(1.0);
    let side = |v: u32| ((f64::from(v) * s).round() as u32).max(1);
    let small = image::imageops::thumbnail(img, side(w), side(h));
    let mut bytes = Vec::new();
    let encoded = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 80).encode_image(&small);
    match encoded {
        Ok(()) => format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&bytes)
        ),
        Err(_) => String::new(),
    }
}

/// Đọc ảnh xám trong cache; `None` khi thiếu hoặc hỏng (ảnh đó không tham gia tìm).
fn cached(dir: &Path, hash: &str) -> Option<GrayImage> {
    Some(image::open(dir.join(format!("{hash}.jpg"))).ok()?.into_luma8())
}

/// Các ứng viên đã chấm điểm của một ảnh khách gửi.
struct Search<'a> {
    paths: &'a CatalogPaths,
    library: &'a [LibraryPhoto],
    query: Query,
    /// Điểm đã có, theo vị trí trong `library`.
    scores: HashMap<usize, f32>,
}

impl Search<'_> {
    /// Dò thô `candidates` (vị trí trong `library`) với các góc xoay rồi chấm điểm những ảnh khớp nhất.
    fn run(&mut self, candidates: &[usize], degrees: &[f64]) {
        let (ids, thumbs): (Vec<usize>, Vec<GrayImage>) = candidates
            .par_iter()
            .filter_map(|&i| Some((i, cached(&self.paths.thumbs, &self.library[i].file_hash)?)))
            .unzip();
        let mut fits: Vec<_> = ids.into_iter().zip(self.query.coarse(&thumbs, degrees)).collect();
        fits.sort_by(|a, b| b.1.score.total_cmp(&a.1.score));
        fits.truncate(VERIFY);
        let scored: Vec<(usize, f32)> = fits
            .par_iter()
            .filter_map(|(i, fit)| {
                let preview = cached(&self.paths.previews, &self.library[*i].file_hash)?;
                Some((*i, self.query.verify(&preview, fit)))
            })
            .collect();
        for (i, score) in scored {
            let best = self.scores.entry(i).or_insert(score);
            *best = best.max(score);
        }
    }

    /// Kết luận từ các điểm đã có: mức chắc chắn và vị trí các ảnh trong `library`.
    fn conclude(&self) -> (MatchStatus, Vec<usize>) {
        let mut scored: Vec<(usize, f32)> = self.scores.iter().map(|(&i, &s)| (i, s)).collect();
        scored.sort_unstable_by_key(|&(i, _)| i);
        let values: Vec<f32> = scored.iter().map(|&(_, s)| s).collect();
        match decide(&values) {
            Decision::Certain(n) => (MatchStatus::Found, vec![scored[n].0]),
            Decision::Review(order) => (MatchStatus::Review, order.into_iter().map(|n| scored[n].0).collect()),
            Decision::Missing => (MatchStatus::Missing, Vec::new()),
        }
    }
}

/// Tìm `sent` trong `library`. `embed` tính embedding của một ảnh. Nặng CPU: gọi ngoài luồng giao diện.
fn search(
    sent: &RgbImage,
    library: &[LibraryPhoto],
    paths: &CatalogPaths,
    embed: impl Fn(&RgbImage) -> Result<Vec<f32>, String>,
) -> Result<(MatchStatus, Vec<usize>), String> {
    let trimmed = trim_border(sent).map(|r| image::imageops::crop_imm(sent, r.x, r.y, r.w, r.h).to_image());
    let mut vectors = vec![embed(sent)?];
    if let Some(cut) = &trimmed {
        vectors.push(embed(cut)?);
    }
    let likeness = |p: &LibraryPhoto| vectors.iter().map(|v| cosine(v, &p.embedding)).fold(f32::MIN, f32::max);
    let mut order: Vec<(usize, f32)> = library.iter().map(likeness).enumerate().collect();
    order.sort_by(|a, b| b.1.total_cmp(&a.1));
    order.truncate(MORE_CANDIDATES);
    let candidates: Vec<usize> = order.into_iter().map(|(i, _)| i).collect();
    let (first, more) = candidates.split_at(FIRST_CANDIDATES.min(candidates.len()));

    let photo = trimmed.as_ref().unwrap_or(sent);
    let mut search = Search {
        paths,
        library,
        query: Query::new(&image::imageops::grayscale(photo)),
        scores: HashMap::new(),
    };
    search.run(first, &[0.0]);
    let result = search.conclude();
    if result.0 == MatchStatus::Found {
        return Ok(result);
    }
    search.run(first, &ANGLES);
    search.run(more, &[0.0]);
    Ok(search.conclude())
}

/// Các ảnh tìm được của dự án: đã có embedding của model hiện tại.
async fn library(catalog: &Catalog) -> Result<Vec<LibraryPhoto>, String> {
    let rows = catalog
        .analyses_of_kind(KIND_EMBEDDING, &IMAGE_EMBEDDING.model_ref())
        .await
        .map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .filter_map(|r| {
            Some(LibraryPhoto {
                id: r.photo_id,
                embedding: from_f16_bytes(&r.data?),
                file_hash: r.input_hash,
            })
        })
        .collect())
}

/// Tìm ảnh gốc của ảnh khách gửi ở `path`.
///
/// Chạy trong luồng nền; khởi động AI nếu chưa chạy. Dùng mọi nhân CPU nên gọi lần lượt từng ảnh.
///
/// Ảnh hỏng hay không tính được thì báo ở [`ImageMatch::error`], để các ảnh khác vẫn tìm tiếp.
///
/// # Errors
/// Lỗi chung khiến ảnh nào cũng không tìm được: chưa ảnh nào của dự án được Phân tích AI, AI không khởi động
/// được, hoặc lỗi catalog.
pub async fn find(catalog: &Catalog, ai: Arc<AiService>, path: String) -> Result<ImageMatch, String> {
    let library = library(catalog).await?;
    let total = catalog
        .count_photos(&PhotoFilter::default())
        .await
        .map_err(|e| e.to_string())?;
    if library.is_empty() {
        return Err("Chưa ảnh nào được Phân tích AI. Hãy bấm Phân tích AI ở Thư viện rồi tìm lại.".to_string());
    }
    let searchable = library.len();
    let paths = catalog.paths().clone();
    let source = PathBuf::from(&path);
    let (thumb, outcome) = tokio::task::spawn_blocking(move || -> Result<_, String> {
        let sent = match read_photo(&source) {
            Ok(sent) => sent,
            Err(e) => return Ok((String::new(), Err(e))),
        };
        let analyzer = ai.analyzer().map_err(|e| format!("AI chưa sẵn sàng: {e}"))?;
        let embed = |img: &RgbImage| analyzer.embed(embedding_input(img)).map_err(|e| e.to_string());
        let outcome = search(&sent, &library, &paths, embed).map(|(status, found)| {
            let ids: Vec<PhotoId> = found.into_iter().map(|i| library[i].id).collect();
            (status, ids)
        });
        Ok((thumb_url(&sent), outcome))
    })
    .await
    .map_err(|e| e.to_string())??;
    let (status, ids, error) = match outcome {
        Ok((status, ids)) => (status, ids, None),
        Err(e) => (MatchStatus::Missing, Vec::new(), Some(e)),
    };

    let mut photos = Vec::with_capacity(ids.len());
    for id in ids {
        photos.push(catalog.photo(id).await.map_err(|e| e.to_string())?);
    }
    Ok(ImageMatch {
        path,
        thumb,
        status,
        photos,
        error,
        searchable,
        total: usize::try_from(total).unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::AiConfig;
    use std::collections::BTreeMap;
    use std::time::Instant;

    #[test]
    fn dropped_folders_are_opened_and_other_files_reported() {
        let dir = tempfile::tempdir().expect("tempdir");
        let inner = dir.path().join("Khách gửi");
        std::fs::create_dir(&inner).expect("thư mục");
        for name in ["b.JPG", "a.webp", "c.heic"] {
            std::fs::write(inner.join(name), b"x").expect("ghi");
        }
        let text = |p: &Path| p.to_string_lossy().into_owned();
        // Thả cả thư mục lẫn một ảnh trong đó: ảnh chỉ tính một lần.
        let files = client_files(&[text(&inner), text(&inner.join("b.JPG"))]);
        assert_eq!(files.photos, [text(&inner.join("a.webp")), text(&inner.join("b.JPG"))]);
        assert_eq!(files.skipped, ["c.heic"]);
    }

    #[test]
    fn unreadable_photos_are_reported() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("hỏng.jpg");
        std::fs::write(&path, b"khong phai anh").expect("ghi");
        assert!(read_photo(&path).expect_err("phải lỗi").contains("Không đọc được"));
        RgbImage::new(10, 400).save(dir.path().join("nhỏ.png")).expect("ghi");
        assert!(read_photo(&dir.path().join("nhỏ.png")).is_err());
    }

    /// Đo trên ảnh khách gửi giả lập của `spikes/find-by-image/dump.py`. Mở catalog sẽ chạy migration nên **chỉ trỏ vào
    /// bản sao** mà script đó tạo:
    /// `PA_MATCH_DATA=<thư mục làm việc> PA_AI_MODELS=… cargo test -p pa-desktop --lib simulated_client -- --ignored --nocapture`
    ///
    /// `PA_MATCH_STEP=N` chỉ lấy 1 trong mỗi N ảnh. Mỗi ảnh được tìm hai lần: có ảnh gốc, và sau khi bỏ ảnh gốc ra.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "cần PA_MATCH_DATA do spikes/find-by-image/dump.py tạo"]
    async fn simulated_client_photos() {
        let root = PathBuf::from(std::env::var("PA_MATCH_DATA").expect("PA_MATCH_DATA"));
        let step: usize = std::env::var("PA_MATCH_STEP").map_or(1, |v| v.parse().expect("số"));
        let catalog = Catalog::open(&root.join("project")).await.expect("dự án");
        let library = library(&catalog).await.expect("embedding");
        let paths = catalog.paths().clone();
        let worker = PathBuf::from(std::env::var("PA_AI_WORKER").expect("PA_AI_WORKER"));
        let ai = AiService::new(AiConfig {
            worker_exe: Some(worker),
            ..AiConfig::for_app(None, None)
        });
        let analyzer = ai.analyzer().expect("AI");
        let embed = |img: &RgbImage| analyzer.embed(embedding_input(img)).map_err(|e| e.to_string());
        // [chắc chắn đúng, chắc chắn sai, xem lại có ảnh đúng, xem lại thiếu, không thấy, nhận bừa khi không có]
        let mut table: BTreeMap<String, [usize; 6]> = BTreeMap::new();
        let mut times = Vec::new();
        for path in client_files(&[root.join("sent").to_string_lossy().into_owned()])
            .photos
            .iter()
            .step_by(step)
        {
            let stem = Path::new(path).file_stem().and_then(|s| s.to_str()).expect("tên");
            let (hash, kind) = stem.split_once('_').expect("<băm>_<kiểu>");
            let t = Instant::now();
            let sent = read_photo(Path::new(path)).expect("ảnh");
            let (status, found) = search(&sent, &library, &paths, embed).expect("tìm");
            times.push((t.elapsed().as_millis(), status == MatchStatus::Found));
            let has = found.iter().any(|&i| library[i].file_hash == hash);
            let row = table.entry(kind.to_string()).or_default();
            row[match (status, has) {
                (MatchStatus::Found, true) => 0,
                (MatchStatus::Found, false) => 1,
                (MatchStatus::Review, true) => 2,
                (MatchStatus::Review, false) => 3,
                (MatchStatus::Missing, _) => 4,
            }] += 1;
            let others: Vec<LibraryPhoto> = library
                .iter()
                .filter(|p| p.file_hash != hash)
                .map(|p| LibraryPhoto {
                    id: p.id,
                    file_hash: p.file_hash.clone(),
                    embedding: p.embedding.clone(),
                })
                .collect();
            if search(&sent, &others, &paths, embed).expect("tìm").0 == MatchStatus::Found {
                row[5] += 1;
                println!("nhận bừa: {stem}");
            }
        }
        println!("kiểu: [chắc đúng, chắc SAI, xem lại có, xem lại thiếu, không thấy, nhận bừa khi không có]");
        table.iter().for_each(|(k, v)| println!("{k}: {v:?}"));
        for sure in [true, false] {
            let mut ms: Vec<u128> = times.iter().filter(|t| t.1 == sure).map(|t| t.0).collect();
            ms.sort_unstable();
            if let (Some(mid), Some(max)) = (ms.get(ms.len() / 2), ms.last()) {
                println!(
                    "chắc chắn={sure}: {} ảnh, trung vị {mid} ms, lâu nhất {max} ms",
                    ms.len()
                );
            }
        }
    }
}
