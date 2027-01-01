# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this repo is

Monorepo for a local-first desktop app (Tauri v2 + React + Rust core) that automates photographer post-processing: culling → scene-based normalize (EV/WB) → preset/LUT → batch export. Commercial name is currently **Moc Studio**. Technical identifiers are `photo-auto`, `pa-*` crates, `@photo-auto/*` packages, and the `pa://` scheme.

Phase 0 (spikes D1–D4, report D6) is done and approved; see [docs/reports/phase-0-report.md](docs/reports/phase-0-report.md). **Phase 1 is in progress.** The monorepo is scaffolded (pnpm + Turborepo for `apps/*` and `packages/*`, a Cargo workspace for `crates/*`), and product code is being added. [README.md](README.md) lists every root config file and command.

**Language:**

- Docs are in **Vietnamese**. Keep that language when editing them.
- Identifiers and commit messages are in **English**.
- **Code descriptions are in Vietnamese and mandatory** (rule from the project owner, see [00-overview § Quy ước mô tả code](docs/design/00-overview.md#quy-ước-mô-tả-code)):
  - every folder has a `README.md` (purpose, file list with one line each, dependencies, how to run);
  - every file has a header (Rust `//!`, TS `/** @module … */`);
  - every public function/type has a doc comment (Rust `///`, TS JSDoc), covering parameters with units, return value, errors, and hot-path notes.
  - Update descriptions in the same commit as the code.

## Where to look first

- [docs/design/00-overview.md](docs/design/00-overview.md): scope, personas, MVP. Entry point and index to the other docs.
- [docs/design/01-architecture.md](docs/design/01-architecture.md): runnable units, performance budgets, **ADR-01…ADR-12**. Read the relevant ADR before changing anything architectural.
- [docs/design/02-domain.md](docs/design/02-domain.md): ubiquitous language (Project, Photo, WorkingImage, BurstGroup, SceneCluster, EditRecipe, NormalizeAdjust…). Use these terms in code.
- [docs/design/03-planning.md](docs/design/03-planning.md): phases. Phase 0 table D1–D6 tracks spike status and pass criteria.
- [docs/design/05-pipeline-spec.md](docs/design/05-pipeline-spec.md): the fixed-order color pipeline and the intermediate image sizes.
- [docs/guides/dev-setup.md](docs/guides/dev-setup.md): machine setup (Windows + macOS) and troubleshooting.
- [docs/guides/windows-installer.md](docs/guides/windows-installer.md): building the unsigned Windows installer (`tauri:installer`) and collecting logs from testers.
- [docs/reports/phase-0-report.md](docs/reports/phase-0-report.md): Phase 0 measurements vs budgets, verified license table, go/no-go.

## Monorepo (Phase 1)

| Path                      | Contents                                                                                                                                                                                                                                                                                                                                                             |
| ------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `apps/desktop`            | Tauri v2: `src/` React (`app/` → `modules/` → `core/`), `src-tauri/` Rust shell (`pa-desktop`, in the Cargo workspace). Run `pnpm --filter @photo-auto/desktop tauri:dev` (or `tauri:build --no-bundle`) with `CARGO_TARGET_DIR=D:\dev\target\photo-auto`. UI → Rust only via `src/core/ipc` `command()`; hash router; React Query for Rust data, Zustand per module |
| `crates/pa-*`             | Rust core (`pa-raw`, `pa-color`, `pa-catalog`, `pa-jobs`, `pa-render`, `pa-ai`, `pa-ai-worker`, `pa-culling`, `pa-normalize`, `pa-retouch`, `pa-match`, `pa-license`, `pa-brand`). Inherit `[workspace.package]` and `[workspace.lints]` (`missing_docs` on)                                                                                                                                                                 |
| `packages/*`              | `@photo-auto/*` TS packages (`brand`, `shared-types`, `gl-pipeline`), single `src/index.ts` entry                                                                                                                                                                                                                                                                    |
| `config/brand.json`       | the only place the commercial name lives                                                                                                                                                                                                                                                                                                                             |
| `scripts/check-brand.mjs` | fails if the product name appears outside `brand.json` (`*.md` and `spikes/` are exempt)                                                                                                                                                                                                                                                                             |

`pa-raw` needs LibRaw >= 0.21 and libclang at build time: `VCPKG_ROOT` + `LIBCLANG_PATH` on Windows (same as the raw-decode spike), `pkg-config libraw_r` elsewhere, or `LIBRAW_PREFIX`. Its build script copies the vcpkg DLLs next to exes/tests. AI models (`.onnx`, never committed) are read from `PA_AI_MODELS` (`D:\dev\models` on the dev box) or `models/` next to the app; `pa-ai-worker` must sit next to the app exe, and the `tauri:dev`/`tauri:build` scripts build it first. `cargo test -p pa-raw` also runs over `PA_RAW_SAMPLES` (default `D:\dev\raw-samples`) and skips if absent.

Toolchain: Node 26 + pnpm 12 pinned in `.mise.toml` (installed under `D:\dev\mise`), Rust 1.100.1 in `rust-toolchain.toml`. `spikes/` is excluded from both workspaces.

```powershell
mise install; pnpm install        # also installs lefthook git hooks
pnpm lint                         # Biome: lint + format + module boundaries + noImportCycles
pnpm check:types                  # turbo check-types
pnpm check:brand
pnpm check:rust                   # cargo fmt --check + clippy -D warnings (needs >= 1 crate)
pnpm test; pnpm test:rust
```

Git hooks (Lefthook): pre-commit runs Biome, rustfmt and check-brand; commit-msg runs commitlint; prepare-commit-msg opens commitizen interactively. For non-interactive commits set `LEFTHOOK_EXCLUDE=commitizen`. Do not bypass hooks. pnpm comes from mise, so in PowerShell use `mise exec -- git commit …` or put the mise shims on PATH. CI is GitHub Actions ([.github/workflows/ci.yml](.github/workflows/ci.yml)): Biome, types, brand, Rust (only once a crate exists), commitlint on PRs.

## Spikes (`spikes/`)

Rules from [spikes/README.md](spikes/README.md):

- Each spike is an **independent** project with its own Cargo/pnpm setup. Spikes never import from each other (they may exchange _data files_) and are never reused as product code.
- Measurements go into `<spike>/results/` as `.md`/`.csv`/`.json`, named `<spike>-<date>-<machine>[-variant]`. Results contain numbers and relative file names only, never images.
- Spikes only **read** sample data in `D:\dev\raw-samples\`. RAW files, LUTs, `.onnx` models and `*.pa.json` are gitignored and must never be committed.
- When a spike finishes, update its README results section, the D-row in `03-planning.md`, and any affected ADR in `01-architecture.md`. Recent commits show the expected pattern.

Status:

- D1/D1b `raw-decode` done (→ ADR-12).
- D2 `tauri-protocol` done on Windows (→ ADR-09 revised).
- D3 `color-equivalence` done (→ ADR-03 baked 65³ LUT). D3a demosaic quality runs from `raw-decode --demosaic-quality`.
- D4 `ort-ep` done on Windows (→ ADR-02: each EP in a child process; DirectML on Intel UHD crashes the process; CUDA deferred).
- D6 report approved.
- D5 (Mac rerun) is pending and is a condition for macOS; run it early in Phase 1.

### raw-decode (Rust + LibRaw FFI)

Needs `VCPKG_ROOT` with `libraw[openmp]:x64-windows` and `LIBCLANG_PATH` for bindgen. On non-Windows, set `LIBRAW_PREFIX`. [build.rs](spikes/raw-decode/build.rs) generates the bindings and copies the vcpkg DLLs next to the exe.

```powershell
cd spikes/raw-decode
$env:CARGO_TARGET_DIR = 'D:\dev\target\raw-decode'   # keep build output off C:
cargo build --release
$exe = 'D:\dev\target\raw-decode\release\raw-decode.exe'
& $exe D:\dev\raw-samples --half 20 --full 5 --label <date>-<machine> --out results   # D1
& $exe D:\dev\raw-samples --demosaic-bench 4 --label <date>-<machine> --out results   # LibRaw demosaic compare
& $exe D:\dev\raw-samples --d1b --baseline results\<multibrand>.csv --label <label>   # D1b; D1B_DUMP=<dir> writes PNGs
& $exe D:\dev\raw-samples --export-working <dir> --edge 2560 --max 40                 # D3 input
& $exe D:\dev\raw-samples --demosaic-quality N --label <label>                        # D3 demosaic scoring
```

Modules: `ffi.rs` (bindgen include), `raw.rs` (safe LibRaw wrapper), `demosaic.rs` (2×2 Bayer bin, 3×3 X-Trans superpixel, Malvar–He–Cutler), `d1b.rs`, `working.rs`, `main.rs` (CLI and benchmark passes, with budget constants from the architecture doc).

### tauri-protocol (Tauri v2 + React + WebGL2)

```powershell
cd spikes/tauri-protocol
pnpm install
$env:CARGO_TARGET_DIR = 'D:\dev\target\tauri-protocol'
pnpm tauri build --no-bundle
& D:\dev\target\tauri-protocol\release\tauri-protocol.exe --auto --iterations 20 --label <date>-<machine> --out results
```

Spikes are not linted or type-checked by the root tooling (excluded in `biome.json`), and they keep their own lockfiles.

## Architectural constraints that are easy to violate

- **ADR-03, one color spec with two implementations:** GLSL preview and Rust CPU export must follow the exact step order in 05 §2, and they must agree within ΔE2000 mean ≤ 0.5 and P99 ≤ 1.5. Spatial parameters (blur and mask radii) scale with the image's long edge, never a fixed pixel count, so half-res preview matches full-size export.
- **ADR-05, color spaces:** scene-linear Rec.2020 float up to tone mapping. After that, display-referred Rec.709 primaries with gamma 2.4, where curves, HSL and `.cube` LUTs apply.
- **ADR-12, decoding:** LibRaw (OpenMP build, `raw_r` thread-safe variant, dynamically linked for LGPL) does **only** `unpack`. Black level, working image (binning) and demosaic are done in Rust. Do not reintroduce `dcraw_process`.
- **ADR-09, frame transport:** large frames (f16 working images, tiles, masks) must not go through `pa://` or `invoke`, which are capped at ~80 MB/s on WebView2. Use the frame-transport channel: WebView2 SharedBuffer, with HTTP loopback as fallback. `pa://` is only for small images.
- **Unicode paths on Windows:** always use wide or UTF-16 file APIs (`libraw_open_wfile`, never `libraw_open_file`). Vietnamese folder names break the ANSI APIs. Test sets must include an accented path.
- **ADR-11, branding:** never hard-code the commercial name. It lives only in `config/brand.json`, enforced by `pnpm check:brand`. Stable identifiers (bundle id, `.pa.json`, `pa-*`) must not contain it.
- **ADR-02, AI:** inference runs in Rust `ort` inside a separate `pa-ai-worker` process, supervised; driver crashes must only kill the worker. EP order: discrete GPU via DirectML → CPU (integrated GPUs not used for AI by default; CUDA is a later optional download). Python is allowed only offline, in `tools/model-export`. Models must have commercial-friendly licenses (no AGPL YOLOv8, InsightFace models, etc.).
- Original RAW files are read-only. Exports write `*.tmp` and then rename, and never overwrite without permission.

## Conventions

- Commits follow Conventional Commits with scope, e.g. `feat(pa-raw): …`, `spike(raw-decode): …`, `docs(adr): …`. Allowed types include `spike` (see `commitlint.config.mjs`).
- Performance numbers must name the machine they were measured on. The dev box (i5-10300H 4C/8T, GTX 1650 Ti + Intel UHD, 16 GB) is weaker than the reference machine (8-core, RTX 3050). Always measure real parallel throughput rather than extrapolating from single-image timings.
- Large toolchains, caches and build output live on `D:\dev\`. Keep C: usage minimal.
