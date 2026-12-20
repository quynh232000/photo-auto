# crates/pa-catalog

Catalog SQLite của **một dự án** ([ADR-04](../../docs/design/01-architecture.md), [02-domain](../../docs/design/02-domain.md)). SQLite là nguồn sự thật cho ảnh, cờ/sao/nhãn và recipe; sidecar `.pa.json` chỉ là bản sao (tầng khác ghi). Chỉ Rust core ghi; UI đọc qua lệnh Tauri.

## Bố cục thư mục dự án

```text
<thư mục dự án>/
  catalog.db (+ -wal, -shm)   SQLite WAL, foreign keys, busy_timeout 5 s
  cache/thumbs/  cache/previews/  cache/develop/
  masks/
```

## API

| Nhóm | Hàm |
|---|---|
| Mở/tạo | `Catalog::create(dir, name)`, `Catalog::open(dir)` (tự chạy migration), `close()`, `paths()` |
| Dự án, nguồn | `project()`, `rename_project()`, `add_source(path)` (idempotent), `sources()` |
| Ảnh | `upsert_photos(source, &[NewPhoto])` (một giao dịch; nhập lại giữ cờ/sao/nhãn), `photo(id)`, `list_photos(filter, page)`, `count_photos(filter)` |
| Cờ/sao/nhãn | `set_flag(ids, flag, source)` (AI không đè cờ người dùng), `set_rating(ids, 0..5)`, `set_color_label(ids, label)` |
| Recipe | `recipe(id)`, `save_recipe(id, schema_version, engine_version, json, label)` (+1 mục lịch sử), `history(id)`, `history_recipe(id, seq)`, `unedited_photos()` (ảnh chưa có recipe, để đề xuất khôi phục sidecar) |
| Thiết lập dự án | `setting::<T>(key)`, `set_setting(key, &value)`: khoá → JSON, tầng app định nghĩa khoá (vd. `sidecar.autoWrite`) |
| Phân tích AI | `save_analyses(&[NewAnalysis])` (thêm/thay theo `(ảnh, kind, model_ref)`), `analyses(id)`, `analyses_of_kind(kind, model_ref)`, `photos_missing_analysis(keys)`, `analysis_progress(keys)`; kết quả hợp lệ khi `input_hash` = `file_hash` |
| AI Culling | `replace_culling(bursts, scores, scorer_ref)` (thay toàn bộ + áp cờ, một giao dịch; không đè quyết định của người dùng), `clear_ai_flags()`, `scores()`, `burst_photos(id)`; lọc lưới bằng `PhotoFilter { min_score, collapse_bursts }` |
| Job (lưu trữ cho `pa-jobs`) | `enqueue_job(s)` (idempotent theo khoá), `claim_job(class, kinds)` (nguyên tử), `complete_job`, `fail_job(id, err, retry_at)`, `release_job`, `cancel_job`, `requeue_interrupted_jobs`, `job`, `list_jobs`, `job_counts`, `count_queued_jobs`, `prune_jobs` |
| Nhóm job | `create_job_group(kind, meta, jobs)` (một giao dịch), `job_group`, `list_job_groups(kind)`, `set_job_group_paused` (job con không được nhận khi tạm dừng, bền qua lần mở app), `cancel_queued_in_group`, `group_job_ids`, `requeue_failed_in_group`, `job_group_counts` (theo trạng thái và `result.outcome`), `list_group_jobs`, `delete_job_group` |

Mọi hàm là `async` (sqlx + tokio). `Catalog` rẻ để clone (chia sẻ pool 4 kết nối).

## File

| File | Vai trò |
|---|---|
| `migrations/0001_init.sql` | schema v1: `project`, `source`, `photo`, `edit_recipe`, `edit_history` (nhúng vào binary) |
| `migrations/0002_jobs.sql` | bảng `job` (hàng đợi job nền) |
| `migrations/0003_job_groups.sql` | bảng `job_group`; cột `job.group_id`, `job.result` (kết quả JSON khi xong) |
| `migrations/0004_project_settings.sql` | bảng `project_setting` (khoá → giá trị JSON) |
| `migrations/0005_analysis.sql` | bảng `analysis` (kết quả AI thô: JSON + khối nhị phân) |
| `migrations/0006_culling.sql` | bảng `burst_group`, `quality_score`; `flag_source = ai` nghĩa là người dùng chưa quyết định |
| `src/lib.rs` | public API, tài liệu tổng quan |
| `src/catalog.rs` | `Catalog`, `CatalogPaths`, mở/tạo, dự án, thư mục nguồn |
| `src/photos.rs` | nhập, liệt kê/lọc/đếm, cờ/sao/nhãn |
| `src/recipes.rs` | recipe, lịch sử chỉnh, ảnh chưa có recipe |
| `src/settings.rs` | thiết lập theo dự án (`project_setting`) |
| `src/analysis.rs` | kết quả phân tích AI (`analysis`), ảnh còn thiếu, tiến độ |
| `src/culling.rs` | nhóm burst, điểm chất lượng, áp đề xuất vào cờ |
| `src/jobs.rs` | bảng `job` và `job_group`: thêm/nhận/kết thúc/huỷ job, nhóm job, phục hồi sau crash; kiểu `Job`, `NewJob`, `JobStatus`, `ResourceClass`, `JobGroup`, `JobGroupCounts` |
| `src/model.rs` | kiểu domain (`Photo`, `NewPhoto`, `Flag`, `PhotoFilter`, `StoredRecipe`…), `Serialize` camelCase cho UI |
| `src/error.rs` | `CatalogError` |
| `tests/catalog.rs` | test trên SQLite thật trong thư mục tạm có dấu tiếng Việt |
| `tests/culling.rs` | test culling: bất biến cờ người dùng, thu gọn nhóm, lọc điểm, nhập lại |
| `tests/jobs.rs` | test bảng `job`: idempotent, ưu tiên, backoff, phục hồi sau crash |

## Quy ước schema

- Thời gian: Unix ms; riêng `capture_time` là Unix giây theo giờ máy ảnh.
- Enum lưu `TEXT` có `CHECK` (đọc được khi gỡ lỗi).
- **Không sửa migration đã phát hành**; đổi schema bằng file mới `000N_*.sql`.
- Phase sau thêm bảng: cụm cảnh (Phase 4).

```powershell
cargo test -p pa-catalog
```

**Phụ thuộc:** `sqlx` 0.9 (SQLite đóng gói sẵn, không cần cài), `serde`, `serde_json`, `thiserror`. **Được dùng bởi:** `pa-jobs`; (sắp tới) `pa-desktop`.
