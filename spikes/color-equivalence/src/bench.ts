import { invoke } from "@tauri-apps/api/core";
import { type Params, Pipeline } from "./pipeline";

/**
 * @module bench
 * Điều phối bài đo D3 trong trang web: nạp ảnh qua `pa://`, chạy lượt so khớp màu, đo fps, soạn phần báo cáo fps.
 */

/** Một ảnh làm việc (từ `index.json`). */
export interface ImageEntry {
  file: string;
  width: number;
  height: number;
  camera: string;
}

/** Cấu hình lần chạy, nhận từ lệnh Rust `get_job`. */
export interface Job {
  auto: boolean;
  label: string;
  gpu: WebGLPowerPreference;
  images: ImageEntry[];
  recipes: { name: string; params: Params }[];
  lut_size: number;
  lut_name: string;
  fps_image: number;
}

/** Thống kê so khớp của một lần render, do Rust trả về. */
export interface SubmitResult {
  de_mean: number;
  de_p99: number;
  de_max: number;
  max_code_diff: number;
  cpu_ms: number;
}

const PA = navigator.userAgent.includes("Windows") ? "http://pa.localhost" : "pa://localhost";

/** Tải dữ liệu nhị phân qua `pa://` (Windows: http://pa.localhost). */
async function fetchBin(path: string): Promise<ArrayBuffer> {
  const r = await fetch(`${PA}/${path}`, { cache: "no-store" });
  if (!r.ok) throw new Error(`${path}: ${r.status} ${await r.text()}`);
  return r.arrayBuffer();
}

/** Nạp ảnh thứ `i` lên GPU. */
export async function loadImage(pl: Pipeline, job: Job, i: number) {
  const e = job.images[i];
  pl.setImage(e.width, e.height, new Uint16Array(await fetchBin(`img/${i}`)));
}

/** Nạp creative LUT lên GPU (một lần cho cả lượt chạy). */
export async function setup(pl: Pipeline, job: Job) {
  pl.setLut(job.lut_size, new Float32Array(await fetchBin("lut")));
}

/**
 * Lượt so khớp màu: mọi ảnh × mọi recipe × 2 chế độ (tính trực tiếp, LUT nướng).
 * Kết quả GPU đổi sang RGB u16 rồi gửi cho Rust qua lệnh `submit`.
 * @param onRow gọi sau mỗi lần so, để cập nhật trạng thái trên màn hình
 * @returns thời gian đọc ngược framebuffer của từng lần (ms)
 */
export async function equivalence(
  pl: Pipeline,
  job: Job,
  onRow: (msg: string, r?: SubmitResult) => void,
): Promise<{ readbackMs: number[] }> {
  const readbackMs: number[] = [];
  for (let i = 0; i < job.images.length; i++) {
    await loadImage(pl, job, i);
    const { width: w, height: h } = job.images[i];
    const f32 = new Float32Array(w * h * 4);
    const u16 = new Uint16Array(w * h * 3);
    for (let r = 0; r < job.recipes.length; r++) {
     for (const variant of [0, 1]) {
      pl.baked = variant === 1;
      pl.setParams(job.recipes[r].params);
      const t0 = performance.now();
      pl.renderToFloat(f32);
      readbackMs.push(performance.now() - t0);
      for (let k = 0, o = 0; k < f32.length; k += 4, o += 3) {
        u16[o] = Math.round(Math.min(Math.max(f32[k], 0), 1) * 65535);
        u16[o + 1] = Math.round(Math.min(Math.max(f32[k + 1], 0), 1) * 65535);
        u16[o + 2] = Math.round(Math.min(Math.max(f32[k + 2], 0), 1) * 65535);
      }
      const res = await invoke<SubmitResult>("submit", new Uint8Array(u16.buffer), {
        headers: { "x-image": String(i), "x-recipe": String(r), "x-variant": String(variant) },
      });
      onRow(`${i + 1}/${job.images.length} ${job.images[i].file} · ${job.recipes[r].name}${variant ? " (LUT nướng)" : ""}`, res);
     }
    }
    pl.baked = false;
  }
  return { readbackMs };
}

/** Phân vị `p` (0..100) của dãy số. */
function pct(xs: number[], p: number): number {
  const s = [...xs].sort((a, b) => a - b);
  return s[Math.min(s.length - 1, Math.max(0, Math.ceil((p / 100) * s.length) - 1))];
}

/** Kết quả đo fps của một kịch bản kéo thanh trượt. */
export interface FpsResult {
  recipe: string;
  mode: string;
  gpuMsMed: number; // render + 1-px sync, back to back
  gpuMsP95: number;
  rafFps: number; // requestAnimationFrame loop with a uniform change per frame
  rafSlowFrames: number; // frames slower than 20 ms (below 50 fps)
  rafFrames: number;
}

/** Chờ khung hình kế tiếp; trả về thời điểm của khung đó. */
const nextFrame = () => new Promise<number>((r) => requestAnimationFrame(r));

/**
 * Đo fps khi kéo thanh trượt: mỗi khung đổi một tham số rồi render toàn bộ pipeline ra canvas cỡ ảnh.
 * @param baked dùng LUT nướng cho bước 7–10
 * @param hslDrag true = kéo HSL (phải nướng lại mỗi khung); false = kéo exposure
 */
export async function fps(pl: Pipeline, job: Job, recipeIdx: number, baked: boolean, hslDrag = false): Promise<FpsResult> {
  const p = job.recipes[recipeIdx].params;
  pl.baked = baked;
  pl.setParams(p);
  const step = (k: number) => {
    if (hslDrag) {
      const q = { ...p, use_hsl: true, hsl: p.hsl.map((b, i) => (i === 1 ? [b[0], Math.sin(k / 10) * 0.3, b[2]] : b)) };
      pl.setParams(q);
    } else {
      pl.setExposure(p, Math.sin(k / 10) * 0.5);
    }
  };
  const sync: number[] = [];
  for (let k = 0; k < 10; k++) {
    pl.renderToCanvas();
    pl.sync();
  }
  for (let k = 0; k < 60; k++) {
    step(k);
    const t = performance.now();
    pl.renderToCanvas();
    pl.sync();
    sync.push(performance.now() - t);
  }
  // rAF loop for ~4 s
  const stamps: number[] = [];
  let k = 0;
  await nextFrame();
  const start = performance.now();
  while (performance.now() - start < 4000) {
    step(k++);
    pl.renderToCanvas();
    stamps.push(await nextFrame());
  }
  const deltas = stamps.slice(1).map((t, i) => t - stamps[i]);
  const elapsed = stamps[stamps.length - 1] - stamps[0];
  pl.baked = false;
  return {
    recipe: job.recipes[recipeIdx].name,
    mode: `${baked ? `LUT nướng ${pl.bakeSize}³` : "tính chính xác"} · kéo ${hslDrag ? "HSL" : "exposure"}`,
    gpuMsMed: pct(sync, 50),
    gpuMsP95: pct(sync, 95),
    rafFps: (deltas.length / elapsed) * 1000,
    rafSlowFrames: deltas.filter((d) => d > 20).length,
    rafFrames: deltas.length,
  };
}

/** Soạn phần "Kéo thanh trượt (fps)" của báo cáo. */
export function fpsMarkdown(job: Job, res: FpsResult[], readbackMs: number[]): string {
  const e = job.images[job.fps_image];
  const L = [
    `## Kéo thanh trượt (fps)`,
    "",
    `Ảnh ${e.file} (${e.width}×${e.height}), canvas = kích thước ảnh, mỗi khung đổi exposure rồi chạy toàn bộ pipeline.`,
    "",
    "| Recipe | Chế độ | GPU ms/khung (trung vị) | GPU ms P95 | fps tối đa ước tính | fps rAF đo được | khung > 20 ms | ≥ 50 fps |",
    "|---|---|---:|---:|---:|---:|---:|:-:|",
  ];
  for (const r of res) {
    const ok = r.rafFps >= 50 && r.gpuMsP95 < 20;
    L.push(
      `| ${r.recipe} | ${r.mode} | ${r.gpuMsMed.toFixed(2)} | ${r.gpuMsP95.toFixed(2)} | ${(1000 / r.gpuMsMed).toFixed(0)} | ${r.rafFps.toFixed(1)} | ${r.rafSlowFrames}/${r.rafFrames} | ${ok ? "✅" : "❌"} |`,
    );
  }
  L.push(
    "",
    "- GPU ms/khung: vẽ + `readPixels` 1 px để buộc GPU xong, chạy liên tục (gồm cả độ trễ đồng bộ, nên là cận trên).",
    "- fps rAF: bị giới hạn bởi tần số quét màn hình (60 Hz).",
    `- Readback RGBA32F toàn ảnh (chỉ dùng cho kiểm thử): trung vị ${pct(readbackMs, 50).toFixed(0)} ms.`,
    "",
  );
  return L.join("\n");
}
