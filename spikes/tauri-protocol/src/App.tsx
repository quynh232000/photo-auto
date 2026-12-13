import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Gl } from "./gl";
import { type Config, type Summary, markdown, runBench, summarize } from "./bench";

export function App() {
  const canvas = useRef<HTMLCanvasElement>(null);
  const started = useRef(false);
  const [status, setStatus] = useState("khởi tạo…");
  const [rows, setRows] = useState<Summary[]>([]);
  const [cfg, setCfg] = useState<Config | null>(null);

  async function run(c: Config) {
    const gl = new Gl(canvas.current!, c.gpu);
    const g = gl.info();
    const env = {
      Ngày: new Date().toISOString().slice(0, 10),
      WebView: navigator.userAgent,
      "GPU (WebGL)": `${g.renderer} (${g.vendor}) · powerPreference=${c.gpu}`,
      "MAX_TEXTURE_SIZE": String(g.maxTexture),
      "Cores (hardwareConcurrency)": String(navigator.hardwareConcurrency),
    };
    try {
      const r = await runBench(gl, c, setStatus);
      setRows(summarize(r));
      const md = markdown(c, r, env);
      const path = await invoke<string>("save_results", { markdown: md, json: JSON.stringify({ env, rows: r }) });
      setStatus(`xong → ${path}`);
    } catch (e) {
      const msg = `LỖI: ${e instanceof Error ? e.message : String(e)}`;
      setStatus(msg);
      if (c.auto) await invoke("save_results", { markdown: `# Spike D2 lỗi\n\n${msg}\n`, json: "{}" });
    }
  }

  useEffect(() => {
    if (started.current) return; // StrictMode-safe single start
    started.current = true;
    invoke<Config>("get_config").then((c) => {
      setCfg(c);
      if (c.auto) setTimeout(() => run(c), 500);
      else setStatus("sẵn sàng");
    });
  }, []);

  return (
    <div style={{ padding: 12 }}>
      <div style={{ marginBottom: 8 }}>
        <b>Spike D2 — pa:// → WebGL2</b> · {status}{" "}
        {cfg && !cfg.auto && (
          <button type="button" onClick={() => run(cfg)}>
            Chạy benchmark
          </button>
        )}
      </div>
      <canvas ref={canvas} width={1280} height={853} style={{ width: 640, height: 427, background: "#000" }} />
      {rows.length > 0 && (
        <table style={{ borderCollapse: "collapse", marginTop: 8 }}>
          <thead>
            <tr>
              {["cách", "ảnh", "MB", "nhận (ms)", "MB/s", "upload+vẽ", "tổng", "P95"].map((h) => (
                <th key={h} style={{ textAlign: "right", padding: "2px 8px" }}>
                  {h}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map((s) => (
              <tr key={s.method + s.key}>
                <td style={{ padding: "2px 8px" }}>{s.method}</td>
                <td style={{ padding: "2px 8px" }}>{s.key}</td>
                {[s.mb, s.transferMed, s.mbps, s.gpuMed, s.totalMed, s.totalP95].map((v, i) => (
                  <td key={i} style={{ textAlign: "right", padding: "2px 8px" }}>
                    {v.toFixed(i === 2 ? 0 : 1)}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}
