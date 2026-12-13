# apps/desktop/scripts/

Script Node chạy trước lệnh Tauri.

| File               | Việc                                                                                                                                  |
| ------------------ | ------------------------------------------------------------------------------------------------------------------------------------- |
| `brand-config.mjs` | sinh `src-tauri/tauri.brand.conf.json` (chỉ `productName`) từ `config/brand.json`. Được gọi bởi `pnpm tauri:dev` / `pnpm tauri:build` |
