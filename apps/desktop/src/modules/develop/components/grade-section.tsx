/**
 * @module modules/develop/components/grade-section
 * Mục "Màu vùng tối, vùng sáng" ở panel phải, như Color Grading của Lightroom: mỗi vùng sáng tối một vòng màu, các
 * thanh trượt bên dưới chỉnh tiếp vùng đang chọn. Nằm ở `recipe.grade` (05-pipeline-spec §2.3).
 */
import {
  type EditRecipe,
  type GradeZone,
  type GradeZoneKey,
  gradeOf,
  NO_GRADE,
  withGrade,
} from "@photo-auto/gl-pipeline";
import { useState } from "react";
import { SliderRow } from "@/core/ui";
import { useDevelopStore } from "../store/develop.store";
import { CollapsibleSection } from "./collapsible-section";
import { ColorWheel, hueColor } from "./color-wheel";

/** Thuộc tính của {@link GradeSection}. */
export interface GradeSectionProps {
  /** Recipe đang chỉnh. */
  recipe: EditRecipe;
  /** Bắt đầu một thao tác kéo (ghi mốc Hoàn tác). */
  onCommitStart: () => void;
  /** Sửa recipe. */
  onEdit: (updater: (prev: EditRecipe) => EditRecipe, label: string) => void;
}

/** Các vùng: tên dưới vòng màu, và tên trong lịch sử. */
const ZONES: ReadonlyArray<{ key: GradeZoneKey; short: string; name: string }> = [
  { key: "shadows", short: "Tối", name: "Vùng tối" },
  { key: "midtones", short: "Giữa", name: "Vùng giữa" },
  { key: "highlights", short: "Sáng", name: "Vùng sáng" },
  { key: "global", short: "Cả ảnh", name: "Cả ảnh" },
];

const RAINBOW = `linear-gradient(to right, ${[0, 60, 120, 180, 240, 300, 360].map(hueColor).join(", ")})`;

/** Vùng này có làm ảnh đổi gì không. */
const isUsed = ({ s, l }: Readonly<GradeZone>) => s > 0 || l !== 0;

/** Mục màu riêng cho vùng tối, vùng giữa, vùng sáng và cả ảnh. */
export function GradeSection({ recipe, onCommitStart, onEdit }: GradeSectionProps) {
  const updateRecipe = useDevelopStore((s) => s.updateRecipe);
  const [selected, setSelected] = useState<GradeZoneKey>("shadows");
  const grade = gradeOf(recipe);
  const zone = grade[selected];
  const name = ZONES.find(({ key }) => key === selected)?.name;
  // Hai thanh cuối chỉ nói các vùng gặp nhau ở đâu, nên phải có vùng nào đó đang đổi màu thì mới thấy tác dụng.
  const blends = isUsed(grade.shadows) || isUsed(grade.midtones) || isUsed(grade.highlights);

  const setZone = (key: GradeZoneKey, values: Partial<GradeZone>) => (prev: EditRecipe) => {
    const of = gradeOf(prev);
    return withGrade(prev, { ...of, [key]: { ...of[key], ...values } });
  };
  const setShape = (key: "blending" | "balance", value: number) => (prev: EditRecipe) =>
    withGrade(prev, { ...gradeOf(prev), [key]: value });

  /** Thuộc tính chung của ba thanh thuộc vùng đang chọn. */
  const zoneSlider = (key: keyof GradeZone, label: string) => ({
    label,
    value: zone[key],
    onCommitStart,
    onChange: (v: number) =>
      onEdit(setZone(selected, { [key]: v }), `${name}: ${label.toLowerCase()} ${v}`),
    onReset: () =>
      updateRecipe(
        setZone(selected, { [key]: 0 }),
        `Đặt lại ${label.toLowerCase()} ${name?.toLowerCase()}`,
        true,
      ),
  });
  /** Thuộc tính chung của hai thanh chỉnh chỗ các vùng gặp nhau. */
  const shapeSlider = (key: "blending" | "balance", label: string) => ({
    label,
    value: grade[key],
    onCommitStart,
    onChange: (v: number) => onEdit(setShape(key, v), `${label} ${v}`),
    onReset: () =>
      updateRecipe(setShape(key, NO_GRADE[key]), `Đặt lại ${label.toLowerCase()}`, true),
  });

  return (
    <CollapsibleSection
      id="grade"
      defaultOpen={false}
      title="Màu vùng tối, vùng sáng"
      modified={recipe.grade !== undefined}
      onReset={() =>
        updateRecipe((p) => withGrade(p, NO_GRADE), "Đặt lại Màu vùng tối, vùng sáng", true)
      }
    >
      <div className="grid grid-cols-4 gap-3 px-0.5 pt-1">
        {ZONES.map(({ key, short, name: full }) => (
          <div key={key} className="flex flex-col items-center gap-1.5">
            <ColorWheel
              label={full}
              hue={grade[key].h}
              saturation={grade[key].s}
              selected={key === selected}
              onSelect={() => setSelected(key)}
              onCommitStart={onCommitStart}
              onChange={(h, s) => onEdit(setZone(key, { h, s }), `${full}: màu ${h}°, đậm ${s}`)}
              onReset={() =>
                updateRecipe(setZone(key, { h: 0, s: 0 }), `Bỏ màu ${full.toLowerCase()}`, true)
              }
            />
            <button
              type="button"
              aria-pressed={key === selected}
              onClick={() => setSelected(key)}
              className={`text-[12px] leading-4 whitespace-nowrap transition-colors ${
                key === selected
                  ? "text-lamp-300"
                  : isUsed(grade[key])
                    ? "text-neutral-200 hover:text-neutral-100"
                    : "text-neutral-500 hover:text-neutral-200"
              }`}
            >
              {short}
            </button>
          </div>
        ))}
      </div>

      <div className="mt-2 flex flex-col gap-1.5">
        <SliderRow
          {...zoneSlider("h", "Màu")}
          hint="Cùng thang 0–360° với Lightroom. Phải có Đậm nhạt thì mới thấy màu"
          min={0}
          max={360}
          display={`${Math.round(zone.h)}°`}
          track={RAINBOW}
        />
        <SliderRow
          {...zoneSlider("s", "Đậm nhạt")}
          min={0}
          max={100}
          track={`linear-gradient(to right, #8a8a8a, ${hueColor(zone.h)})`}
        />
        <SliderRow
          {...zoneSlider("l", "Độ sáng")}
          hint="Riêng vùng này sáng lên hoặc tối đi. Nâng vùng tối thì chỗ đen mờ đi, kiểu ảnh phim"
          min={-100}
          max={100}
        />
      </div>

      <div
        title={blends ? undefined : "Chọn màu cho một vùng trước đã"}
        className="mt-2.5 border-t border-neutral-800/70 pt-2"
      >
        <div inert={!blends} className={`flex flex-col gap-1.5 ${blends ? "" : "opacity-40"}`}>
          <SliderRow
            {...shapeSlider("blending", "Pha trộn")}
            hint="Trái là các vùng tách bạch, phải là hoà vào nhau"
            min={0}
            max={100}
            origin={NO_GRADE.blending}
          />
          <SliderRow
            {...shapeSlider("balance", "Cân bằng")}
            hint="Trái thì màu của vùng tối lan rộng ra, phải thì màu của vùng sáng lan rộng ra"
            min={-100}
            max={100}
          />
        </div>
      </div>
      <p className="mt-2 text-[11px] leading-4 text-neutral-500">
        Kéo trong vòng để chọn màu, càng xa tâm càng đậm. Nhấp đúp để bỏ màu.
      </p>
    </CollapsibleSection>
  );
}
