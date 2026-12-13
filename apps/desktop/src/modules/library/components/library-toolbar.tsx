/**
 * @module modules/library/components/library-toolbar
 * Thanh công cụ đầu trang Thư viện: tên dự án, nút nhập thư mục RAW, tiến độ job nền,
 * bộ lọc (cờ, sao, nhãn màu, thư mục nguồn) và thanh chỉnh kích thước ô lưới.
 */
import { useQuery } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { useNavigate } from "react-router";
import { getCopiedRecipe, subscribeRecipeClipboard } from "@/core/lib/recipe-clipboard";
import { applyRecipeBatch, listLibraryPresets, pickFolder } from "../api/library.api";
import { useCloseProject, useImportSource } from "../hooks/use-library";
import { COLOR_LABELS } from "../lib/format";
import { useLibraryStore } from "../store/library.store";
import type { Flag, JobCounts, OpenProjectInfo, Source } from "../types";

/** Thuộc tính của {@link LibraryToolbar}. */
export interface LibraryToolbarProps {
  /** Thông tin dự án đang mở. */
  project: OpenProjectInfo;
  /** Tổng số ảnh khớp bộ lọc hiện tại. */
  totalPhotos: number;
  /** Danh sách thư mục nguồn đã nhập. */
  sources: Source[];
  /** Thống kê hàng đợi job nền. */
  jobCounts?: JobCounts;
}

const FLAG_OPTIONS: ReadonlyArray<{ value: Flag | undefined; label: string }> = [
  { value: undefined, label: "Tất cả" },
  { value: "pick", label: "Pick (P)" },
  { value: "reject", label: "Reject (X)" },
  { value: "none", label: "Chưa gắn" },
];

/** Thanh điều khiển và lọc của màn hình Thư viện. */
export function LibraryToolbar({ project, totalPhotos, sources, jobCounts }: LibraryToolbarProps) {
  const navigate = useNavigate();
  const [importError, setImportError] = useState<string | null>(null);
  const [batchNotice, setBatchNotice] = useState<string | null>(null);
  const [hasCopied, setHasCopied] = useState(() => getCopiedRecipe() !== null);

  useEffect(() => subscribeRecipeClipboard(() => setHasCopied(getCopiedRecipe() !== null)), []);

  const presetsQuery = useQuery({
    queryKey: ["library", "presets"],
    queryFn: listLibraryPresets,
  });

  const filter = useLibraryStore((s) => s.filter);
  const tileSize = useLibraryStore((s) => s.tileSize);
  const selectedIds = useLibraryStore((s) => s.selectedIds);
  const selectedCount = selectedIds.length;
  const activeId = useLibraryStore((s) => s.activeId ?? s.selectedIds[0] ?? null);
  const importProgress = useLibraryStore((s) => s.importProgress);
  const setFlagFilter = useLibraryStore((s) => s.setFlagFilter);
  const setMinRatingFilter = useLibraryStore((s) => s.setMinRatingFilter);
  const setColorLabelFilter = useLibraryStore((s) => s.setColorLabelFilter);
  const setSourceFilter = useLibraryStore((s) => s.setSourceFilter);
  const clearFilters = useLibraryStore((s) => s.clearFilters);
  const setTileSize = useLibraryStore((s) => s.setTileSize);

  const importMut = useImportSource();
  const closeMut = useCloseProject();

  const hasFilter =
    filter.flag !== undefined ||
    filter.minRating !== undefined ||
    filter.colorLabel !== undefined ||
    filter.sourceId !== undefined;

  const activeJobs = (jobCounts?.running ?? 0) + (jobCounts?.queued ?? 0);

  const handleImport = async () => {
    setImportError(null);
    try {
      const folder = await pickFolder("Chọn thư mục chứa ảnh RAW / JPEG");
      if (!folder) return;
      await importMut.mutateAsync(folder);
    } catch (e) {
      setImportError(e instanceof Error ? e.message : String(e));
    }
  };

  return (
    <header className="flex flex-col gap-2 border-b border-neutral-800 bg-neutral-950/90 px-4 py-3">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-baseline gap-3">
          <h1 className="text-base font-medium text-neutral-100">{project.name}</h1>
          <span className="text-xs text-neutral-400">
            {totalPhotos.toLocaleString("vi-VN")} ảnh
            {selectedCount > 0 ? ` · đã chọn ${selectedCount}` : ""}
          </span>
          {(activeJobs > 0 || importProgress !== null) && (
            <span className="flex items-center gap-2 rounded bg-neutral-800 px-2 py-0.5 text-xs text-amber-300">
              <span>
                Đang nhập
                {importProgress !== null ? ` ${Math.round(importProgress * 100)}%` : "..."}
              </span>
              {importProgress !== null && (
                <span className="h-1.5 w-20 overflow-hidden rounded-full bg-neutral-700">
                  <span
                    className="block h-full bg-amber-400 transition-all"
                    style={{ width: `${Math.round(importProgress * 100)}%` }}
                  />
                </span>
              )}
            </span>
          )}
        </div>

        <div className="flex items-center gap-2">
          {batchNotice && <span className="text-xs text-emerald-400">{batchNotice}</span>}
          {selectedCount > 0 && hasCopied && (
            <button
              type="button"
              onClick={async () => {
                const copied = getCopiedRecipe();
                if (!copied) return;
                const n = await applyRecipeBatch(selectedIds, copied, false, "Dán chỉnh sửa");
                setBatchNotice(`Đã dán lên ${n} ảnh`);
                window.setTimeout(() => setBatchNotice(null), 2500);
              }}
              className="rounded border border-neutral-700 px-2.5 py-1.5 text-xs text-neutral-200 hover:bg-neutral-800"
            >
              Dán lên {selectedCount} ảnh
            </button>
          )}
          {selectedCount > 0 && (presetsQuery.data?.length ?? 0) > 0 && (
            <select
              value=""
              onChange={async (e) => {
                const preset = presetsQuery.data?.find((p) => p.id === e.target.value);
                if (!preset) return;
                const n = await applyRecipeBatch(
                  selectedIds,
                  preset.recipe,
                  preset.includeWbExposure,
                  `Áp preset ${preset.name}`,
                );
                setBatchNotice(`Đã áp "${preset.name}" cho ${n} ảnh`);
                window.setTimeout(() => setBatchNotice(null), 2500);
              }}
              className="rounded border border-neutral-700 bg-neutral-900 px-2 py-1.5 text-xs text-neutral-200 outline-none"
            >
              <option value="">Áp preset ({selectedCount})…</option>
              {presetsQuery.data?.map((pr) => (
                <option key={pr.id} value={pr.id}>
                  {pr.name}
                </option>
              ))}
            </select>
          )}
          {activeId !== null && (
            <button
              type="button"
              onClick={() => void navigate(`/develop/${activeId}`)}
              className="rounded bg-sky-500 px-3 py-1.5 text-xs font-medium text-neutral-950 hover:bg-sky-400"
            >
              Chỉnh màu (D)
            </button>
          )}
          <button
            type="button"
            disabled={importMut.isPending}
            onClick={handleImport}
            className="rounded bg-neutral-100 px-3 py-1.5 text-xs font-medium text-neutral-950 hover:bg-white disabled:opacity-50"
          >
            {importMut.isPending ? "Đang xếp hàng..." : "+ Nhập thư mục"}
          </button>
          <button
            type="button"
            disabled={closeMut.isPending}
            onClick={() => closeMut.mutate()}
            className="rounded border border-neutral-700 px-3 py-1.5 text-xs text-neutral-300 hover:bg-neutral-800 disabled:opacity-50"
          >
            Đóng dự án
          </button>
        </div>
      </div>

      <div className="flex flex-wrap items-center justify-between gap-3 text-xs">
        <div className="flex flex-wrap items-center gap-3">
          {/* Lọc cờ */}
          <div className="flex items-center gap-1 rounded border border-neutral-800 bg-neutral-900 p-0.5">
            {FLAG_OPTIONS.map((opt) => {
              const active = filter.flag === opt.value;
              return (
                <button
                  key={opt.label}
                  type="button"
                  onClick={() => setFlagFilter(opt.value)}
                  className={`rounded px-2 py-1 ${
                    active
                      ? "bg-neutral-700 text-neutral-100"
                      : "text-neutral-400 hover:text-neutral-200"
                  }`}
                >
                  {opt.label}
                </button>
              );
            })}
          </div>

          {/* Lọc sao tối thiểu */}
          <div className="flex items-center gap-1">
            <span className="text-neutral-500">Sao ≥</span>
            {[1, 2, 3, 4, 5].map((star) => {
              const active = (filter.minRating ?? 0) >= star;
              return (
                <button
                  key={star}
                  type="button"
                  title={`Từ ${star} sao trở lên`}
                  onClick={() => setMinRatingFilter(filter.minRating === star ? undefined : star)}
                  className={`px-0.5 text-sm leading-none ${
                    active ? "text-amber-400" : "text-neutral-600 hover:text-neutral-400"
                  }`}
                >
                  ★
                </button>
              );
            })}
          </div>

          {/* Lọc nhãn màu */}
          <div className="flex items-center gap-1.5">
            {COLOR_LABELS.map((c) => {
              const active = filter.colorLabel === c.value;
              return (
                <button
                  key={c.value}
                  type="button"
                  title={`Lọc nhãn ${c.label}`}
                  onClick={() => setColorLabelFilter(active ? undefined : c.value)}
                  className={`h-3.5 w-3.5 rounded-full ${c.dotClass} ${
                    active
                      ? "ring-2 ring-white ring-offset-1 ring-offset-neutral-950"
                      : "opacity-50 hover:opacity-100"
                  }`}
                />
              );
            })}
          </div>

          {/* Lọc thư mục nguồn */}
          {sources.length > 1 && (
            <select
              value={filter.sourceId ?? ""}
              onChange={(e) => setSourceFilter(e.target.value ? Number(e.target.value) : undefined)}
              className="max-w-52 rounded border border-neutral-800 bg-neutral-900 px-2 py-1 text-xs text-neutral-200 outline-none"
            >
              <option value="">Tất cả thư mục ({sources.length})</option>
              {sources.map((src) => (
                <option key={src.id} value={src.id}>
                  {src.path}
                </option>
              ))}
            </select>
          )}

          {hasFilter && (
            <button
              type="button"
              onClick={clearFilters}
              className="text-neutral-400 underline hover:text-neutral-200"
            >
              Xoá lọc
            </button>
          )}
        </div>

        {/* Kích thước ô lưới */}
        <label className="flex items-center gap-2 text-neutral-400">
          <span>Cỡ ô</span>
          <input
            type="range"
            min={140}
            max={320}
            step={10}
            value={tileSize}
            onChange={(e) => setTileSize(Number(e.target.value))}
            className="w-24 accent-neutral-200"
          />
        </label>
      </div>

      {importError && (
        <p className="rounded border border-red-900/70 bg-red-950/50 px-3 py-1.5 text-xs text-red-300">
          {importError}
        </p>
      )}
    </header>
  );
}
