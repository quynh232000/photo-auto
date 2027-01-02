/**
 * @module modules/develop/components/effects-section
 * Mục "Hiệu ứng" ở panel phải: Độ trong, Khử nhiễu, Viền tối, Hạt phim. Tác động lên cả ảnh
 * (05-pipeline-spec §2.2).
 *
 * Khử nhiễu chỉ thấy rõ khi phóng ảnh tới 100%, nên đang xem toàn ảnh mà kéo thanh này thì hiện lời nhắc.
 */
import {
  type EditRecipe,
  type Effects,
  effectsOf,
  NO_EFFECTS,
  withEffects,
} from "@photo-auto/gl-pipeline";
import { SliderRow } from "@/core/ui";
import { useDevelopStore } from "../store/develop.store";
import { CollapsibleSection } from "./collapsible-section";

/** Thuộc tính của {@link EffectsSection}. */
export interface EffectsSectionProps {
  /** Recipe đang chỉnh. */
  recipe: EditRecipe;
  /** Bắt đầu một thao tác kéo (ghi mốc Hoàn tác). */
  onCommitStart: () => void;
  /** Sửa recipe. */
  onEdit: (updater: (prev: EditRecipe) => EditRecipe, label: string) => void;
}

const SLIDERS: ReadonlyArray<{ key: keyof Effects; label: string; hint: string; min: number }> = [
  {
    key: "clarity",
    label: "Độ trong",
    hint: "Phải là rõ chi tiết ren, tóc, lá cây; trái là mềm mịn, mơ màng",
    min: -100,
  },
  {
    key: "denoise",
    label: "Khử nhiễu",
    hint: "Bớt hạt và đốm màu ở ảnh chụp thiếu sáng, ISO cao",
    min: 0,
  },
  {
    key: "vignette",
    label: "Viền ảnh",
    hint: "Trái là tối dần ra bốn góc, phải là sáng dần; theo khung đã cắt",
    min: -100,
  },
  { key: "grain", label: "Hạt phim", hint: "Thêm hạt mịn như ảnh chụp phim", min: 0 },
];

/** Mục hiệu ứng cả ảnh. */
export function EffectsSection({ recipe, onCommitStart, onEdit }: EffectsSectionProps) {
  const updateRecipe = useDevelopStore((s) => s.updateRecipe);
  const effects = effectsOf(recipe);
  const set = (key: keyof Effects, value: number) => (prev: EditRecipe) =>
    withEffects(prev, { ...effectsOf(prev), [key]: value });

  return (
    <CollapsibleSection
      id="effects"
      title="Hiệu ứng"
      modified={recipe.effects !== undefined}
      onReset={() => updateRecipe((p) => withEffects(p, NO_EFFECTS), "Đặt lại Hiệu ứng", true)}
    >
      <div className="flex flex-col gap-1.5">
        {SLIDERS.map(({ key, label, hint, min }) => (
          <SliderRow
            key={key}
            label={label}
            hint={hint}
            value={effects[key]}
            min={min}
            max={100}
            onCommitStart={onCommitStart}
            onChange={(v) => onEdit(set(key, v), `${label} ${v}`)}
            onReset={() => updateRecipe(set(key, 0), `Đặt lại ${label.toLowerCase()}`, true)}
          />
        ))}
      </div>
      {effects.denoise > 0 && (
        <p className="mt-2 text-[11px] leading-4 text-neutral-500">
          Phóng ảnh tới 100% (phím Z) để thấy rõ phần khử nhiễu.
        </p>
      )}
    </CollapsibleSection>
  );
}
