//! Đọc bổ sung serial thân máy cho dự án nhập trước khi catalog có cột `body_serial` (06 §4).
//!
//! Ảnh nhập mới đã có serial ngay từ [`crate::import`]. Mỗi lần mở dự án, [`enqueue_missing`] xếp **một** job
//! nền cho những ảnh còn thiếu; job chỉ đọc phần đầu file gốc, không giải nén ảnh. File không mở được
//! (vd. ổ cứng ngoài chưa cắm) được bỏ qua và thử lại ở lần mở dự án sau.

use pa_catalog::{Catalog, NewJob, PhotoId, ResourceClass};
use pa_jobs::{JobContext, JobError, JobRunner};
use pa_raw::RawFile;
use rayon::prelude::*;
use std::path::Path;

/// Loại job đọc bổ sung serial của cả dự án.
pub const JOB_READ_SERIALS: &str = "read_body_serials";
/// Số ảnh mỗi lô: đủ nhỏ để huỷ nhanh khi đóng dự án và không mất nhiều nếu app tắt giữa chừng.
const BATCH: usize = 64;

/// Xếp job đọc serial nếu dự án còn ảnh chưa đọc. Trả `true` khi có việc phải làm.
///
/// # Errors
/// Lỗi catalog hoặc hàng đợi, dạng chuỗi.
pub async fn enqueue_missing(catalog: &Catalog, runner: &JobRunner) -> Result<bool, String> {
    let missing = catalog.photos_without_serial().await.map_err(|e| e.to_string())?;
    if missing.is_empty() {
        return Ok(false);
    }
    // Ưu tiên thấp nhất (0): không chen trước việc người dùng đang chờ.
    let job = NewJob::new(JOB_READ_SERIALS, ResourceClass::Io, serde_json::Value::Null)
        .with_priority(0)
        .with_idempotency_key(JOB_READ_SERIALS)
        .with_rerun_done();
    runner.enqueue(&job).await.map_err(|e| e.to_string())?;
    Ok(true)
}

/// Handler job [`JOB_READ_SERIALS`]. Chạy lại an toàn: chỉ đọc ảnh còn thiếu.
///
/// # Errors
/// [`JobError::Cancelled`] khi bị huỷ; [`JobError::fatal`] khi không ghi được catalog.
pub fn run(catalog: &Catalog, ctx: &JobContext) -> Result<(), JobError> {
    let fatal = |e: pa_catalog::CatalogError| JobError::fatal(e.to_string());
    let missing = ctx.block_on(catalog.photos_without_serial()).map_err(fatal)?;
    let mut read = 0;
    for (i, batch) in missing.chunks(BATCH).enumerate() {
        ctx.check_cancelled()?;
        let serials: Vec<(PhotoId, String)> = batch
            .par_iter()
            .filter_map(|(id, path)| {
                let raw = RawFile::open(Path::new(path)).ok()?;
                Some((*id, raw.metadata().body_serial))
            })
            .collect();
        ctx.block_on(catalog.set_body_serials(&serials)).map_err(fatal)?;
        read += serials.len();
        ctx.progress(((i + 1) * BATCH).min(missing.len()) as f64 / missing.len() as f64);
    }
    tracing::info!("đọc serial thân máy: {read}/{} ảnh", missing.len());
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ai::{AiConfig, AiService};
    use pa_catalog::NewPhoto;
    use std::path::PathBuf;
    use std::sync::Arc;

    /// Một file RAW mẫu bất kỳ, hoặc `None` nếu máy này không có bộ mẫu.
    pub(crate) fn sample() -> Option<PathBuf> {
        let dir = std::env::var_os("PA_RAW_SAMPLES").map_or_else(|| r"D:\dev\raw-samples".into(), PathBuf::from);
        walkdir::WalkDir::new(dir)
            .into_iter()
            .flatten()
            .map(walkdir::DirEntry::into_path)
            .find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("arw")))
    }

    /// Dự án cũ: ảnh đọc được thì có serial, ảnh mất file vẫn để trống để lần sau thử lại.
    #[tokio::test(flavor = "multi_thread")]
    async fn fills_old_projects_and_retries_unreadable_files() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cat = Catalog::create(&tmp.path().join("Dự án"), "serial")
            .await
            .expect("catalog");
        let source = cat.add_source(tmp.path()).await.expect("nguồn");
        let sample = sample();
        let mut paths = vec!["Z:/không có/mất.ARW".to_string()];
        paths.extend(sample.iter().map(|p| p.to_string_lossy().into_owned()));
        let photos: Vec<NewPhoto> = paths
            .into_iter()
            .map(|source_path| NewPhoto {
                source_path,
                orientation: 1,
                ..Default::default()
            })
            .collect();
        let ids = cat.upsert_photos(source, &photos).await.expect("ảnh");

        let ai = Arc::new(AiService::new(AiConfig::default()));
        let runner = crate::import::start_runner(cat.clone(), ai).await.expect("hàng đợi");
        // Lượt hai kiểm rằng job đã xong vẫn được xếp lại cho ảnh còn thiếu.
        for _ in 0..2 {
            assert_eq!(enqueue_missing(&cat, &runner).await, Ok(true));
            runner.wait_idle().await.expect("chờ xong");
        }
        let left = cat.photos_without_serial().await.expect("còn thiếu");
        assert_eq!(left.iter().map(|(id, _)| *id).collect::<Vec<_>>(), ids[..1]);
        if sample.is_some() {
            let serial = cat.photo(ids[1]).await.expect("ảnh").body_serial;
            assert!(serial.is_some_and(|s| !s.is_empty()));
        } else {
            eprintln!("bỏ qua phần đọc RAW: không có bộ mẫu (đặt PA_RAW_SAMPLES)");
        }
    }
}
