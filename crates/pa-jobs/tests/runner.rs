//! Test tích hợp của `JobRunner` trên catalog SQLite thật (thư mục tạm có dấu tiếng Việt).

use pa_catalog::Catalog;
use pa_jobs::{
    EnqueueOutcome, JobError, JobEvent, JobRunner, JobStatus, JobsError, NewJob, ResourceClass, RunnerConfig,
    handler_fn,
};
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Catalog mới trong thư mục tạm.
async fn catalog() -> (tempfile::TempDir, Catalog) {
    let tmp = tempfile::tempdir().unwrap();
    let cat = Catalog::create(&tmp.path().join("Dự án job"), "jobs").await.unwrap();
    (tmp, cat)
}

/// Cấu hình nhanh cho test.
fn fast(cpu_slots: usize) -> RunnerConfig {
    RunnerConfig {
        cpu_slots,
        io_slots: 2,
        poll_interval: Duration::from_millis(20),
        retry_backoff: Duration::from_millis(10),
        progress_interval: Duration::ZERO,
        ..RunnerConfig::default()
    }
}

/// `wait_idle` có giới hạn thời gian để test không treo.
async fn idle(r: &JobRunner) {
    tokio::time::timeout(Duration::from_secs(10), r.wait_idle())
        .await
        .expect("timeout")
        .unwrap();
}

fn cpu(kind: &str, payload: serde_json::Value) -> NewJob {
    NewJob::new(kind, ResourceClass::Cpu, payload)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn runs_jobs_with_events_and_slot_limits() {
    let (_tmp, cat) = catalog().await;
    let live = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));
    let (l, p) = (live.clone(), peak.clone());
    let runner = JobRunner::builder(cat.clone())
        .config(fast(2))
        .handler(handler_fn("work", move |ctx| {
            let n = l.fetch_add(1, Ordering::SeqCst) + 1;
            p.fetch_max(n, Ordering::SeqCst);
            for i in 0..5 {
                ctx.progress(f64::from(i) / 5.0);
                std::thread::sleep(Duration::from_millis(10));
            }
            l.fetch_sub(1, Ordering::SeqCst);
            Ok(())
        }))
        .start()
        .await
        .unwrap();
    let mut rx = runner.subscribe();
    let jobs: Vec<NewJob> = (0..6).map(|i| cpu("work", json!(i))).collect();
    let ids: Vec<_> = runner
        .enqueue_many(&jobs)
        .await
        .unwrap()
        .into_iter()
        .map(|e| e.id)
        .collect();
    idle(&runner).await;

    assert_eq!(peak.load(Ordering::SeqCst), 2, "không vượt cpu_slots");
    for id in &ids {
        let j = cat.job(*id).await.unwrap().unwrap();
        assert_eq!((j.status, j.attempts, j.progress), (JobStatus::Done, 1, 1.0));
    }
    let mut started = 0;
    let mut ended = 0;
    let mut progress = 0;
    while let Ok(ev) = rx.try_recv() {
        match ev {
            JobEvent::Started { .. } => started += 1,
            JobEvent::Ended { status, .. } => {
                assert_eq!(status, JobStatus::Done);
                ended += 1;
            }
            JobEvent::Progress { .. } => progress += 1,
            _ => {}
        }
    }
    assert_eq!((started, ended), (6, 6));
    assert!(progress >= 6);
    // Event serialize đúng dạng UI đọc.
    let v = serde_json::to_value(JobEvent::Started {
        id: ids[0],
        kind: "work".into(),
        attempt: 1,
    })
    .unwrap();
    assert_eq!(
        v,
        json!({"type": "started", "id": ids[0].0, "kind": "work", "attempt": 1})
    );
    runner.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn priority_order_and_pause() {
    let (_tmp, cat) = catalog().await;
    let order = Arc::new(Mutex::new(Vec::new()));
    let o = order.clone();
    let runner = JobRunner::builder(cat)
        .config(fast(1))
        .handler(handler_fn("p", move |ctx| {
            o.lock().unwrap().push(ctx.payload::<String>()?);
            Ok(())
        }))
        .start()
        .await
        .unwrap();
    runner.pause();
    assert!(runner.is_paused());
    runner.enqueue(&cpu("p", json!("low"))).await.unwrap();
    runner
        .enqueue(&cpu("p", json!("high")).with_priority(10))
        .await
        .unwrap();
    runner.enqueue(&cpu("p", json!("mid")).with_priority(5)).await.unwrap();
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert!(order.lock().unwrap().is_empty(), "đang tạm dừng thì không chạy");
    runner.resume();
    idle(&runner).await;
    assert_eq!(*order.lock().unwrap(), ["high", "mid", "low"]);
    runner.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn retry_fatal_and_panic() {
    let (_tmp, cat) = catalog().await;
    let runner = JobRunner::builder(cat.clone())
        .config(fast(2))
        .handler(handler_fn("flaky", |ctx| {
            if ctx.attempt() < 2 {
                Err(JobError::retryable("busy"))
            } else {
                Ok(())
            }
        }))
        .handler(handler_fn("broken", |_| Err(JobError::fatal("corrupt file"))))
        .handler(handler_fn("always", |_| Err(JobError::retryable("still busy"))))
        .handler(handler_fn("panics", |_| panic!("boom")))
        .start()
        .await
        .unwrap();
    let flaky = runner.enqueue(&cpu("flaky", json!(null))).await.unwrap().id;
    let broken = runner.enqueue(&cpu("broken", json!(null))).await.unwrap().id;
    let always = runner
        .enqueue(&cpu("always", json!(null)).with_max_attempts(3))
        .await
        .unwrap()
        .id;
    let panics = runner.enqueue(&cpu("panics", json!(null))).await.unwrap().id;
    idle(&runner).await;

    let j = cat.job(flaky).await.unwrap().unwrap();
    assert_eq!((j.status, j.attempts), (JobStatus::Done, 2));
    let j = cat.job(broken).await.unwrap().unwrap();
    assert_eq!(
        (j.status, j.attempts, j.error.as_deref()),
        (JobStatus::Failed, 1, Some("corrupt file"))
    );
    let j = cat.job(always).await.unwrap().unwrap();
    assert_eq!((j.status, j.attempts), (JobStatus::Failed, 3));
    let j = cat.job(panics).await.unwrap().unwrap();
    assert_eq!(j.status, JobStatus::Failed);
    assert!(j.error.unwrap().contains("boom"));
    runner.shutdown(Duration::from_secs(1)).await;
}

/// Handler chạy tới khi bị huỷ (mô phỏng job dài).
fn until_cancelled(started: Arc<AtomicUsize>) -> impl Fn(&pa_jobs::JobContext) -> Result<(), JobError> {
    move |ctx| {
        started.fetch_add(1, Ordering::SeqCst);
        loop {
            ctx.check_cancelled()?;
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// Chờ tới khi `n` lần chạy đã bắt đầu.
async fn wait_started(started: &AtomicUsize, n: usize) {
    for _ in 0..500 {
        if started.load(Ordering::SeqCst) >= n {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("job did not start");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancel_running_and_queued() {
    let (_tmp, cat) = catalog().await;
    let started = Arc::new(AtomicUsize::new(0));
    let runner = JobRunner::builder(cat.clone())
        .config(fast(1))
        .handler(handler_fn("long", until_cancelled(started.clone())))
        .start()
        .await
        .unwrap();
    let a = runner.enqueue(&cpu("long", json!(1))).await.unwrap().id;
    let b = runner.enqueue(&cpu("long", json!(2))).await.unwrap().id;
    wait_started(&started, 1).await;
    assert_eq!(runner.running().await, vec![a]);

    // b đang chờ (chỉ 1 slot) → huỷ ngay; a đang chạy → huỷ khi handler dừng.
    assert!(runner.cancel(b).await.unwrap());
    assert!(runner.cancel(a).await.unwrap());
    idle(&runner).await;
    assert_eq!(cat.job(a).await.unwrap().unwrap().status, JobStatus::Cancelled);
    assert_eq!(cat.job(b).await.unwrap().unwrap().status, JobStatus::Cancelled);
    assert!(!runner.cancel(a).await.unwrap(), "đã kết thúc");
    assert_eq!(started.load(Ordering::SeqCst), 1);
    runner.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn shutdown_releases_and_next_start_resumes() {
    let (_tmp, cat) = catalog().await;
    let started = Arc::new(AtomicUsize::new(0));
    let runner = JobRunner::builder(cat.clone())
        .config(fast(1))
        .handler(handler_fn("long", until_cancelled(started.clone())))
        .start()
        .await
        .unwrap();
    let id = runner.enqueue(&cpu("long", json!(null))).await.unwrap().id;
    wait_started(&started, 1).await;
    assert!(runner.shutdown(Duration::from_secs(2)).await);
    let j = cat.job(id).await.unwrap().unwrap();
    assert_eq!(
        (j.status, j.attempts),
        (JobStatus::Queued, 0),
        "trả lại, không tính lượt"
    );

    // Lần mở sau: handler mới chạy xong job.
    let runner = JobRunner::builder(cat.clone())
        .config(fast(1))
        .handler(handler_fn("long", |_| Ok(())))
        .start()
        .await
        .unwrap();
    idle(&runner).await;
    assert_eq!(cat.job(id).await.unwrap().unwrap().status, JobStatus::Done);
    runner.shutdown(Duration::from_secs(1)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn crash_recovery_idempotency_and_errors() {
    let (_tmp, cat) = catalog().await;
    // Mô phỏng crash: job bị nhận (running) mà không ai chạy.
    let id = cat.enqueue_job(&cpu("x", json!(null))).await.unwrap().id;
    cat.claim_job(ResourceClass::Cpu, &["x"]).await.unwrap().unwrap();

    let runs = Arc::new(AtomicUsize::new(0));
    let r = runs.clone();
    let runner = JobRunner::builder(cat.clone())
        .config(fast(2))
        .handler(handler_fn("x", move |_| {
            r.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }))
        .start()
        .await
        .unwrap();
    idle(&runner).await;
    let j = cat.job(id).await.unwrap().unwrap();
    assert_eq!((j.status, j.attempts), (JobStatus::Done, 2));

    // Idempotent: cùng khoá chỉ chạy một lần.
    let keyed = cpu("x", json!(null)).with_idempotency_key("x:1:v1");
    assert_eq!(runner.enqueue(&keyed).await.unwrap().outcome, EnqueueOutcome::Created);
    idle(&runner).await;
    assert_eq!(runner.enqueue(&keyed).await.unwrap().outcome, EnqueueOutcome::Existing);
    idle(&runner).await;
    assert_eq!(runs.load(Ordering::SeqCst), 2);

    assert!(matches!(
        runner.enqueue(&cpu("nope", json!(null))).await,
        Err(JobsError::UnknownKind(k)) if k == "nope"
    ));
    runner.shutdown(Duration::from_secs(1)).await;

    let dup = JobRunner::builder(cat)
        .handler(handler_fn("x", |_| Ok(())))
        .handler(handler_fn("x", |_| Ok(())))
        .start()
        .await;
    assert!(matches!(dup, Err(JobsError::DuplicateKind("x"))));
}
