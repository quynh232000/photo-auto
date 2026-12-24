//! AI Culling trong app desktop (02-domain W2): đọc kết quả phân tích AI từ catalog, chạy
//! `pa-culling` rồi ghi nhóm, điểm và cờ đề xuất.
//!
//! Chạy ngay trong lệnh, không qua hàng đợi job: không đọc ảnh, chỉ tính trên số đo đã lưu (dưới
//! một giây với vài nghìn ảnh), nên kéo thanh "độ nghiêm" là thấy kết quả mới.

use crate::ai::{KIND_EMBEDDING, KIND_FACES, KIND_QUALITY, QUALITY_REF};
use pa_ai::{Analyzer, Face, GlobalQuality, IMAGE_EMBEDDING, from_f16_bytes};
use pa_catalog::{Catalog, Flag, NewBurst, NewScore, Page, Photo, PhotoFilter, PhotoId, StoredAnalysis, StoredScore};
use pa_culling::{CullingPolicy, CullingResult, PhotoSignals, SCORER_REF, Suggestion, cull};
use serde::Serialize;
use serde_json::json;
use std::collections::HashMap;

/// Khoá thiết lập dự án: độ nghiêm dùng ở lần lọc gần nhất (0..1).
const SETTING_STRICTNESS: &str = "culling.strictness";
/// Số ảnh đọc mỗi lượt từ catalog.
const PAGE_SIZE: i64 = 5000;

/// Kết quả một lần lọc tự động.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CullingSummary {
    /// Số ảnh đã chấm (đủ kết quả phân tích).
    pub scored: usize,
    /// Số ảnh chưa phân tích nên bị bỏ qua.
    pub skipped: usize,
    /// Số nhóm chụp liên tiếp.
    pub bursts: usize,
    /// Số ảnh được AI đặt Pick.
    pub picked: u64,
    /// Số ảnh được AI đặt Reject.
    pub rejected: u64,
}

/// Kết quả culling hiện có của dự án, để UI vẽ huy hiệu và thanh điều khiển.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CullingOverview {
    /// Độ nghiêm của lần lọc gần nhất, hoặc mặc định.
    pub strictness: f32,
    /// Điểm, đề xuất và nhóm của từng ảnh đã chấm.
    pub scores: Vec<StoredScore>,
}

/// Một nhóm chụp liên tiếp, để UI dựng màn duyệt nhóm.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BurstView {
    /// Ảnh trong nhóm theo thứ tự chụp.
    pub photos: Vec<Photo>,
}

/// Gom nhóm, chấm điểm mọi ảnh đã phân tích và áp đề xuất vào cờ (không đè quyết định của người
/// dùng). `strictness` (0..1) được nhớ theo dự án.
///
/// # Errors
/// Lỗi catalog, hoặc kết quả phân tích đã lưu không đọc được, dạng chuỗi cho UI.
pub async fn run(catalog: &Catalog, strictness: f32) -> Result<CullingSummary, String> {
    let policy = CullingPolicy::new(strictness);
    let (signals, skipped) = load_signals(catalog).await?;
    let (scored, result) = tokio::task::spawn_blocking(move || (signals.len(), cull(&signals, &policy)))
        .await
        .map_err(|e| e.to_string())?;
    let (bursts, scores) = to_rows(&result);
    let applied = catalog
        .replace_culling(&bursts, &scores, SCORER_REF)
        .await
        .map_err(|e| e.to_string())?;
    catalog
        .set_setting(SETTING_STRICTNESS, &policy.strictness())
        .await
        .map_err(|e| e.to_string())?;
    Ok(CullingSummary {
        scored,
        skipped,
        bursts: bursts.len(),
        picked: applied.picked,
        rejected: applied.rejected,
    })
}

/// Đọc kết quả culling hiện có (danh sách rỗng nếu chưa lọc lần nào).
///
/// # Errors
/// Lỗi catalog, dạng chuỗi.
pub async fn overview(catalog: &Catalog) -> Result<CullingOverview, String> {
    let strictness = catalog
        .setting::<f32>(SETTING_STRICTNESS)
        .await
        .map_err(|e| e.to_string())?
        .unwrap_or(CullingPolicy::DEFAULT_STRICTNESS);
    let scores = catalog.scores().await.map_err(|e| e.to_string())?;
    Ok(CullingOverview { strictness, scores })
}

/// Ảnh của một nhóm theo thứ tự chụp.
///
/// # Errors
/// Lỗi catalog, dạng chuỗi.
pub async fn burst(catalog: &Catalog, burst_id: i64) -> Result<BurstView, String> {
    let photos = catalog.burst_photos(burst_id).await.map_err(|e| e.to_string())?;
    Ok(BurstView { photos })
}

/// Dựng [`PhotoSignals`] cho mọi ảnh đủ 3 kết quả phân tích còn hợp lệ. Trả kèm số ảnh bị bỏ qua
/// vì chưa phân tích.
async fn load_signals(catalog: &Catalog) -> Result<(Vec<PhotoSignals>, usize), String> {
    let load = |kind: &'static str, model: String| async move {
        let rows = catalog
            .analyses_of_kind(kind, &model)
            .await
            .map_err(|e| e.to_string())?;
        Ok::<HashMap<PhotoId, StoredAnalysis>, String>(rows.into_iter().map(|r| (r.photo_id, r)).collect())
    };
    let mut faces = load(KIND_FACES, Analyzer::faces_model_ref()).await?;
    let mut embeddings = load(KIND_EMBEDDING, IMAGE_EMBEDDING.model_ref()).await?;
    let mut qualities = load(KIND_QUALITY, QUALITY_REF.to_string()).await?;

    let mut out = Vec::with_capacity(embeddings.len());
    let (mut offset, mut skipped) = (0, 0);
    loop {
        let page = Page {
            offset,
            limit: PAGE_SIZE,
        };
        let photos = catalog
            .list_photos(&PhotoFilter::default(), page)
            .await
            .map_err(|e| e.to_string())?;
        let n = photos.len() as i64;
        for p in photos {
            let rows = (
                faces.remove(&p.id),
                embeddings.remove(&p.id).and_then(|e| e.data),
                qualities.remove(&p.id),
            );
            let (Some(f), Some(e), Some(q)) = rows else {
                skipped += 1;
                continue;
            };
            out.push(signals(&p, &f, &e, q)?);
        }
        offset += n;
        if n < PAGE_SIZE {
            return Ok((out, skipped));
        }
    }
}

/// Dựng tín hiệu của một ảnh từ các kết quả đã lưu.
fn signals(
    p: &Photo,
    faces: &StoredAnalysis,
    embedding: &[u8],
    quality: StoredAnalysis,
) -> Result<PhotoSignals, String> {
    let bad = |e: serde_json::Error| format!("Ảnh #{}: kết quả phân tích hỏng: {e}", p.id.0);
    let faces: Vec<Face> = serde_json::from_value(faces.payload["faces"].clone()).map_err(bad)?;
    let quality: GlobalQuality = serde_json::from_value(quality.payload).map_err(bad)?;
    // EXIF 5–8 xoay 90°: rộng và cao đổi chỗ so với cảm biến.
    let (w, h) = if p.orientation >= 5 {
        (p.height, p.width)
    } else {
        (p.width, p.height)
    };
    Ok(PhotoSignals {
        id: p.id.0,
        camera: format!("{} {}", p.camera_make, p.camera_model),
        capture_time: p.capture_time,
        path: p.source_path.clone(),
        aspect: w.max(1) as f32 / h.max(1) as f32,
        embedding: from_f16_bytes(embedding),
        faces,
        quality,
    })
}

/// Đổi kết quả `pa-culling` thành hàng để ghi catalog.
fn to_rows(r: &CullingResult) -> (Vec<NewBurst>, Vec<NewScore>) {
    let bursts = r
        .bursts
        .iter()
        .map(|b| NewBurst {
            members: b.members.iter().copied().map(PhotoId).collect(),
            best: PhotoId(b.best),
        })
        .collect();
    let scores = r
        .photos
        .iter()
        .map(|v| NewScore {
            photo_id: PhotoId(v.id),
            overall: f64::from(v.score.overall),
            suggestion: match v.suggestion {
                Suggestion::None => Flag::None,
                Suggestion::Pick => Flag::Pick,
                Suggestion::Reject => Flag::Reject,
            },
            detail: json!({ "parts": v.score, "reasons": v.reasons }),
        })
        .collect();
    (bursts, scores)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pa_ai::to_f16_bytes;
    use pa_catalog::{FlagSource, NewAnalysis, NewPhoto};

    /// Ghi đủ 3 kết quả phân tích giả cho một ảnh.
    async fn analyze(cat: &Catalog, id: PhotoId, hash: &str, embedding: [f32; 2], sharpness: f32) {
        let item = |kind: &str, model_ref: String, payload, data| NewAnalysis {
            photo_id: id,
            kind: kind.into(),
            model_ref,
            input_hash: hash.into(),
            payload,
            data,
        };
        let quality = json!({ "sharpness": sharpness, "sharpnessCells": [], "motionBlur": 0.1,
                              "highlightClip": 0.0, "shadowClip": 0.0 });
        cat.save_analyses(&[
            item(
                KIND_FACES,
                Analyzer::faces_model_ref(),
                json!({ "count": 0, "faces": [] }),
                None,
            ),
            item(
                KIND_EMBEDDING,
                IMAGE_EMBEDDING.model_ref(),
                json!({}),
                Some(to_f16_bytes(&embedding)),
            ),
            item(KIND_QUALITY, QUALITY_REF.into(), quality, None),
        ])
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn runs_on_analyzed_photos_only_and_remembers_strictness() {
        let tmp = tempfile::tempdir().unwrap();
        let cat = Catalog::create(&tmp.path().join("Dự án"), "p").await.unwrap();
        let src = cat.add_source(std::path::Path::new("E:/Ảnh")).await.unwrap();
        let photos: Vec<NewPhoto> = (0..5)
            .map(|i| NewPhoto {
                source_path: format!("E:/Ảnh/{i}.ARW"),
                file_hash: format!("h{i}"),
                capture_time: Some(if i < 3 { 100 } else { 100 * i }),
                width: 6000,
                height: 4000,
                orientation: 1,
                ..Default::default()
            })
            .collect();
        let ids = cat.upsert_photos(src, &photos).await.unwrap();
        assert_eq!(overview(&cat).await.unwrap().strictness, 0.5);
        for (i, s) in [(0, 300.0), (1, 900.0), (2, 200.0), (3, 4.0)] {
            analyze(&cat, ids[i], &format!("h{i}"), [1.0, 0.0], s).await;
        }
        cat.set_flag(&ids[3..4], Flag::Pick, FlagSource::User).await.unwrap();

        let r = run(&cat, 0.6).await.unwrap();
        assert_eq!((r.scored, r.skipped, r.bursts, r.picked, r.rejected), (4, 1, 1, 1, 0));
        let o = overview(&cat).await.unwrap();
        assert_eq!(o.strictness, 0.6);
        assert_eq!(o.scores.len(), 4);
        assert!(o.scores[1].is_best);
        assert_eq!(o.scores[1].detail["reasons"], json!(["best_in_burst"]));
        // AI vẫn cho biết nó muốn loại, nhưng cờ của người dùng được giữ.
        assert_eq!(o.scores[3].suggestion, Flag::Reject);
        assert_eq!(cat.photo(ids[3]).await.unwrap().flag, Flag::Pick);
        assert_eq!(burst(&cat, ids[0].0).await.unwrap().photos.len(), 3);
    }

    /// Báo cáo trên dự án thật đã phân tích, để hiệu chỉnh ngưỡng. Mở catalog sẽ chạy migration,
    /// nên **chỉ trỏ vào bản sao**:
    /// `PA_CULL_PROJECT=<bản sao> cargo test -p pa-desktop --lib report_on_project -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "cần PA_CULL_PROJECT trỏ tới bản sao một dự án đã phân tích"]
    async fn report_on_project() {
        let dir = std::env::var("PA_CULL_PROJECT").expect("PA_CULL_PROJECT");
        let cat = Catalog::open(std::path::Path::new(&dir)).await.unwrap();
        for s in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let t = std::time::Instant::now();
            let r = run(&cat, s).await.unwrap();
            println!("độ nghiêm {s}: {r:?} ({:.0} ms)", t.elapsed().as_secs_f64() * 1e3);
        }
        run(&cat, 0.5).await.unwrap();
        let mut v: Vec<f64> = cat.scores().await.unwrap().iter().map(|s| s.overall).collect();
        v.sort_by(f64::total_cmp);
        let q = |p: usize| v[(v.len() - 1) * p / 100];
        println!(
            "điểm P5/25/50/75/95: {:.2} {:.2} {:.2} {:.2} {:.2}",
            q(5),
            q(25),
            q(50),
            q(75),
            q(95)
        );
    }
}
