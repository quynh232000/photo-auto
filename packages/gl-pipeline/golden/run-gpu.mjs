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
 * - Mỗi ca render thêm lần nữa từ bản RGB9E5 của cùng ảnh (đường của lưới cảnh) và phải trùng với bản
 *   RGBA16F tới sai số lượng tử; nhờ vậy ngưỡng ΔE của ADR-03 phủ cả hai đường.
 * - Ảnh nạp theo dải (`createImageSmoothly`, đường của màn Chỉnh màu) phải ra đúng hình của ảnh nạp một lần.
 * - Kiểm tra đường ảnh xem trước (`createImageFromDisplay`): vẽ với recipe mặc định phải ra lại đúng ảnh
 *   nguồn, ở vài mức nền phơi sáng.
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

/** Chênh lệch trung bình tối đa giữa hai đường nạp ảnh (đơn vị 1/255). */
const MAX_FORMAT_DIFF = 0.5;
/** Chênh lệch lớn nhất cho phép giữa ảnh xem trước và chính nó sau khi qua pipeline (đơn vị 1/255). */
const MAX_PREVIEW_DIFF = 2;

const here = dirname(fileURLToPath(import.meta.url));
const dir = process.argv[2];
if (!dir) {
  console.error("Cách dùng: node run-gpu.mjs <thư-mục golden>");
  process.exit(2);
}

const manifest = JSON.parse(await readFile(join(dir, "manifest.json"), "utf8"));
const inputB64 = (await readFile(join(dir, "input.f16"))).toString("base64");
const maskB64 = (await readFile(join(dir, "mask.f32"))).toString("base64");
const skinB64 = (await readFile(join(dir, "skin.rgba"))).toString("base64");
const personB64 = (await readFile(join(dir, "person.r8"))).toString("base64");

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
    ({ b64, mask, skin, person, width, height }) => {
      const decode = (text) => {
        const bin = atob(text);
        const bytes = new Uint8Array(bin.length);
        for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
        return bytes.buffer;
      };
      const canvas = document.getElementById("c");
      canvas.width = width;
      canvas.height = height;
      // f16 → số thực, rồi đóng gói ba kênh chung một số mũ như `proxy.rs` của app.
      const toFloat = (h) => {
        const sign = h & 0x8000 ? -1 : 1;
        const exponent = (h >> 10) & 31;
        const fraction = h & 0x3ff;
        if (exponent === 0) return sign * fraction * 2 ** -24;
        return sign * (1 + fraction / 1024) * 2 ** (exponent - 15);
      };
      const toRgb9e5 = (half) => {
        const out = new Uint32Array(half.length / 4);
        for (let i = 0; i < out.length; i++) {
          const rgb = [0, 1, 2].map((c) => Math.max(0, toFloat(half[i * 4 + c])));
          const max = Math.max(...rgb);
          let e = Math.max(-16, max > 0 ? Math.floor(Math.log2(max)) : -16) + 16;
          if (Math.floor(max * 2 ** (24 - e) + 0.5) >= 512) e++;
          const [r, g, b] = rgb.map((v) => Math.floor(v * 2 ** (24 - e) + 0.5));
          out[i] = (r | (g << 9) | (b << 18) | (e << 27)) >>> 0;
        }
        return out;
      };
      const pipeline = new window.GlPipeline.GlColorPipeline(canvas);
      const half = new Uint16Array(decode(b64));
      const toneMask = {
        width: mask.width,
        height: mask.height,
        data: new Float32Array(decode(mask.b64)),
      };
      const skinMap = {
        width: skin.width,
        height: skin.height,
        data: new Uint8Array(decode(skin.b64)),
        faces: skin.faces,
      };
      const personMask = { ...person, data: new Uint8Array(decode(person.b64)) };
      const packed = toRgb9e5(half);
      window.__golden = {
        pipeline,
        gl: canvas.getContext("webgl2"),
        width,
        height,
        /** Ảnh test ở hai định dạng, cùng một nền phơi sáng. */
        images: (baselineEv) =>
          [half, packed].map((data) => {
            const image = pipeline.createImage({ width, height, data, baselineEv }, toneMask);
            pipeline.setImageSkin(image, skinMap);
            pipeline.setImagePerson(image, personMask);
            return image;
          }),
      };
      const gl = window.__golden.gl;
      const dbg = gl.getExtension("WEBGL_debug_renderer_info");
      return dbg ? gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
    },
    {
      b64: inputB64,
      mask: { b64: maskB64, width: manifest.maskWidth, height: manifest.maskHeight },
      skin: {
        b64: skinB64,
        width: manifest.skinWidth,
        height: manifest.skinHeight,
        faces: manifest.skinFaces,
      },
      person: { b64: personB64, width: manifest.personWidth, height: manifest.personHeight },
      width: manifest.width,
      height: manifest.height,
    },
  );

  await mkdir(join(dir, "gpu"), { recursive: true });
  await writeFile(join(dir, "gpu", "renderer.txt"), `${renderer}\n`);
  console.log(`golden-gpu: ${browser.browserType().name()} (${channel}) · ${renderer}`);

  let worst = 0;
  for (const c of manifest.cases) {
    const lut = c.lut ? JSON.parse(await readFile(join(dir, c.lut), "utf8")) : null;
    const { b64, formatDiff } = await page.evaluate(
      ({ recipe, baselineEv, lut }) => {
        const { pipeline, gl, width, height, images } = window.__golden;
        pipeline.uploadCreativeLut(
          lut ? { size: lut.size, data: new Float32Array(lut.data) } : null,
        );
        const [px, packed] = images(baselineEv).map((image) => {
          pipeline.bindImage(image);
          pipeline.render(recipe);
          const out = new Uint8Array(width * height * 4);
          gl.readPixels(0, 0, width, height, gl.RGBA, gl.UNSIGNED_BYTE, out);
          pipeline.deleteImage(image);
          return out;
        });
        // Ảnh thu nhỏ (RGB9E5) cố ý không khử nhiễu.
        const formatDiff = recipe.effects?.denoise
          ? 0
          : px.reduce((sum, v, i) => sum + Math.abs(v - packed[i]), 0) / px.length;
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
        return { b64: btoa(s), formatDiff };
      },
      { recipe: c.recipe, baselineEv: c.baselineEv, lut },
    );
    worst = Math.max(worst, formatDiff);
    if (formatDiff > MAX_FORMAT_DIFF) {
      throw new Error(`${c.name}: RGB9E5 lệch RGBA16F ${formatDiff.toFixed(2)}/255`);
    }
    await writeFile(join(dir, "gpu", `${c.name}.rgba`), Buffer.from(b64, "base64"));
  }
  // Nạp theo dải: ảnh đủ lớn để phải chia nhiều dải, dải cuối thiếu hàng, mỗi hàng một màu riêng.
  const stripDiff = await page.evaluate(async () => {
    const { pipeline, gl, width, height } = window.__golden;
    const image = { width: 1024, height: 1700, baselineEv: 1.2 };
    const data = new Uint16Array(image.width * image.height * 4);
    for (let i = 0; i < data.length; i++) {
      const y = Math.floor(i / (image.width * 4));
      data[i] = i % 4 === 3 ? 0x3c00 : 0x3000 + ((y * 37 + i * 11) % 0x0c00);
    }
    const shot = (gpu) => {
      pipeline.bindImage(gpu);
      pipeline.render(window.GlPipeline.defaultRecipe());
      const px = new Uint8Array(width * height * 4);
      gl.readPixels(0, 0, width, height, gl.RGBA, gl.UNSIGNED_BYTE, px);
      pipeline.deleteImage(gpu);
      return px;
    };
    pipeline.uploadCreativeLut(null);
    const whole = shot(pipeline.createImage({ ...image, data }));
    const { signal } = new AbortController();
    const strips = shot(await pipeline.createImageSmoothly({ ...image, data }, null, signal));
    if (whole.every((v) => v === whole[0])) throw new Error("Ảnh thử không có chi tiết");
    return whole.reduce((worst, v, i) => Math.max(worst, Math.abs(v - strips[i])), 0);
  });
  if (stripDiff !== 0) throw new Error(`Ảnh nạp theo dải lệch ${stripDiff}/255`);
  // Ảnh xem trước: màu ngẫu nhiên phủ cả khối sRGB, kèm dải xám đủ 256 mức.
  const previewDiff = await page.evaluate(async () => {
    const { pipeline, gl, width, height } = window.__golden;
    const { data } = new ImageData(width, height);
    let state = 1;
    for (let i = 0; i < data.length; i++) {
      state = (state * 1103515245 + 12345) & 0x7fffffff;
      const gray = Math.min(255, (i >> 2) % width);
      data[i] = i % 4 === 3 ? 255 : i < width * 4 * 8 ? gray : state >> 16;
    }
    const source = await createImageBitmap(new ImageData(data, width, height), {
      colorSpaceConversion: "none",
    });
    pipeline.uploadCreativeLut(null);
    let worst = 0;
    for (const baselineEv of [0.23, 1.2, 1.9]) {
      const image = pipeline.createImageFromDisplay(source, baselineEv);
      pipeline.bindImage(image);
      pipeline.render(window.GlPipeline.defaultRecipe());
      const px = new Uint8Array(data.length);
      gl.readPixels(0, 0, width, height, gl.RGBA, gl.UNSIGNED_BYTE, px);
      pipeline.deleteImage(image);
      for (let y = 0; y < height; y++) {
        for (let x = 0; x < width * 4; x++) {
          const got = px[(height - 1 - y) * width * 4 + x];
          worst = Math.max(worst, Math.abs(got - data[y * width * 4 + x]));
        }
      }
    }
    return worst;
  });
  if (previewDiff > MAX_PREVIEW_DIFF) {
    throw new Error(`Ảnh xem trước lệch ${previewDiff}/255 sau khi qua pipeline`);
  }
  console.log(`golden-gpu: đã render ${manifest.cases.length} ca`);
  console.log(`golden-gpu: ảnh xem trước qua pipeline lệch tối đa ${previewDiff}/255`);
  console.log(`golden-gpu: RGB9E5 lệch RGBA16F trung bình tối đa ${worst.toFixed(3)}/255`);
} finally {
  await browser.close();
}
