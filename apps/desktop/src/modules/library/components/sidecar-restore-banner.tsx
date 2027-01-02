/**
 * @module modules/library/components/sidecar-restore-banner
 * Dải nhắc dưới thanh công cụ Thư viện sau khi nhập xong: có ảnh chưa có recipe trong dự án nhưng
 * cạnh file gốc có sidecar `.pa.json` (chỉnh ở máy khác hoặc trước khi mất catalog). Người dùng
 * chọn Khôi phục (chép recipe vào catalog) hoặc Bỏ qua (ẩn tới lần nhập sau). ADR-04: ảnh đã có
 * recipe không bao giờ bị sidecar ghi đè.
 */
import { type ReactNode, useState } from "react";
import { useRestoreSidecars, useSidecarCandidates } from "../hooks/use-library";
import { useLibraryStore } from "../store/library.store";

/** Thuộc tính của {@link SidecarRestoreBanner}. */
export interface SidecarRestoreBannerProps {
  /** Đã mở dự án (chỉ khi đó mới truy vấn). */
  enabled: boolean;
}

/** Dải nhắc khôi phục recipe từ sidecar; không hiện gì khi không có ứng viên. */
export function SidecarRestoreBanner({ enabled }: SidecarRestoreBannerProps) {
  const candidates = useSidecarCandidates(enabled).data ?? [];
  const dismissed = useLibraryStore((s) => s.sidecarPromptDismissed);
  const dismiss = useLibraryStore((s) => s.dismissSidecarPrompt);
  const restore = useRestoreSidecars();
  const [result, setResult] = useState<string | null>(null);

  if (result) {
    return (
      <Strip tone="ok">
        <span className="flex-1">{result}</span>
        <button
          type="button"
          onClick={() => setResult(null)}
          className="px-2 text-neutral-400 hover:text-neutral-200"
        >
          Đóng
        </button>
      </Strip>
    );
  }
  if (dismissed || candidates.length === 0) return null;

  const handleRestore = () => {
    restore.mutate(
      candidates.map((c) => c.photoId),
      {
        onSuccess: (r) => {
          const parts = [`Đã khôi phục chỉnh sửa cho ${r.restored} ảnh từ .pa.json.`];
          if (r.errors.length > 0) parts.push(`${r.errors.length} ảnh lỗi: ${r.errors[0]}`);
          setResult(parts.join(" "));
        },
        onError: (e) => setResult(`Lỗi khôi phục: ${e.message}`),
      },
    );
  };

  return (
    <Strip tone="info">
      <span className="flex-1">
        Tìm thấy <strong className="text-neutral-100">{candidates.length} ảnh</strong> có file chỉnh
        sửa <span className="font-mono">.pa.json</span> cạnh ảnh gốc. Khôi phục chỉnh sửa vào dự án
        này?
      </span>
      <button
        type="button"
        onClick={dismiss}
        disabled={restore.isPending}
        className="rounded px-2.5 py-1 text-neutral-300 hover:bg-neutral-800 disabled:opacity-40"
      >
        Bỏ qua
      </button>
      <button
        type="button"
        onClick={handleRestore}
        disabled={restore.isPending}
        className="bg-lamp-400 hover:bg-lamp-300 rounded px-3 py-1 font-medium text-neutral-950 disabled:opacity-40"
      >
        {restore.isPending ? "Đang khôi phục…" : "Khôi phục"}
      </button>
    </Strip>
  );
}

/** Khung dải nhắc một dòng. */
function Strip({ tone, children }: { tone: "info" | "ok"; children: ReactNode }) {
  return (
    <div
      className={`flex shrink-0 items-center gap-2 border-b px-4 py-2 text-[13px] ${
        tone === "info"
          ? "border-lamp-900/60 bg-lamp-950/40 text-neutral-300"
          : "border-emerald-900/60 bg-emerald-950/30 text-neutral-300"
      }`}
    >
      {children}
    </div>
  );
}
