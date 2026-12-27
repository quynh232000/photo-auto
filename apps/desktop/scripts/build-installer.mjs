/**
 * @module build-installer
 * Build bộ cài Windows (NSIS) chạy được trên máy sạch: `pnpm --filter @photo-auto/desktop tauri:installer`.
 *
 * 1. Build `pa-ai-worker`, rồi gom vào `<target>/release/installer-stage/`: worker, DirectML, DLL
 *    LibRaw (vcpkg), runtime Visual C++, model AI (kiểm SHA-256 theo `pa-ai/src/models.rs`) và
 *    thông báo giấy phép.
 * 2. Sinh `src-tauri/tauri.installer.conf.json` (gitignore) khai báo các file đó là resource, nằm
 *    cạnh exe sau khi cài.
 * 3. Chạy `tauri build --bundles nsis`, kiểm mọi DLL cần thiết đều có trong bộ cài, in đường dẫn.
 *
 * Phải gom ra thư mục riêng: `tauri-build` chép resource vào `<target>/release/`, nên nguồn không
 * được chính là file ở đó.
 *
 * Biến môi trường: `VCPKG_ROOT` (bắt buộc), `LIBCLANG_PATH`, `PA_AI_MODELS` (mặc định
 * `D:\dev\models`), `CARGO_TARGET_DIR`. Bộ cài chưa ký số.
 */
import { execFileSync, execSync } from "node:child_process";
import { createHash } from "node:crypto";
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { missingDlls } from "./pe-imports.mjs";
import { buildNotices } from "./third-party-notices.mjs";

const at = (rel) => fileURLToPath(new URL(rel, import.meta.url));
const REPO = at("../../..");
const APP = at("..");

/** DLL của LibRaw, khớp `WINDOWS_DLLS` trong `crates/pa-raw/build.rs`. */
const LIBRAW_DLLS = ["raw_r.dll", "jpeg62.dll", "lcms2-2.dll", "libz.dll", "jasper.dll"];

/** Runtime Visual C++ (đặt cạnh exe thay cho bộ cài VC++ riêng), theo thư mục con của Redist. */
const VC_DLLS = {
  CRT: ["msvcp140.dll", "msvcp140_1.dll", "vcruntime140.dll", "vcruntime140_1.dll"],
  OpenMP: ["vcomp140.dll"],
};

/** Dừng với thông báo lỗi. */
function fail(message) {
  console.error(`build-installer: ${message}`);
  process.exit(1);
}

/** Chạy lệnh qua shell, in thẳng ra màn hình; lỗi thì dừng. */
const run = (command, cwd) => execSync(command, { cwd, stdio: "inherit" });

/** SHA-256 (hex) của một file. */
const sha256 = (path) => createHash("sha256").update(readFileSync(path)).digest("hex");

/**
 * Thư mục redist x64 mới nhất của Visual Studio.
 * @returns {string} vd. `…/VC/Redist/MSVC/14.44.35112/x64`
 */
function vcRedistDir() {
  const vswhere = join(
    process.env["ProgramFiles(x86)"] ?? "C:\\Program Files (x86)",
    "Microsoft Visual Studio/Installer/vswhere.exe",
  );
  const root = execFileSync(
    vswhere,
    ["-latest", "-products", "*", "-property", "installationPath"],
    { encoding: "utf8" },
  ).trim();
  const base = join(root, "VC/Redist/MSVC");
  const version = readdirSync(base)
    .filter((v) => /^\d+\./.test(v))
    .sort((a, b) => a.localeCompare(b, "en", { numeric: true }))
    .at(-1);
  if (!version) fail(`không thấy Visual C++ Redist trong ${base}`);
  return join(base, version, "x64");
}

/**
 * Danh sách model app cần, đọc từ mã nguồn để không phải khai báo hai nơi.
 * @returns {{ file: string, sha256: string }[]}
 */
function modelSpecs() {
  const source = readFileSync(join(REPO, "crates/pa-ai/src/models.rs"), "utf8");
  const specs = [...source.matchAll(/file: "([^"]+\.onnx)",\s*sha256: "([0-9a-f]{64})"/g)].map(
    ([, file, hash]) => ({ file, sha256: hash }),
  );
  const declared = source.match(/: ModelSpec = ModelSpec \{/g)?.length ?? 0;
  if (specs.length === 0 || specs.length !== declared) {
    fail(`đọc được ${specs.length}/${declared} model trong models.rs; định dạng file đã đổi?`);
  }
  return specs;
}

if (process.platform !== "win32") fail("chỉ chạy trên Windows");
if (!process.env.VCPKG_ROOT) fail("chưa đặt VCPKG_ROOT (xem docs/guides/dev-setup.md)");

run("node scripts/brand-config.mjs", APP);
run("cargo build --release --locked -p pa-ai-worker", REPO);

const { target_directory: target } = JSON.parse(
  execFileSync("cargo", ["metadata", "--format-version", "1", "--no-deps"], {
    cwd: REPO,
    maxBuffer: 2 ** 26,
  }),
);
const release = join(target, "release");
const stage = join(release, "installer-stage");
rmSync(stage, { recursive: true, force: true });
mkdirSync(join(stage, "models"), { recursive: true });

/** Đường dẫn trong bộ cài (tương đối với exe) của mọi file đã gom. */
const payload = [];
/** Chép một file vào thư mục gom. */
function add(source, dest) {
  if (!existsSync(source)) fail(`thiếu file ${source}`);
  copyFileSync(source, join(stage, dest));
  payload.push(dest);
}

for (const f of ["pa-ai-worker.exe", "DirectML.dll"]) add(join(release, f), f);
const vcpkg = join(process.env.VCPKG_ROOT, "installed/x64-windows");
for (const f of LIBRAW_DLLS) add(join(vcpkg, "bin", f), f);
const redist = vcRedistDir();
for (const [part, files] of Object.entries(VC_DLLS)) {
  const dir = readdirSync(redist).find((d) => new RegExp(`^Microsoft\\.VC\\d+\\.${part}$`).test(d));
  if (!dir) fail(`không thấy Microsoft.VC*.${part} trong ${redist}`);
  for (const f of files) add(join(redist, dir, f), f);
}
const models = process.env.PA_AI_MODELS ?? "D:\\dev\\models";
for (const m of modelSpecs()) {
  add(join(models, m.file), `models/${m.file}`);
  if (sha256(join(stage, "models", m.file)) !== m.sha256) fail(`${m.file}: sai SHA-256`);
}
writeFileSync(join(stage, "THIRD-PARTY-NOTICES.txt"), buildNotices(join(vcpkg, "share")));
payload.push("THIRD-PARTY-NOTICES.txt");

const slash = (p) => p.replaceAll("\\", "/");
const config = {
  bundle: {
    active: true,
    targets: ["nsis"],
    resources: Object.fromEntries(payload.map((f) => [slash(join(stage, f)), f])),
    windows: {
      webviewInstallMode: { type: "downloadBootstrapper", silent: true },
      nsis: { installMode: "currentUser", languages: ["Vietnamese", "English"] },
    },
  },
};
writeFileSync(
  join(APP, "src-tauri/tauri.installer.conf.json"),
  `${JSON.stringify(config, null, 2)}\n`,
);

const bundleDir = join(release, "bundle/nsis");
rmSync(bundleDir, { recursive: true, force: true });
run(
  "pnpm exec tauri build --bundles nsis --config src-tauri/tauri.brand.conf.json --config src-tauri/tauri.installer.conf.json",
  APP,
);

const binaries = payload.filter((f) => /\.(exe|dll)$/i.test(f)).map((f) => join(stage, f));
const missing = missingDlls([join(release, "pa-desktop.exe"), ...binaries]);
if (missing.length > 0) fail(`bộ cài thiếu DLL:\n  ${missing.join("\n  ")}`);

const installer = readdirSync(bundleDir).find((f) => f.endsWith("-setup.exe"));
if (!installer) fail(`không thấy bộ cài trong ${bundleDir}`);
const path = join(bundleDir, installer);
console.log(
  `\nbuild-installer: xong, ${payload.length} file kèm theo (${relative(REPO, stage) || stage})`,
);
console.log(`  ${path}`);
console.log(`  ${(readFileSync(path).length / 1e6).toFixed(0)} MB, SHA-256 ${sha256(path)}`);
