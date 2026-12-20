/**
 * @module modules/settings/components/ai-panel
 * Khối "AI" trong trang Cài đặt: thiết bị đang chạy, GPU của máy, model đã nạp, các lần sập và
 * nút khởi động lại (ADR-02).
 */
import { Button, PanelCard } from "@/core/ui";
import { useAiStatus, useRestartAi } from "../hooks/use-ai-status";
import type { AiStatus } from "../types";
import { InfoRow } from "./internal/info-row";

const STATE_LABELS: Record<AiStatus["state"], string> = {
  idle: "Chưa chạy (tự bật khi phân tích ảnh)",
  starting: "Đang khởi động…",
  ready: "Sẵn sàng",
  failed: "Lỗi khởi động",
};

/** Nhãn cách app dùng một GPU. */
function adapterNote(a: AiStatus["adapters"][number]): string {
  if (a.blocked) return "đã chặn vì từng gây sập";
  return a.used ? "được dùng" : "không dùng";
}

/** Khối trạng thái AI. */
export function AiPanel() {
  const { data, error } = useAiStatus();
  const restart = useRestartAi();
  const canRestart =
    data !== undefined && (data.state !== "idle" || data.blockedAdapters.length > 0);
  return (
    <PanelCard
      icon="chip"
      title="AI"
      description="Tìm khuôn mặt, đo độ nét và chọn ảnh. Chạy ngay trên máy bạn, không gửi ảnh đi đâu."
    >
      {error ? <p className="text-sm text-red-400">{error.message}</p> : null}
      {data ? (
        <>
          <dl className="space-y-1 text-sm">
            <InfoRow label="Trạng thái" value={STATE_LABELS[data.state]} />
            {data.currentEp ? <InfoRow label="Đang chạy trên" value={data.currentEp} /> : null}
            {data.models.map((m) => (
              <InfoRow key={m.model} label={m.model} value={m.ep} />
            ))}
          </dl>
          {data.error ? (
            <p className="mt-2 text-sm break-words text-red-400">{data.error}</p>
          ) : null}
          {data.adapters.length > 0 ? (
            <ul className="mt-3 space-y-0.5 text-xs text-neutral-400">
              {data.adapters.map((a) => (
                <li key={`${a.name}:${a.vramMb}`}>
                  {a.name} ({a.vramMb.toLocaleString("vi-VN")} MB): {adapterNote(a)}
                </li>
              ))}
            </ul>
          ) : null}
          {data.crashes.length > 0 ? (
            <p className="mt-2 text-xs text-amber-400">
              Tiến trình AI đã sập {data.crashes.length} lần trong phiên này và được chuyển sang
              thiết bị khác. Lần gần nhất: {data.crashes.at(-1)?.reason}
            </p>
          ) : null}
          {canRestart ? (
            <Button
              disabled={restart.isPending || data.state === "starting"}
              onClick={() => restart.mutate()}
              title="Tắt tiến trình AI và thử lại mọi GPU, kể cả GPU đã bị chặn"
              className="mt-4"
            >
              Khởi động lại AI
            </Button>
          ) : null}
          {restart.error ? (
            <p className="mt-2 text-sm text-red-400">{restart.error.message}</p>
          ) : null}
        </>
      ) : null}
    </PanelCard>
  );
}
