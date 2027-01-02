/**
 * @module modules/develop/components/develop-left-panel
 * Panel trái của Develop (bố cục quen thuộc của các app chỉnh ảnh): Preset (`preset-section`) và Lịch sử chỉnh sửa (nhấp để quay về một mốc).
 * Chân panel có Sao chép / Dán chỉnh sửa, kèm bảng chọn phần mang theo. Danh sách ảnh để chuyển ảnh nằm ở filmstrip dưới.
 */

import { useKeyHints } from "@/core/hotkeys";
import { Icon } from "@/core/ui";
import { PartsMenu } from "@/modules/batch-edit";
import { DEVELOP_COMMANDS } from "../lib/shortcuts";
import type { HistoryEntry, PresetItem } from "../types";
import { CollapsibleSection } from "./collapsible-section";
import { PresetSection } from "./preset-section";

/** Thuộc tính của {@link DevelopLeftPanel}. */
export interface DevelopLeftPanelProps {
  /** Preset của dự án, rồi preset có sẵn trong app. */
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
  const { hint } = useKeyHints();
  const historyNewestFirst = [...history].reverse();

  return (
    <aside className="bg-panel flex w-[240px] shrink-0 flex-col border-r border-black/40">
      <div className="flex-1 overflow-y-auto">
        <PresetSection
          presets={presets}
          onSave={onSavePreset}
          onImportXmp={onImportXmp}
          onDelete={onDeletePreset}
        />

        {/* ── Lịch sử ── */}
        <CollapsibleSection
          id="history"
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
          title={hint("Sao chép chỉnh sửa", DEVELOP_COMMANDS.copy)}
          className="flex-1 rounded-md border border-neutral-700/70 py-1.5 text-[12.5px] text-neutral-300 transition-colors hover:border-neutral-500 hover:bg-neutral-800 hover:text-white"
        >
          Sao chép
        </button>
        <div className="flex flex-1 rounded-md border border-neutral-700/70 transition-colors hover:border-neutral-500">
          <button
            type="button"
            onClick={onPaste}
            disabled={!hasClipboard}
            title={hint("Dán chỉnh sửa", DEVELOP_COMMANDS.paste)}
            className="flex-1 rounded-l-md py-1.5 pl-2 text-[12.5px] text-neutral-300 transition-colors hover:bg-neutral-800 hover:text-white disabled:opacity-35 disabled:hover:bg-transparent"
          >
            Dán
          </button>
          <PartsMenu
            trigger={(toggle, open) => (
              <button
                type="button"
                onClick={toggle}
                title="Chọn phần mang theo khi dán"
                aria-label="Chọn phần mang theo khi dán"
                aria-expanded={open}
                className="rounded-r-md px-1.5 text-neutral-500 transition-colors hover:bg-neutral-800 hover:text-white"
              >
                <Icon name={open ? "down" : "up"} className="h-3 w-3" />
              </button>
            )}
          />
        </div>
      </div>
    </aside>
  );
}
