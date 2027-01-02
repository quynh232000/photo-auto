/**
 * @module modules/develop/components/develop-controls
 * Panel phải của Develop (bảng công cụ chỉnh màu). Đứng yên ở trên: histogram, thông số chụp và hàng nút công cụ
 * ({@link ToolStrip}). Phần cuộn: tuỳ chọn của công cụ đang mở, rồi những gì hay dùng nhất trước: Ánh sáng (kèm nút Tự
 * động), Màu sắc (kèm ống hút cân bằng trắng), Da ({@link SkinSection}), Hiệu ứng ({@link EffectsSection}), Cân theo cảnh. Ba mục nâng cao (Đường cong sáng
 * tối, Từng màu, Bộ màu `.cube`) đóng sẵn. Chân panel có nút đặt lại toàn bộ.
 * Preset và Lịch sử nằm ở panel trái ({@link DevelopLeftPanel}).
 */
import {
  type BasicAdjust,
  defaultRecipe,
  type EditRecipe,
  type HslAdjust,
  hasSkinRetouch,
  localOf,
  normalizedTemp,
  retouchOf,
  type SkinFace,
  type SkinLevel,
} from "@photo-auto/gl-pipeline";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { deepEqual } from "@/core/lib/deep-equal";
import { Icon, type IconName, SliderRow } from "@/core/ui";
import { pickCubeLut } from "../api/develop.api";
import { toActiveLut, useSeedLutCache } from "../hooks/use-creative-lut-sync";
import type { Size } from "../lib/crop-geometry";
import { TEMPERATURE_SCALE } from "../lib/temperature";
import { useDevelopStore } from "../store/develop.store";
import type { DevelopPhoto } from "../types";
import { BaseInfo } from "./base-info";
import { CollapsibleSection } from "./collapsible-section";
import { CropPanel } from "./crop-panel";
import { EffectsSection } from "./effects-section";
import { HistogramChart } from "./histogram-chart";
import { LocalPanel } from "./local-panel";
import { RetouchPanel } from "./retouch-panel";
import { SceneSection } from "./scene-section";
import { SkinSection } from "./skin-section";
import { ToneCurveEditor, type ToneCurveEditorProps } from "./tone-curve-editor";
import { ToolStrip } from "./tool-strip";
import { WaistPanel } from "./waist-panel";

/** Thuộc tính của {@link DevelopControls}. */
export interface DevelopControlsProps {
  /** Ảnh đang mở; `null` khi chưa đọc được danh sách ảnh. */
  photo: DevelopPhoto | null;
  /** Kích thước ảnh làm việc (px, đã xoay theo EXIF); `null` khi chưa tải. */
  size: Size | null;
  /** Kích thước ảnh gốc cùng hướng (px), để hiện kích thước file xuất khi cắt. */
  sourceSize: Size | null;
  /** Tự động chỉnh sáng ảnh này. */
  onAutoTone: () => void;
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

/** Các thanh của mục Ánh sáng. */
const LIGHT_KEYS = ["exposure", "contrast", "highlights", "shadows", "whites", "blacks"] as const;
/** Các thanh của mục Màu sắc. */
const COLOR_KEYS = ["temp_offset", "tint_offset", "vibrance", "saturation"] as const;

/** Panel phải chứa toàn bộ công cụ chỉnh màu của màn hình Develop. */
export function DevelopControls({
  photo,
  size,
  sourceSize,
  onAutoTone,
  onApplyToScene,
  onApplySkin,
  onApplyPersonSkin,
}: DevelopControlsProps) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const cropMode = useDevelopStore((s) => s.cropMode);
  const retouchMode = useDevelopStore((s) => s.retouchMode);
  const waistMode = useDevelopStore((s) => s.waistMode);
  const localMode = useDevelopStore((s) => s.localMode);
  const whiteMode = useDevelopStore((s) => s.whiteMode);
  const enterWhite = useDevelopStore((s) => s.enterWhite);
  const finishWhite = useDevelopStore((s) => s.finishWhite);
  const tool = cropMode
    ? "crop"
    : retouchMode
      ? "retouch"
      : waistMode
        ? "waist"
        : localMode
          ? "local"
          : null;
  // Tuỳ chọn của công cụ nằm ở đầu phần cuộn: mở công cụ thì đưa nó vào tầm mắt.
  useEffect(() => {
    if (tool !== null) scrollRef.current?.scrollTo({ top: 0 });
  }, [tool]);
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
        `Áp bộ màu ${loaded.name}`,
        true,
      );
    } catch (e) {
      setLutError(e instanceof Error ? e.message : String(e));
    }
  };

  const handleClearLut = () => {
    setCreativeLut(null);
    updateRecipe((prev) => ({ ...prev, lut_ref: null }), "Bỏ bộ màu", true);
  };

  /** Nhiệt độ màu trước khi chỉnh tay: 6500 K, hoặc kết quả cân theo cảnh. */
  const baseTemp = Math.round(normalizedTemp(recipe));
  const temp = TEMPERATURE_SCALE.clamp(baseTemp + recipe.basic.temp_offset);
  const changed = (keys: readonly (keyof BasicAdjust)[]) =>
    keys.some((key) => recipe.basic[key] !== DEFAULTS.basic[key]);
  const resetBasic = (keys: readonly (keyof BasicAdjust)[], label: string) => {
    const defaults = Object.fromEntries(keys.map((key) => [key, DEFAULTS.basic[key]]));
    updateRecipe((p) => ({ ...p, basic: { ...p.basic, ...defaults } }), label, true);
  };
  const lightModified = changed(LIGHT_KEYS);
  const colorModified = changed(COLOR_KEYS);
  const curveModified = !deepEqual(recipe.tone_curve, DEFAULTS.tone_curve);
  const hslLabel = HSL_TABS.find((t) => t.field === hslField)?.label.toLowerCase();
  const hslModified = !deepEqual(recipe.hsl, DEFAULTS.hsl);
  const anyModified =
    lightModified ||
    colorModified ||
    recipe.crop !== null ||
    curveModified ||
    hslModified ||
    recipe.lut_ref !== null ||
    hasSkinRetouch(recipe) ||
    recipe.effects !== undefined ||
    retouchOf(recipe).length > 0 ||
    localOf(recipe).length > 0;

  return (
    <aside className="bg-panel flex w-[300px] shrink-0 flex-col border-l border-black/40">
      <PhotoSummary photo={photo} />

      <ToolStrip ready={size !== null} />

      <div ref={scrollRef} className="flex-1 overflow-y-auto">
        {tool === "crop" ? <CropPanel size={size} sourceSize={sourceSize} /> : null}
        {tool === "retouch" ? <RetouchPanel /> : null}
        {tool === "waist" ? <WaistPanel /> : null}
        {tool === "local" ? <LocalPanel /> : null}

        {/* ── Ánh sáng ── */}
        <CollapsibleSection
          id="light"
          title="Ánh sáng"
          modified={lightModified}
          onReset={() => resetBasic(LIGHT_KEYS, "Đặt lại Ánh sáng")}
          trailing={
            <QuickButton
              icon="sparkle"
              disabled={size === null}
              title="Tự chỉnh Phơi sáng, Vùng sáng, Vùng tối, Điểm trắng, Điểm đen cho ảnh này (A)"
              onClick={onAutoTone}
            >
              Tự động
            </QuickButton>
          }
        >
          <div className="flex flex-col gap-1.5">
            <SliderRow
              {...basicSlider("exposure", "Phơi sáng")}
              hint="Cả ảnh sáng lên hoặc tối đi"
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
            <SliderRow
              {...basicSlider("contrast", "Tương phản")}
              hint="Chênh lệch giữa chỗ sáng và chỗ tối"
              min={-100}
              max={100}
            />
            <SliderRow
              {...basicSlider("highlights", "Vùng sáng")}
              hint="Kéo sang trái để lấy lại chi tiết ở trời, váy trắng, ánh đèn"
              min={-100}
              max={100}
            />
            <SliderRow
              {...basicSlider("shadows", "Vùng tối")}
              hint="Kéo sang phải để thấy rõ chỗ khuất sáng, tóc, vest đen"
              min={-100}
              max={100}
            />
            <SliderRow
              {...basicSlider("whites", "Điểm trắng")}
              hint="Chỗ sáng nhất của ảnh trắng tới đâu"
              min={-100}
              max={100}
            />
            <SliderRow
              {...basicSlider("blacks", "Điểm đen")}
              hint="Chỗ tối nhất của ảnh đen tới đâu"
              min={-100}
              max={100}
            />
          </div>
          <div className="mt-2 flex justify-end text-[11px]">
            <BaseInfo photo={photo} />
          </div>
        </CollapsibleSection>

        {/* ── Màu sắc ── */}
        <CollapsibleSection
          id="color"
          title="Màu sắc"
          modified={colorModified}
          onReset={() => resetBasic(COLOR_KEYS, "Đặt lại Màu sắc")}
          trailing={
            <QuickButton
              icon="pipette"
              active={whiteMode}
              disabled={size === null}
              title="Bấm vào chỗ phải là màu trắng trên ảnh để hết ám vàng, ám xanh (I)"
              onClick={whiteMode ? finishWhite : enterWhite}
            >
              Lấy màu trắng
            </QuickButton>
          }
        >
          <div className="flex flex-col gap-1.5">
            <SliderRow
              {...basicSlider("temp_offset", "Nhiệt độ")}
              {...TEMPERATURE_SCALE.slider}
              hint="Trái là lạnh hơn (xanh), phải là ấm hơn (vàng)"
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
              {...basicSlider("tint_offset", "Ngả màu")}
              hint="Trái là ngả lục, phải là ngả hồng (Tint)"
              min={-100}
              max={100}
              track="linear-gradient(to right, #3aa84a, #d9d9d9, #c447b8)"
            />
            <SliderRow
              {...basicSlider("vibrance", "Độ rực")}
              hint="Làm tươi màu nhạt, giữ màu da tự nhiên"
              min={-100}
              max={100}
              track="linear-gradient(to right, #8a8a8a, #5fb6d9)"
            />
            <SliderRow
              {...basicSlider("saturation", "Bão hoà")}
              hint="Mọi màu đậm lên hoặc nhạt đi như nhau; -100 là đen trắng"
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

        {/* ── Hiệu ứng ── */}
        <EffectsSection recipe={recipe} onCommitStart={startEdit} onEdit={applyEdit} />

        {/* ── Cân theo cảnh (chỉ khi ảnh thuộc một cảnh) ── */}
        <SceneSection
          recipe={recipe}
          onCommitStart={startEdit}
          onEdit={applyEdit}
          onApplyToScene={onApplyToScene}
        />

        {/* ── Đường cong sáng tối ── */}
        <CollapsibleSection
          id="curve"
          defaultOpen={false}
          title="Đường cong sáng tối"
          modified={curveModified}
          onReset={() =>
            updateRecipe(
              (p) => ({ ...p, tone_curve: structuredClone(DEFAULTS.tone_curve) }),
              "Đặt lại Đường cong",
              true,
            )
          }
        >
          <SegmentedTabs
            value={curveMode}
            onChange={setCurveMode}
            options={[
              { value: "point", label: "Kéo điểm" },
              { value: "parametric", label: "Thanh trượt" },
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
                      `Đường cong: ${label} ${v}`,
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
                      `Đặt lại Đường cong: ${label}`,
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
          id="hsl"
          defaultOpen={false}
          title="Từng màu"
          modified={hslModified}
          onReset={() =>
            updateRecipe(
              (p) => ({ ...p, hsl: structuredClone(DEFAULTS.hsl) }),
              "Đặt lại Từng màu",
              true,
            )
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
                    `Màu ${ch.label}: ${hslLabel} ${v}`,
                  )
                }
                onReset={() =>
                  updateRecipe(
                    (p) => ({
                      ...p,
                      hsl: { ...p.hsl, [ch.key]: { ...p.hsl[ch.key], [hslField]: 0 } },
                    }),
                    `Đặt lại màu ${ch.label}`,
                    true,
                  )
                }
              />
            ))}
          </div>
        </CollapsibleSection>

        {/* ── LUT sáng tạo ── */}
        <CollapsibleSection
          id="lut"
          defaultOpen={false}
          title="Bộ màu có sẵn (.cube)"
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
                  title="Bỏ bộ màu"
                  onClick={handleClearLut}
                  className="rounded-md border border-neutral-700/60 px-2 py-1.5 text-[12.5px] text-neutral-500 transition-colors hover:border-red-800 hover:text-red-400"
                >
                  ✕
                </button>
              )}
            </div>
            {recipe.lut_ref && creativeLutError?.hash === recipe.lut_ref.hash && (
              <p className="text-[11px] text-amber-400/80">
                Không nạp được bộ màu "{recipe.lut_ref.name}": {creativeLutError.message}. Ảnh xuất
                sẽ báo lỗi cho tới khi chọn lại file .cube.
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
                    `Độ mạnh bộ màu ${v}%`,
                  )
                }
                onReset={() =>
                  updateRecipe(
                    (p) => ({ ...p, lut_ref: p.lut_ref ? { ...p.lut_ref, strength: 1 } : null }),
                    "Đặt lại độ mạnh bộ màu",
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

/** Nút nhỏ trên thanh tiêu đề của một mục, cho cách chỉnh nhanh. */
function QuickButton({
  icon,
  active = false,
  disabled,
  title,
  onClick,
  children,
}: {
  icon: IconName;
  active?: boolean;
  disabled: boolean;
  title: string;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      aria-pressed={active}
      disabled={disabled}
      title={title}
      onClick={onClick}
      className={`flex items-center gap-1.5 rounded-md px-2 py-1 text-[12px] transition-colors disabled:opacity-40 ${
        active
          ? "bg-lamp-500/15 text-lamp-300"
          : "bg-neutral-800/70 text-neutral-300 hover:bg-neutral-700/70 hover:text-neutral-100"
      }`}
    >
      <Icon name={icon} className="h-3.5 w-3.5" />
      {children}
    </button>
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
