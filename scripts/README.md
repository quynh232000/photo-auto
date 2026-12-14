# scripts/

Script Node nhỏ cho hook và CI, chạy bằng `pnpm <lệnh>` ở gốc repo.

| File              | Lệnh               | Việc                                                                                                                                                            |
| ----------------- | ------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `check-brand.mjs` | `pnpm check:brand` | chặn tên thương mại (`productName` trong `config/brand.json`) xuất hiện ngoài file đó. Miễn: `*.md`, `spikes/`, file có dấu `@generated from config/brand.json` |
| `golden-color.mjs` | `pnpm test:golden` | golden-image test ADR-03: chạy `pa-color` `golden export` → `gl-pipeline/golden/run-gpu.mjs` → `golden compare`; trượt ngưỡng ΔE thì mã thoát ≠ 0 |
