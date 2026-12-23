# Moc Studio — Tổng quan

> Điểm vào của bộ tài liệu thiết kế. Chỉ thiết kế, chưa có code.
> Tạo: 2026-12-09 · Trạng thái: **confirmed** (xác nhận 2026-12-12; trọng tâm hiện tại: công nghệ lõi Phase 0–4)
> Nguồn: [photo_batch_editor.md](../photo_batch_editor.md) (bản ý tưởng gốc)
> Mục lục: [Kiến trúc](./01-architecture.md) · [Domain](./02-domain.md) · [Kế hoạch](./03-planning.md) · [Phân tích bản gốc](./04-analysis.md) · [Đặc tả pipeline ảnh & AI](./05-pipeline-spec.md) · [Ý tưởng tính năng khác biệt](./06-feature-ideas.md) · [Cài đặt môi trường dev](../guides/dev-setup.md) · [Báo cáo Phase 0](../reports/phase-0-report.md)

## Context & scope

- **Vấn đề / mục tiêu:** Nhiếp ảnh gia dịch vụ (cưới, sự kiện, kỷ yếu, studio) mỗi job có 1.500–6.000 file RAW. Lọc ảnh, cân màu, áp màu và retouch cơ bản hiện tốn 1–3 ngày công trên Lightroom + Photoshop. Sản phẩm tự động hoá chuỗi việc đó **ngay trên máy người dùng** (local-first): lọc trùng/hỏng → chuẩn hoá sáng & cân bằng trắng theo cảnh → áp preset → retouch hàng loạt → xuất file. Mục tiêu: rút một job 3.000 ảnh xuống **dưới 2 giờ thao tác người** (máy chạy nền).
- **Người dùng / đối tượng:**
  - *Photographer/editor tự hậu kỳ* (persona chính): dùng Lightroom thành thạo, máy Windows có GPU tầm trung hoặc MacBook M-series, cần nhanh và màu ổn định.
  - *Studio có editor riêng*: nhiều máy, cần dùng chung preset của studio.
  - *Chủ studio*: quan tâm license, chi phí, preset thương hiệu.
- **Phạm vi MVP (bản thương mại đầu tiên):**
  1. Thư viện: nhập thư mục RAW/JPEG, lưới thumbnail, cờ Pick/Reject, chấm sao.
  2. AI Culling: gom burst, chấm nét/nhắm mắt, tự Pick tấm tốt nhất mỗi cụm.
  3. Develop: thanh trượt cơ bản (Exposure, Contrast, Highlights, Shadows, Whites, Blacks, Temp, Tint, Vibrance, Saturation), Tone Curve, HSL, 3D LUT `.cube`. Preview real-time.
  4. Smart Normalize: tự cân sáng + WB **theo cụm cảnh** trước khi áp preset.
  5. Batch Export JPEG/TIFF, profile xuất, hàng đợi chạy nền.
  6. License key + auto-update + bộ cài đã ký số.
- **Tầm nhìn dài hạn (không thuộc MVP):** retouch da, xoá vật thể (LaMa), bóp eo/kéo chân, Generative Fill qua cloud, nhập preset Lightroom (`.xmp`), đẩy ảnh đã xuất thẳng lên Framory ([framory-design.md](../references/framory-design.md)), chợ preset, đồng bộ preset cho studio.
- **Ngoài phạm vi (hiện tại):** quản lý tài sản ảnh kiểu DAM đầy đủ, chỉnh layer kiểu Photoshop, video, bản di động/web, xử lý trên cloud mặc định.
- **Ràng buộc:**
  - Nhân lực: **1 dev (solo)**. Thời gian và chi phí hạ tầng phải thấp.
  - Chi phí vận hành gần như cố định, không tăng theo số ảnh người dùng xử lý (local-first).
  - Phần cứng tối thiểu: Windows 10/11 64-bit, RAM 16 GB, GPU DX12. macOS 13+ trên Apple Silicon, RAM 16 GB.
  - Model AI phải dùng thương mại được (xem [04-analysis.md §3](./04-analysis.md#3-rủi-ro-giấy-phép-license-model--thư-viện)).

## Stack summary

| Hạng mục | Lựa chọn |
|---|---|
| Ngôn ngữ chính | **Rust** (core, xử lý ảnh, AI inference) + **TypeScript** (UI, cloud API). Python **chỉ** dùng offline (nghiên cứu, export model sang ONNX), không đóng gói vào app |
| Runnable units | Desktop app (Tauri v2: React UI + Rust core) · AI worker (tiến trình Rust con) · Cloud API (license/preset/update) · Admin web tối giản (TBD) |
| Backend runtime | Desktop: native Rust. Cloud: Node.js (NestJS) |
| Database | Local: **SQLite** (sqlx, WAL). Cloud: **PostgreSQL** |
| Hạ tầng / hosting | Cloud API trên 1 VPS nhỏ (Docker) · **Cloudflare R2** cho bộ cài, model pack, preset · Cloudflare CDN |
| Xử lý ảnh | LibRaw (giải mã RAW) · pipeline màu tự viết (Rust SIMD / wgpu) · libvips (resize, ICC, encode) · GLSL/WebGL2 cho preview |
| AI runtime | ONNX Runtime qua crate `ort`. Execution provider: DirectML (Windows), CoreML (macOS), CPU dự phòng; CUDA là gói tải thêm ở giai đoạn sau |

## Tooling (house default unless overridden)

| Hạng mục | Lựa chọn | Override? |
|---|---|---|
| Package manager | pnpm (TS) · Cargo workspace (Rust) | Thêm Cargo |
| Monorepo build | Turborepo (TS) · Cargo (Rust), Turborepo gọi task Cargo | Thêm Cargo |
| Lint + format | Biome (TS, gồm cả kiểm vòng import `noImportCycles` thay cho madge) · rustfmt + clippy (Rust) · ruff (Python offline tools) | Thêm cho Rust/Python; bỏ madge (chưa hỗ trợ TS 7) |
| Git hooks | Lefthook | |
| Runtime version mgr | mise (Node, pnpm, Rust toolchain, Python) | Thêm Rust/Python |
| Commit | conventional commits + commitizen | |
| CHANGELOG | git-cliff, **repo-wide** (TBD: tách theo app desktop/cloud?) | |
| Tailwind class sort | Có → Biome `useSortedClasses` | |
| Ngôn ngữ docs & commit | Docs: **tiếng Việt** (theo tài liệu gốc). Commit: English | Override docs |
| Mô tả code (bắt buộc, chốt 2026-12-13) | Mọi **folder** có `README.md`; mọi **module/file** có doc header; mọi **function/type public** có doc comment. Viết **tiếng Việt**, tên định danh vẫn tiếng Anh. Chi tiết ở mục dưới | Thêm mới |

### Quy ước mô tả code

Mục đích: chủ dự án đọc từng phần mà hiểu được, không cần dò code.

| Cấp | Ở đâu | Phải có |
|---|---|---|
| Folder (app, package, crate, module, spike) | `README.md` trong folder | Folder dùng để làm gì; danh sách file/thư mục con kèm một dòng mô tả; phụ thuộc vào ai, ai phụ thuộc vào nó; cách chạy/test (nếu có) |
| Module / file | Đầu file: Rust `//!`, TS `/** @module … */` | Trách nhiệm của file; dữ liệu vào/ra chính; điều kiện, giả định quan trọng (đơn vị, không gian màu, luồng chạy) |
| Function / type / struct | Ngay trên định nghĩa: Rust `///`, TS JSDoc `/** */` | Làm gì; ý nghĩa từng tham số (kèm đơn vị, khoảng giá trị); giá trị trả về; lỗi có thể xảy ra; ghi chú hiệu năng nếu nằm trên đường nóng |

- Function nội bộ rất ngắn, tự giải thích qua tên (vd. `clamp01`) được miễn. Còn lại đều phải viết.
- CI kiểm tra sau Phase 1: `#![warn(missing_docs)]` cho crate Rust, quy tắc lint JSDoc cho package TS.
- Sửa code thì sửa mô tả trong cùng commit. Mô tả sai còn tệ hơn không có.

## Repo layout (dự kiến)

- **Repo:** monorepo.
- **Layout:**
  ```text
  config/
    brand.json          # tên & thương hiệu tập trung (ADR-11), nguồn duy nhất
  apps/
    desktop/            # Tauri v2: src/ (React) + src-tauri/ (Rust shell)
    cloud-api/          # NestJS: license, preset, update manifest
    admin-web/          # (TBD) quản trị license tối giản
  crates/               # Cargo workspace
    pa-catalog/         # SQLite, migration, repository
    pa-raw/             # FFI LibRaw, đọc EXIF, embedded preview
    pa-color/           # toán màu dùng chung (spec + CPU impl)
    pa-render/          # render xuất file (CPU/wgpu) + libvips
    pa-ai/              # registry model, tiền/hậu xử lý, ort
    pa-ai-worker/       # binary tiến trình AI
    pa-jobs/            # hàng đợi job, scheduler theo tài nguyên
    pa-license/         # xác thực license token, HWID
    pa-brand/           # hằng số thương hiệu sinh từ config/brand.json
  packages/
    brand/              # @photo-auto/brand: hằng số thương hiệu sinh từ config/brand.json
    shared-types/       # @photo-auto/shared-types: schema EditRecipe, DTO (sinh từ Rust bằng ts-rs/specta)
    gl-pipeline/        # @photo-auto/gl-pipeline: shader GLSL + renderer preview
  tools/
    model-export/       # Python: export/quantize model sang ONNX, golden data
    golden-images/      # bộ ảnh chuẩn để test tương đương preview/export
  ```
- **Shared package:** có, scope `@photo-auto/…`. Đây là **mã nội bộ cố định**, không đổi theo tên thương mại (ADR-11).

## Key decisions (summary)

Chi tiết và lý do ở [01-architecture.md § Key technical decisions](./01-architecture.md#key-technical-decisions-adr-lite).

1. **Bỏ Python sidecar trong app.** AI chạy bằng ONNX Runtime trong một tiến trình Rust riêng (`pa-ai-worker`). Bộ cài nhỏ hơn hàng trăm MB, khởi động nhanh, ít bị antivirus báo nhầm. *(Đảo quyết định của bản gốc.)*
2. **Một đặc tả màu, hai bản cài đặt có kiểm thử tương đương:** GLSL cho preview, Rust cho xuất file. Hai bản phải khớp nhau trong ngưỡng ΔE2000. Libvips **không** làm toán màu, chỉ resize, ICC và encode.
3. **SQLite là nguồn sự thật.** File JSON đi kèm ảnh chỉ là bản sao lưu/di động.
4. **Smart Normalize theo cụm cảnh**, không theo từng tấm, để các ảnh liên tiếp không bị nhảy màu.
5. **Model AI tải theo gói** từ R2 khi bật tính năng, có kiểm tra hash. Không nhét hết vào bộ cài.
6. **Chỉ dùng model có license thương mại.** Thay YOLOv8-Pose (AGPL), RMBG-1.4 (phi thương mại), face-parsing train trên CelebAMask-HQ.
7. **MVP = Culling + Develop + Normalize + Export.** Retouch hình thể để sau. Lộ trình 12 tuần của bản gốc được kéo dài thành ~7 tháng cho bản thương mại đầu.
8. Cloud backend dùng **NestJS + PostgreSQL + R2**, theo chuẩn backend của team (modular-backend).
9. **Tên thương mại "Moc Studio" khai báo tập trung** trong `config/brand.json`, không viết cứng trong code. Định danh kỹ thuật (bundle id, thư mục dữ liệu, prefix `pa-*`) tách riêng và cố định sau bản phát hành đầu.
10. **LibRaw chỉ `unpack` (build OpenMP); ảnh làm việc và demosaic tự viết bằng Rust** (ADR-12), dựa trên số đo spike D1/D1b.
11. **Ảnh nhỏ qua `pa://`, ảnh lớn (texture f16) qua kênh khung ảnh riêng:** SharedBuffer trên Windows, HTTP loopback dự phòng (ADR-09, sửa theo spike D2).
12. **Bước 7–10 của pipeline màu (curve, HSL, vibrance, LUT) nướng thành một LUT 3D 65³, dùng chung cho preview và export** (ADR-03, theo spike D3). Màu GLSL và Rust khớp ΔE TB 0,001; GPU tích hợp kéo thanh trượt đạt 60 fps.
13. **AI chạy trong `pa-ai-worker` tách tiến trình, có supervisor; ưu tiên GPU rời, GPU tích hợp mặc định dùng CPU** (ADR-02, theo spike D4). DirectML trên Intel UHD làm sập cả tiến trình; GPU rời khớp CPU (Δ 2e-5) và đạt 25 ảnh/s cho phân tích culling.

## Open items (TBD)

- Tên sản phẩm: **Moc Studio** (chốt 2026-12-12). Còn TBD: domain, kiểm tra nhãn hiệu, bundle identifier.
- Mô hình giá: mua đứt + phí cập nhật / thuê bao tháng / theo máy? Có bản dùng thử?
- Thị trường: Việt Nam trước. **i18n làm từ ngày đầu** (không viết cứng chuỗi giao diện; định dạng tiền/ngày theo vùng) để mở rộng quốc tế sau. Cổng thanh toán: TBD ở Phase 5.
- Có hỗ trợ macOS Intel không (đề xuất: **không**).
- Có cần Admin web riêng, hay quản trị license qua công cụ có sẵn (vd. Lemon Squeezy/Paddle/Keygen)?
- Liên kết với Framory: cùng tài khoản? Đẩy ảnh trực tiếp ở phiên bản nào?
- ~~Git host, CI~~ → **GitHub + GitHub Actions** (chốt 2026-12-12), runner Windows + macOS có sẵn. Lệch chuẩn GitLab của team vì cần build/ký số/notarize macOS.
- CHANGELOG chung một file hay tách theo app.
