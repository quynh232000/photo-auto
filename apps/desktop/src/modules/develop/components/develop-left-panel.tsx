/**
 * @module modules/develop/components/develop-left-panel
 * Panel trái của Develop (bố cục quen thuộc của các app chỉnh ảnh): Preset (tìm, áp, tạo từ
 * ảnh hiện tại, nhập `.xmp` Lightroom, xoá) và Lịch sử chỉnh sửa (nhấp để quay về một mốc).
 * Chân panel có Sao chép / Dán chỉnh sửa. Danh sách ảnh để chuyển ảnh nằm ở filmstrip dưới.
 */
import { mergeEffects, withEffects } from "@photo-auto/gl-pipeline";
import { useState } from "react";
import { useDevelopStore } from "../store/develop.store";
import type { HistoryEntry, PresetItem } from "../types";
import { CollapsibleSection } from "./collapsible-section";

/** Thuộc tính của {@link DevelopLeftPanel}. */
export interface DevelopLeftPanelProps {
  /** Preset đã lưu trong dự án. */
  presets: PresetItem[];
  /** Lịch sử đã lưu của ảnh đang mở (cũ → mới). */
  history: HistoryEntry[];
  /** `true` khi có recipe trong clipboard để dán. */
  hasClipboard: boolean;
  /** Quay về mốc lịch sử `seq`. */
  onRestoreHistory: (seq: number) => void;
  /** Lưu recipe hiện tại thành preset (`includeWbExposure`: có lưu WB và phơi sáng không). */
  onSavePreset: (name: string, includeWbExposure: boolean) => Promise<void>;
  /** Nhập preset `.xmp` Lightroom (`folderMode = true`: chọn cả thư mục). */
  onImportXmp: (folderMode: boolean) => Promise<void>;
  /** Xoá preset theo định danh. */
  onDeletePreset: (id: string) => void;
  /** Sao chép chỉnh sửa của ảnh hiện tại. */
  onCopy: () => void;
  /** Dán chỉnh sửa đã sao chép vào ảnh hiện tại. */
  onPaste: () => void;
}

/** Định dạng giờ:phút từ Unix ms. */
function formatTime(ms: number): string {
  const d = new Date(ms);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

/** Panel trái: Preset + Lịch sử + Sao chép/Dán. */
export function DevelopLeftPanel({
  presets,
  history,
  hasClipboard,
  onRestoreHistory,
  onSavePreset,
  onImportXmp,
  onDeletePreset,
  onCopy,
  onPaste,
}: DevelopLeftPanelProps) {
  const updateRecipe = useDevelopStore((s) => s.updateRecipe);
  const [query, setQuery] = useState("");
  const [creating, setCreating] = useState(false);
  const [presetName, setPresetName] = useState("");
  const [includeWb, setIncludeWb] = useState(false);
  const [busy, setBusy] = useState(false);
  const [lastApplied, setLastApplied] = useState<string | null>(null);

  const filtered = query.trim()
    ? presets.filter((p) => p.name.toLowerCase().includes(query.trim().toLowerCase()))
    : presets;

  const runBusy = async (fn: () => Promise<void>) => {
    setBusy(true);
    try {
      await fn();
    } finally {
      setBusy(false);
    }
  };

  const applyPreset = (pr: PresetItem) => {
    setLastApplied(pr.id);
    updateRecipe(
      (prev) => ({
        ...withEffects(prev, mergeEffects(pr.recipe, prev)),
        basic: pr.includeWbExposure
          ? { ...pr.recipe.basic }
          : {
              ...pr.recipe.basic,
              exposure: prev.basic.exposure,
              temp_offset: prev.basic.temp_offset,
              tint_offset: prev.basic.tint_offset,
            },
        tone_curve: structuredClone(pr.recipe.tone_curve),
        hsl: structuredClone(pr.recipe.hsl),
        lut_ref: pr.recipe.lut_ref ? { ...pr.recipe.lut_ref } : null,
      }),
      `Áp preset ${pr.name}`,
      true,
    );
  };

  const historyNewestFirst = [...history].reverse();

  return (
    <aside className="bg-panel flex w-[240px] shrink-0 flex-col border-r border-black/40">
      <div className="flex-1 overflow-y-auto">
        {/* ── Preset ── */}
        <CollapsibleSection
          title="Preset"
          trailing={
            <>
              <IconBtn
                title="Tạo preset từ ảnh hiện tại"
                active={creating}
                onClick={() => setCreating((v) => !v)}
              >
                <path d="M8 3v10M3 8h10" />
              </IconBtn>
              <IconBtn
                title="Nhập file .xmp Lightroom"
                disabled={busy}
                onClick={() => void runBusy(() => onImportXmp(false))}
              >
                <path d="M8 2v8M5 7l3 3 3-3M3 12v1.5h10V12" />
              </IconBtn>
              <IconBtn
                title="Nhập cả thư mục .xmp"
                disabled={busy}
                onClick={() => void runBusy(() => onImportXmp(true))}
              >
                <path d="M2 4.5h4l1.5 1.5H14v6.5H2z" />
              </IconBtn>
            </>
          }
        >
          {creating && (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                const name = presetName.trim();
                if (!name || busy) return;
                void runBusy(async () => {
                  await onSavePreset(name, includeWb);
                  setPresetName("");
                  setCreating(false);
                });
              }}
              className="bg-well mb-2 flex flex-col gap-1.5 rounded-md border border-neutral-700/60 p-2"
            >
              <input
                // biome-ignore lint/a11y/noAutofocus: người dùng vừa bấm "+" để gõ tên preset
                autoFocus
                type="text"
                value={presetName}
                onChange={(e) => setPresetName(e.target.value)}
                onKeyDown={(e) => e.key === "Escape" && setCreating(false)}
                placeholder="Tên preset"
                className="bg-well focus:border-lamp-600 rounded border border-neutral-700/70 px-2 py-1 text-[12.5px] text-neutral-200 outline-none"
              />
              <label className="flex items-center gap-1.5 text-[12px] text-neutral-400">
                <input
                  type="checkbox"
                  checked={includeWb}
                  onChange={(e) => setIncludeWb(e.target.checked)}
                />
                Gồm cân bằng trắng và phơi sáng
              </label>
              <div className="flex justify-end gap-1.5">
                <button
                  type="button"
                  onClick={() => setCreating(false)}
                  className="rounded px-2 py-0.5 text-[12px] text-neutral-400 hover:text-neutral-200"
                >
                  Huỷ
                </button>
                <button
                  type="submit"
                  disabled={!presetName.trim() || busy}
                  className="bg-lamp-400 hover:bg-lamp-300 rounded px-2.5 py-0.5 text-[12px] font-medium text-neutral-950 disabled:opacity-35"
                >
                  Tạo
                </button>
              </div>
            </form>
          )}

          {presets.length > 6 && (
            <input
              type="search"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Tìm preset…"
              className="bg-well mb-1.5 w-full rounded-md border border-neutral-800 px-2 py-1 text-[12.5px] text-neutral-200 outline-none placeholder:text-neutral-600 focus:border-neutral-600"
            />
          )}

          {filtered.length > 0 ? (
            <ul className="-mx-1 flex flex-col">
              {filtered.map((pr) => (
                <li key={pr.id} className="group/preset flex items-center">
                  <button
                    type="button"
                    onClick={() => applyPreset(pr)}
                    title={`Áp preset "${pr.name}"`}
                    className={`flex-1 truncate rounded px-2 py-1 text-left text-[12.5px] transition-colors hover:bg-neutral-800/70 hover:text-white ${
                      lastApplied === pr.id ? "text-lamp-300" : "text-neutral-300"
                    }`}
                  >
                    {pr.name}
                  </button>
                  <button
                    type="button"
                    title="Xoá preset"
                    onClick={() => onDeletePreset(pr.id)}
                    className="px-1.5 text-[11px] text-transparent transition-colors group-hover/preset:text-neutral-600 group-hover/preset:hover:text-red-400"
                  >
                    ✕
                  </button>
                </li>
              ))}
            </ul>
          ) : (
            <p className="py-2 text-[12px] leading-4 text-neutral-600">
              {presets.length === 0
                ? "Chưa có preset. Bấm + để tạo từ ảnh này, hoặc nhập .xmp từ Lightroom."
                : "Không có preset khớp."}
            </p>
          )}
        </CollapsibleSection>

        {/* ── Lịch sử ── */}
        <CollapsibleSection
          title="Lịch sử"
          trailing={
            history.length > 0 ? (
              <span className="pr-1 text-[11px] text-neutral-600">{history.length}</span>
            ) : undefined
          }
        >
          {historyNewestFirst.length > 0 ? (
            <ul className="-mx-1 flex flex-col">
              {historyNewestFirst.map((item, i) => (
                <li key={item.seq}>
                  <button
                    type="button"
                    onClick={() => onRestoreHistory(item.seq)}
                    title="Quay về mốc này"
                    className={`flex w-full items-center gap-2 rounded px-2 py-1 text-left text-[12.5px] transition-colors hover:bg-neutral-800/70 ${
                      i === 0 ? "bg-neutral-800/50 text-neutral-100" : "text-neutral-400"
                    }`}
                  >
                    <span className="flex-1 truncate">{item.label}</span>
                    <span className="shrink-0 text-[11px] text-neutral-600 tabular-nums">
                      {formatTime(item.createdAt)}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          ) : (
            <p className="py-2 text-[12px] text-neutral-600">Chưa có lịch sử chỉnh sửa.</p>
          )}
        </CollapsibleSection>
      </div>

      {/* ── Chân panel: Sao chép / Dán ── */}
      <div className="flex shrink-0 gap-2 border-t border-neutral-800/70 p-2">
        <button
          type="button"
          onClick={onCopy}
          title="Sao chép chỉnh sửa (Ctrl+Shift+C)"
          className="flex-1 rounded-md border border-neutral-700/70 py-1.5 text-[12.5px] text-neutral-300 transition-colors hover:border-neutral-500 hover:bg-neutral-800 hover:text-white"
        >
          Sao chép
        </button>
        <button
          type="button"
          onClick={onPaste}
          disabled={!hasClipboard}
          title="Dán chỉnh sửa (Ctrl+Shift+V)"
          className="flex-1 rounded-md border border-neutral-700/70 py-1.5 text-[12.5px] text-neutral-300 transition-colors hover:border-neutral-500 hover:bg-neutral-800 hover:text-white disabled:opacity-35 disabled:hover:bg-transparent"
        >
          Dán
        </button>
      </div>
    </aside>
  );
}

/** Nút biểu tượng nhỏ ở tiêu đề mục (vẽ `children` là các `path` SVG 16×16). */
function IconBtn({
  children,
  title,
  onClick,
  disabled,
  active,
}: {
  children: React.ReactNode;
  title: string;
  onClick: () => void;
  disabled?: boolean;
  active?: boolean;
}) {
  return (
    <button
      type="button"
      title={title}
      onClick={onClick}
      disabled={disabled}
      className={`flex h-5 w-5 items-center justify-center rounded transition-colors disabled:opacity-30 ${
        active
          ? "bg-lamp-600/25 text-lamp-300"
          : "text-neutral-500 hover:bg-neutral-800 hover:text-neutral-200"
      }`}
    >
      <svg
        className="h-3 w-3"
        viewBox="0 0 16 16"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
      >
        {children}
      </svg>
    </button>
  );
}
