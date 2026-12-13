import { invoke } from "@tauri-apps/api/core";
import { Gl, type Format } from "./gl";

export interface ImageMeta {
  key: string;
  width: number;
  height: number;
  format: Format;
  bytes: number;
  checksum: number;
}

export interface Config {
  auto: boolean;
  iterations: number;
  label: string;
  gpu: WebGLPowerPreference;
  images: ImageMeta[];
  transports: { http_port: number; http_token: string; shared_buffer: boolean };
}

export type Method = "pa-mem" | "pa-disk" | "invoke-raw" | "http-local" | "sb-cached" | "sb-copy";
export const METHODS: Method[] = ["pa-mem", "pa-disk", "invoke-raw", "http-local", "sb-cached", "sb-copy"];

// WebView2 host object; absent on macOS/Linux.
interface SharedBufferEvent extends Event {
  additionalData: { key: string };
  getBuffer(): ArrayBuffer;
}
interface WebView2 {
  addEventListener(type: "sharedbufferreceived", cb: (e: SharedBufferEvent) => void): void;
  releaseBuffer(buf: ArrayBuffer): void;
}
const webview2: WebView2 | undefined = (window as unknown as { chrome?: { webview?: WebView2 } }).chrome?.webview;

const pendingShared = new Map<string, (buf: ArrayBuffer) => void>();
webview2?.addEventListener("sharedbufferreceived", (e) => {
  const key = e.additionalData.key;
  const resolve = pendingShared.get(key);
  pendingShared.delete(key);
  resolve?.(e.getBuffer());
});

export function methodsFor(cfg: Config): Method[] {
  return METHODS.filter((m) => !m.startsWith("sb-") || (cfg.transports.shared_buffer && webview2 !== undefined));
}

const METHOD_DESC: Record<Method, string> = {
  "pa-mem": "`pa://` handler async, ảnh nằm sẵn trong RAM (cache nóng)",
  "pa-disk": "`pa://` handler async, mỗi lần đọc lại file cache trên đĩa (page cache của OS nóng)",
  "invoke-raw": "`invoke` trả `tauri::ipc::Response` (IPC nhị phân)",
  "http-local": "HTTP server loopback `127.0.0.1:<port>/<token>/<key>` (tiny_http, ảnh trong RAM)",
  "sb-cached": "WebView2 SharedBuffer tạo sẵn 1 lần/ảnh (như slot cache mà decoder ghi thẳng vào), mỗi lần chỉ post",
  "sb-copy": "WebView2 SharedBuffer tạo mới + memcpy mỗi lần (trường hợp xấu nhất)",
};

interface Sample {
  ttfb: number; // request → response headers (protocol only)
  transfer: number; // request → full ArrayBuffer in JS
  gpu: number; // texSubImage2D + draw + readPixels sync
  total: number; // request → pixels on canvas
}

export interface Row {
  method: Method;
  image: ImageMeta;
  checksumOk: boolean;
  samples: Sample[];
}

// Windows (WebView2) maps custom schemes to http://<scheme>.localhost; macOS/Linux use <scheme>://localhost.
const PA_BASE = navigator.userAgent.includes("Windows") ? "http://pa.localhost" : "pa://localhost";

export function checksum(buf: ArrayBuffer): number {
  const w = new Uint32Array(buf);
  let h = 0x811c9dc5;
  for (let i = 0; i < w.length; i++) h = Math.imul(h ^ w[i], 16777619);
  return h >>> 0;
}

async function fetchBytes(cfg: Config, method: Method, key: string): Promise<{ buf: ArrayBuffer; ttfb: number }> {
  const t0 = performance.now();
  if (method === "sb-cached" || method === "sb-copy") {
    const got = new Promise<ArrayBuffer>((resolve, reject) => {
      pendingShared.set(key, resolve);
      setTimeout(() => reject(new Error(`SharedBuffer ${key}: no sharedbufferreceived within 5 s`)), 5000);
    });
    await invoke("post_shared", { key, reuse: method === "sb-cached" });
    const buf = await got;
    return { buf, ttfb: performance.now() - t0 };
  }
  if (method === "http-local") {
    const { http_port, http_token } = cfg.transports;
    const res = await fetch(`http://127.0.0.1:${http_port}/${http_token}/${key}`, { cache: "no-store" });
    const ttfb = performance.now() - t0;
    if (!res.ok) throw new Error(`${res.status} ${await res.text()}`);
    return { buf: await res.arrayBuffer(), ttfb };
  }
  if (method === "invoke-raw") {
    const buf = await invoke<ArrayBuffer>("get_image", { key });
    return { buf, ttfb: performance.now() - t0 };
  }
  const src = method === "pa-mem" ? "mem" : "disk";
  const res = await fetch(`${PA_BASE}/${src}/${key}`, { cache: "no-store" });
  const ttfb = performance.now() - t0;
  if (!res.ok) throw new Error(`${res.status} ${await res.text()}`);
  return { buf: await res.arrayBuffer(), ttfb };
}

async function once(gl: Gl, cfg: Config, method: Method, img: ImageMeta, verify = false): Promise<{ s: Sample; ok: boolean }> {
  const t0 = performance.now();
  const { buf, ttfb } = await fetchBytes(cfg, method, img.key);
  const t1 = performance.now();
  gl.uploadAndDraw(img.key, img.width, img.height, img.format, buf);
  const t2 = performance.now();
  const ok = verify && buf.byteLength === img.bytes && checksum(buf) === img.checksum;
  if (method.startsWith("sb-")) webview2?.releaseBuffer(buf);
  return { s: { ttfb, transfer: t1 - t0, gpu: t2 - t1, total: t2 - t0 }, ok };
}

const idle = () => new Promise((r) => setTimeout(r, 0));

export async function runBench(
  gl: Gl,
  cfg: Config,
  onProgress: (msg: string) => void,
  warmup = 3,
): Promise<Row[]> {
  const rows: Row[] = [];
  for (const img of cfg.images) {
    for (const method of methodsFor(cfg)) {
      onProgress(`${method} · ${img.key}`);
      let checksumOk = false;
      for (let i = 0; i < warmup; i++) {
        const { ok } = await once(gl, cfg, method, img, i === 0);
        if (i === 0) checksumOk = ok;
        await idle();
      }
      const samples: Sample[] = [];
      for (let i = 0; i < cfg.iterations; i++) {
        samples.push((await once(gl, cfg, method, img)).s);
        await idle(); // let GC / IPC settle between requests, like real navigation
      }
      rows.push({ method, image: img, checksumOk, samples });
    }
  }
  return rows;
}

function pct(xs: number[], p: number): number {
  const s = [...xs].sort((a, b) => a - b);
  return s[Math.min(s.length - 1, Math.ceil((p / 100) * s.length) - 1)];
}

const med = (xs: number[]) => pct(xs, 50);
const f1 = (x: number) => x.toFixed(1);

export interface Summary {
  method: Method;
  key: string;
  mb: number;
  checksumOk: boolean;
  ttfbMed: number;
  transferMed: number;
  mbps: number;
  gpuMed: number;
  totalMed: number;
  totalP95: number;
  totalMax: number;
}

export function summarize(rows: Row[]): Summary[] {
  return rows.map((r) => {
    const tr = r.samples.map((s) => s.transfer);
    const tot = r.samples.map((s) => s.total);
    const mb = r.image.bytes / 1e6;
    return {
      method: r.method,
      key: r.image.key,
      mb,
      checksumOk: r.checksumOk,
      ttfbMed: med(r.samples.map((s) => s.ttfb)),
      transferMed: med(tr),
      mbps: mb / (med(tr) / 1000),
      gpuMed: med(r.samples.map((s) => s.gpu)),
      totalMed: med(tot),
      totalP95: pct(tot, 95),
      totalMax: Math.max(...tot),
    };
  });
}

export const BUDGET_MS = 150;
export const TARGET_KEY = "w2560_f16";

export function markdown(cfg: Config, rows: Row[], env: Record<string, string>): string {
  const sum = summarize(rows);
  const L: string[] = [];
  L.push(`# Spike D2 — tauri-protocol · ${cfg.label}`, "");
  L.push(`Tiêu chí (03-planning): ảnh 2560 px RGBA f16 tới canvas < ${BUDGET_MS} ms khi cache nóng.`, "");
  L.push("## Môi trường", "");
  for (const [k, v] of Object.entries(env)) L.push(`- **${k}:** ${v}`);
  L.push(`- **Lặp:** ${cfg.iterations} lần đo / ô (sau 3 lần khởi động)`, "");
  L.push("## Cách truyền", "");
  for (const m of methodsFor(cfg)) L.push(`- \`${m}\`: ${METHOD_DESC[m]}`);
  L.push("", "## Kết quả (ms, trung vị trừ khi ghi khác)", "");
  L.push("| Cách | Ảnh | MB | Checksum | TTFB | Nhận xong | MB/s | Upload+vẽ | **Tổng** | Tổng P95 | Tổng max | < 150 ms |");
  L.push("|---|---|---:|:-:|---:|---:|---:|---:|---:|---:|---:|:-:|");
  for (const s of sum) {
    const pass = s.key === TARGET_KEY ? (s.totalP95 < BUDGET_MS ? "✅" : s.totalMed < BUDGET_MS ? "⚠️ P95" : "❌") : "";
    L.push(
      `| ${s.method} | ${s.key} | ${f1(s.mb)} | ${s.checksumOk ? "✓" : "✗"} | ${f1(s.ttfbMed)} | ${f1(s.transferMed)} | ${s.mbps.toFixed(0)} | ${f1(s.gpuMed)} | **${f1(s.totalMed)}** | ${f1(s.totalP95)} | ${f1(s.totalMax)} | ${pass} |`,
    );
  }
  L.push("", "- TTFB: từ lúc gửi yêu cầu tới khi có header (với `invoke` = toàn bộ thời gian nhận).");
  L.push("- Upload+vẽ: `texSubImage2D` + vẽ 1 tam giác + `readPixels` 1 px để buộc GPU chạy xong.");
  L.push("- MB/s: kích thước ảnh / thời gian nhận xong (trung vị).", "");
  return L.join("\n");
}
