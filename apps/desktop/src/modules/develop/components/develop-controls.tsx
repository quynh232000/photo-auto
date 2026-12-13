/**
 * @module modules/develop/components/develop-controls
 * Thanh bên chỉnh màu cho màn hình Develop: Cơ bản (WB/EV/Contrast/Vibrance/Sat),
 * Tone Curve tham số, HSL 8 kênh, Creative 3D LUT (`.cube`) và lịch sử chỉnh.
 */
import type { HslAdjust } from "@photo-auto/gl-pipeline";
import { useState } from "react";
import { pickCubeLut } from "../api/develop.api";
import { useDevelopStore } from "../store/develop.store";
import type { HistoryEntry, PresetItem } from "../types";
import { HistogramChart } from "./histogram-chart";

/** Thuộc tính của {@link DevelopControls}. */
export interface DevelopControlsProps {
  /** Danh sách lịch sử đã lưu của ảnh. */
  history: HistoryEntry[];
  /** Danh sách preset đã lưu trong dự án. */
  presets: PresetItem[];
  /** Gọi khi người dùng bấm vào một mốc lịch sử để khôi phục. */
  onRestoreHistory: (seq: number) => void;
  /** Gọi khi người dùng lưu recipe hiện tại thành preset mới. */
  onSavePreset: (name: string, includeWbExposure: boolean) => Promise<void>;
  /** Gọi khi người dùng nhập preset Lightroom (`.xmp`) từ file hoặc thư mục. */
  onImportXmp: (folderMode: boolean) => Promise<void>;
  /** Gọi khi người dùng xoá một preset. */
  onDeletePreset: (id: string) => void;
  /** Gọi khi người dùng bấm lưu ngay. */
  onSaveNow: () => void;
  /** `true` khi đang lưu xuống SQLite. */
  saving: boolean;
}

type HslChannelKey = keyof HslAdjust;

const HSL_CHANNELS: ReadonlyArray<{ key: HslChannelKey; label: string; dot: string }> = [
  { key: "red", label: "Đỏ", dot: "bg-red-500" },
  { key: "orange", label: "Cam", dot: "bg-orange-400" },
  { key: "yellow", label: "Vàng", dot: "bg-yellow-400" },
  { key: "green", label: "Lục", dot: "bg-emerald-500" },
  { key: "aqua", label: "Ngọc", dot: "bg-cyan-400" },
  { key: "blue", label: "Lam", dot: "bg-blue-500" },
  { key: "purple", label: "Tím", dot: "bg-purple-500" },
  { key: "magenta", label: "Hồng", dot: "bg-pink-500" },
];

interface SliderRowProps {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  display?: string;
  onChange: (val: number) => void;
  onReset: () => void;
  onCommitStart: () => void;
}

function SliderRow({
  label,
  value,
  min,
  max,
  step = 1,
  display,
  onChange,
  onReset,
  onCommitStart,
}: SliderRowProps) {
  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-center justify-between text-[11px]">
        <button
          type="button"
          title="Nhấp đúp để đặt về mặc định"
          onDoubleClick={onReset}
          className="text-neutral-300 hover:text-white"
        >
          {label}
        </button>
        <span className="font-mono text-neutral-400">{display ?? value.toFixed(0)}</span>
      </div>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onPointerDown={onCommitStart}
        onChange={(e) => onChange(Number(e.target.value))}
        className="h-1.5 w-full cursor-pointer accent-sky-400"
      />
    </div>
  );
}

/** Thanh bên chứa toàn bộ công cụ chỉnh màu của màn hình Develop. */
export function DevelopControls({
  history,
  presets,
  onRestoreHistory,
  onSavePreset,
  onImportXmp,
  onDeletePreset,
  onSaveNow,
  saving,
}: DevelopControlsProps) {
  const [hslChannel, setHslChannel] = useState<HslChannelKey>("orange");
  const [lutError, setLutError] = useState<string | null>(null);
  const [commitNext, setCommitNext] = useState(false);
  const [presetName, setPresetName] = useState("");
  const [includeWb, setIncludeWb] = useState(false);
  const [presetBusy, setPresetBusy] = useState(false);

  const recipe = useDevelopStore((s) => s.recipe);
  const dirty = useDevelopStore((s) => s.dirty);
  const beforeMode = useDevelopStore((s) => s.beforeMode);
  const creativeLut = useDevelopStore((s) => s.creativeLut);
  const histogram = useDevelopStore((s) => s.histogram);
  const canUndo = useDevelopStore((s) => s.past.length > 0);
  const canRedo = useDevelopStore((s) => s.future.length > 0);

  const updateRecipe = useDevelopStore((s) => s.updateRecipe);
  const resetRecipe = useDevelopStore((s) => s.resetRecipe);
  const undo = useDevelopStore((s) => s.undo);
  const redo = useDevelopStore((s) => s.redo);
  const toggleBeforeMode = useDevelopStore((s) => s.toggleBeforeMode);
  const setCreativeLut = useDevelopStore((s) => s.setCreativeLut);

  const applyEdit = (updater: Parameters<typeof updateRecipe>[0], label: string) => {
    updateRecipe(updater, label, commitNext);
    if (commitNext) setCommitNext(false);
  };

  const handlePickLut = async () => {
    setLutError(null);
    try {
      const loaded = await pickCubeLut();
      if (!loaded) return;
      setCreativeLut({
        name: loaded.name,
        lut: { size: loaded.size, data: new Float32Array(loaded.data) },
      });
      updateRecipe(
        (prev) => ({
          ...prev,
          lut_ref: {
            hash: `local:${loaded.name}`,
            name: loaded.name,
            strength: prev.lut_ref?.strength ?? 0.8,
            input_space: "rec709_g24",
          },
        }),
        `Áp LUT ${loaded.name}`,
        true,
      );
    } catch (e) {
      setLutError(e instanceof Error ? e.message : String(e));
    }
  };

  const handleClearLut = () => {
    setCreativeLut(null);
    updateRecipe((prev) => ({ ...prev, lut_ref: null }), "Bỏ LUT", true);
  };

  const activeBand = recipe.hsl[hslChannel];
  const effectiveTemp = Math.round(6500 + recipe.basic.temp_offset);

  return (
    <aside className="flex w-80 shrink-0 flex-col border-l border-neutral-800 bg-neutral-900/60">
      <div className="flex items-center justify-between gap-1 border-b border-neutral-800 px-3 py-2 text-xs">
        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={toggleBeforeMode}
            className={`rounded px-2 py-1 ${
              beforeMode
                ? "bg-amber-500/20 text-amber-300"
                : "border border-neutral-700 text-neutral-300 hover:bg-neutral-800"
            }`}
          >
            Trước/Sau (\)
          </button>
          <button
            type="button"
            disabled={!canUndo}
            onClick={undo}
            title="Hoàn tác (Ctrl+Z)"
            className="rounded border border-neutral-700 px-2 py-1 text-neutral-300 hover:bg-neutral-800 disabled:opacity-35"
          >
            ↶
          </button>
          <button
            type="button"
            disabled={!canRedo}
            onClick={redo}
            title="Làm lại (Ctrl+Y)"
            className="rounded border border-neutral-700 px-2 py-1 text-neutral-300 hover:bg-neutral-800 disabled:opacity-35"
          >
            ↷
          </button>
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={resetRecipe}
            className="rounded border border-neutral-700 px-2 py-1 text-neutral-300 hover:bg-neutral-800"
          >
            Đặt lại
          </button>
          <button
            type="button"
            disabled={!dirty || saving}
            onClick={onSaveNow}
            className="rounded bg-neutral-100 px-2.5 py-1 font-medium text-neutral-950 hover:bg-white disabled:opacity-40"
          >
            {saving ? "Lưu..." : dirty ? "Lưu" : "Đã lưu"}
          </button>
        </div>
      </div>

      <div className="flex flex-1 flex-col gap-5 overflow-y-auto p-4">
        {/* Histogram RGB + Luma */}
        <HistogramChart data={histogram} />

        {/* Cơ bản */}
        <section className="flex flex-col gap-3">
          <h2 className="text-xs font-semibold tracking-wide text-neutral-400 uppercase">Cơ bản</h2>
          <SliderRow
            label="Nhiệt độ (Temp)"
            value={effectiveTemp}
            min={2500}
            max={12000}
            step={50}
            display={`${effectiveTemp} K`}
            onCommitStart={() => setCommitNext(true)}
            onChange={(v) =>
              applyEdit(
                (p) => ({ ...p, basic: { ...p.basic, temp_offset: v - 6500 } }),
                `Nhiệt độ ${v}K`,
              )
            }
            onReset={() =>
              updateRecipe(
                (p) => ({ ...p, basic: { ...p.basic, temp_offset: 0 } }),
                "Đặt lại nhiệt độ",
                true,
              )
            }
          />
          <SliderRow
            label="Sắc độ (Tint)"
            value={recipe.basic.tint_offset}
            min={-100}
            max={100}
            step={1}
            onCommitStart={() => setCommitNext(true)}
            onChange={(v) =>
              applyEdit((p) => ({ ...p, basic: { ...p.basic, tint_offset: v } }), `Tint ${v}`)
            }
            onReset={() =>
              updateRecipe(
                (p) => ({ ...p, basic: { ...p.basic, tint_offset: 0 } }),
                "Đặt lại tint",
                true,
              )
            }
          />
          <SliderRow
            label="Phơi sáng (EV)"
            value={recipe.basic.exposure}
            min={-4}
            max={4}
            step={0.05}
            display={`${recipe.basic.exposure >= 0 ? "+" : ""}${recipe.basic.exposure.toFixed(2)}`}
            onCommitStart={() => setCommitNext(true)}
            onChange={(v) =>
              applyEdit(
                (p) => ({ ...p, basic: { ...p.basic, exposure: v } }),
                `Phơi sáng ${v.toFixed(2)}`,
              )
            }
            onReset={() =>
              updateRecipe(
                (p) => ({ ...p, basic: { ...p.basic, exposure: 0 } }),
                "Đặt lại phơi sáng",
                true,
              )
            }
          />
          <SliderRow
            label="Tương phản"
            value={recipe.basic.contrast}
            min={-100}
            max={100}
            onCommitStart={() => setCommitNext(true)}
            onChange={(v) =>
              applyEdit((p) => ({ ...p, basic: { ...p.basic, contrast: v } }), `Tương phản ${v}`)
            }
            onReset={() =>
              updateRecipe(
                (p) => ({ ...p, basic: { ...p.basic, contrast: 0 } }),
                "Đặt lại tương phản",
                true,
              )
            }
          />
          <SliderRow
            label="Độ rực (Vibrance)"
            value={recipe.basic.vibrance}
            min={-100}
            max={100}
            onCommitStart={() => setCommitNext(true)}
            onChange={(v) =>
              applyEdit((p) => ({ ...p, basic: { ...p.basic, vibrance: v } }), `Vibrance ${v}`)
            }
            onReset={() =>
              updateRecipe(
                (p) => ({ ...p, basic: { ...p.basic, vibrance: 0 } }),
                "Đặt lại vibrance",
                true,
              )
            }
          />
          <SliderRow
            label="Bão hoà (Saturation)"
            value={recipe.basic.saturation}
            min={-100}
            max={100}
            onCommitStart={() => setCommitNext(true)}
            onChange={(v) =>
              applyEdit((p) => ({ ...p, basic: { ...p.basic, saturation: v } }), `Saturation ${v}`)
            }
            onReset={() =>
              updateRecipe(
                (p) => ({ ...p, basic: { ...p.basic, saturation: 0 } }),
                "Đặt lại saturation",
                true,
              )
            }
          />
        </section>

        {/* Tone Curve tham số */}
        <section className="flex flex-col gap-3 border-t border-neutral-800 pt-4">
          <h2 className="text-xs font-semibold tracking-wide text-neutral-400 uppercase">
            Tone Curve
          </h2>
          {(
            [
              ["h", "Highlights"],
              ["l", "Lights"],
              ["d", "Darks"],
              ["s", "Shadows"],
            ] as const
          ).map(([key, lbl]) => (
            <SliderRow
              key={key}
              label={lbl}
              value={recipe.tone_curve.parametric[key]}
              min={-100}
              max={100}
              onCommitStart={() => setCommitNext(true)}
              onChange={(v) =>
                applyEdit(
                  (p) => ({
                    ...p,
                    tone_curve: {
                      ...p.tone_curve,
                      parametric: { ...p.tone_curve.parametric, [key]: v },
                    },
                  }),
                  `Curve ${lbl} ${v}`,
                )
              }
              onReset={() =>
                updateRecipe(
                  (p) => ({
                    ...p,
                    tone_curve: {
                      ...p.tone_curve,
                      parametric: { ...p.tone_curve.parametric, [key]: 0 },
                    },
                  }),
                  `Đặt lại Curve ${lbl}`,
                  true,
                )
              }
            />
          ))}
        </section>

        {/* HSL 8 kênh */}
        <section className="flex flex-col gap-3 border-t border-neutral-800 pt-4">
          <h2 className="text-xs font-semibold tracking-wide text-neutral-400 uppercase">
            HSL (OkLCh)
          </h2>
          <div className="flex flex-wrap gap-1.5">
            {HSL_CHANNELS.map((ch) => {
              const active = hslChannel === ch.key;
              return (
                <button
                  key={ch.key}
                  type="button"
                  onClick={() => setHslChannel(ch.key)}
                  className={`flex items-center gap-1 rounded px-2 py-1 text-[11px] ${
                    active
                      ? "bg-neutral-700 text-white"
                      : "bg-neutral-800/70 text-neutral-400 hover:text-neutral-200"
                  }`}
                >
                  <span className={`h-2 w-2 rounded-full ${ch.dot}`} />
                  {ch.label}
                </button>
              );
            })}
          </div>

          <SliderRow
            label="Sắc độ (Hue)"
            value={activeBand.h}
            min={-100}
            max={100}
            onCommitStart={() => setCommitNext(true)}
            onChange={(v) =>
              applyEdit(
                (p) => ({ ...p, hsl: { ...p.hsl, [hslChannel]: { ...p.hsl[hslChannel], h: v } } }),
                `HSL ${hslChannel} H ${v}`,
              )
            }
            onReset={() =>
              updateRecipe(
                (p) => ({ ...p, hsl: { ...p.hsl, [hslChannel]: { ...p.hsl[hslChannel], h: 0 } } }),
                `Đặt lại HSL ${hslChannel} H`,
                true,
              )
            }
          />
          <SliderRow
            label="Bão hoà (Sat)"
            value={activeBand.s}
            min={-100}
            max={100}
            onCommitStart={() => setCommitNext(true)}
            onChange={(v) =>
              applyEdit(
                (p) => ({ ...p, hsl: { ...p.hsl, [hslChannel]: { ...p.hsl[hslChannel], s: v } } }),
                `HSL ${hslChannel} S ${v}`,
              )
            }
            onReset={() =>
              updateRecipe(
                (p) => ({ ...p, hsl: { ...p.hsl, [hslChannel]: { ...p.hsl[hslChannel], s: 0 } } }),
                `Đặt lại HSL ${hslChannel} S`,
                true,
              )
            }
          />
          <SliderRow
            label="Độ sáng (Lum)"
            value={activeBand.l}
            min={-100}
            max={100}
            onCommitStart={() => setCommitNext(true)}
            onChange={(v) =>
              applyEdit(
                (p) => ({ ...p, hsl: { ...p.hsl, [hslChannel]: { ...p.hsl[hslChannel], l: v } } }),
                `HSL ${hslChannel} L ${v}`,
              )
            }
            onReset={() =>
              updateRecipe(
                (p) => ({ ...p, hsl: { ...p.hsl, [hslChannel]: { ...p.hsl[hslChannel], l: 0 } } }),
                `Đặt lại HSL ${hslChannel} L`,
                true,
              )
            }
          />
        </section>

        {/* Creative 3D LUT */}
        <section className="flex flex-col gap-2.5 border-t border-neutral-800 pt-4">
          <h2 className="text-xs font-semibold tracking-wide text-neutral-400 uppercase">
            LUT 3D (.cube)
          </h2>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={handlePickLut}
              className="flex-1 rounded border border-neutral-700 bg-neutral-800 px-3 py-1.5 text-xs text-neutral-200 hover:bg-neutral-700"
            >
              {creativeLut ? `Đổi LUT (${creativeLut.name})` : "Chọn file .cube…"}
            </button>
            {creativeLut && (
              <button
                type="button"
                onClick={handleClearLut}
                className="rounded border border-neutral-700 px-2.5 py-1.5 text-xs text-neutral-400 hover:bg-neutral-800 hover:text-neutral-200"
              >
                Bỏ
              </button>
            )}
          </div>
          {creativeLut && recipe.lut_ref && (
            <SliderRow
              label="Độ mạnh LUT"
              value={Math.round(recipe.lut_ref.strength * 100)}
              min={0}
              max={100}
              display={`${Math.round(recipe.lut_ref.strength * 100)}%`}
              onCommitStart={() => setCommitNext(true)}
              onChange={(v) =>
                applyEdit(
                  (p) => ({
                    ...p,
                    lut_ref: p.lut_ref ? { ...p.lut_ref, strength: v / 100 } : null,
                  }),
                  `LUT ${v}%`,
                )
              }
              onReset={() =>
                updateRecipe(
                  (p) => ({
                    ...p,
                    lut_ref: p.lut_ref ? { ...p.lut_ref, strength: 1 } : null,
                  }),
                  "Đặt lại độ mạnh LUT",
                  true,
                )
              }
            />
          )}
          {lutError && <p className="text-[11px] text-red-400">{lutError}</p>}
        </section>

        {/* Preset */}
        <section className="flex flex-col gap-2 border-t border-neutral-800 pt-4">
          <div className="flex items-center justify-between gap-2">
            <h2 className="text-xs font-semibold tracking-wide text-neutral-400 uppercase">
              Preset ({presets.length})
            </h2>
            <div className="flex items-center gap-1">
              <button
                type="button"
                disabled={presetBusy}
                onClick={async () => {
                  setPresetBusy(true);
                  try {
                    await onImportXmp(false);
                  } finally {
                    setPresetBusy(false);
                  }
                }}
                className="rounded border border-neutral-700 px-1.5 py-0.5 text-[10px] text-neutral-300 hover:bg-neutral-800 disabled:opacity-40"
              >
                + File .xmp
              </button>
              <button
                type="button"
                disabled={presetBusy}
                onClick={async () => {
                  setPresetBusy(true);
                  try {
                    await onImportXmp(true);
                  } finally {
                    setPresetBusy(false);
                  }
                }}
                className="rounded border border-neutral-700 px-1.5 py-0.5 text-[10px] text-neutral-300 hover:bg-neutral-800 disabled:opacity-40"
              >
                + Thư mục .xmp
              </button>
            </div>
          </div>
          <form
            onSubmit={async (e) => {
              e.preventDefault();
              if (!presetName.trim() || presetBusy) return;
              setPresetBusy(true);
              try {
                await onSavePreset(presetName.trim(), includeWb);
                setPresetName("");
              } finally {
                setPresetBusy(false);
              }
            }}
            className="flex flex-col gap-1.5"
          >
            <div className="flex gap-1.5">
              <input
                type="text"
                value={presetName}
                onChange={(e) => setPresetName(e.target.value)}
                placeholder="Tên preset mới..."
                className="flex-1 rounded border border-neutral-700 bg-neutral-950 px-2 py-1 text-xs text-neutral-100 outline-none focus:border-neutral-500"
              />
              <button
                type="submit"
                disabled={!presetName.trim() || presetBusy}
                className="rounded bg-neutral-200 px-2.5 py-1 text-xs font-medium text-neutral-950 hover:bg-white disabled:opacity-40"
              >
                Lưu
              </button>
            </div>
            <label className="flex items-center gap-1.5 text-[11px] text-neutral-400">
              <input
                type="checkbox"
                checked={includeWb}
                onChange={(e) => setIncludeWb(e.target.checked)}
                className="accent-sky-400"
              />
              Bao gồm WB & Exposure
            </label>
          </form>

          {presets.length > 0 && (
            <div className="flex max-h-32 flex-col gap-1 overflow-y-auto">
              {presets.map((pr) => (
                <div
                  key={pr.id}
                  className="flex items-center justify-between gap-1 rounded bg-neutral-800/60 px-2 py-1 text-[11px]"
                >
                  <button
                    type="button"
                    onClick={() =>
                      updateRecipe(
                        (prev) => ({
                          ...prev,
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
                      )
                    }
                    className="flex-1 truncate text-left text-neutral-200 hover:text-white"
                  >
                    {pr.name}
                  </button>
                  <button
                    type="button"
                    title="Xoá preset"
                    onClick={() => onDeletePreset(pr.id)}
                    className="px-1 text-neutral-500 hover:text-red-400"
                  >
                    ×
                  </button>
                </div>
              ))}
            </div>
          )}
        </section>

        {/* Lịch sử chỉnh sửa */}
        {history.length > 0 && (
          <section className="flex flex-col gap-1.5 border-t border-neutral-800 pt-4">
            <h2 className="text-xs font-semibold tracking-wide text-neutral-400 uppercase">
              Lịch sử ({history.length})
            </h2>
            <div className="flex max-h-36 flex-col gap-1 overflow-y-auto">
              {[...history].reverse().map((item) => (
                <button
                  key={item.seq}
                  type="button"
                  onClick={() => onRestoreHistory(item.seq)}
                  className="flex items-center justify-between rounded px-2 py-1 text-left text-[11px] text-neutral-300 hover:bg-neutral-800"
                >
                  <span className="truncate">{item.label}</span>
                  <span className="text-neutral-500">#{item.seq}</span>
                </button>
              ))}
            </div>
          </section>
        )}
      </div>
    </aside>
  );
}
