/**
 * @module brand-config
 * Sinh `src-tauri/tauri.brand.conf.json` từ `config/brand.json` (ADR-11) trước khi chạy
 * `tauri dev`/`tauri build`. File sinh ra được Tauri gộp vào `tauri.conf.json` qua `--config`,
 * chỉ chứa `productName` (tên bộ cài, tên app hiển thị) và nhà phát hành. File này bị gitignore: không
 * sửa tay, không commit.
 */
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

/** Đường dẫn tuyệt đối tính từ thư mục chứa script. */
const at = (rel) => fileURLToPath(new URL(rel, import.meta.url));

const brand = JSON.parse(readFileSync(at("../../../config/brand.json"), "utf8"));
const out = { productName: brand.productName, bundle: { publisher: brand.productName } };
writeFileSync(at("../src-tauri/tauri.brand.conf.json"), `${JSON.stringify(out, null, 2)}\n`);
console.log(`brand-config: productName = ${brand.productName}`);
