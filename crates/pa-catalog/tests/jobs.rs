//! Test tích hợp bảng `job` của `pa-catalog`: idempotent, nhận job theo lớp/ưu tiên, thử lại,
//! huỷ và phục hồi sau crash. Chạy trên SQLite thật trong thư mục tạm có dấu tiếng Việt.

use pa_catalog::{Catalog, EnqueueOutcome, JobStatus, NewJob, ResourceClass};
use serde_json::json;

/// Catalog mới trong thư mục tạm (giữ `TempDir` sống cùng test).
async fn catalog() -> (tempfile::TempDir, Catalog) {
    let tmp = tempfile::tempdir().unwrap();
    let cat = Catalog::create(&tmp.path().join("Hàng đợi"), "jobs").await.unwrap();
    (tmp, cat)
}

#[tokio::test]
async fn idempotent_enqueue() {
    let (_tmp, cat) = catalog().await;
    let job = NewJob::new("thumb", ResourceClass::Cpu, json!({"photo": 1})).with_idempotency_key("thumb:1:h:v1");
    let a = cat.enqueue_job(&job).await.unwrap();
    assert_eq!(a.outcome, EnqueueOutcome::Created);
    let b = cat.enqueue_job(&job).await.unwrap();
    assert_eq!(
        (b.id, b.outcome, b.status),
        (a.id, EnqueueOutcome::Existing, JobStatus::Queued)
    );

    // Huỷ rồi thêm lại: đặt lại về queued, cùng id.
    assert!(cat.cancel_job(a.id).await.unwrap());
    let c = cat.enqueue_job(&job.clone().with_priority(5)).await.unwrap();
    assert_eq!((c.id, c.outcome), (a.id, EnqueueOutcome::Requeued));
    assert_eq!(cat.job(a.id).await.unwrap().unwrap().priority, 5);

    // Xong rồi: không chạy lại.
    let claimed = cat.claim_job(ResourceClass::Cpu, &["thumb"]).await.unwrap().unwrap();
    assert!(cat.complete_job(claimed.id).await.unwrap());
    let d = cat.enqueue_job(&job).await.unwrap();
    assert_eq!((d.outcome, d.status), (EnqueueOutcome::Existing, JobStatus::Done));

    // Không có khoá: luôn tạo mới.
    let free = NewJob::new("scan", ResourceClass::Io, json!({}));
    let x = cat.enqueue_job(&free).await.unwrap();
    let y = cat.enqueue_job(&free).await.unwrap();
    assert_ne!(x.id, y.id);
}

#[tokio::test]
async fn claim_by_class_kind_and_priority() {
    let (_tmp, cat) = catalog().await;
    let low = cat
        .enqueue_job(&NewJob::new("a", ResourceClass::Cpu, json!(1)))
        .await
        .unwrap()
        .id;
    let high = cat
        .enqueue_job(&NewJob::new("a", ResourceClass::Cpu, json!(2)).with_priority(10))
        .await
        .unwrap()
        .id;
    let io = cat
        .enqueue_job(&NewJob::new("a", ResourceClass::Io, json!(3)))
        .await
        .unwrap()
        .id;
    let other = cat
        .enqueue_job(&NewJob::new("b", ResourceClass::Cpu, json!(4)))
        .await
        .unwrap()
        .id;

    let first = cat.claim_job(ResourceClass::Cpu, &["a"]).await.unwrap().unwrap();
    assert_eq!((first.id, first.status, first.attempts), (high, JobStatus::Running, 1));
    assert_eq!(first.payload, json!(2));
    assert_eq!(
        cat.claim_job(ResourceClass::Cpu, &["a"]).await.unwrap().unwrap().id,
        low
    );
    // Loại "b" không đăng ký → không nhận; lớp IO tách riêng.
    assert!(cat.claim_job(ResourceClass::Cpu, &["a"]).await.unwrap().is_none());
    assert_eq!(cat.claim_job(ResourceClass::Io, &["a"]).await.unwrap().unwrap().id, io);
    assert_eq!(
        cat.claim_job(ResourceClass::Cpu, &["a", "b"])
            .await
            .unwrap()
            .unwrap()
            .id,
        other
    );

    let counts = cat.job_counts().await.unwrap();
    assert_eq!((counts.running, counts.queued), (4, 0));
}

/// Unix ms hiện tại.
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

#[tokio::test]
async fn retry_backoff_and_exhaustion() {
    let (_tmp, cat) = catalog().await;
    let id = cat
        .enqueue_job(&NewJob::new("x", ResourceClass::Gpu, json!(null)).with_max_attempts(2))
        .await
        .unwrap()
        .id;

    cat.claim_job(ResourceClass::Gpu, &["x"]).await.unwrap().unwrap();
    let st = cat.fail_job(id, "boom 1", Some(now_ms() + 80)).await.unwrap();
    assert_eq!(st, Some(JobStatus::Queued));
    // Chưa tới run_after → chưa nhận được; job không còn running → fail_job bỏ qua.
    assert!(cat.claim_job(ResourceClass::Gpu, &["x"]).await.unwrap().is_none());
    assert_eq!(cat.fail_job(id, "ignored", None).await.unwrap(), None);

    tokio::time::sleep(std::time::Duration::from_millis(120)).await;
    let again = cat.claim_job(ResourceClass::Gpu, &["x"]).await.unwrap().unwrap();
    assert_eq!((again.attempts, again.error.as_deref()), (2, Some("boom 1")));
    // Hết lượt → failed dù xin thử lại.
    assert_eq!(
        cat.fail_job(id, "boom 2", Some(0)).await.unwrap(),
        Some(JobStatus::Failed)
    );
    let job = cat.job(id).await.unwrap().unwrap();
    assert_eq!((job.attempts, job.error.as_deref()), (2, Some("boom 2")));
    assert!(job.finished_at.is_some());
    assert_eq!(cat.list_jobs(&[JobStatus::Failed], 10).await.unwrap().len(), 1);
}

#[tokio::test]
async fn crash_recovery_release_and_prune() {
    let (tmp, cat) = catalog().await;
    let a = cat
        .enqueue_job(&NewJob::new("x", ResourceClass::Cpu, json!(1)))
        .await
        .unwrap()
        .id;
    let b = cat
        .enqueue_job(&NewJob::new("x", ResourceClass::Cpu, json!(2)).with_max_attempts(1))
        .await
        .unwrap()
        .id;
    let c = cat
        .enqueue_job(&NewJob::new("x", ResourceClass::Cpu, json!(3)))
        .await
        .unwrap()
        .id;
    for _ in 0..3 {
        cat.claim_job(ResourceClass::Cpu, &["x"]).await.unwrap().unwrap();
    }
    // Tắt app có trật tự: c được trả lại không tính lượt.
    assert!(cat.release_job(c).await.unwrap());
    assert_eq!(cat.job(c).await.unwrap().unwrap().attempts, 0);

    // "Crash": đóng rồi mở lại; a, b còn running.
    cat.close().await;
    let cat = Catalog::open(&tmp.path().join("Hàng đợi")).await.unwrap();
    assert_eq!(cat.requeue_interrupted_jobs().await.unwrap(), 2);
    assert_eq!(cat.job(a).await.unwrap().unwrap().status, JobStatus::Queued);
    let b = cat.job(b).await.unwrap().unwrap();
    assert_eq!((b.status, b.error.as_deref()), (JobStatus::Failed, Some("interrupted")));

    // Huỷ, rồi dọn: failed được giữ lại.
    assert!(cat.cancel_job(a).await.unwrap());
    assert!(!cat.cancel_job(a).await.unwrap());
    assert_eq!(cat.prune_jobs(now_ms() + 1).await.unwrap(), 1);
    let left = cat.list_jobs(&[], 10).await.unwrap();
    assert_eq!(left.len(), 2);
    assert!(left.iter().all(|j| j.status != JobStatus::Cancelled));
}
