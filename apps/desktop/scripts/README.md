# apps/desktop/scripts/

Script Node cho lệnh Tauri và bộ cài.

| File | Việc |
| --- | --- |
| `brand-config.mjs` | sinh `src-tauri/tauri.brand.conf.json` (`productName`, nhà phát hành) từ `config/brand.json`; mọi lệnh `pnpm tauri:*` gọi nó trước |
| `build-installer.mjs` | `pnpm tauri:installer`: gom DLL, worker, model, giấy phép rồi build bộ cài NSIS ([hướng dẫn](../../../docs/guides/windows-installer.md)) |
| `pe-imports.mjs` | đọc bảng import của exe/DLL, tìm DLL còn thiếu trong bộ cài |
| `third-party-notices.mjs` | dựng `THIRD-PARTY-NOTICES.txt` từ Cargo, pnpm, vcpkg và [licenses/](../licenses/) |
