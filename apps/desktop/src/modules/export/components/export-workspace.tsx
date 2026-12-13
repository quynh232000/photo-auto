/**
 * @module modules/export/components/export-workspace
 * Màn hình Xuất ảnh hàng loạt (`/export`): chọn nguồn ảnh (Pick / Tất cả), thư mục đích,
 * cấu hình `ExportProfile`, chạy nền qua `pa-jobs` và theo dõi tiến độ trực tiếp.
 */
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { subscribe } from "@/core/ipc";
import { EmptyState, Page } from "@/core/ui";
import {
  cancelExport,
  fetchPhotoIds,
  getExportReport,
  getOpenProject,
  pauseExport,
  pickExportFolder,
  resumeExport,
  startExportBatch,
} from "../api/export.api";
import type { ConflictPolicy, ExportProfile } from "../types";

/** Màn hình cấu hình và theo dõi xuất ảnh hàng loạt. */
export function ExportWorkspace() {
  const qc = useQueryClient();

  const [scope, setScope] = useState<"pick" | "all">("pick");
  const [destDir, setDestDir] = useState("");
  const [formatKind, setFormatKind] = useState<"jpeg" | "tiff16">("jpeg");
  const [jpegQuality, setJpegQuality] = useState(92);
  const [resizePreset, setResizePreset] = useState<"original" | "2048" | "3000" | "4096">(
    "original",
  );
  const [nameTemplate, setNameTemplate] = useState("{name}");
  const [conflict, setConflict] = useState<ConflictPolicy>("rename");
  const [paused, setPaused] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const projectQuery = useQuery({
    queryKey: ["export", "project"],
    queryFn: getOpenProject,
  });
  const hasProject = Boolean(projectQuery.data);

  const pickIdsQuery = useQuery({
    queryKey: ["export", "ids", "pick"],
    queryFn: () => fetchPhotoIds("pick"),
    enabled: hasProject,
  });

  const allIdsQuery = useQuery({
    queryKey: ["export", "ids", "all"],
    queryFn: () => fetchPhotoIds("all"),
    enabled: hasProject,
  });

  const reportQuery = useQuery({
    queryKey: ["export", "report"],
    queryFn: getExportReport,
    enabled: hasProject,
  });

  // Lắng nghe sự kiện từ `pa-jobs` để cập nhật báo cáo tiến độ xuất trực tiếp.
  useEffect(() => {
    if (!hasProject) return;
    let active = true;
    let unlisten: (() => void) | undefined;

    void subscribe<{ type: string; paused?: boolean }>("jobs:event", (ev) => {
      if (!active) return;
      if (ev.type === "queuePaused" && typeof ev.paused === "boolean") {
        setPaused(ev.paused);
      }
      if (ev.type === "started" || ev.type === "progress" || ev.type === "ended") {
        void qc.invalidateQueries({ queryKey: ["export", "report"] });
      }
    }).then((fn) => {
      if (!active) fn();
      else unlisten = fn;
    });

    return () => {
      active = false;
      unlisten?.();
    };
  }, [hasProject, qc]);

  if (projectQuery.isPending) {
    return (
      <Page title="Xuất ảnh">
        <p className="text-sm text-neutral-400">Đang kiểm tra dự án...</p>
      </Page>
    );
  }

  if (!projectQuery.data) {
    return (
      <Page title="Xuất ảnh">
        <EmptyState title="Chưa mở dự án nào">
          Hãy mở hoặc tạo dự án ở mục <strong>Thư viện</strong> trước khi xuất ảnh.
        </EmptyState>
      </Page>
    );
  }

  const pickIds = pickIdsQuery.data ?? [];
  const allIds = allIdsQuery.data ?? [];
  const targetIds = scope === "pick" ? pickIds : allIds;
  const report = reportQuery.data ?? null;
  const isRunning = report !== null && !report.finished;

  const handleStart = async () => {
    setError(null);
    if (targetIds.length === 0) {
      setError(
        scope === "pick"
          ? "Chưa có ảnh nào được gắn cờ Pick (P)."
          : "Dự án chưa có ảnh nào để xuất.",
      );
      return;
    }
    if (!destDir.trim()) {
      setError("Vui lòng chọn thư mục lưu ảnh xuất.");
      return;
    }

    const profile: ExportProfile = {
      format: formatKind === "jpeg" ? { kind: "jpeg", quality: jpegQuality } : { kind: "tiff16" },
      maxLongEdge: resizePreset === "original" ? null : Number(resizePreset),
      nameTemplate: nameTemplate.trim() || "{name}",
      conflict,
    };

    setSubmitting(true);
    try {
      await startExportBatch(targetIds, destDir.trim(), profile);
      await qc.invalidateQueries({ queryKey: ["export", "report"] });
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setSubmitting(false);
    }
  };

  const progressPct =
    report && report.total > 0 ? Math.round((report.completed / report.total) * 100) : 0;

  return (
    <Page title={`Xuất ảnh — ${projectQuery.data.name}`}>
      <div className="mx-auto flex max-w-2xl flex-col gap-6">
        <section className="flex flex-col gap-4 rounded-lg border border-neutral-800 bg-neutral-900/60 p-5 text-sm">
          {/* Nguồn ảnh */}
          <div className="flex flex-col gap-1.5">
            <span className="text-xs font-medium text-neutral-300">Tập ảnh cần xuất</span>
            <div className="flex gap-2">
              <button
                type="button"
                onClick={() => setScope("pick")}
                className={`rounded border px-3 py-1.5 text-xs ${
                  scope === "pick"
                    ? "border-sky-500 bg-sky-500/15 text-sky-300"
                    : "border-neutral-700 text-neutral-300 hover:bg-neutral-800"
                }`}
              >
                Ảnh Pick ({pickIds.length})
              </button>
              <button
                type="button"
                onClick={() => setScope("all")}
                className={`rounded border px-3 py-1.5 text-xs ${
                  scope === "all"
                    ? "border-sky-500 bg-sky-500/15 text-sky-300"
                    : "border-neutral-700 text-neutral-300 hover:bg-neutral-800"
                }`}
              >
                Toàn bộ dự án ({allIds.length})
              </button>
            </div>
          </div>

          {/* Thư mục đích */}
          <div className="flex flex-col gap-1.5">
            <span className="text-xs font-medium text-neutral-300">Thư mục lưu ảnh xuất</span>
            <div className="flex gap-2">
              <input
                type="text"
                value={destDir}
                onChange={(e) => setDestDir(e.target.value)}
                placeholder="D:\Exports\cuoi-minh-lan"
                className="flex-1 rounded border border-neutral-700 bg-neutral-950 px-3 py-1.5 text-xs text-neutral-100 outline-none focus:border-neutral-500"
              />
              <button
                type="button"
                onClick={async () => {
                  const picked = await pickExportFolder();
                  if (picked) setDestDir(picked);
                }}
                className="rounded border border-neutral-700 bg-neutral-800 px-3 py-1.5 text-xs text-neutral-200 hover:bg-neutral-700"
              >
                Chọn thư mục…
              </button>
            </div>
          </div>

          {/* Định dạng + chất lượng */}
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
            <label className="flex flex-col gap-1.5 text-xs text-neutral-300">
              Định dạng
              <select
                value={formatKind}
                onChange={(e) => setFormatKind(e.target.value as "jpeg" | "tiff16")}
                className="rounded border border-neutral-700 bg-neutral-950 px-2.5 py-1.5 text-xs text-neutral-100 outline-none"
              >
                <option value="jpeg">JPEG (8-bit sRGB)</option>
                <option value="tiff16">TIFF 16-bit (không nén mất dữ liệu)</option>
              </select>
            </label>

            {formatKind === "jpeg" ? (
              <label className="flex flex-col gap-1.5 text-xs text-neutral-300">
                <span>Chất lượng JPEG: {jpegQuality}%</span>
                <input
                  type="range"
                  min={60}
                  max={100}
                  value={jpegQuality}
                  onChange={(e) => setJpegQuality(Number(e.target.value))}
                  className="mt-1 accent-sky-400"
                />
              </label>
            ) : (
              <div className="flex items-end text-xs text-neutral-500">
                TIFF 16-bit giữ trọn độ sâu màu cho in ấn hoặc hậu kỳ tiếp.
              </div>
            )}
          </div>

          {/* Kích thước + trùng tên */}
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
            <label className="flex flex-col gap-1.5 text-xs text-neutral-300">
              Giới hạn cạnh dài
              <select
                value={resizePreset}
                onChange={(e) =>
                  setResizePreset(e.target.value as "original" | "2048" | "3000" | "4096")
                }
                className="rounded border border-neutral-700 bg-neutral-950 px-2.5 py-1.5 text-xs text-neutral-100 outline-none"
              >
                <option value="original">Giữ nguyên độ phân giải gốc</option>
                <option value="4096">4096 px (4K)</option>
                <option value="3000">3000 px (Giao khách web/in)</option>
                <option value="2048">2048 px (Mạng xã hội)</option>
              </select>
            </label>

            <label className="flex flex-col gap-1.5 text-xs text-neutral-300">
              Khi trùng tên file
              <select
                value={conflict}
                onChange={(e) => setConflict(e.target.value as ConflictPolicy)}
                className="rounded border border-neutral-700 bg-neutral-950 px-2.5 py-1.5 text-xs text-neutral-100 outline-none"
              >
                <option value="rename">Tự đổi tên (_1, _2…)</option>
                <option value="skip">Bỏ qua ảnh đã có</option>
                <option value="overwrite">Ghi đè</option>
              </select>
            </label>
          </div>

          {/* Mẫu tên file */}
          <label className="flex flex-col gap-1.5 text-xs text-neutral-300">
            <span>
              Mẫu tên file <span className="text-neutral-500">({"dùng {name}, {seq}"})</span>
            </span>
            <input
              type="text"
              value={nameTemplate}
              onChange={(e) => setNameTemplate(e.target.value)}
              className="rounded border border-neutral-700 bg-neutral-950 px-3 py-1.5 font-mono text-xs text-neutral-100 outline-none focus:border-neutral-500"
            />
          </label>

          {error && (
            <p className="rounded border border-red-900/70 bg-red-950/50 px-3 py-2 text-xs text-red-300">
              {error}
            </p>
          )}

          <div className="flex items-center justify-end gap-2 pt-1">
            <button
              type="button"
              disabled={submitting || isRunning || targetIds.length === 0}
              onClick={handleStart}
              className="rounded bg-neutral-100 px-4 py-2 text-xs font-medium text-neutral-950 hover:bg-white disabled:opacity-40"
            >
              {submitting
                ? "Đang xếp hàng..."
                : `Xuất ${targetIds.length} ảnh (${formatKind === "jpeg" ? "JPEG" : "TIFF 16-bit"})`}
            </button>
          </div>
        </section>

        {/* Tiến độ & báo cáo lượt xuất */}
        {report && (
          <section className="flex flex-col gap-3 rounded-lg border border-neutral-800 bg-neutral-900/60 p-5 text-xs">
            <div className="flex items-center justify-between gap-2">
              <div className="font-medium text-neutral-100">
                {report.finished ? "Hoàn tất lượt xuất" : "Đang xuất hàng loạt..."} (
                {report.completed}/{report.total} · {progressPct}%)
              </div>
              {isRunning && (
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => void (paused ? resumeExport() : pauseExport())}
                    className="rounded border border-neutral-700 px-2.5 py-1 text-neutral-200 hover:bg-neutral-800"
                  >
                    {paused ? "Tiếp tục" : "Tạm dừng"}
                  </button>
                  <button
                    type="button"
                    onClick={() => void cancelExport(report.jobId)}
                    className="rounded border border-red-900/70 px-2.5 py-1 text-red-300 hover:bg-red-950/50"
                  >
                    Huỷ
                  </button>
                </div>
              )}
            </div>

            <div className="h-2 w-full overflow-hidden rounded-full bg-neutral-800">
              <div
                className={`h-full transition-all ${
                  report.finished ? "bg-emerald-500" : "bg-sky-400"
                }`}
                style={{ width: `${progressPct}%` }}
              />
            </div>

            <div className="flex flex-wrap gap-4 text-neutral-400">
              <span>Thành công: {report.succeeded}</span>
              <span>Bỏ qua: {report.skipped}</span>
              <span>Lỗi: {report.failed}</span>
              <span className="truncate">Đích: {report.destDir}</span>
            </div>

            {report.errors.length > 0 && (
              <div className="max-h-32 overflow-y-auto rounded border border-red-900/60 bg-red-950/40 p-2.5 text-[11px] text-red-300">
                {report.errors.map((errMsg) => (
                  <div key={errMsg}>{errMsg}</div>
                ))}
              </div>
            )}
          </section>
        )}
      </div>
    </Page>
  );
}
