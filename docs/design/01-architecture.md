# Moc Studio — Kiến trúc

> Cấu trúc hệ thống. Chỉ thiết kế, chưa có code.
> Đặc tả thuật toán, thứ tự toán màu và registry model: [05-pipeline-spec.md](./05-pipeline-spec.md).

## System context

Moc Studio là một **ứng dụng desktop local-first**. Mọi việc nặng (giải mã RAW, AI, render) chạy trên máy người dùng. Cloud chỉ làm ba việc nhẹ: xác thực license, phát hành preset/model pack/bản cập nhật, và (tuỳ chọn, sau MVP) làm proxy Generative Fill. Ảnh của khách hàng **không bao giờ rời máy**, trừ khi người dùng chủ động gọi một tính năng cloud và đã đồng ý.

```text
             ┌────────────────────────── Máy người dùng ─────────────────────────────┐
 Photographer│  ┌──────────────┐   invoke/events   ┌───────────────────────────────┐ │
 ───────────►│  │ UI (React,   │◄─────────────────►│ Rust core (Tauri)             │ │
             │  │ WebGL2)      │  pa:// + frames   │ catalog · raw · jobs · render │ │
             │  └──────────────┘◄──── (binary) ────┤ license · updater             │ │
             │                                     └──────┬────────────┬───────────┘ │
             │                     stdio/IPC (msgpack) ▲  │            │ đọc/ghi     │
             │                                     ┌───┴──▼──────┐  ┌──▼──────────┐  │
             │                                     │ pa-ai-worker│  │ Ổ đĩa:      │  │
             │                                     │ ONNX Runtime│  │ RAW gốc(RO) │  │
             │                                     │ DML/CoreML  │  │ catalog.db  │  │
             │                                     └─────────────┘  │ cache/      │  │
             │                                                      │ export/     │  │
             └───────────────────────────┬──────────────────────────┴─────────────┴──┘
                                         │ HTTPS (license, manifest, tải gói)
                         ┌───────────────▼─────────────────┐     ┌─────────────────────┐
                         │ Cloud API (NestJS + Postgres)   │────►│ Cloudflare R2 + CDN │
                         │ license · preset · update       │     │ bộ cài, model, LUT  │
                         └───────────────┬─────────────────┘     └─────────────────────┘
                                         │ (sau MVP) proxy có tính credit
                                         ▼
                              Fal.ai / Replicate (Generative Fill)
```

**Tác nhân bên ngoài:** photographer/editor · nhà cung cấp thanh toán (TBD) · Cloudflare R2 · nhà cung cấp GPU cloud (sau MVP) · Framory (sau MVP).

## Runnable units / components

### Desktop shell — `apps/desktop` (Tauri v2 app)
- **Trách nhiệm:** cửa sổ, menu, phím tắt, vòng đời app. Chứa UI React và Rust core trong cùng một tiến trình.
- **Tech:** Tauri v2, WebView2 (Windows) / WKWebView (macOS).
- **Talks to:** `pa-ai-worker` (sinh tiến trình con), Cloud API, hệ thống file.
- **Exposes:** UI. Không mở cổng mạng nào.

### UI — `apps/desktop/src` (web app chạy trong webview)
- **Trách nhiệm:** lưới ảnh ảo hoá (hàng nghìn ô), màn so sánh burst, Develop với canvas WebGL2, histogram, panel preset, hàng đợi job, cài đặt.
- **Tech:** React + TypeScript + Tailwind, React Query (gọi tới Rust như một "server" qua `invoke`), Zustand (state cục bộ theo module), `@photo-auto/gl-pipeline` (WebGL2 + GLSL).
- **Talks to:** Rust core qua `invoke` (lệnh), `event` (tiến độ job), custom protocol `pa://` (ảnh nhỏ: thumbnail, preview JPEG), kênh khung ảnh lớn (texture f16) theo [ADR-09](#adr-09--truyền-ảnh-ui--core-pa-cho-ảnh-nhỏ-kênh-khung-ảnh-riêng-cho-ảnh-lớn).
- **Exposes:** giao diện người dùng.

### Rust core — `apps/desktop/src-tauri` + `crates/*` (thư viện trong tiến trình chính)
- **Trách nhiệm:**
  - `pa-match`: tìm ảnh gốc từ ảnh khách gửi bằng căn khớp và chấm điểm giống (tính toán thuần).
  - `pa-culling`: gom burst, chấm điểm, đề xuất Pick/Reject từ kết quả phân tích (tính toán thuần).
  - `pa-retouch`: dựng bản đồ làm mịn da từ ảnh làm việc và vùng da AI tìm; dựng miếng vá xoá vật thể từ nét cọ và kết quả LaMa; dựng miếng vá bóp eo từ đường eo, mask người và nền do LaMa dựng (tính toán thuần).
  - `pa-normalize`: đo màu và da trên ảnh 512 px, chia cụm cảnh, tính EV/WB cho từng ảnh (tính toán thuần, ADR-07).
  - `pa-catalog`: SQLite catalog (dự án, ảnh, recipe, nhóm, điểm, job), migration.
  - `pa-raw`: FFI tới LibRaw: đọc EXIF, embedded JPEG, giải mã half-size/full-size.
  - `pa-color`: đặc tả toán màu + bản cài đặt CPU (SIMD) dùng cho xuất file và golden test.
  - `pa-render`: dựng ảnh xuất từ RAW + EditRecipe (CPU, sau này thêm wgpu), libvips để resize/ICC/encode.
  - `pa-jobs`: hàng đợi job bền vững (lưu trong SQLite), scheduler theo lớp tài nguyên (IO / CPU / GPU), huỷ, tạm dừng, chạy tiếp sau crash.
  - `pa-license`: kiểm tra token license đã ký, HWID, thời gian ân hạn offline.
  - Updater: plugin updater của Tauri, manifest đã ký.
- **Tech:** Rust (tokio, rayon, sqlx, `libraw-sys`/bindgen, `libvips`, `fast_image_resize`, `zstd`).
- **Talks to:** SQLite, hệ thống file, `pa-ai-worker`, Cloud API.
- **Exposes:** lệnh Tauri (`#[tauri::command]`), event, handler cho `pa://`, kênh khung ảnh lớn (SharedBuffer trên Windows, xem ADR-09).

### AI worker — `crates/pa-ai-worker` (tiến trình con)
- **Trách nhiệm:** nạp model ONNX, chạy inference theo lô (phát hiện mặt, landmark, embedding, pose, matting, segmentation da, LaMa). Trả kết quả có cấu trúc (vector, bbox, landmark) hoặc mask (ghi vào file cache, chỉ trả đường dẫn).
- **Tech:** Rust + `ort` (ONNX Runtime). Chọn EP lúc khởi động: GPU rời qua DirectML → CPU trên Windows (CUDA là gói tải thêm ở giai đoạn sau, xem ADR-02); CoreML → CPU trên macOS. GPU tích hợp không dùng mặc định cho AI (D4, xem ADR-02).
- **Talks to:** Rust core qua stdin/stdout (khung độ dài + MessagePack). Dữ liệu ảnh truyền qua file tạm hoặc shared memory, không đi qua pipe.
- **Exposes:** giao thức RPC nội bộ: `load_model`, `infer_batch`, `unload`, `health`.
- **Vì sao tách tiến trình:** lỗi driver GPU hoặc tràn VRAM chỉ làm sập worker, không sập app. Core tự khởi động lại worker và thử lại job với EP=CPU. VRAM cũng được giải phóng sạch khi worker thoát.
- **Chia crate (2026-12-20):** `crates/pa-ai` (thư viện cho tiến trình chính, không link `ort`) chứa giao thức (khung `u32 LE` + MessagePack, tối đa 64 MiB), `auto_plan` và `Supervisor`. `crates/pa-ai-worker` (binary) chứa `ort` và liệt kê DXGI. Supervisor chạy `pa-ai-worker --probe` để lấy danh sách GPU, lập kế hoạch EP rồi sinh `pa-ai-worker --ep dml:N`. Mỗi yêu cầu có hạn giờ (mở model 120 s, suy luận 30 s); quá hạn coi như sập cứng.

### Cloud API — `apps/cloud-api` (service)
- **Trách nhiệm:** kích hoạt/huỷ kích hoạt license theo thiết bị, cấp token license đã ký (Ed25519), phát manifest cập nhật và model pack, phân phối preset của studio (sau MVP), webhook thanh toán.
- **Tech:** NestJS (theo modular-backend: modules + Clean layers, Drizzle), PostgreSQL, R2 (URL tải có chữ ký).
- **Talks to:** PostgreSQL, R2, nhà cung cấp thanh toán (webhook), email giao dịch.
- **Exposes:** HTTPS REST `/v1/licenses/*`, `/v1/updates/*`, `/v1/packs/*`, `/v1/presets/*`.

### Admin web — `apps/admin-web` (TBD)
- **Trách nhiệm:** tra cứu license, reset thiết bị, cấp license thủ công.
- **Ghi chú:** có thể bỏ nếu dùng dịch vụ license/thanh toán có sẵn trang quản trị.

## Frontend module map (if applicable)

> Phân rã ở mức thiết kế, theo chuẩn modular (`app/` → `modules/` → `core/`, phụ thuộc một chiều).

- **Các module (`modules/*`):**
  | Module | Nội dung |
  |---|---|
  | `library` | nhập thư mục, cây thư mục/dự án, lưới ảnh ảo hoá, bộ lọc (cờ, sao, điểm), metadata |
  | `culling` | cụm burst, màn so sánh 2–4 tấm, điểm nét/mắt, tự Pick, phím tắt P/X/1–5 |
  | `develop` | canvas, thanh trượt, tone curve, HSL, histogram, trước/sau, chỉnh cùng lúc một nhóm ảnh |
  | `batch-edit` | mang chỉnh sửa hoặc preset sang nhiều ảnh một lượt, chọn phần mang theo, hoàn tác cả lượt |
  | `edited-photo` | một ảnh theo đúng chỉnh sửa của nó, cho lưới và ảnh xem lớn của Thư viện, màn Soát lỗi, dải ảnh; đọc recipe và LUT |
  | `presets` | thư viện preset (LUT + tham số), nhập `.cube`, preset của studio |
  | `normalize` | màn Cảnh: xem và duyệt cụm cảnh, chỉnh / khoá / tách / gộp cụm, mục tiêu chung và độ mạnh chuẩn hoá |
  | `retouch` *(sau MVP)* | cọ mask, xoá vật thể, da, hình thể |
  | `export` | profile xuất, hàng đợi, đổi tên file, watermark (TBD) |
  | `jobs` | trung tâm tiến độ job nền, huỷ/tạm dừng |
  | `account` | license, kích hoạt, cập nhật |
  | `settings` | GPU/EP, thư mục cache, dung lượng cache, ngôn ngữ |
- **Primitive trung lập domain (`core/`):** `ui` (design system), `ipc` (bọc `invoke`/`listen`/`pa://` có kiểu, và `loadFrame(key)` che giấu cách truyền khung ảnh lớn theo nền tảng), `gl` (dùng lại `@photo-auto/gl-pipeline`), `virtual-grid`, `hotkeys`, `i18n`, `config`, `lib`.
- **Entity có thể dùng chung:** `Photo` (library, culling, develop, export) và `EditRecipe` (develop, presets, normalize, export) được ≥ 3 module dùng. Đây là tín hiệu sớm cho một lớp `entities`. Đề xuất: lúc đầu đặt type ở `@photo-auto/shared-types` (sinh từ Rust), **chưa** tạo lớp `entities` cho tới khi có logic dùng chung thật.
- **Ghép module (route layer):**
  - `/library` = library + jobs (badge)
  - `/cull/:projectId` = culling + library (filmstrip)
  - `/normalize` = normalize
  - `/develop/:photoId` = develop + presets + normalize + library (filmstrip)
  - `/export` = export + jobs

## Data & storage

- **Kho dữ liệu:**
  | Nơi | Nội dung | Ghi chú |
  |---|---|---|
  | Thư mục RAW gốc | file RAW/JPEG của người dùng | **chỉ đọc**, không bao giờ ghi |
  | `catalog.db` (SQLite, WAL) | dự án, ảnh, EXIF đã parse, cờ/sao, điểm AI, embedding (BLOB f16), cụm, EditRecipe (JSON + version), job, profile xuất | một catalog cho mỗi dự án (job chụp), dễ sao lưu và chuyển máy. Kèm **một DB toàn cục nhỏ** (`global.db` trong thư mục app) cho preset, cài đặt, danh sách dự án gần đây (chốt 2026-12-12) |
  | `<catalog>/cache/thumbs` | thumbnail 320 px WebP | sinh lúc nhập |
  | `<catalog>/cache/previews` | preview 2048 px từ embedded JPEG | cho lưới/culling |
  | `<catalog>/cache/develop` | ảnh làm việc half-size, linear, f16, không nén (~48 MB với máy 24 MP) | LRU theo lần mở cuối: tối đa 20 GB và không quá nửa chỗ ổ đĩa còn dành được cho nó |
  | `<catalog>/cache/normalize` | ảnh đo 512 px, linear, RGB9E5 | ~0,7 MB mỗi ảnh; xoá thì lần Cân sau đo lại |
  | `<catalog>/masks` | mask AI và mask cọ (PNG 8-bit / RLE) | tham chiếu từ EditRecipe theo hash |
  | `<catalog>/luts` | LUT sáng tạo `.cube`, tên file `<sha256>.cube` | chép vào lúc chọn LUT; `lut_ref.hash` = `sha256:<hex>`. Preview và xuất đều đọc từ đây, không phụ thuộc file gốc |
  | `<ảnh>.pa.json` cạnh ảnh gốc | bản sao EditRecipe | bật/tắt theo dự án (ADR-04). Ghi nguyên tử. Dùng khi khôi phục catalog |
  | `%APPDATA%/…/models` | model pack ONNX | dùng chung cho các catalog |
  | PostgreSQL (cloud) | tài khoản, license, thiết bị, kích hoạt, preset studio, bản phát hành | |
  | R2 | bộ cài, model pack, preset, manifest | URL có chữ ký |
- **Sở hữu:** Rust core là nơi duy nhất ghi `catalog.db` và cache. UI chỉ đọc qua lệnh. Worker chỉ ghi vào thư mục mask/tạm do core cấp.
- **Luồng dữ liệu (tổng quát):**
  1. *Nhập:* quét → EXIF + embedded JPEG → thumbnail/preview → ghi bản ghi `Photo`.
  2. *Phân tích:* job AI đọc preview → worker → điểm/embedding/landmark → catalog.
  3. *Develop:* core giải mã half-size → cache f16 → UI nhận qua kênh khung ảnh (ADR-09) thành float texture → shader áp EditRecipe → canvas.
  4. *Xuất:* core giải mã full-size → `pa-color` áp EditRecipe → ops AI (mask) → libvips resize/ICC/encode → file đích.

## Integrations

| Hệ thống ngoài | Chiều | Giao thức / xác thực | Ghi chú |
|---|---|---|---|
| Cloud API của mình | out | HTTPS REST, token license ký Ed25519 + device ID | app vẫn chạy khi offline trong thời gian ân hạn |
| Cloudflare R2 / CDN | out | HTTPS, URL có chữ ký | bộ cài, model pack (kiểm SHA-256), preset |
| Tauri Updater | out | manifest JSON ký bằng minisign | khoá ký giữ offline |
| Nhà cung cấp thanh toán (TBD) | in (webhook) | HMAC webhook | Paddle / Lemon Squeezy (quốc tế, lo cả VAT) · VNPay/MoMo/chuyển khoản (VN) |
| Fal.ai / Replicate *(sau MVP)* | out qua proxy cloud | API key nằm ở server, không ở client | tính credit, gửi ảnh cắt nhỏ, cần đồng ý rõ ràng |
| Framory *(sau MVP)* | out | OAuth / API token | đẩy ảnh đã xuất vào section của project |

## Cross-cutting concerns

- **AuthN/AuthZ:**
  - Desktop: không có tài khoản người dùng trong app. Chỉ có license key → token license (JWT/PASETO ký Ed25519, chứa `license_id`, `device_hash`, `features`, `exp`). Token được kiểm offline bằng public key nhúng trong app. Gia hạn trực tuyến mỗi 7 ngày, ân hạn offline 14–30 ngày (TBD).
  - Cloud: API key cho admin, rate limit endpoint kích hoạt.
- **Bảo mật & bí mật:**
  - Không nhúng secret của bên thứ ba vào client.
  - Khoá ký updater và khoá ký license giữ offline (hoặc trong KMS).
  - Chống crack ở mức **hợp lý**: kiểm token ở nhiều điểm, ràng buộc HWID "mềm" (cho đổi máy N lần/năm). Không đầu tư vào obfuscation nặng: tốn công và dễ gây báo nhầm antivirus.
  - Quyền riêng tư: ảnh khách không lên mạng. Telemetry tắt mặc định (opt-in), chỉ gửi sự kiện ẩn danh và crash report đã lọc đường dẫn.
- **Observability:**
  - Desktop: `tracing` ghi log xoay vòng vào thư mục app. Lệnh "Xuất gói chẩn đoán" (log + thông tin GPU/EP + phiên bản model, không kèm ảnh). Crash report qua Sentry (opt-in).
  - Cloud: log có cấu trúc, healthcheck, uptime monitor.
- **Xử lý lỗi & khả năng phục hồi:**
  - Job idempotent theo khoá `(photo_id, op, input_hash, model_version)`. Có kết quả rồi thì bỏ qua.
  - Job ghi trạng thái vào SQLite, chạy tiếp sau khi app crash.
  - Worker AI sập → khởi động lại với backoff. Sập 2 lần liên tiếp trên cùng một ảnh → đánh dấu lỗi ảnh đó, chạy tiếp lô. EP GPU lỗi → hạ xuống CPU và báo người dùng.
  - Xuất file: ghi `*.tmp` rồi rename. Không bao giờ ghi đè file đích nếu chưa được cho phép.
  - File RAW không đọc được / camera chưa hỗ trợ → vẫn nhập bằng embedded JPEG, gắn nhãn "chưa hỗ trợ develop".
  - **Đường dẫn Unicode trên Windows:** mọi thao tác mở file (LibRaw, libvips, SQLite) phải dùng API UTF-16/wide (`libraw_open_wfile`, …). API `char*` ANSI của LibRaw lỗi với tên thư mục có dấu tiếng Việt (đã xác nhận 2026-12-13). Bộ test RAW phải có ít nhất một đường dẫn có dấu.
- **Cấu hình & môi trường:**
  - Desktop: kênh `stable` / `beta` (manifest updater riêng). Feature flag lấy từ claim `features` trong token license (vd. `retouch`, `genfill`).
  - Cloud: `dev` / `prod`, cấu hình qua biến môi trường.
- **Hiệu năng (ngân sách mục tiêu; xác minh ở Phase 0):**
  | Thao tác | Mục tiêu | Máy tham chiếu |
  |---|---|---|
  | Nhập + thumbnail | ≥ 30 ảnh/giây | SSD NVMe, 8 nhân |
  | Phân tích culling | ≥ 10 ảnh/giây | RTX 3050 / M1 |
  | Mở ảnh vào Develop (cache nóng) | < 150 ms | |
  | Mở ảnh vào Develop (cache nguội) | < 1,2 s | ảnh 45 MP |
  | Kéo thanh trượt | ≥ 50 fps ở canvas 2560 px | |
  | Xuất JPEG full-size, không AI | ≥ 1 ảnh/giây | 45 MP, 8 nhân |
  | Bộ nhớ khi nhập 5.000 ảnh | < 2 GB RSS | |
 
  > Đo spike D1 (2026-12-13, i5-10300H 4 nhân, Sony 24 MP): preview nhúng 0,8 ms; nhập 128 ảnh/s; half-size P95 526 ms (≈ 0,98 s @45 MP); **giải mã full-size bằng `dcraw_process` + AHD chỉ ~0,54 ảnh/s @45 MP → không đạt** nếu giữ nguyên. Hướng xử lý: LibRaw chỉ unpack + demosaic, phần màu do `pa-color` làm song song; demosaic PPG nhanh gấp ~3,4× AHD. Chi tiết: [spikes/raw-decode](../../spikes/raw-decode/README.md). **Lần 2, 16 dòng máy:** đọc được 25/25 file; nhập đạt 59,7 ảnh/s khi chọn ảnh nhúng nhỏ nhất đủ dùng (16,7 ảnh/s nếu decode ảnh nhúng full-size); `unpack` đơn luồng của RAF/NEF/CR2 nén đã tốn 0,95–3,35 s → mở Develop cache nguội và xuất full-size không đạt nếu dùng nguyên LibRaw. Hướng xử lý (chờ duyệt): hiện ảnh nhúng trước rồi giải mã RAW nền; tạo sẵn ảnh làm việc bằng job nền; demosaic tự viết chạy song song; LibRaw build OpenMP.

## Key technical decisions (ADR-lite)

### ADR-01 · Tauri v2 thay vì Electron
- **Decision:** giữ Tauri v2 như bản gốc.
- **Why:** bộ cài nhỏ, tốn ít RAM. Core viết bằng Rust nên gọi thẳng LibRaw/ONNX được, không cần thêm lớp Node native addon.
- **Alternatives considered:** Electron (nặng, nhưng Chromium đồng nhất trên mọi OS). Native Qt/egui (UI phức tạp tốn công hơn). Chấp nhận rủi ro khác biệt WebView2 và WKWebView, test cả hai trong CI.

### ADR-02 · AI inference bằng Rust + `ort` trong tiến trình riêng, bỏ Python sidecar *(đảo quyết định gốc)*
- **Decision:** mọi model được export sang ONNX từ trước. Inference chạy trong `pa-ai-worker` (Rust). Python chỉ nằm trong `tools/model-export` để export/quantize/tạo golden data.
- **Why:** gói Python (onnxruntime + opencv + mediapipe + numpy) qua PyInstaller/Nuitka thường thêm vài trăm MB, khởi động chậm, hay bị antivirus báo nhầm, và phải đóng gói riêng cho từng OS/kiến trúc. Mọi model trong danh sách đều export ONNX được. Tiền/hậu xử lý (resize, normalize, NMS, warp) viết bằng Rust không khó. Tách tiến trình vẫn giữ được ưu điểm cách ly lỗi của sidecar.
- **Alternatives considered:** Python sidecar (prototype nhanh hơn, nhưng phân phối khó). Inference ngay trong tiến trình chính (crash GPU sẽ kéo sập app). MediaPipe bản C++ (build phức tạp).
- **Hệ quả:** prototype thuật toán vẫn làm trong Jupyter. Khi chốt thì port sang Rust, kiểm bằng golden output (sai lệch tensor < 1e-3).
- **Bổ sung sau spike D4 (2026-12-13, i5-10300H + GTX 1650 Ti + Intel UHD):**
  - **Cách ly tiến trình là bắt buộc, không chỉ là "nên có".** DirectML trên Intel UHD abort cả tiến trình bằng lỗi native trong driver (`LLVM ERROR: SPIRV internal error`, 3/3 lần). Rust không bắt được lỗi này; chỉ tiến trình con chết, tiến trình cha vẫn sống.
  - Có hai loại lỗi EP. *Lỗi mềm* (thiếu thiết bị, thiếu EP): ORT trả lỗi khi mở session, mở lại trên CPU ngay trong worker. *Lỗi cứng* (driver sập): supervisor khởi động lại worker với EP kế tiếp và xếp lại job dở.
  - **Chọn EP:** liệt kê adapter DXGI, ưu tiên GPU rời (DXGI #0 trên laptop Optimus là Intel), bỏ qua Microsoft Basic Render Driver. GPU tích hợp không dùng mặc định cho AI. Lần đầu chạy, probe EP trong tiến trình con với 1 ảnh mẫu so golden; sập hoặc lệch thì đưa `adapter + driver version` vào danh sách chặn.
  - **Số đo:** DirectML GTX 1650 Ti khớp CPU (max |Δ| 2e-5). Pipeline YuNet + CLIP ViT-B/32 (model thử ở spike, đã thay bằng MobileNetV3 ngày 2026-12-24, xem [05 §8](./05-pipeline-spec.md)): 25,5 ảnh/s (GPU rời), 14,4 ảnh/s (chỉ CPU), đạt ngân sách ≥ 10 ảnh/s ngay trên máy dev. Tiền xử lý (resize) là nút cổ chai, phải chạy song song và pipeline với suy luận. Với DirectML, CLIP batch 1 nhanh hơn batch 8. Session mở một lần và giữ lại (DirectML mất 0,3–1,3 s để mở).
  - **CUDA hoãn lại.** CUDA EP cần CUDA 13 runtime + cuDNN 9 (~1–1,5 GB DLL), không có sẵn trong driver. MVP chỉ đóng gói DirectML (18 MB) + CPU. CUDA được đánh giá lại khi có model nặng (matting, inpainting), dưới dạng gói tải thêm cho máy NVIDIA, giống cách phân phối model retouch.
  - Chi tiết: [spikes/ort-ep](../../spikes/ort-ep/README.md).
- **Bổ sung khi cài đặt (2026-12-20, `pa-ai` + `pa-ai-worker`):** khi worker sập (thoát bất thường, pipe đứt, quá hạn), supervisor ghi lại EP, mã thoát và dòng cuối stderr; chặn adapter theo khoá `vendor:device:tên`; sinh worker với EP kế tiếp; nạp lại các model đã mở rồi chạy lại yêu cầu dở. Sập ngay trên CPU thì trả lỗi cho job; yêu cầu sau sinh worker CPU mới. Danh sách chặn do app lưu giữa các lần chạy (chưa thêm khoá driver version; probe so golden lúc chạy lần đầu vẫn còn làm).

### ADR-03 · Một đặc tả màu, hai bản cài đặt, kiểm thử tương đương
- **Decision:** `pa-color` định nghĩa thứ tự và công thức từng phép (xem [05 §2](./05-pipeline-spec.md#2-pipeline-màu-color-pipeline)). Preview dùng GLSL (WebGL2, float texture). Xuất file dùng Rust CPU (SIMD + rayon), giai đoạn sau có thể chuyển sang wgpu compute. CI chạy bộ golden image: ΔE2000 trung bình ≤ 0,5 và P99 ≤ 1,5 giữa preview (đọc lại bằng headless WebGL) và bản xuất.
- **Bổ sung sau spike D3 (2026-12-13): bước 7–10 nướng thành một LUT 3D.**
  - Tone curve, HSL, vibrance/saturation và creative LUT chỉ phụ thuộc vào giá trị display, nên `pa-color` **định nghĩa** chúng là một LUT 3D 65³, tra bằng nội suy tứ diện. Preview và export dùng **cùng** cách này.
  - Khi một tham số của bước 7–10 đổi thì nướng lại LUT: GPU ~1,4 ms; CPU dùng rayon. Mỗi điểm ảnh chỉ còn tính bước 2–6 và tra LUT một lần.
  - **Số đo D3** (40 ảnh × 13 recipe, Intel UHD):
    - GLSL khớp Rust: ΔE TB 0,0011, P99 0,003, max 0,07.
    - Kéo thanh trượt với preset nặng ở 2560 px: từ 46 fps (tính trực tiếp, không đạt) lên **60 fps** (9,4 ms/khung).
    - Sai số của chính LUT 65³ so với tính trực tiếp: ΔE TB 0,019, P99 0,31, max 2,3 (chỉ vài điểm ảnh ở recipe cực đoan). Sai số này là một phần của đặc tả, không phải độ lệch giữa hai engine.
  - Hệ quả: cần golden test "nướng vs tính trực tiếp" để kích thước LUT không bị giảm âm thầm. Có thể tăng lên 97³ nếu người dùng thấy dải màu (banding) ở HSL.
  - Chi tiết: [spikes/color-equivalence](../../spikes/color-equivalence/README.md).
- **Bổ sung (2026-12-24): engine màu 2, ảnh mặc định sáng như JPEG của máy.** Trước đó ảnh vừa mở tối hơn JPEG của máy khoảng 1,8 EV.
  - Mỗi ảnh có một **nền phơi sáng** đo từ JPEG nhúng, và đường cong tone map mới có điểm trắng bằng mức cảm biến bão hoà. Công thức và số đo: [05 §2](./05-pipeline-spec.md#2-pipeline-màu-color-pipeline).
  - Hai engine cùng tồn tại, chọn theo `engine_version` của recipe; golden test phủ cả hai (32 ca). Recipe cũ ra đúng từng điểm ảnh như trước. Dự án cũ chỉ đổi khi người dùng bấm chuyển, và chuyển cả dự án một lần.
  - *Phương án khác:* tra bảng theo dòng máy (sai với ISO mở rộng và chế độ chừa sáng, máy mới phải chờ cập nhật); ép ảnh khớp hẳn JPEG bằng đường cong đo riêng từng ảnh (Phơi sáng và Contrast mất nghĩa ổn định giữa các ảnh).
- **Why:** bản gốc dùng WebGL cho preview và libvips cho xuất. Libvips không có các phép kiểu Lightroom (tone curve tham số, HSL, highlights/shadows cục bộ, 3D LUT tứ diện), nên hai engine sẽ cho ra hai màu khác nhau. Lệch giữa màn hình và file xuất là lỗi tệ nhất với photographer.
- **Alternatives considered:** render preview bằng Rust/wgpu rồi stream frame lên webview (độ trễ IPC, khó đạt 50 fps). Chỉ dùng WGSL qua WebGPU trong webview (WebGPU trên WKWebView/WebView2 chưa đủ ổn định để làm nền tảng; xem lại năm 2027).

### ADR-04 · SQLite là nguồn sự thật, JSON sidecar chỉ là bản sao
- **Decision:** EditRecipe nằm trong catalog. Nếu bật, ghi kèm `<file>.pa.json` (ghi nguyên tử, có `schema_version`, `engine_version`). Lúc nhập, nếu thấy `.pa.json` thì hỏi có khôi phục không.
  - **Cài đặt (2026-12-20):** bật/tắt theo **dự án** (bảng `project_setting` trong `catalog.db`, khoá `sidecar.autoWrite`, mặc định tắt), vì sidecar ghi vào thư mục nguồn của chính dự án đó. Khi bật, mỗi lần lưu recipe (chỉnh tay, áp preset hàng loạt) ghi lại sidecar; lỗi ghi (thẻ nhớ chỉ đọc) chỉ log, không làm hỏng việc lưu. Nút ghi tay trên toolbar Develop vẫn có.
  - **Khôi phục:** sau mỗi lần nhập xong, Thư viện hỏi khôi phục cho các ảnh **chưa có recipe** trong catalog mà có sidecar đọc được. Ảnh đã có recipe không bao giờ bị sidecar ghi đè (catalog thắng), nên không có xung đột hai chiều. Recipe khôi phục giữ `schema_version`/`engine_version` của sidecar; sidecar của bản app mới hơn bị bỏ qua. Code: `apps/desktop/src-tauri/src/sidecar.rs`.
- **Why:** bản gốc lưu cả hai nơi mà không nói bên nào thắng khi lệch nhau. Một nguồn duy nhất tránh xung đột. Sidecar vẫn giữ lợi ích di động/sao lưu. Mask lưu thành file riêng vì nhét vào JSON thì quá nặng.

### ADR-05 · Không gian màu làm việc
- **Decision:** từ demosaic tới tone mapping: **scene-referred, tuyến tính, gam Rec.2020, float**. Sau tone mapping: display-referred, primaries Rec.709, hàm truyền **gamma 2.4** (BT.1886). Tone Curve, HSL, Vibrance và 3D LUT sáng tạo (`.cube`) đều áp trên không gian này (đúng với giả định của đa số LUT thương mại cho video/ảnh). Chỉ ở bước cuối mới chuyển sang OETF của đích. Xuất: sRGB (mặc định), Adobe RGB, Display P3 kèm ICC. Chi tiết: [05 §2](./05-pipeline-spec.md#2-pipeline-màu-color-pipeline).
- **Why:** phơi sáng và WB chỉ đúng vật lý trên dữ liệu tuyến tính. LUT bán trên thị trường thường được làm cho đầu vào display-referred.
- **TBD:** hỗ trợ LUT dạng log (input space khai báo trong metadata preset).

### ADR-06 · Vai trò của LibRaw, libvips, OpenCV
- **Decision:** LibRaw (build **OpenMP**): **chỉ `unpack`** dữ liệu RAW; demosaic tự viết bằng Rust (ADR-12). Libvips: resize chất lượng cao, chuyển ICC, encode JPEG (mozjpeg)/TIFF, ghi EXIF/XMP. **Không dùng OpenCV** trong app. Phép hình học (warp, TPS, blur) tự viết hoặc dùng crate Rust nhỏ, để tránh kéo theo dependency C++ lớn.
- **Why:** giảm kích thước và độ phức tạp khi build đa nền tảng.

### ADR-07 · Smart Normalize theo cụm cảnh
- **Decision:** gom ảnh theo (khoảng thời gian EXIF + màu ánh sáng + thông số phơi sáng) thành **cụm cảnh**. Ước lượng WB/EV cho cả cụm, sau đó chỉ tinh chỉnh từng ảnh trong biên độ nhỏ.
- **Why:** chuẩn hoá từng tấm riêng làm các ảnh liên tiếp lệch màu nhau ("nhấp nháy"). Album cưới cần đồng nhất theo cảnh.
- **Cài đặt (2026-12-22):** `crates/pa-normalize` là tính toán thuần và tất định trên số đo đã lưu, không cần model riêng (dùng lại khuôn mặt và embedding của Phân tích AI, thiếu vẫn chạy). Chi tiết và hằng số ở [05 §5](./05-pipeline-spec.md#5-smart-normalize).
- **Consequences:**
  - Đo tách khỏi giải: mỗi RAW chỉ mở một lần; cân lại, đổi mục tiêu, tách hay gộp cụm mất ~0,1 s cho 350 ảnh, nên chạy ngay trong lệnh, không qua hàng đợi.
  - Giá trị máy tính, phần người dùng chỉnh cho cả cụm và phần chỉnh tay từng ảnh được lưu riêng, nên chạy lại không cộng dồn và không xoá công của người dùng. Cụm người dùng đã đụng tới thì khoá.
  - Phải giữ ảnh đo 512 px của mọi ảnh trên đĩa (~0,7 MB mỗi ảnh, ~2 GB cho 3.000 ảnh), đổi lại màn duyệt vẽ được cả lưới theo recipe mà không mở RAW.

### ADR-08 · Model pack tải theo nhu cầu
- **Decision:** bộ cài chỉ chứa ONNX Runtime và các model culling nhỏ (< 30 MB). Model retouch (matting, LaMa, pose) là "gói" tải từ R2 khi bật tính năng, kiểm SHA-256, có version.
- **Why:** bộ cài nhỏ. Cập nhật model không cần phát hành lại app.

### ADR-09 · Truyền ảnh UI ↔ core: `pa://` cho ảnh nhỏ, kênh khung ảnh riêng cho ảnh lớn
- **Decision** (sửa sau spike D2, 2026-12-13):
  - `invoke` chỉ chở JSON nhỏ.
  - **Ảnh nhỏ** (thumbnail, embedded JPEG preview, ≲ 1 MB) phục vụ qua `pa://` (Tauri async URI scheme handler, chạy ngoài UI thread, có cache header), dùng được thẳng trong `<img src>`.
  - **Ảnh lớn** (ảnh làm việc RGBA f16, tile zoom 100%, mask) đi qua một **kênh khung ảnh** (frame transport) có giao diện chung `loadFrame(key) → ArrayBuffer` ở `core/ipc`, phía Rust là trait `FrameTransport`. Cài đặt theo nền tảng:
    | Nền tảng | Cài đặt | Số đo D2 (2560 f16, 35 MB, tới canvas) |
    |---|---|---|
    | Windows | **WebView2 SharedBuffer** (`CreateSharedBuffer` + `PostSharedBufferToScript`, chỉ đọc). Rust giữ một pool buffer = các slot cache; decoder/render ghi thẳng vào slot, mỗi lần mở ảnh chỉ post | 25 ms (P95 30) |
    | macOS | chốt ở D5: đo `pa://` (WKURLSchemeHandler) và HTTP loopback, chọn cái nhanh hơn | — |
    | Dự phòng mọi nơi | HTTP loopback `127.0.0.1:<port ngẫu nhiên>/<token phiên>/<key>`, CORS chỉ cho origin của app | 91 ms (P95 126) |
  - Ảnh đo 512 px của màn Cảnh (RGB9E5, ~0,7 MB) cũng đi kênh này dù nhỏ: màn hình tải hàng chục ảnh một lúc và cần dữ liệu thô cho GPU.
  - WebView2 Runtime phải có `ICoreWebView2_17` (SharedBuffer). Kiểm tra lúc khởi động; thiếu thì tự rơi về HTTP loopback.
- **Why:** trên WebView2, mọi đường đi qua custom scheme (`pa://`, và cả `invoke` nhị phân vì IPC của Tauri cũng là custom scheme) **kẹt ở ~80 MB/s**, dù dữ liệu lấy từ RAM hay từ đĩa. Một khung 35 MB vì thế mất ~450 ms, gấp 3 ngân sách 150 ms. Upload `texSubImage2D` + vẽ chỉ tốn 16 ms. Số đo: [spikes/tauri-protocol](../../spikes/tauri-protocol/README.md).
- **Alternatives considered:**
  - giảm dữ liệu (u8 display-referred 17,5 MB vẫn 215 ms, lại mất dải động cho shader);
  - nén LZ4 (tốn CPU cả hai đầu, ảnh thật nén kém);
  - chỉ dùng HTTP loopback (đạt nhưng sát ngân sách, P95 126 ms; khi ép GPU rời thì rớt lên 160 ms; mở thêm một cổng TCP cần token và thêm bề mặt tấn công);
  - stream frame render sẵn từ Rust (đã loại ở ADR-02).
- **GPU của WebView:** trên laptop Optimus, WebView2 mặc định dùng iGPU (Intel UHD), kể cả khi WebGL xin `powerPreference: "high-performance"`. Cờ `--force_high_performance_gpu` (`additionalBrowserArgs` của cửa sổ Tauri) ép được sang GPU rời, nhưng upload chậm hơn (16 → 47 ms) vì khung hình phải copy về iGPU để hiển thị. Đây là một **cài đặt** của app, không viết cứng. **Mặc định (sau D3): dùng GPU rời nếu có.** Lý do: kéo thanh trượt nhanh hơn 6–10 lần (1–4 ms so với 9–11 ms trên Intel UHD), đổi lại mở ảnh chậm hơn khoảng 30 ms. Bước 4 (guided filter nhiều pass) chưa đo, nên cần dư địa này.

### ADR-10 · Cloud backend NestJS + PostgreSQL + R2
- **Decision:** theo chuẩn backend của team (modular-backend: NestJS, Drizzle). Bỏ phương án Laravel.
- **Why:** dùng chung TypeScript và schema với `shared-types`, theo chuẩn có sẵn của team.
- **Alternatives considered:** dùng hẳn dịch vụ license (Keygen, Lemon Squeezy license API). Hợp lý nếu muốn giảm việc ở Phase 5; quyết ở [03](./03-planning.md).

### ADR-11 · Tên và thương hiệu khai báo tập trung, tách khỏi định danh kỹ thuật
- **Decision:** tên thương mại hiện tại là **Moc Studio** (chốt 2026-12-12). Không viết cứng tên này ở bất kỳ đâu trong code. Mọi thông tin thương hiệu nằm trong **một file duy nhất** `config/brand.json` (có trong repo, không phải secret). Các nơi dùng đều đọc từ file này:
  | Nơi dùng | Cách lấy |
  |---|---|
  | Tauri (`tauri.conf.json`: `productName`, tiêu đề cửa sổ, tên bộ cài) | script build sinh từ `brand.json` |
  | Rust core | `build.rs` sinh hằng số trong crate nhỏ `pa-brand` (`PRODUCT_NAME`, …) |
  | UI React | module sinh tự động `@photo-auto/brand`. Chuỗi i18n dùng biến `{productName}`, không viết tên trực tiếp |
  | Cloud API, email, landing | đọc cùng file lúc build |
- **Hằng số hay env:** thông tin thương hiệu giống nhau ở mọi môi trường nên là **hằng số build-time**. Biến môi trường chỉ dành cho giá trị khác nhau theo môi trường: URL Cloud API, kênh cập nhật, DSN crash report.
- **Hai lớp, quy tắc đổi khác nhau:**
  | Lớp | Gồm | Đổi được không |
  |---|---|---|
  | Hiển thị | `productName`, `shortName`, tagline, logo/icon, domain, email hỗ trợ, URL trang chủ | đổi bất cứ lúc nào, chỉ cần sửa `brand.json` và build lại |
  | Định danh ổn định | bundle identifier (TBD, **không** chứa tên thương mại), tên thư mục dữ liệu app, tên service trong Keychain/Credential Manager, URL scheme, phần mở rộng sidecar `.pa.json`, prefix mã nội bộ `pa-*` / `@photo-auto/*` | chốt trước bản phát hành đầu tiên, **sau đó không đổi** |
- **Why:** đổi lớp định danh sau khi đã phát hành sẽ làm hỏng tự động cập nhật, mất license đã lưu và mất đường dẫn tới catalog của người dùng. Tách hai lớp cho phép đổi tên thương mại (hoặc làm bản white-label cho studio sau này) mà không ảnh hưởng người dùng cũ.
- **Kiểm tra:** CI (và Lefthook) chặn chuỗi tên thương mại xuất hiện ngoài `config/brand.json` và các file được sinh ra từ nó.

### ADR-12 · LibRaw chỉ unpack; ảnh làm việc và demosaic tự viết bằng Rust
- **Decision:** dùng LibRaw build OpenMP, chỉ gọi `libraw_unpack` để lấy dữ liệu CFA. `pa-raw` tạo mặt phẳng CFA f32 (trừ black level, chuẩn hoá) rồi:
  - **ảnh làm việc** (Develop, Normalize): gộp 2×2 cho Bayer (½ cạnh), siêu điểm 3×3 cho X-Trans (⅓ cạnh), song song theo hàng;
  - **full-size** (Export): demosaic tự viết, song song theo hàng/ô.
    - Bayer: Malvar–He–Cutler (MHC) làm đường nhanh. Phase 2 tự viết thêm một thuật toán chất lượng cao (ứng viên RCD, DHT) làm mặc định cho file xuất.
    - X-Trans: Markesteijn tự viết (Phase 2); trước đó dùng LibRaw 1-pass.
  - **Nhân hệ số WB as-shot vào mặt phẳng CFA trước khi demosaic** (sau đó chia lại nếu pipeline cần dữ liệu chưa WB). Demosaic dựa trên tương quan giữa các kênh, nên chạy trên dữ liệu chưa WB sẽ kém hẳn (D3a).
  - Xuất chạy **2–3 ảnh cùng lúc** để che thời gian `unpack` đơn luồng (NEF, CR2).
- **Why (spike D1/D1b, i5-10300H 4 nhân):** `dcraw_process` của LibRaw đơn luồng và chậm (AHD 3–8 s/ảnh, X-Trans 3-pass 17–28 s). Cách mới: mở Develop P95 1,13 s (trước 2,2 s), xuất 1,04 ảnh/s @45 MP với 3 ảnh cùng lúc (trước ~0,24). OpenMP giảm `unpack` Fujifilm 3,7×, Canon CR3 ~3×. Chi tiết: [spikes/raw-decode](../../spikes/raw-decode/README.md).
- **Chất lượng demosaic (spike D3a, 10 file Bayer, ảnh chuẩn gộp 4×4):**
  | Thuật toán | CPSNR |
  |---|---:|
  | bilinear | 32,6 dB |
  | MHC chạy trên dữ liệu chưa WB | 32,1 dB |
  | **MHC chạy trên dữ liệu đã WB** | **34,2 dB** |
  | LibRaw AHD | 35,7 dB |
  | LibRaw DHT | 36,6 dB |

  MHC đủ cho ảnh làm việc và bản xuất nháp. File xuất cuối của ảnh cưới cần thuật toán tốt hơn.
- **Hệ quả:** chất lượng demosaic thuộc trách nhiệm của mình → golden test demosaic dùng chính bài đo D3a (ghép mosaic lại → dựng → CPSNR, ΔE). Bộ cài phải kèm VC++ runtime (`VCOMP140.DLL`). Định dạng không phải CFA (sRAW, DNG tuyến tính) cần đường riêng (TBD).
- **Alternatives considered:** giữ `dcraw_process` (không đạt ngân sách); demosaic trên GPU ngay (để sau, khi đã có wgpu ở `pa-render`); rawspeed/rawloader (ít định dạng hơn LibRaw).

## Open architecture questions (TBD)

- ~~Catalog theo dự án hay toàn cục?~~ → **chốt:** mỗi dự án một `catalog.db` + một `global.db` nhỏ dùng chung. Đồng bộ preset studio và liên kết Framory sau này chỉ đụng tới `global.db`.
- Xuất file bằng wgpu compute ngay từ đầu hay để sau? (đề xuất: CPU trước, đo hiệu năng rồi mới quyết)
- Shared memory hay file tạm cho dữ liệu worker? (đề xuất: file tạm trên SSD trước, đơn giản)
- DirectML đang ở chế độ bảo trì; cần đánh giá Windows ML / OpenVINO EP cho GPU Intel, AMD.
- Có hỗ trợ GPU tích hợp cũ (Intel UHD) không, hay chỉ chạy AI bằng CPU trên các máy đó? *(D4: DirectML trên Intel UHD sập driver → mặc định dùng CPU cho AI trên GPU tích hợp; chờ đánh giá Windows ML / OpenVINO.)*
- Định dạng token license: JWT hay PASETO v4.public.
