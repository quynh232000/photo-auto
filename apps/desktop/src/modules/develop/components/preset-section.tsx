/**
 * @module modules/develop/components/preset-section
 * Mục "Preset" ở panel trái: mỗi preset là một ô ảnh nhỏ của chính ảnh đang mở. Rê chuột để xem thử trên ảnh lớn, bấm để
 * áp, rồi kéo thanh Độ đậm ở đầu mục nếu màu hơi gắt. Preset của người dùng đứng trước, preset có sẵn trong app ở dưới.
 * Trên tiêu đề có nút tạo và nhập `.xmp` Lightroom.
 */
import { type PointerEvent, type ReactNode, useEffect, useRef, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { SliderRow } from "@/core/ui";
import { useLutLoader } from "../hooks/use-creative-lut-sync";
import { type ThumbScene, usePresetThumb, useThumbScene } from "../hooks/use-preset-thumbs";
import {
  applyPreset,
  canFade,
  isPresetApplied,
  type PresetInUse,
  presetInUse,
  setPresetStrength,
} from "../lib/presets";
import { gapNames } from "../lib/xmp-report";
import { useDevelopStore } from "../store/develop.store";
import type { PresetItem } from "../types";
import { CollapsibleSection } from "./collapsible-section";

/** Thuộc tính của {@link PresetSection}. */
export interface PresetSectionProps {
  /** Preset của dự án, rồi preset có sẵn trong app. */
  presets: PresetItem[];
  /** Lưu recipe hiện tại thành preset (`includeWbExposure`: có lưu WB và phơi sáng không). */
  onSave: (name: string, includeWbExposure: boolean) => Promise<void>;
  /** Nhập preset `.xmp` Lightroom (`folderMode = true`: chọn cả thư mục). */
  onImportXmp: (folderMode: boolean) => Promise<void>;
  /** Xoá preset theo định danh. */
  onDelete: (id: string) => void;
}

/** Rê chuột lâu chừng này mới xem thử (ms). */
const HOVER_MS = 90;
/**
 * Trong lúc chờ mà con trỏ còn đi quá chừng này (px) thì nó chỉ băng qua, vd. từ ô vừa bấm lên thanh Độ đậm: chờ
 * tiếp, để ảnh lớn không nháy.
 */
const PASSING_PX = 25;
/** Cạnh dài của ảnh trong ô (px CSS): ảnh dọc vẫn phủ kín bề ngang của ô rộng khoảng 104 px. */
const THUMB_EDGE = 160;
/** Từ chừng này preset của người dùng thì có ô tìm. */
const SEARCH_FROM = 9;

/** Mục Preset. */
export function PresetSection({ presets, onSave, onImportXmp, onDelete }: PresetSectionProps) {
  const updateRecipe = useDevelopStore((s) => s.updateRecipe);
  const setPreview = useDevelopStore((s) => s.setPreview);
  const inUse = useDevelopStore(useShallow((s) => presetInUse(s.recipe, presets)));
  const loadLut = useLutLoader();
  const scene = useThumbScene();
  const [query, setQuery] = useState("");
  const [creating, setCreating] = useState(false);
  const [busy, setBusy] = useState(false);

  /** Lần rê chuột đang chờ hoặc đang xem thử (tăng `turn` là bỏ lần trước), và vị trí con trỏ trên các ô. */
  const hover = useRef({ turn: 0, timer: 0, x: 0, y: 0 });
  const track = (e: PointerEvent) => Object.assign(hover.current, { x: e.clientX, y: e.clientY });
  const stopPreview = () => {
    hover.current.turn += 1;
    window.clearTimeout(hover.current.timer);
    setPreview(null);
  };
  useEffect(() => {
    const { current } = hover;
    return () => {
      current.turn += 1;
      window.clearTimeout(current.timer);
      useDevelopStore.getState().setPreview(null);
    };
  }, []);
  /** Ô nằm dưới con trỏ lúc thả thanh Độ đậm: tay kéo lệch xuống đó chứ không phải muốn xem thử. */
  const strayTile = useRef<Element | null>(null);
  const startPreview = (preset: PresetItem, e: PointerEvent) => {
    stopPreview();
    const stray = e.currentTarget === strayTile.current;
    strayTile.current = null;
    if (stray) return;
    track(e);
    const { current } = hover;
    const { turn } = current;
    const wait = (x: number, y: number) => {
      current.timer = window.setTimeout(async () => {
        if (Math.hypot(current.x - x, current.y - y) > PASSING_PX) {
          wait(current.x, current.y);
          return;
        }
        const lut = await loadLut(preset.recipe.lut_ref);
        if (turn !== current.turn) return;
        const of = useDevelopStore.getState().recipe;
        setPreview({ name: preset.name, of, recipe: applyPreset(of, preset), lut });
      }, HOVER_MS);
    };
    wait(current.x, current.y);
  };

  const apply = (preset: PresetItem) => {
    stopPreview();
    // Đã đúng preset này, chưa giảm và chưa chỉnh thêm gì. Các ảnh đang chỉnh cùng thì có thể chưa.
    const { recipe, companions } = useDevelopStore.getState();
    const applied = inUse?.preset.id === preset.id && isPresetApplied(recipe, preset);
    if (applied && companions.live.size === 0) return;
    updateRecipe((prev) => applyPreset(prev, preset), `Áp preset ${preset.name}`, true);
  };

  const runBusy = async (fn: () => Promise<void>) => {
    setBusy(true);
    try {
      await fn();
    } finally {
      setBusy(false);
    }
  };

  const own = presets.filter((p) => !p.builtin);
  const wanted = query.trim().toLowerCase();
  const searching = own.length >= SEARCH_FROM && wanted !== "";
  const match = (p: PresetItem) => !searching || p.name.toLowerCase().includes(wanted);
  const groups = [
    { title: "Của bạn", items: own.filter(match) },
    { title: "Có sẵn", items: presets.filter((p) => p.builtin && match(p)) },
  ].filter((g) => g.items.length > 0);

  return (
    <CollapsibleSection
      id="presets"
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
      <StrengthRow
        inUse={inUse}
        onRelease={(x, y) => {
          strayTile.current = document.elementFromPoint(x, y)?.closest("li") ?? null;
        }}
      />

      {creating ? (
        <CreateForm
          busy={busy}
          onCancel={() => setCreating(false)}
          onCreate={(name, includeWb) =>
            void runBusy(async () => {
              await onSave(name, includeWb);
              setCreating(false);
            })
          }
        />
      ) : null}

      {own.length >= SEARCH_FROM ? (
        <input
          type="search"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Tìm preset…"
          className="bg-well mb-2.5 w-full rounded-md border border-neutral-800 px-2 py-1 text-[12.5px] text-neutral-200 outline-none placeholder:text-neutral-600 focus:border-neutral-600"
        />
      ) : null}

      <div className="flex flex-col gap-3" onPointerMove={track}>
        {groups.map(({ title, items }) => (
          <div key={title}>
            {own.length > 0 ? (
              <h3 className="mb-1.5 text-[11.5px] leading-4 text-neutral-500">{title}</h3>
            ) : null}
            <ul className="grid grid-cols-2 gap-x-2 gap-y-2.5">
              {items.map((preset) => (
                <PresetTile
                  key={preset.id}
                  preset={preset}
                  scene={scene}
                  applied={preset.id === inUse?.preset.id}
                  onApply={() => apply(preset)}
                  onEnter={(e) => startPreview(preset, e)}
                  onLeave={stopPreview}
                  onDelete={preset.builtin ? null : () => onDelete(preset.id)}
                />
              ))}
            </ul>
          </div>
        ))}
        {searching && groups.length === 0 ? (
          <p className="text-[12px] leading-4 text-neutral-500">Không có preset khớp.</p>
        ) : null}
      </div>
    </CollapsibleSection>
  );
}

/**
 * Thanh Độ đậm của preset đang dùng, dính ở đầu mục khi cuộn danh sách. Không có preset nào để giảm thì mờ đi nhưng
 * vẫn giữ chỗ, để lúc áp preset các ô không xê dịch dưới con trỏ.
 */
function StrengthRow({
  inUse,
  onRelease,
}: {
  inUse: PresetInUse | null;
  /** Vừa thả chuột sau khi kéo, ở toạ độ này của cửa sổ. */
  onRelease: (x: number, y: number) => void;
}) {
  const updateRecipe = useDevelopStore((s) => s.updateRecipe);
  /** Thay đổi kế tiếp mở đầu một lần kéo mới, nên phải ghi mốc Undo. */
  const commitNext = useRef(false);
  const shown = inUse && canFade(inUse.preset) ? inUse : null;
  const percent = Math.round((shown?.strength ?? 0) * 100);

  const change = (value: number, commit: boolean) => {
    if (!shown) return;
    const { preset } = shown;
    updateRecipe(
      // Trong các ảnh đang chỉnh cùng có thể có ảnh không dùng preset này.
      (prev) => (presetInUse(prev, [preset]) ? setPresetStrength(prev, preset, value / 100) : prev),
      `Độ đậm ${preset.name} ${value}%`,
      commit,
    );
    commitNext.current = false;
  };

  return (
    <div
      title={shown ? undefined : "Áp một preset, rồi kéo thanh này để giảm bớt"}
      onPointerUp={(e) => onRelease(e.clientX, e.clientY)}
      // Chừa lề dưới thay vì đệm, để không che viền sáng của các ô hàng đầu.
      className="bg-panel sticky top-0 z-10 -mx-3 -mt-1.5 mb-1.5 px-3 pt-1.5 pb-1"
    >
      <div inert={!shown} className={shown ? "" : "opacity-40"}>
        <SliderRow
          label="Độ đậm"
          hint="Giảm khi màu của preset hơi gắt. Thanh nào bạn đã tự chỉnh thì giữ nguyên."
          value={percent}
          min={0}
          max={100}
          display={shown ? `${percent}%` : "–"}
          onCommitStart={() => {
            commitNext.current = true;
          }}
          onChange={(value) => change(value, commitNext.current)}
          onReset={() => change(100, true)}
        />
      </div>
    </div>
  );
}

/** Một ô preset: ảnh, tên, và nút xoá khi rê chuột vào preset của người dùng. */
function PresetTile({
  preset,
  scene,
  applied,
  onApply,
  onEnter,
  onLeave,
  onDelete,
}: {
  preset: PresetItem;
  scene: ThumbScene | null;
  applied: boolean;
  onApply: () => void;
  onEnter: (e: PointerEvent) => void;
  onLeave: () => void;
  onDelete: (() => void) | null;
}) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const edge = Math.round(THUMB_EDGE * Math.min(window.devicePixelRatio, 2));
  const drawn = usePresetThumb(canvasRef, preset, scene, edge);
  /** Đã bấm xoá một lần, chờ bấm lại để xoá thật: xoá preset không hoàn tác được. */
  const [confirming, setConfirming] = useState(false);

  return (
    <li
      className="group/preset relative min-w-0"
      onPointerEnter={onEnter}
      onPointerLeave={() => {
        setConfirming(false);
        onLeave();
      }}
    >
      <button
        type="button"
        aria-pressed={applied}
        title={
          preset.gaps?.length
            ? `${preset.name}\nChưa đọc được từ Lightroom: ${gapNames(preset.gaps)}`
            : preset.name
        }
        onClick={onApply}
        // Lề cuộn bằng thanh Độ đậm đang dính, để ô được chọn bằng phím Tab không nằm khuất sau nó.
        className="block w-full scroll-mt-14 text-left"
      >
        <span
          className={`bg-well block aspect-[4/3] overflow-hidden rounded-md ring-offset-2 ring-offset-[var(--color-panel)] transition-shadow ${
            applied ? "ring-lamp-400 ring-2" : "ring-neutral-500 group-hover/preset:ring-1"
          }`}
        >
          <canvas
            ref={canvasRef}
            className={`h-full w-full object-cover object-[50%_30%] transition-opacity duration-200 ${
              drawn ? "opacity-100" : "opacity-0"
            }`}
          />
        </span>
        <span
          className={`mt-1.5 block truncate text-[12px] leading-4 transition-colors ${
            applied ? "text-lamp-300" : "text-neutral-400 group-hover/preset:text-neutral-100"
          }`}
        >
          {preset.name}
        </span>
      </button>
      {onDelete ? (
        <button
          type="button"
          aria-label={confirming ? `Xoá hẳn preset ${preset.name}` : `Xoá preset ${preset.name}`}
          title={confirming ? "Bấm lần nữa để xoá hẳn" : "Xoá preset"}
          onClick={() => {
            if (!confirming) return setConfirming(true);
            onDelete();
            // Ô sắp biến mất dưới con trỏ nên sẽ không có sự kiện rời ô.
            onLeave();
          }}
          className={`absolute top-1 right-1 h-5 min-w-5 rounded px-1 text-[11px] leading-5 opacity-0 transition-opacity group-hover/preset:opacity-100 focus-visible:opacity-100 ${
            confirming
              ? "bg-red-600 font-medium text-white"
              : "bg-black/65 text-neutral-200 hover:bg-black/85"
          }`}
        >
          {confirming ? "Xoá?" : "✕"}
        </button>
      ) : null}
    </li>
  );
}

/** Ô nhập tên để lưu chỉnh sửa hiện tại thành preset. */
function CreateForm({
  busy,
  onCancel,
  onCreate,
}: {
  busy: boolean;
  onCancel: () => void;
  onCreate: (name: string, includeWbExposure: boolean) => void;
}) {
  const [name, setName] = useState("");
  const [includeWb, setIncludeWb] = useState(false);
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        if (name.trim() && !busy) onCreate(name.trim(), includeWb);
      }}
      className="bg-well mb-3 flex flex-col gap-2 rounded-md border border-neutral-700/60 p-2"
    >
      <input
        // biome-ignore lint/a11y/noAutofocus: người dùng vừa bấm "+" để gõ tên preset
        autoFocus
        type="text"
        value={name}
        onChange={(e) => setName(e.target.value)}
        onKeyDown={(e) => e.key === "Escape" && onCancel()}
        placeholder="Tên preset"
        className="bg-well focus:border-lamp-600 rounded border border-neutral-700/70 px-2 py-1 text-[12.5px] text-neutral-200 outline-none"
      />
      <label className="flex items-start gap-1.5 text-[12px] leading-4 text-neutral-400">
        <input
          type="checkbox"
          checked={includeWb}
          onChange={(e) => setIncludeWb(e.target.checked)}
          className="mt-0.5"
        />
        Gồm cân bằng trắng và phơi sáng
      </label>
      <div className="flex justify-end gap-1.5">
        <button
          type="button"
          onClick={onCancel}
          className="rounded px-2 py-0.5 text-[12px] text-neutral-400 hover:text-neutral-200"
        >
          Huỷ
        </button>
        <button
          type="submit"
          disabled={!name.trim() || busy}
          className="bg-lamp-400 hover:bg-lamp-300 rounded px-2.5 py-0.5 text-[12px] font-medium text-neutral-950 disabled:opacity-35"
        >
          Tạo
        </button>
      </div>
    </form>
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
  children: ReactNode;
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
