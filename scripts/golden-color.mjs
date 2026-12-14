/**
 * @module scripts/golden-color
 * Điều phối golden-image test ADR-03 (preview GPU so với export CPU, ΔE2000):
 * 1. `pa-color` ví dụ `golden export`: ảnh test + recipe + kết quả CPU;
 * 2. `packages/gl-pipeline/golden/run-gpu.mjs`: kết quả GPU (WebGL2 headless);
 * 3. `pa-color` ví dụ `golden compare`: bảng ΔE, `report.json`, mã thoát ≠ 0 nếu trượt ngưỡng.
 *
 * Thư mục làm việc: tham số đầu tiên, mặc định `<CARGO_TARGET_DIR | target>/golden-color`.
 * Cách chạy: `pnpm test:golden` (biến môi trường của `run-gpu.mjs` vẫn dùng được).
 */
import { spawnSync } from "node:child_process";
import { mkdirSync } from "node:fs";
import { join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
// biome-ignore lint/suspicious/noUndeclaredEnvVars: script chạy trực tiếp bằng node, không qua turbo
const targetDir = process.env.CARGO_TARGET_DIR ?? join(root, "target");
const dir = resolve(process.argv[2] ?? join(targetDir, "golden-color"));
mkdirSync(dir, { recursive: true });

/** Chạy một lệnh, in output trực tiếp; trả mã thoát. */
function run(cmd, args) {
  const res = spawnSync(cmd, args, { cwd: root, stdio: "inherit" });
  if (res.error) throw res.error;
  return res.status ?? 1;
}

const cargo = ["run", "-q", "-p", "pa-color", "--release", "--example", "golden", "--"];
let code = run("cargo", [...cargo, "export", dir]);
if (code === 0)
  code = run(process.execPath, [join(root, "packages/gl-pipeline/golden/run-gpu.mjs"), dir]);
if (code === 0) code = run("cargo", [...cargo, "compare", dir]);
process.exit(code);
