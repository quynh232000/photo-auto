# packages/gl-pipeline/golden

Bước GPU của golden-image test ADR-03: chứng minh preview WebGL2 (`GlColorPipeline`) cho ra màu giống bản xuất CPU (`pa-color`) trong ngưỡng ΔE2000 mean ≤ 0,5 và P99 ≤ 1,5.

| File | Vai trò |
| --- | --- |
| `run-gpu.mjs` | Đọc `<dir>/manifest.json` + `input.f16` + `mask.f32` + `skin.rgba` + `person.r8` (do `pa-color` `golden export` ghi), đóng gói `../src` bằng esbuild, render từng recipe trong trình duyệt headless qua `playwright-core`, ghi `<dir>/gpu/<ca>.rgba` và `renderer.txt`; đồng thời kiểm tra ảnh RGB9E5 (đường của lưới cảnh) và ảnh nạp theo dải ra cùng hình với RGBA16F, và JPEG xem trước vẽ với recipe mặc định ra lại đúng nó |

Phụ thuộc: `esbuild`, `playwright-core` (devDependencies; không tải trình duyệt, dùng Edge/Chrome có sẵn).

Chạy cả quy trình từ gốc repo: `mise exec -- pnpm test:golden`. Chi tiết ca kiểm tra và định dạng file: `crates/pa-color/examples/golden.rs`.
