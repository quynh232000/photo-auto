/**
 * @module modules/develop/components/develop-controls
 * Panel phải của Develop (bảng công cụ chỉnh màu): Histogram + thông số chụp ở đầu (cố định),
 * rồi các mục thu gọn Cắt & Xoay, Xoá vật thể ({@link RetouchPanel}), Bóp eo ({@link WaistPanel}), Cơ bản (cân bằng trắng / tông / sắc thái), Da ({@link SkinSection}),
 * Tone Curve (điểm + tham số), HSL 8 kênh và LUT sáng tạo `.cube`. Chân panel có nút đặt lại toàn bộ.
 * Preset và Lịch sử nằm ở panel trái ({@link DevelopLeftPanel}).
 */
import {
  type BasicAdjust,
  defaultRecipe,
  type EditRecipe,
  type HslAdjust,
  hasSkinRetouch,
  normalizedTemp,
  retouchOf,
  type SkinFace,
  type SkinLevel,
} from "@photo-auto/gl-pipeline";
import { type ReactNode, useRef, useState } from "react";
import { deepEqual } from "@/core/lib/deep-equal";
import { SliderRow } from "@/core/ui";
import { pickCubeLut } from "../api/develop.api";
import { toActiveLut, useSeedLutCache } from "../hooks/use-creative-lut-sync";
import type { Size } from "../lib/crop-geometry";
import { TEMPERATURE_SCALE } from "../lib/temperature";
import { useDevelopStore } from "../store/develop.store";
import type { DevelopPhoto } from "../types";
import { BaseInfo } from "./base-info";
import { CollapsibleSection } from "./collapsible-section";
import { CropPanel } from "./crop-panel";
import { HistogramChart } from "./histogram-chart";
import { RetouchPanel } from "./retouch-panel";
import { SceneSection } from "./scene-section";
import { SkinSection } from "./skin-section";
import { ToneCurveEditor, type ToneCurveEditorProps } from "./tone-curve-editor";
import { WaistPanel } from "./waist-panel";

/** Thuộc tính của {@link DevelopControls}. */
export interface DevelopControlsProps {
  /** Ảnh đang mở; `null` khi chưa đọc được danh sách ảnh. */
  photo: DevelopPhoto | null;
  /** Kích thước ảnh làm việc (px, đã xoay theo EXIF); `null` khi chưa tải. */
  size: Size | null;
  /** Kích thước ảnh gốc cùng hướng (px), để hiện kích thước file xuất khi cắt. */
  sourceSize: Size | null;
  /** Chuyển phơi sáng và cân bằng trắng của ảnh này thành chỉnh chung cho cả cảnh. */
  onApplyToScene: () => void;
  /** Mở hộp thoại áp mức da của ảnh này cho nhiều ảnh. */
  onApplySkin: () => void;
  /** Mở hộp thoại áp mức da của một người cho mọi ảnh có người đó. */
  onApplyPersonSkin: (face: SkinFace, skin: SkinLevel) => void;
}

type HslChannelKey = keyof HslAdjust;
type HslField = "h" | "s" | "l";
type CurveMode = "point" | "parametric";

/** 8 kênh HSL: nhãn tiếng Việt, màu đại diện và sắc độ hai kênh lân cận (để tô dải Hue). */
const HSL_CHANNELS: ReadonlyArray<{
  key: HslChannelKey;
  label: string;
  color: string;
  from: string;
  to: string;
}> = [
  { key: "red", label: "Đỏ", color: "#ef4444", from: "#ec4899", to: "#f97316" },
  { key: "orange", label: "Cam", color: "#f97316", from: "#ef4444", to: "#eab308" },
  { key: "yellow", label: "Vàng", color: "#eab308", from: "#f97316", to: "#22c55e" },
  { key: "green", label: "Lục", color: "#22c55e", from: "#eab308", to: "#06b6d4" },
  { key: "aqua", label: "Lam ngọc", color: "#06b6d4", from: "#22c55e", to: "#3b82f6" },
  { key: "blue", label: "Lam", color: "#3b82f6", from: "#06b6d4", to: "#a855f7" },
  { key: "purple", label: "Tím", color: "#a855f7", from: "#3b82f6", to: "#ec4899" },
  { key: "magenta", label: "Hồng", color: "#ec4899", from: "#a855f7", to: "#ef4444" },
];

const HSL_TABS: ReadonlyArray<{ field: HslField; label: string }> = [
  { field: "h", label: "Sắc độ" },
  { field: "s", label: "Bão hoà" },
  { field: "l", label: "Độ sáng" },
];

const CURVE_ZONES = [
  ["h", "Vùng sáng nhất"],
  ["l", "Vùng sáng"],
  ["d", "Vùng tối"],
  ["s", "Vùng tối nhất"],
] as const;

/** Dải màu cho thanh HSL theo trường đang chỉnh. */
function hslTrack(field: HslField, ch: (typeof HSL_CHANNELS)[number]): string {
  if (field === "h") return `linear-gradient(to right, ${ch.from}, ${ch.color}, ${ch.to})`;
  if (field === "s") return `linear-gradient(to right, #8a8a8a, ${ch.color})`;
  return `linear-gradient(to right, #111, ${ch.color}, #fff)`;
}

/** Định dạng tốc độ màn trập dạng phân số. */
function formatShutter(s: number | null): string | null {
  if (s === null || s <= 0) return null;
  if (s >= 1) return `${s.toFixed(s >= 10 ? 0 : 1)}″`;
  return `1/${Math.round(1 / s)}`;
}

const DEFAULTS = defaultRecipe();

/** Panel phải chứa toàn bộ công cụ chỉnh màu của màn hình Develop. */
export function DevelopControls({
  photo,
  size,
  sourceSize,
  onApplyToScene,
  onApplySkin,
  onApplyPersonSkin,
}: DevelopControlsProps) {
  const [hslField, setHslField] = useState<HslField>("h");
  const [curveMode, setCurveMode] = useState<CurveMode>("point");
  const [lutError, setLutError] = useState<string | null>(null);
  /** Thay đổi kế tiếp mở đầu một thao tác mới, nên phải ghi mốc Undo. */
  const commitNext = useRef(false);

  const recipe = useDevelopStore((s) => s.recipe);
  const creativeLut = useDevelopStore((s) => s.creativeLut);
  const updateRecipe = useDevelopStore((s) => s.updateRecipe);
  const setCreativeLut = useDevelopStore((s) => s.setCreativeLut);
  const creativeLutError = useDevelopStore((s) => s.creativeLutError);
  const seedLutCache = useSeedLutCache();
  const resetRecipe = useDevelopStore((s) => s.resetRecipe);

  const startEdit = () => {
    commitNext.current = true;
  };
  /** Áp một thay đổi từ thanh trượt; chỉ thay đổi đầu tiên sau `startEdit` ghi mốc Undo. */
  const applyEdit = (updater: (prev: EditRecipe) => EditRecipe, label: string) => {
    updateRecipe(updater, label, commitNext.current);
    commitNext.current = false;
  };

  /** Tạo props chung cho một thanh trượt thuộc nhóm `basic`. */
  const basicSlider = (key: keyof BasicAdjust, label: string) => ({
    label,
    value: recipe.basic[key],
    onCommitStart: startEdit,
    onChange: (v: number) =>
      applyEdit((p) => ({ ...p, basic: { ...p.basic, [key]: v } }), `${label} ${v}`),
    onReset: () =>
      updateRecipe(
        (p) => ({ ...p, basic: { ...p.basic, [key]: DEFAULTS.basic[key] } }),
        `Đặt lại ${label.toLowerCase()}`,
        true,
      ),
  });

  const handlePickLut = async () => {
    setLutError(null);
    try {
      const loaded = await pickCubeLut();
      if (!loaded) return;
      const active = toActiveLut(loaded);
      seedLutCache(active);
      setCreativeLut(active);
      updateRecipe(
        (prev) => ({
          ...prev,
          lut_ref: {
            hash: loaded.hash,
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

  /** Nhiệt độ màu trước khi chỉnh tay: 6500 K, hoặc kết quả cân theo cảnh. */
  const baseTemp = Math.round(normalizedTemp(recipe));
  const temp = TEMPERATURE_SCALE.clamp(baseTemp + recipe.basic.temp_offset);
  const basicModified = !deepEqual(recipe.basic, DEFAULTS.basic);
  const curveModified = !deepEqual(recipe.tone_curve, DEFAULTS.tone_curve);
  const hslModified = !deepEqual(recipe.hsl, DEFAULTS.hsl);
  const anyModified =
    basicModified ||
    curveModified ||
    hslModified ||
    recipe.lut_ref !== null ||
    hasSkinRetouch(recipe) ||
    retouchOf(recipe).length > 0;

  return (
    <aside className="bg-panel flex w-[300px] shrink-0 flex-col border-l border-black/40">
      <PhotoSummary photo={photo} />

      <div className="flex-1 overflow-y-auto">
        {/* ── Cắt & Xoay ── */}
        <CropPanel size={size} sourceSize={sourceSize} />

        {/* ── Xoá vật thể ── */}
        <RetouchPanel ready={size !== null} />
        <WaistPanel ready={size !== null} />

        {/* ── Cân theo cảnh (chỉ khi ảnh thuộc một cảnh) ── */}
        <SceneSection
          recipe={recipe}
          onCommitStart={startEdit}
          onEdit={applyEdit}
          onApplyToScene={onApplyToScene}
        />

        {/* ── Cơ bản ── */}
        <CollapsibleSection
          title="Cơ bản"
          modified={basicModified}
          onReset={() =>
            updateRecipe((p) => ({ ...p, basic: { ...DEFAULTS.basic } }), "Đặt lại Cơ bản", true)
          }
        >
          <GroupLabel>Cân bằng trắng</GroupLabel>
          <div className="flex flex-col gap-1.5">
            <SliderRow
              {...basicSlider("temp_offset", "Nhiệt độ")}
              {...TEMPERATURE_SCALE.slider}
              value={TEMPERATURE_SCALE.toPosition(temp)}
              origin={TEMPERATURE_SCALE.toPosition(baseTemp)}
              display={`${temp} K`}
              track="linear-gradient(to right, #3b6fd6, #d9d9d9, #e0b331)"
              onChange={(v) => {
                const kelvin = TEMPERATURE_SCALE.fromPosition(v);
                applyEdit(
                  (p) => ({ ...p, basic: { ...p.basic, temp_offset: kelvin - baseTemp } }),
                  `Nhiệt độ ${kelvin} K`,
                );
              }}
            />
            <SliderRow
              {...basicSlider("tint_offset", "Sắc độ (Tint)")}
              min={-100}
              max={100}
              track="linear-gradient(to right, #3aa84a, #d9d9d9, #c447b8)"
            />
          </div>

          <GroupLabel trailing={<BaseInfo photo={photo} />}>Tông</GroupLabel>
          <div className="flex flex-col gap-1.5">
            <SliderRow
              {...basicSlider("exposure", "Phơi sáng")}
              min={-4}
              max={4}
              step={0.05}
              display={`${recipe.basic.exposure > 0 ? "+" : ""}${recipe.basic.exposure.toFixed(2)}`}
              onChange={(v) =>
                applyEdit(
                  (p) => ({ ...p, basic: { ...p.basic, exposure: v } }),
                  `Phơi sáng ${v.toFixed(2)} EV`,
                )
              }
            />
            <SliderRow {...basicSlider("contrast", "Tương phản")} min={-100} max={100} />
            <SliderRow {...basicSlider("highlights", "Vùng sáng")} min={-100} max={100} />
            <SliderRow {...basicSlider("shadows", "Vùng tối")} min={-100} max={100} />
            <SliderRow {...basicSlider("whites", "Điểm trắng")} min={-100} max={100} />
            <SliderRow {...basicSlider("blacks", "Điểm đen")} min={-100} max={100} />
          </div>

          <GroupLabel>Sắc thái</GroupLabel>
          <div className="flex flex-col gap-1.5">
            <SliderRow
              {...basicSlider("vibrance", "Độ rực")}
              min={-100}
              max={100}
              track="linear-gradient(to right, #8a8a8a, #5fb6d9)"
            />
            <SliderRow
              {...basicSlider("saturation", "Bão hoà")}
              min={-100}
              max={100}
              track="linear-gradient(to right, #8a8a8a, #e0573f)"
            />
          </div>
        </CollapsibleSection>

        {/* ── Da ── */}
        <SkinSection
          recipe={recipe}
          fileHash={photo?.fileHash ?? null}
          onCommitStart={startEdit}
          onEdit={applyEdit}
          onApplyToMany={onApplySkin}
          onApplyToPerson={onApplyPersonSkin}
        />

        {/* ── Tone Curve ── */}
        <CollapsibleSection
          title="Tone Curve"
          modified={curveModified}
          onReset={() =>
            updateRecipe(
              (p) => ({ ...p, tone_curve: structuredClone(DEFAULTS.tone_curve) }),
              "Đặt lại Tone Curve",
              true,
            )
          }
        >
          <SegmentedTabs
            value={curveMode}
            onChange={setCurveMode}
            options={[
              { value: "point", label: "Điểm" },
              { value: "parametric", label: "Tham số" },
            ]}
          />
          <div className="mt-2">
            <LiveToneCurve
              curve={recipe.tone_curve}
              onChange={(points, commit, label) =>
                updateRecipe(
                  (p) => ({ ...p, tone_curve: { ...p.tone_curve, points_rgb: points } }),
                  label,
                  commit,
                )
              }
            />
          </div>
          {curveMode === "point" ? (
            <p className="mt-1.5 text-[11px] leading-4 text-neutral-500">
              Nhấp để thêm điểm, kéo để chỉnh, nhấp đúp vào điểm để xoá.
            </p>
          ) : (
            <div className="mt-2 flex flex-col gap-1.5">
              {CURVE_ZONES.map(([key, label]) => (
                <SliderRow
                  key={key}
                  label={label}
                  value={recipe.tone_curve.parametric[key]}
                  min={-100}
                  max={100}
                  onCommitStart={startEdit}
                  onChange={(v) =>
                    applyEdit(
                      (p) => ({
                        ...p,
                        tone_curve: {
                          ...p.tone_curve,
                          parametric: { ...p.tone_curve.parametric, [key]: v },
                        },
                      }),
                      `Curve ${label} ${v}`,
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
                      `Đặt lại Curve ${label}`,
                      true,
                    )
                  }
                />
              ))}
            </div>
          )}
        </CollapsibleSection>

        {/* ── HSL ── */}
        <CollapsibleSection
          title="HSL / Màu"
          modified={hslModified}
          onReset={() =>
            updateRecipe((p) => ({ ...p, hsl: structuredClone(DEFAULTS.hsl) }), "Đặt lại HSL", true)
          }
        >
          <SegmentedTabs
            value={hslField}
            onChange={setHslField}
            options={HSL_TABS.map((t) => ({ value: t.field, label: t.label }))}
          />
          <div className="mt-2 flex flex-col gap-1.5">
            {HSL_CHANNELS.map((ch) => (
              <SliderRow
                key={ch.key}
                label={ch.label}
                value={recipe.hsl[ch.key][hslField]}
                min={-100}
                max={100}
                track={hslTrack(hslField, ch)}
                onCommitStart={startEdit}
                onChange={(v) =>
                  applyEdit(
                    (p) => ({
                      ...p,
                      hsl: { ...p.hsl, [ch.key]: { ...p.hsl[ch.key], [hslField]: v } },
                    }),
                    `HSL ${ch.label} ${hslField.toUpperCase()} ${v}`,
                  )
                }
                onReset={() =>
                  updateRecipe(
                    (p) => ({
                      ...p,
                      hsl: { ...p.hsl, [ch.key]: { ...p.hsl[ch.key], [hslField]: 0 } },
                    }),
                    `Đặt lại HSL ${ch.label}`,
                    true,
                  )
                }
              />
            ))}
          </div>
        </CollapsibleSection>

        {/* ── LUT sáng tạo ── */}
        <CollapsibleSection
          title="LUT sáng tạo"
          modified={recipe.lut_ref !== null}
          onReset={handleClearLut}
        >
          <div className="flex flex-col gap-2">
            <div className="flex items-center gap-1.5">
              <button
                type="button"
                onClick={handlePickLut}
                title={creativeLut ? "Đổi file .cube" : "Chọn file .cube"}
                className="bg-well flex-1 truncate rounded-md border border-neutral-700/60 px-2.5 py-1.5 text-left text-[12.5px] text-neutral-300 transition-colors hover:border-neutral-500 hover:text-neutral-100"
              >
                {creativeLut ? creativeLut.name : "Chọn file .cube…"}
              </button>
              {creativeLut && (
                <button
                  type="button"
                  title="Bỏ LUT"
                  onClick={handleClearLut}
                  className="rounded-md border border-neutral-700/60 px-2 py-1.5 text-[12.5px] text-neutral-500 transition-colors hover:border-red-800 hover:text-red-400"
                >
                  ✕
                </button>
              )}
            </div>
            {recipe.lut_ref && creativeLutError?.hash === recipe.lut_ref.hash && (
              <p className="text-[11px] text-amber-400/80">
                Không nạp được LUT "{recipe.lut_ref.name}": {creativeLutError.message}. Ảnh xuất sẽ
                báo lỗi cho tới khi chọn lại file .cube.
              </p>
            )}
            {recipe.lut_ref && (
              <SliderRow
                label="Độ mạnh"
                value={Math.round(recipe.lut_ref.strength * 100)}
                min={0}
                max={100}
                origin={0}
                display={`${Math.round(recipe.lut_ref.strength * 100)}%`}
                onCommitStart={startEdit}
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
                    (p) => ({ ...p, lut_ref: p.lut_ref ? { ...p.lut_ref, strength: 1 } : null }),
                    "Đặt lại độ mạnh LUT",
                    true,
                  )
                }
              />
            )}
            {lutError && <p className="text-[11px] text-red-400">{lutError}</p>}
          </div>
        </CollapsibleSection>
      </div>

      {/* ── Chân panel ── */}
      <div className="flex shrink-0 items-center gap-2 border-t border-neutral-800/70 p-2">
        <button
          type="button"
          disabled={!anyModified}
          onClick={resetRecipe}
          title="Đặt lại toàn bộ chỉnh sửa (Ctrl+Shift+R)"
          className="flex-1 rounded-md border border-neutral-700/70 py-1.5 text-[12.5px] text-neutral-300 transition-colors hover:border-neutral-500 hover:bg-neutral-800 hover:text-white disabled:opacity-35 disabled:hover:bg-transparent"
        >
          Đặt lại tất cả
        </button>
      </div>
    </aside>
  );
}

/**
 * Histogram và thông số chụp, đứng yên ở đầu panel. Đọc histogram ở đây chứ không ở panel, để mỗi lần đếm xong
 * không phải dựng lại mọi thanh trượt.
 */
function PhotoSummary({ photo }: { photo: DevelopPhoto | null }) {
  const histogram = useDevelopStore((s) => s.histogram);
  const shot = [
    photo?.iso ? `ISO ${photo.iso}` : null,
    photo?.focalMm ? `${Math.round(photo.focalMm)} mm` : null,
    photo?.aperture ? `f/${Number(photo.aperture.toFixed(1))}` : null,
    formatShutter(photo?.shutterS ?? null),
  ];
  return (
    <div className="border-b border-neutral-800/70 px-3 pt-3 pb-2">
      <HistogramChart data={histogram} />
      <div className="mt-1.5 grid grid-cols-4 text-center text-[11px] text-neutral-500 tabular-nums">
        {[0, 1, 2, 3].map((i) => (
          <span key={i}>{shot[i] ?? "—"}</span>
        ))}
      </div>
    </div>
  );
}

/** {@link ToneCurveEditor} trên nền histogram đang đếm, cùng lý do với {@link PhotoSummary}. */
function LiveToneCurve(props: Omit<ToneCurveEditorProps, "luma">) {
  const luma = useDevelopStore((s) => s.histogram?.luma ?? null);
  return <ToneCurveEditor {...props} luma={luma} />;
}

/** Nhãn nhóm nhỏ bên trong một mục (ví dụ "Cân bằng trắng"), có thể kèm thông tin ở mép phải. */
function GroupLabel({ children, trailing }: { children: ReactNode; trailing?: ReactNode }) {
  return (
    <div className="mt-2 mb-0.5 flex items-baseline justify-between gap-2 text-[11px] text-neutral-500 first:mt-0">
      <span className="font-medium">{children}</span>
      {trailing}
    </div>
  );
}

/** Nhóm nút chọn một trong nhiều (segmented control). */
function SegmentedTabs<T extends string>({
  value,
  onChange,
  options,
}: {
  value: T;
  onChange: (value: T) => void;
  options: ReadonlyArray<{ value: T; label: string }>;
}) {
  return (
    <div className="bg-well flex rounded-md p-0.5">
      {options.map((opt) => (
        <button
          key={opt.value}
          type="button"
          onClick={() => onChange(opt.value)}
          className={`flex-1 rounded-[5px] py-1 text-center text-[12px] font-medium transition-colors ${
            value === opt.value
              ? "bg-neutral-700/80 text-neutral-100"
              : "text-neutral-500 hover:text-neutral-300"
          }`}
        >
          {opt.label}
        </button>
      ))}
    </div>
  );
}
