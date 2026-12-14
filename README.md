# photo-auto

Monorepo của app desktop xử lý ảnh hậu kỳ cho photographer: culling bằng AI, chuẩn hoá màu theo cảnh, preset/LUT, xuất hàng loạt. Chạy local-first (Tauri v2 + React + Rust core). Tên thương mại không viết ở đây: xem [config/brand.json](config/brand.json) (ADR-11).

Tài liệu thiết kế bắt đầu từ [docs/design/00-overview.md](docs/design/00-overview.md). Cài môi trường máy ở [docs/guides/dev-setup.md](docs/guides/dev-setup.md).

## Cấu trúc

| Thư mục                | Nội dung                                                                                              |
| ---------------------- | ----------------------------------------------------------------------------------------------------- |
| [apps/](apps/)         | Ứng dụng chạy được: `desktop` (Tauri, đã có khung), `cloud-api` (NestJS, Phase 5)                     |
| [crates/](crates/) | Cargo workspace các crate Rust `pa-*` (hiện có `pa-raw`, `pa-catalog`, `pa-jobs`) + `apps/desktop/src-tauri` |
| [packages/](packages/) | Package TypeScript dùng chung `@photo-auto/*` (hiện có `brand`)                                       |
| [config/](config/)     | Cấu hình dùng chung toàn repo, gồm `brand.json`                                                       |
| [tools/](tools/)       | Công cụ offline (export model ONNX, golden images). Chưa có                                           |
| [scripts/](scripts/)   | Script kiểm tra chạy trong hook và CI                                                                 |
| [spikes/](spikes/)     | Code thử nghiệm Phase 0, độc lập, **không** thuộc workspace nào                                       |
| [docs/](docs/)         | Thiết kế, hướng dẫn, báo cáo (tiếng Việt)                                                             |

## Bắt đầu

```powershell
mise install          # Node + pnpm theo .mise.toml (Rust theo rust-toolchain.toml, qua rustup)
pnpm install          # cài devDependencies và bật git hooks (lefthook)
```

| Lệnh                           | Việc                                                                            |
| ------------------------------ | ------------------------------------------------------------------------------- |
| `pnpm lint` / `pnpm check`     | Biome: lint + format (`check` tự sửa). Gồm luật ranh giới module và vòng import |
| `pnpm check:types`             | kiểm tra kiểu TS mọi app/package (Turborepo)                                    |
| `pnpm check:brand`             | chặn tên thương mại viết cứng ngoài `config/brand.json`                         |
| `pnpm check:rust`              | `cargo fmt --check` + `clippy -D warnings` cho workspace Rust                   |
| `pnpm test` / `pnpm test:rust` | test TS / Rust                                                                  |
| `pnpm test:golden`             | golden-image test ADR-03: preview GPU so với export CPU (ΔE2000)                |
| `pnpm commit`                  | viết commit message có hướng dẫn (commitizen)                                   |
| `pnpm changelog`               | sinh `CHANGELOG.md` từ commit (git-cliff)                                       |

## Quy ước

- **Commit:** Conventional Commits, tiếng Anh, có scope: `feat(pa-raw): …`, `docs(adr): …`, `spike(ort-ep): …`. Hook `commit-msg` kiểm tra bằng commitlint.
- **Mô tả code (bắt buộc):** mọi folder có `README.md`, mọi file có doc header, mọi item public có doc comment, viết tiếng Việt. Rust bật `missing_docs` cho cả workspace. Chi tiết: [00-overview § Quy ước mô tả code](docs/design/00-overview.md#quy-ước-mô-tả-code).
- **Dữ liệu:** không bao giờ commit RAW, ảnh khách hàng, model `.onnx`, LUT, `*.pa.json` (đã chặn trong `.gitignore`).

## File cấu hình gốc

| File                                                                      | Vai trò                                                                                                       |
| ------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| `package.json`, `pnpm-workspace.yaml`, `turbo.json`, `tsconfig.base.json` | workspace pnpm (`apps/*`, `packages/*`), task Turborepo, cấu hình TS strict dùng chung                        |
| `Cargo.toml`, `rust-toolchain.toml`, `rustfmt.toml`                       | workspace Cargo (`crates/*`, loại trừ `spikes/`), khoá phiên bản Rust, định dạng                              |
| `.mise.toml`                                                              | khoá Node + pnpm                                                                                              |
| `biome.json`                                                              | lint + format TS/JS/JSON/CSS, ranh giới `modules/`–`core/`, sắp xếp class Tailwind, chặn vòng import          |
| `lefthook.yml`                                                            | git hooks: Biome, rustfmt, check-brand (pre-commit); commitlint (commit-msg); commitizen (prepare-commit-msg) |
| `commitlint.config.mjs`, `cliff.toml`                                     | luật commit message, cấu hình changelog                                                                       |
| `.github/workflows/ci.yml`                                                | CI GitHub Actions                                                                                             |
