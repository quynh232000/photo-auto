/**
 * @module gl-pipeline/golden/run-gpu
 * Bước GPU của golden-image test ADR-03: render từng ca trong `<dir>/manifest.json` bằng chính
 * `GlColorPipeline` (WebGL2) trong trình duyệt headless, ghi `<dir>/gpu/<ca>.rgba`.
 * Bước trước (`golden export`) và bước sau (`golden compare`) do `pa-color` làm; xem
 * `crates/pa-color/examples/golden.rs` và `scripts/golden-color.mjs`.
 *
 * - Đóng gói `src/index.ts` bằng esbuild thành IIFE (biến toàn cục `GlPipeline`).
 * - Điều khiển trình duyệt bằng `playwright-core` (không tải trình duyệt riêng): mặc định Edge
 *   trên Windows, Chrome ở nơi khác; đổi bằng `PA_GOLDEN_BROWSER` (`msedge`, `chrome`, `chromium`)
 *   hoặc trỏ thẳng file chạy bằng `PA_GOLDEN_BROWSER_PATH`.
 * - `PA_GOLDEN_SWIFTSHADER=1`: ép WebGL chạy phần mềm (SwiftShader), giống máy CI không có GPU.
 * - Đọc điểm ảnh bằng `readPixels` ngay sau `render()` (cùng tác vụ, không cần
 *   `preserveDrawingBuffer`) rồi lật hàng để hàng trên cùng đứng trước, khớp với CPU.
 *
 * Cách chạy: `node packages/gl-pipeline/golden/run-gpu.mjs <dir>`
 */
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";
import { chromium } from "playwright-core";

const here = dirname(fileURLToPath(import.meta.url));
const dir = process.argv[2];
if (!dir) {
  console.error("Cách dùng: node run-gpu.mjs <thư-mục golden>");
  process.exit(2);
}

const manifest = JSON.parse(await readFile(join(dir, "manifest.json"), "utf8"));
const inputB64 = (await readFile(join(dir, "input.f16"))).toString("base64");

const bundle = await build({
  entryPoints: [resolve(here, "../src/index.ts")],
  bundle: true,
  write: false,
  format: "iife",
  globalName: "GlPipeline",
  target: "es2022",
  logLevel: "silent",
});

const channel =
  process.env.PA_GOLDEN_BROWSER ?? (process.platform === "win32" ? "msedge" : "chrome");
const args = process.env.PA_GOLDEN_SWIFTSHADER
  ? ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"]
  : ["--ignore-gpu-blocklist"];
const browser = await chromium.launch({
  headless: true,
  args,
  ...(process.env.PA_GOLDEN_BROWSER_PATH
    ? { executablePath: process.env.PA_GOLDEN_BROWSER_PATH }
    : channel === "chromium"
      ? {}
      : { channel }),
});

try {
  const page = await browser.newPage();
  page.on("pageerror", (err) => console.error(`[trang] ${err.message}`));
  await page.setContent("<!doctype html><canvas id='c'></canvas>");
  await page.addScriptTag({ content: bundle.outputFiles[0].text });

  // Nạp ảnh vào trang một lần, tạo pipeline.
  const renderer = await page.evaluate(
    ({ b64, width, height }) => {
      const bin = atob(b64);
      const bytes = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
      const canvas = document.getElementById("c");
      canvas.width = width;
      canvas.height = height;
      const pipeline = new window.GlPipeline.GlColorPipeline(canvas);
      pipeline.uploadWorkingImageF16(width, height, new Uint16Array(bytes.buffer));
      window.__golden = { pipeline, gl: canvas.getContext("webgl2"), width, height };
      const gl = window.__golden.gl;
      const dbg = gl.getExtension("WEBGL_debug_renderer_info");
      return dbg ? gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
    },
    { b64: inputB64, width: manifest.width, height: manifest.height },
  );

  await mkdir(join(dir, "gpu"), { recursive: true });
  await writeFile(join(dir, "gpu", "renderer.txt"), `${renderer}\n`);
  console.log(`golden-gpu: ${browser.browserType().name()} (${channel}) · ${renderer}`);

  for (const c of manifest.cases) {
    const lut = c.lut ? JSON.parse(await readFile(join(dir, c.lut), "utf8")) : null;
    const b64 = await page.evaluate(
      ({ recipe, lut }) => {
        const { pipeline, gl, width, height } = window.__golden;
        pipeline.uploadCreativeLut(
          lut ? { size: lut.size, data: new Float32Array(lut.data) } : null,
        );
        pipeline.render(recipe);
        const px = new Uint8Array(width * height * 4);
        gl.readPixels(0, 0, width, height, gl.RGBA, gl.UNSIGNED_BYTE, px);
        // readPixels trả hàng dưới cùng trước: lật lại cho hàng trên cùng đứng trước.
        const out = new Uint8Array(px.length);
        const stride = width * 4;
        for (let y = 0; y < height; y++) {
          out.set(px.subarray((height - 1 - y) * stride, (height - y) * stride), y * stride);
        }
        let s = "";
        for (let i = 0; i < out.length; i += 0x8000) {
          s += String.fromCharCode.apply(null, out.subarray(i, i + 0x8000));
        }
        return btoa(s);
      },
      { recipe: c.recipe, lut },
    );
    await writeFile(join(dir, "gpu", `${c.name}.rgba`), Buffer.from(b64, "base64"));
  }
  console.log(`golden-gpu: đã render ${manifest.cases.length} ca`);
} finally {
  await browser.close();
}
