/**
 * @module modules/develop/components/curve-section
 * Mục "Đường cong sáng tối" ở panel phải: kéo điểm trên đường cong chung hoặc trên đường cong riêng của kênh đỏ, lục,
 * lam, hay chỉnh bằng bốn thanh trượt. Tất cả nằm ở `recipe.tone_curve` (05-pipeline-spec §2, bước 7).
 */
import {
  defaultRecipe,
  type EditRecipe,
  type HistogramData,
  type ParametricCurve,
  type ToneCurve,
} from "@photo-auto/gl-pipeline";
import { useMemo, useState } from "react";
import { deepEqual } from "@/core/lib/deep-equal";
import { SliderRow } from "@/core/ui";
import { useDevelopStore } from "../store/develop.store";
import { CollapsibleSection } from "./collapsible-section";
import { SegmentedTabs } from "./segmented-tabs";
import { type CurvePoints, ToneCurveEditor, type ToneCurveEditorProps } from "./tone-curve-editor";

/** Thuộc tính của {@link CurveSection}. */
export interface CurveSectionProps {
  /** Recipe đang chỉnh. */
  recipe: EditRecipe;
  /** Bắt đầu một thao tác kéo (ghi mốc Hoàn tác). */
  onCommitStart: () => void;
  /** Sửa recipe. */
  onEdit: (updater: (prev: EditRecipe) => EditRecipe, label: string) => void;
}

/** Một đường cong kéo điểm được, gọi theo tên trường của nó trong recipe. */
type CurveKey = Exclude<keyof ToneCurve, "parametric">;
/** Một kênh của histogram. */
type HistogramChannel = Exclude<keyof HistogramData, "bins">;

/** Các đường cong: tên, màu nét vẽ, histogram làm nền, và kéo lên xuống thì ảnh đổi ra sao. */
const CURVES: Record<
  CurveKey,
  { label: string; color: string; channel: HistogramChannel; hint: string }
> = {
  points_rgb: {
    label: "Chung",
    color: "#e5e5e5",
    channel: "luma",
    hint: "Kéo lên thì sáng hơn, kéo xuống thì tối đi.",
  },
  points_red: {
    label: "Đỏ",
    color: "#f87171",
    channel: "r",
    hint: "Kéo lên thì ngả đỏ, kéo xuống thì ngả lam ngọc.",
  },
  points_green: {
    label: "Lục",
    color: "#4ade80",
    channel: "g",
    hint: "Kéo lên thì ngả lục, kéo xuống thì ngả hồng.",
  },
  points_blue: {
    label: "Lam",
    color: "#60a5fa",
    channel: "b",
    hint: "Kéo lên thì ngả lam, kéo xuống thì ngả vàng.",
  },
};
const CURVE_KEYS: readonly CurveKey[] = ["points_rgb", "points_red", "points_green", "points_blue"];

const SLIDERS: ReadonlyArray<[keyof ParametricCurve, string]> = [
  ["h", "Vùng sáng nhất"],
  ["l", "Vùng sáng"],
  ["d", "Vùng tối"],
  ["s", "Vùng tối nhất"],
];

/** Đường cong chưa chỉnh gì. */
const UNTOUCHED = defaultRecipe().tone_curve;

/** Các điểm của một đường cong; kênh chưa có đường riêng thì là đường chéo. */
const pointsOf = (curve: ToneCurve, key: CurveKey) => curve[key] ?? UNTOUCHED.points_rgb;

/** Đường cong này có khác đường chéo không. Đường chung tính cả phần của bốn thanh trượt. */
const isTouched = (curve: ToneCurve, key: CurveKey) =>
  !deepEqual(pointsOf(curve, key), UNTOUCHED.points_rgb) ||
  (key === "points_rgb" && !deepEqual(curve.parametric, UNTOUCHED.parametric));

/** Đặt các điểm của một đường cong. Kênh riêng trở lại đường chéo thì bỏ hẳn, như lúc chưa chỉnh. */
function withPoints(curve: ToneCurve, key: CurveKey, points: CurvePoints): ToneCurve {
  const next = { ...curve, [key]: points };
  return key === "points_rgb" || isTouched(next, key) ? next : straightened(curve, key);
}

/** Đưa một đường cong về đường chéo; các đường khác giữ nguyên. */
function straightened(curve: ToneCurve, key: CurveKey): ToneCurve {
  if (key === "points_rgb") return { ...curve, ...structuredClone(UNTOUCHED) };
  const { [key]: _, ...rest } = curve;
  return rest;
}

/** Mục đường cong sáng tối. */
export function CurveSection({ recipe, onCommitStart, onEdit }: CurveSectionProps) {
  const updateRecipe = useDevelopStore((s) => s.updateRecipe);
  const [tab, setTab] = useState<CurveKey | "parametric">("points_rgb");
  const curve = recipe.tone_curve;
  // Bốn thanh trượt uốn đường cong chung, nên đồ thị phía trên chúng là đường đó.
  const key = tab === "parametric" ? "points_rgb" : tab;
  const { label, color, channel, hint } = CURVES[key];
  // Đường riêng của kênh áp sau đường chung, và vẽ một mình nó.
  const shown = useMemo(
    () => (key === "points_rgb" ? curve : { ...UNTOUCHED, points_rgb: pointsOf(curve, key) }),
    [curve, key],
  );

  const setPoints = (points: CurvePoints, commit: boolean, action: string) =>
    updateRecipe(
      (p) => ({ ...p, tone_curve: withPoints(p.tone_curve, key, points) }),
      key === "points_rgb" ? action : `${action} ${label}`,
      commit,
    );
  const setSlider = (slider: keyof ParametricCurve, value: number) => (p: EditRecipe) => ({
    ...p,
    tone_curve: {
      ...p.tone_curve,
      parametric: { ...p.tone_curve.parametric, [slider]: value },
    },
  });

  return (
    <CollapsibleSection
      id="curve"
      defaultOpen={false}
      title="Đường cong sáng tối"
      modified={!deepEqual(curve, UNTOUCHED)}
      onReset={() =>
        updateRecipe(
          (p) => ({ ...p, tone_curve: structuredClone(UNTOUCHED) }),
          "Đặt lại Đường cong",
          true,
        )
      }
    >
      <SegmentedTabs
        value={tab}
        onChange={setTab}
        options={[
          ...CURVE_KEYS.map((value) => ({
            value,
            label: CURVES[value].label,
            title: CURVES[value].hint,
            color: CURVES[value].color,
            modified: isTouched(curve, value),
          })),
          { value: "parametric", label: "Thanh trượt", title: "Chỉnh đường chung bằng bốn thanh" },
        ]}
      />
      <div className="mt-2">
        <LiveToneCurve
          curve={shown}
          label={`Đường cong ${label}`}
          color={color}
          channel={channel}
          onChange={setPoints}
        />
      </div>
      {tab === "parametric" ? (
        <div className="mt-2 flex flex-col gap-1.5">
          {SLIDERS.map(([slider, name]) => (
            <SliderRow
              key={slider}
              label={name}
              value={curve.parametric[slider]}
              min={-100}
              max={100}
              onCommitStart={onCommitStart}
              onChange={(v) => onEdit(setSlider(slider, v), `Đường cong: ${name} ${v}`)}
              onReset={() =>
                updateRecipe(setSlider(slider, 0), `Đặt lại Đường cong: ${name}`, true)
              }
            />
          ))}
        </div>
      ) : (
        <div className="mt-1.5 flex items-start gap-2 text-[11px] leading-4 text-neutral-500">
          <p className="flex-1">{hint} Nhấp để thêm điểm, nhấp đúp vào điểm để xoá.</p>
          <button
            type="button"
            disabled={!isTouched(curve, key)}
            onClick={() =>
              updateRecipe(
                (p) => ({ ...p, tone_curve: straightened(p.tone_curve, key) }),
                `Đặt lại đường cong ${label}`,
                true,
              )
            }
            className="shrink-0 text-neutral-400 transition-colors hover:text-neutral-100 disabled:invisible"
          >
            Đặt lại
          </button>
        </div>
      )}
    </CollapsibleSection>
  );
}

/**
 * {@link ToneCurveEditor} trên nền histogram đang đếm. Đọc histogram ở đây chứ không ở mục, để mỗi lần đếm xong không
 * phải dựng lại các thanh trượt.
 */
function LiveToneCurve({
  channel,
  ...props
}: Omit<ToneCurveEditorProps, "histogram"> & { channel: HistogramChannel }) {
  const histogram = useDevelopStore((s) => s.histogram?.[channel] ?? null);
  return <ToneCurveEditor {...props} histogram={histogram} />;
}
