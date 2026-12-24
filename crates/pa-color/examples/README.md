# crates/pa-color/examples

| File | Vai trò |
| --- | --- |
| `golden.rs` | Golden-image test ADR-03. `export <dir>`: sinh ảnh test Rec.2020 bằng thuật toán (dải xám −10…+6,5 EV, vòng sắc độ ngoài gam 709, tông da, điểm ngẫu nhiên), 32 ca (recipe × engine 1 và 2 × nền phơi sáng, gồm các ca Highlights / Shadows / Whites / Blacks), mask tông `mask.f32` tính một lần cho cả hai bên, kết quả CPU. `compare <dir>`: ΔE2000 với kết quả GPU, in bảng, ghi `report.json`, mã thoát 1 nếu trượt ngưỡng |

Phụ thuộc thêm: `serde_json` (dev-dependency). Thường chạy qua `pnpm test:golden` ở gốc repo (xem `scripts/golden-color.mjs`).
