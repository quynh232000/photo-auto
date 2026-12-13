import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Pipeline } from "./pipeline";
import { type FpsResult, type Job, equivalence, fps, fpsMarkdown, loadImage, setup } from "./bench";

/**
 * @module App
 * Màn hình duy nhất của spike D3: tự chạy toàn bộ bài đo khi mở, hiện trạng thái và canvas.
 */

/** Thành phần gốc: lấy cấu hình (`get_job`), chạy so khớp màu rồi đo fps, cuối cùng gọi `save_results`. */
export function App() {
  const canvas = useRef<HTMLCanvasElement>(null);
  const started = useRef(false);
  const [status, setStatus] = useState("khởi tạo…");
  const [log, setLog] = useState<string[]>([]);

  async function run(job: Job) {
    try {
      const pl = new Pipeline(canvas.current!, job.gpu);
      const env = [
        `- **Ngày:** ${new Date().toISOString().slice(0, 10)}`,
        `- **WebView:** ${navigator.userAgent}`,
        `- **GPU (WebGL):** ${pl.info()} · powerPreference=${job.gpu}`,
      ].join("\n");
      await setup(pl, job);
      let worst = 0;
      const { readbackMs } = await equivalence(pl, job, (msg, r) => {
        if (r) worst = Math.max(worst, r.de_max);
        setStatus(`${msg} — ΔE TB ${r?.de_mean.toFixed(4)} P99 ${r?.de_p99.toFixed(3)} (max đến giờ ${worst.toFixed(3)})`);
      });
      setStatus("đo fps…");
      await loadImage(pl, job, job.fps_image);
      const c = canvas.current!;
      c.width = pl.w;
      c.height = pl.h;
      const res: FpsResult[] = [];
      const want = ["identity", "tổng hợp (preset cưới)", "cực đoan (+2.5 EV, sat +60, LUT)"];
      for (const name of want) {
        const idx = job.recipes.findIndex((r) => r.name === name);
        if (idx < 0) continue;
        for (const baked of [false, true]) {
          setStatus(`đo fps: ${name}${baked ? " (LUT nướng)" : ""}`);
          res.push(await fps(pl, job, idx, baked));
        }
      }
      const preset = job.recipes.findIndex((r) => r.name === "tổng hợp (preset cưới)");
      for (const baked of [false, true]) res.push(await fps(pl, job, preset, baked, true));
      setLog(res.map((r) => JSON.stringify(r)));
      const path = await invoke<string>("save_results", { envMd: env, fpsMd: fpsMarkdown(job, res, readbackMs) });
      setStatus(`xong → ${path}`);
    } catch (e) {
      const msg = `LỖI: ${e instanceof Error ? e.message : String(e)}`;
      setStatus(msg);
      if (job.auto) await invoke("save_results", { envMd: msg, fpsMd: "" });
    }
  }

  useEffect(() => {
    if (started.current) return;
    started.current = true;
    invoke<Job>("get_job").then((job) => {
      if (job.images.length === 0) {
        setStatus("không có ảnh làm việc — chạy raw-decode --export-working trước");
        return;
      }
      setTimeout(() => run(job), 300);
    });
  }, []);

  return (
    <div style={{ padding: 12 }}>
      <div style={{ marginBottom: 8 }}>
        <b>Spike D3 — GLSL ↔ Rust</b> · {status}
      </div>
      <canvas ref={canvas} width={1280} height={853} style={{ width: 960, height: "auto", background: "#000" }} />
      <pre style={{ fontSize: 11 }}>{log.join("\n")}</pre>
    </div>
  );
}
