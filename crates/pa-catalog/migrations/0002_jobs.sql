-- Hàng đợi job nền (02-domain: Job; 01-architecture: pa-jobs). Bảng nằm trong catalog.db
-- (một migrator cho một DB). Truy vấn ở src/jobs.rs; phần chạy job ở crate pa-jobs.
-- Vòng đời: queued → running → done | failed | cancelled (failed có thể quay lại queued
-- khi thử lại; running quay lại queued khi app tắt/crash giữa chừng).
CREATE TABLE job (
    id              INTEGER PRIMARY KEY,
    kind            TEXT    NOT NULL,                              -- loại job, vd. 'import.scan'
    payload         TEXT    NOT NULL CHECK (json_valid(payload)),  -- tham số JSON, handler tự đọc
    resource_class  TEXT    NOT NULL CHECK (resource_class IN ('io', 'cpu', 'gpu')),
    priority        INTEGER NOT NULL DEFAULT 0,                    -- lớn hơn chạy trước
    status          TEXT    NOT NULL DEFAULT 'queued'
                    CHECK (status IN ('queued', 'running', 'done', 'failed', 'cancelled')),
    attempts        INTEGER NOT NULL DEFAULT 0,                    -- số lần đã nhận chạy
    max_attempts    INTEGER NOT NULL DEFAULT 3 CHECK (max_attempts >= 1),
    run_after       INTEGER NOT NULL DEFAULT 0,                    -- Unix ms; backoff khi thử lại
    progress        REAL    NOT NULL DEFAULT 0,                    -- 0..1, ghi khi kết thúc
    error           TEXT,                                          -- lỗi lần chạy gần nhất
    idempotency_key TEXT    UNIQUE,                                -- vd. 'thumb:42:<hash>:v1'
    created_at      INTEGER NOT NULL,                              -- Unix ms
    updated_at      INTEGER NOT NULL,
    started_at      INTEGER,
    finished_at     INTEGER
);

-- Nhận job: lọc theo lớp tài nguyên + trạng thái, chọn ưu tiên cao nhất rồi id nhỏ nhất.
CREATE INDEX job_queue ON job (resource_class, status, priority DESC, id);
CREATE INDEX job_by_status ON job (status, id);
