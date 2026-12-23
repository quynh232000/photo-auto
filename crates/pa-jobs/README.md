# crates/pa-jobs

Hàng đợi job nền **bền vững** ([01-architecture](../../docs/design/01-architecture.md): `pa-jobs`; [02-domain](../../docs/design/02-domain.md): Job). Mọi việc nặng chạy nền đều đi qua đây: nhập thư mục, thumbnail/preview, ảnh làm việc, phân tích AI, render xuất.

Job lưu ở bảng `job` trong `catalog.db` của dự án (schema và truy vấn ở [`pa-catalog`](../pa-catalog/)), nên tắt app hay crash giữa chừng không mất việc.

## Hoạt động

```text
enqueue ──► bảng job (queued) ──claim──► task điều phối ──spawn_blocking──► JobHandler::run
                 ▲                         (slot theo lớp IO/CPU/GPU)            │
                 └── thử lại (backoff) ◄── fail_job ◄──────── kết quả ◄─────────┘
                                           complete_job / cancel_job / release_job
```

- **Lớp tài nguyên:** mỗi lớp có số slot riêng (`RunnerConfig`): IO 4, CPU = số luồng − 1, GPU 1 (một worker AI, ADR-02).
- **Thứ tự:** ưu tiên cao trước, cùng ưu tiên thì job cũ trước.
- **Idempotent:** `NewJob::with_idempotency_key("thumb:<photo>:<hash>:v1")`. Job cùng khoá đang chờ, đang chạy hoặc đã xong thì không thêm lại; đã lỗi hoặc huỷ thì được đặt lại.
- **Thử lại:** `JobError::retryable` thì thử lại nếu còn lượt (mặc định 3), backoff 2 s × 2ⁿ (tối đa 5 phút). `JobError::fatal` thì dừng luôn. Handler panic được bắt và coi là lỗi vĩnh viễn, không sập app.
- **Huỷ / tạm dừng:**
  - `cancel(id)`: job đang chờ thì huỷ ngay; job đang chạy dừng ở lần `check_cancelled()` kế tiếp.
  - `pause()`/`resume()`: tạm dừng cả hàng đợi; job đang chạy vẫn chạy nốt.
- **Giới hạn theo loại:** `RunnerConfig::with_kind_limit(kind, n)`: tối đa `n` job loại đó chạy cùng lúc, kể cả khi lớp còn slot (vd. xuất ảnh: 3, vì mỗi job đã tự song song hoá và tốn RAM). Slot còn lại vẫn dùng cho loại khác.
- **Nhóm job** (một việc người dùng thấy như một, vd. một lô xuất gồm mỗi ảnh một job):
  - `enqueue_group(kind, meta, jobs)` tạo nhóm và job con trong một giao dịch.
  - `pause_group`/`resume_group`: lưu trong DB, nên vẫn tạm dừng sau khi mở lại app; job con đang chạy chạy nốt.
  - `cancel_group`: huỷ job con đang chờ, báo huỷ job con đang chạy.
  - `retry_failed_in_group`: xếp lại job con lỗi.
  - Tiến độ nhóm đọc từ catalog (`job_group_counts`).
- **Kết quả job:** handler gọi `ctx.set_result(json)`; lưu vào `job.result` khi xong. Trường `"outcome"` được đếm riêng theo nhóm (vd. `"skipped"`).
- **Tắt / crash:**
  - `shutdown(timeout)` trả job dở về hàng đợi, không tính lượt.
  - Crash thì lần `start()` sau xếp lại job còn `running` (tính một lượt; hết lượt thì `failed` với lỗi `interrupted`). Vì vậy đừng đặt `with_max_attempts(1)` chỉ để khỏi thử lại file hỏng: `JobError::fatal` đã lo việc đó.
- **Event** (`subscribe()`): `enqueued`, `started`, `progress` (tối đa mỗi 100 ms một lần cho mỗi job), `ended`, `queuePaused`, `groupChanged`. Bốn loại đầu mang `kind` của job, để mỗi màn hình chỉ nghe loại job của mình. Chuyển thẳng thành Tauri event cho UI.

## Viết handler

```rust
struct ThumbHandler { catalog: pa_catalog::Catalog }

impl JobHandler for ThumbHandler {
    fn kind(&self) -> &'static str { "thumb" }
    fn run(&self, ctx: &JobContext) -> Result<(), JobError> {
        let photo: i64 = ctx.payload()?;          // payload sai → lỗi vĩnh viễn
        ctx.check_cancelled()?;                   // gọi giữa các bước dài
        ctx.progress(0.5);
        // ctx.block_on(self.catalog.…) khi cần gọi API async
        Ok(())
    }
}
```

Handler phải **idempotent**: ghi `*.tmp` rồi rename, upsert thay vì insert. Lý do: job có thể chạy lại sau crash.

## File

| File | Vai trò |
|---|---|
| `src/lib.rs` | public API, ví dụ dùng, re-export kiểu job từ `pa-catalog` |
| `src/runner.rs` | `JobRunner`, `JobRunnerBuilder`, `RunnerConfig`: điều phối, ghi kết quả, huỷ, tạm dừng, tắt |
| `src/handler.rs` | `JobHandler`, `JobContext` (payload, huỷ, tiến độ, `block_on`), `handler_fn` |
| `src/event.rs` | `JobEvent` (serialize cho UI) |
| `src/error.rs` | `JobsError` (lỗi runner), `JobError` (lỗi handler trả về) |
| `tests/runner.rs` | test: slot, giới hạn theo loại, ưu tiên, tạm dừng, nhóm (tạm dừng/huỷ/thử lại/kết quả), thử lại, lỗi vĩnh viễn, panic, huỷ, tắt rồi chạy tiếp, phục hồi sau crash |

```powershell
cargo test -p pa-jobs
```

**Phụ thuộc:** `pa-catalog`, `tokio`, `serde`/`serde_json`, `thiserror`, `tracing`.
**Được dùng bởi:** (sắp tới) `pa-desktop`. Hai việc để lại cho bước sau:
- Chuyển `JobEvent` thành Tauri event.
- Gọi `shutdown` khi đóng cửa sổ.

**Mở rộng sau:**
- Tách trait lưu trữ khi cần hàng đợi thứ hai (vd. job toàn cục trong `global.db`).
