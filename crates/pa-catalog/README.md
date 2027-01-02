# crates/pa-catalog

Catalog SQLite của **một dự án** ([ADR-04](../../docs/design/01-architecture.md), [02-domain](../../docs/design/02-domain.md)). SQLite là nguồn sự thật cho ảnh, cờ/sao/nhãn và recipe; sidecar `.pa.json` chỉ là bản sao (tầng khác ghi). Chỉ Rust core ghi; UI đọc qua lệnh Tauri.

## Bố cục thư mục dự án

```text
<thư mục dự án>/
  catalog.db (+ -wal, -shm)   SQLite WAL, foreign keys, busy_timeout 5 s
  cache/thumbs/  cache/previews/  cache/develop/  cache/normalize/  cache/skin/  cache/person/
  cache/retouch/  cache/faces/
  masks/
```

## API

| Nhóm | Hàm |
|---|---|
| Mở/tạo | `Catalog::create(dir, name)`, `Catalog::open(dir)` (tự chạy migration), `close()`, `paths()` |
| Dự án, nguồn | `project()`, `rename_project()`, `add_source(path)` (idempotent), `sources()` |
| Ảnh | `upsert_photos(source, &[NewPhoto])` (một giao dịch; nhập lại giữ cờ/sao/nhãn), `photo(id)`, `list_photos(filter, page)`, `photos(filter)` (không phân trang), `count_photos(filter)`, `photos_without_serial()` + `set_body_serials(…)` (đọc bổ sung serial cho dự án cũ), `Photo::camera_key()` (khoá thân máy); `PhotoFilter` lọc theo cờ (gồm hoặc trừ), sao, nhãn, đã chỉnh hay chưa, nguồn, điểm, nhóm, bộ sưu tập |
| Cờ/sao/nhãn | `set_flag(ids, flag, source)` (AI không đè cờ người dùng), `set_rating(ids, 0..5)`, `set_color_label(ids, label)` |
| Recipe | `recipe(id)`, `recipes_of(ids)`, `recipes()` (mọi ảnh có recipe), `save_recipe(&NewRecipe, label)` (+1 mục lịch sử), `save_recipes(&[NewRecipe], label, merge_within)` (cả lô trong một giao dịch, gộp mục lịch sử liền nhau cùng nhãn), `history_changes(entries)` (recipe tại và ngay trước các mục của một lô, để hoàn tác), `recipe_engines()` (số recipe theo `engine_version`), `history(id)`, `history_recipe(id, seq)`, `photos_without_recipe()` (để đề xuất khôi phục sidecar). `NewRecipe.edited` là dấu "đã chỉnh" ([02-domain](../../docs/design/02-domain.md)): nơi ghi tự tính, vì catalog không đọc nội dung recipe; đọc lại ở `Photo.edited`. `unmarked_recipes()` + `mark_recipes(…)` tính bổ sung cho recipe lưu trước khi có dấu này |
| Thiết lập dự án | `setting::<T>(key)`, `set_setting(key, &value)`: khoá → JSON, tầng app định nghĩa khoá (vd. `sidecar.autoWrite`) |
| Phân tích AI | `save_analyses(&[NewAnalysis])` (thêm/thay theo `(ảnh, kind, model_ref)`), `analyses(id)`, `analyses_of_kind(kind, model_ref)`, `photos_missing_analysis(keys, filter)`, `analysis_progress(keys, filter)`, `erase_analyses(kind)` (ghi đè nội dung cũ); kết quả hợp lệ khi `input_hash` = `file_hash` |
| AI Culling | `replace_culling(bursts, scores, scorer_ref)` (thay toàn bộ + áp cờ, một giao dịch; không đè quyết định của người dùng), `clear_ai_flags()`, `scores()`, `burst_photos(id)`; lọc lưới bằng `PhotoFilter { min_score, collapse_bursts }` |
| Bộ sưu tập | `collections()` (kèm số ảnh), `create_collection(name, ids)` (tên duy nhất), `add_to_collection`, `remove_from_collection`, `delete_collection` (ảnh giữ nguyên); lọc lưới bằng `PhotoFilter { collection_id }` |
| Thân máy | `cameras()`, `set_camera_clocks(&[(CameraId, giây)])`: `capture_time` là giờ đã chỉnh, giờ trong file = `capture_time - clock_offset_s` |
| Soát lỗi trước khi giao | `delivery_exceptions()`, `add_delivery_exceptions(items)`, `clear_delivery_exceptions()`: các mục đã đánh dấu "cố ý" (`DeliveryException`) |
| Phần lễ | `photo_ceremonies()`, `set_photo_ceremony(ids, Some(id) \| None)`: nhãn theo ảnh; danh sách phần nằm ở thiết lập dự án |
| Smart Normalize | `scenes()` (cảnh kèm ảnh, theo thứ tự chụp), `scene_members(id)` (ảnh cùng cảnh, trừ ảnh đã loại), `replace_scenes(remove, put, recipes, label, merge_within)`: mọi thay đổi về cảnh cùng recipe của ảnh trong một giao dịch |
| Job (lưu trữ cho `pa-jobs`) | `enqueue_job(s)` (idempotent theo khoá; `with_rerun_done` để chạy lại job đã xong), `claim_job(class, kinds)` (nguyên tử), `complete_job`, `fail_job(id, err, retry_at)`, `release_job`, `cancel_job`, `requeue_interrupted_jobs`, `job`, `list_jobs`, `job_counts`, `count_queued_jobs`, `prune_jobs` |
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
| `migrations/0007_scenes.sql` | bảng `scene`, `scene_photo` (Smart Normalize) |
| `migrations/0008_collections.sql` | bảng `collection`, `collection_photo` (bộ sưu tập ảnh có tên) |
| `migrations/0009_delivery_exceptions.sql` | bảng `delivery_exception` (mục soát lỗi đã đánh dấu "cố ý") |
| `migrations/0011_camera_clock.sql` | cột `photo.clock_offset_s`: độ lệch giờ của thân máy, đã cộng sẵn vào `capture_time` |
| `migrations/0010_body_serial.sql` | cột `photo.body_serial` (serial thân máy; NULL = chưa đọc), lấy lại từ số đo màu đã có |
| `migrations/0012_photo_ceremony.sql` | bảng `photo_ceremony` (phần lễ của từng ảnh) |
| `migrations/0013_recipe_edited.sql` | cột `edit_recipe.edited`: người dùng đã chỉnh ảnh hay chưa (NULL = lưu trước khi có cột này) |
| `src/lib.rs` | public API, tài liệu tổng quan |
| `src/catalog.rs` | `Catalog`, `CatalogPaths`, mở/tạo, dự án, thư mục nguồn |
| `src/photos.rs` | nhập, liệt kê/lọc/đếm, cờ/sao/nhãn |
| `src/recipes.rs` | recipe, lưu theo lô, dấu "đã chỉnh", lịch sử chỉnh, ảnh chưa có recipe |
| `src/settings.rs` | thiết lập theo dự án (`project_setting`) |
| `src/analysis.rs` | kết quả phân tích AI (`analysis`), ảnh còn thiếu, tiến độ |
| `src/culling.rs` | nhóm burst, điểm chất lượng, áp đề xuất vào cờ |
| `src/scenes.rs` | cảnh của Smart Normalize, ghi cùng recipe trong một giao dịch |
| `src/collections.rs` | bộ sưu tập: tạo, thêm/bỏ ảnh, xoá |
| `src/cameras.rs` | thân máy trong dự án, chỉnh lệch giờ từng máy |
| `src/ceremonies.rs` | phần lễ của từng ảnh: đọc, đặt, bỏ |
| `src/delivery.rs` | ngoại lệ của bước soát lỗi trước khi giao: đọc, thêm, xoá hết |
| `src/jobs.rs` | bảng `job` và `job_group`: thêm/nhận/kết thúc/huỷ job, nhóm job, phục hồi sau crash; kiểu `Job`, `NewJob`, `JobStatus`, `ResourceClass`, `JobGroup`, `JobGroupCounts` |
| `src/model.rs` | kiểu domain (`Photo`, `NewPhoto`, `Flag`, `PhotoFilter`, `StoredRecipe`…), `Serialize` camelCase cho UI |
| `src/error.rs` | `CatalogError` |
| `tests/catalog.rs` | test trên SQLite thật trong thư mục tạm có dấu tiếng Việt |
| `tests/culling.rs` | test culling: bất biến cờ người dùng, thu gọn nhóm, lọc điểm, nhập lại |
| `tests/scenes.rs` | test cảnh: ghi/đọc, thay thế nguyên tử, chuyển ảnh giữa các cảnh, gộp lịch sử |
| `tests/cameras.rs` | test chỉnh lệch giờ: thứ tự ảnh, nhập lại, đọc serial sau |
| `tests/ceremonies.rs` | test nhãn phần lễ của ảnh |
| `tests/delivery.rs` | test ngoại lệ của bước soát lỗi trước khi giao |
| `tests/collections.rs` | test vòng đời bộ sưu tập và lọc lưới theo bộ sưu tập |
| `tests/jobs.rs` | test bảng `job`: idempotent, ưu tiên, backoff, phục hồi sau crash |

## Quy ước schema

- Thời gian: Unix ms; riêng `capture_time` là Unix giây theo giờ máy ảnh.
- Enum lưu `TEXT` có `CHECK` (đọc được khi gỡ lỗi).
- **Không sửa migration đã phát hành**; đổi schema bằng file mới `000N_*.sql`.

```powershell
cargo test -p pa-catalog
```

**Phụ thuộc:** `sqlx` 0.9 (SQLite đóng gói sẵn, không cần cài), `serde`, `serde_json`, `thiserror`. **Được dùng bởi:** `pa-jobs`, `pa-desktop`.
