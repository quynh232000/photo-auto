/**
 * @module third-party-notices
 * Dựng nội dung `THIRD-PARTY-NOTICES.txt` cho bộ cài: thư viện native, model AI, crate Rust thực
 * sự vào bản Windows (theo `cargo metadata`) và gói JS production (theo `pnpm licenses`).
 * Văn bản giống hệt nhau chỉ in một lần, kèm danh sách thành phần dùng nó.
 */
import { execFileSync, execSync } from "node:child_process";
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const at = (rel) => fileURLToPath(new URL(rel, import.meta.url));
const LICENSE_FILE = /^(licen[sc]e|copying|notice|unlicense)/i;

/**
 * Một thành phần bên thứ ba.
 * @typedef {{ name: string, license: string, source: string, texts: string[] }} Component
 */

/** Đọc file văn bản, chuẩn hoá xuống dòng để so trùng được. */
const readText = (path) => readFileSync(path, "utf8").replace(/\r\n/g, "\n").trim();

/** Nội dung mọi file giấy phép ở ngay trong một thư mục. */
const licenseTexts = (dir) =>
  readdirSync(dir, { withFileTypes: true })
    .filter((e) => e.isFile() && LICENSE_FILE.test(e.name))
    .map((e) => readText(join(dir, e.name)));

/**
 * Crate Rust được link vào app và worker (bỏ build-/dev-dependency và crate của repo).
 * @returns {Component[]}
 */
function rustCrates() {
  const target = "x86_64-pc-windows-msvc";
  const meta = JSON.parse(
    execFileSync(
      "cargo",
      ["metadata", "--format-version", "1", "--locked", "--filter-platform", target],
      { cwd: at("../../.."), maxBuffer: 2 ** 28 },
    ),
  );
  const packages = new Map(meta.packages.map((p) => [p.id, p]));
  const nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
  const seen = new Set();
  const queue = meta.packages
    .filter((p) => p.name === "pa-desktop" || p.name === "pa-ai-worker")
    .map((p) => p.id);
  while (queue.length > 0) {
    const id = queue.pop();
    if (seen.has(id)) continue;
    seen.add(id);
    for (const dep of nodes.get(id).deps) {
      if (dep.dep_kinds.some((k) => k.kind === null)) queue.push(dep.pkg);
    }
  }
  return [...seen]
    .map((id) => packages.get(id))
    .filter((p) => p.source !== null)
    .map((p) => ({
      name: `${p.name} ${p.version}`,
      license: p.license ?? "see text",
      source: `https://crates.io/crates/${p.name}/${p.version}`,
      texts: licenseTexts(dirname(p.manifest_path)),
    }));
}

/**
 * Gói JS production của app.
 * @returns {Component[]}
 */
function jsPackages() {
  // pnpm là file .cmd trên Windows nên phải chạy qua shell.
  const out = execSync("pnpm licenses list --prod --json", { cwd: at(".."), encoding: "utf8" });
  return Object.entries(JSON.parse(out)).flatMap(([license, items]) =>
    items.map((p) => ({
      name: `${p.name} ${p.versions.join(", ")}`,
      license,
      source: p.homepage ?? `https://www.npmjs.com/package/${p.name}`,
      texts: p.paths.flatMap(licenseTexts),
    })),
  );
}

/**
 * Thư viện native và model AI (khai báo tay, văn bản lấy từ vcpkg và `licenses/`).
 * @param {string} vcpkgShare thư mục `share` của vcpkg triplet
 * @returns {Component[]}
 */
function nativeAndModels(vcpkgShare) {
  const vcpkg = (port) => [readText(join(vcpkgShare, port, "copyright"))];
  const local = (...files) => files.map((f) => readText(at(`../licenses/${f}`)));
  const apache = local("apache-2.0.txt");
  return [
    {
      name: "LibRaw (raw_r.dll, unmodified, dynamically linked; you may replace the DLL)",
      license: "LGPL-2.1",
      source: "https://github.com/LibRaw/LibRaw",
      texts: vcpkg("libraw"),
    },
    {
      name: "Little CMS 2 (lcms2-2.dll)",
      license: "MIT",
      source: "https://www.littlecms.com",
      texts: vcpkg("lcms"),
    },
    {
      name: "libjpeg-turbo (jpeg62.dll)",
      license: "IJG AND BSD-3-Clause",
      source: "https://libjpeg-turbo.org",
      texts: vcpkg("libjpeg-turbo"),
    },
    {
      name: "JasPer (jasper.dll)",
      license: "JasPer-2.0",
      source: "https://github.com/jasper-software/jasper",
      texts: vcpkg("jasper"),
    },
    { name: "zlib (libz.dll)", license: "Zlib", source: "https://zlib.net", texts: vcpkg("zlib") },
    {
      name: "ONNX Runtime 1.31.0",
      license: "MIT",
      source: "https://github.com/microsoft/onnxruntime",
      texts: local("onnxruntime-LICENSE.txt", "onnxruntime-ThirdPartyNotices.txt"),
    },
    {
      name: "DirectML 1.15.4 (DirectML.dll)",
      license: "Microsoft Software License Terms",
      source: "https://www.nuget.org/packages/Microsoft.AI.DirectML/1.15.4",
      texts: local("directml-LICENSE.txt"),
    },
    {
      name: "Microsoft Visual C++ Runtime",
      license: "Microsoft Visual Studio distributable code",
      source: "https://learn.microsoft.com/visualstudio/releases/2022/redistribution",
      texts: [],
    },
    {
      name: "YuNet face detector (model)",
      license: "MIT",
      source: "https://github.com/opencv/opencv_zoo",
      texts: local("yunet-LICENSE.txt"),
    },
    {
      name: "MediaPipe Face Landmarker, Selfie Multiclass (models, converted to ONNX)",
      license: "Apache-2.0",
      source: "https://github.com/google-ai-edge/mediapipe",
      texts: apache,
    },
    {
      name: "MobileNetV3-Large ra_in1k from timm (model, trimmed)",
      license: "Apache-2.0",
      source: "https://huggingface.co/timm/mobilenetv3_large_100.ra_in1k",
      texts: apache,
    },
    {
      name: "LaMa big-lama (model, converted to ONNX and modified)",
      license: "Apache-2.0",
      source: "https://github.com/advimman/lama",
      texts: apache,
    },
    {
      name: "AuraFace-v1 (model, converted to 16-bit)",
      license: "Apache-2.0",
      source: "https://huggingface.co/fal/AuraFace-v1",
      texts: apache,
    },
  ];
}

/**
 * Dựng toàn bộ nội dung file thông báo.
 * @param {string} vcpkgShare thư mục `share` của vcpkg triplet (`<root>/installed/x64-windows/share`)
 * @returns {string} văn bản UTF-8
 */
export function buildNotices(vcpkgShare) {
  const byName = (a, b) => a.name.localeCompare(b.name, "en");
  const components = [
    ...nativeAndModels(vcpkgShare),
    ...rustCrates().sort(byName),
    ...jsPackages().sort(byName),
  ];
  /** Văn bản giấy phép → các thành phần dùng nó. */
  const texts = new Map();
  for (const c of components) {
    for (const t of new Set(c.texts)) texts.set(t, [...(texts.get(t) ?? []), c.name]);
  }
  const rule = "=".repeat(80);
  return [
    "THIRD-PARTY NOTICES",
    "",
    "This application includes the following third-party components.",
    "Source code of each open-source component is available at the listed address.",
    "",
    ...components.map((c) => `- ${c.name}\n    License: ${c.license}\n    ${c.source}`),
    ...[...texts].map(([text, users]) => `\n${rule}\n${users.join("\n")}\n${rule}\n\n${text}`),
    "",
  ].join("\n");
}
