/**
 * @module modules/develop/components/scene-section
 * Mục "Cân theo cảnh" ở panel phải (Smart Normalize): ảnh đang được bù bao nhiêu, độ mạnh riêng cho
 * ảnh này, và nút đưa phần chỉnh tay của nó thành chỉnh chung cho cả cảnh.
 */
import { type EditRecipe, normalizedTemp } from "@photo-auto/gl-pipeline";
import { Button, SliderRow } from "@/core/ui";
import { CollapsibleSection } from "./collapsible-section";

/** Thuộc tính của {@link SceneSection}. */
export interface SceneSectionProps {
  /** Recipe đang chỉnh. */
  recipe: EditRecipe;
  /** Bắt đầu một thao tác kéo (ghi mốc Hoàn tác). */
  onCommitStart: () => void;
  /** Sửa recipe. */
  onEdit: (updater: (prev: EditRecipe) => EditRecipe, label: string) => void;
  /** Đưa phơi sáng và cân bằng trắng chỉnh tay thành chỉnh chung cho cả cảnh. */
  onApplyToScene: () => void;
}

/** Độ mạnh dưới mức này coi như tắt, không suy ngược ra phần chỉnh của cảnh được (khớp `MIN_STRENGTH`). */
const MIN_STRENGTH = 0.05;

/** Số có dấu, vd. `+2.36`. */
const signed = (v: number, digits: number) => `${v > 0 ? "+" : ""}${v.toFixed(digits)}`;

/** Mục cân theo cảnh; ẩn khi ảnh không thuộc cảnh nào. */
export function SceneSection({ recipe, onCommitStart, onEdit, onApplyToScene }: SceneSectionProps) {
  const { normalize, basic } = recipe;
  if (normalize.scene_cluster_id === null) return null;
  const { strength } = normalize;
  const manual = basic.exposure !== 0 || basic.temp_offset !== 0 || basic.tint_offset !== 0;
  const setStrength = (value: number) =>
    onEdit(
      (p) => ({ ...p, normalize: { ...p.normalize, strength: value } }),
      `Độ mạnh cân ${Math.round(value * 100)}%`,
    );

  return (
    <CollapsibleSection id="scene" title="Cân theo cảnh">
      <p className="text-[12.5px] leading-5 text-neutral-400 tabular-nums">
        Đang bù {signed(normalize.ev * strength, 2)} EV, {Math.round(normalizedTemp(recipe))} K, ngả
        màu {signed(normalize.tint * strength, 0)}
      </p>
      <div className="mt-1.5">
        <SliderRow
          label="Độ mạnh"
          hint="Chỉ cho ảnh này. 0% là ảnh như chưa cân."
          value={Math.round(strength * 100)}
          min={0}
          max={100}
          origin={0}
          display={`${Math.round(strength * 100)}%`}
          onCommitStart={onCommitStart}
          onChange={(v) => setStrength(v / 100)}
          onReset={() => {
            onCommitStart();
            setStrength(1);
          }}
        />
      </div>
      <Button
        className="mt-2 w-full"
        disabled={!manual || strength < MIN_STRENGTH}
        title="Đưa Phơi sáng, Nhiệt độ và Ngả màu bạn đã chỉnh ở ảnh này sang mọi ảnh trong cảnh"
        onClick={onApplyToScene}
      >
        Áp phơi sáng và màu cho cả cảnh
      </Button>
    </CollapsibleSection>
  );
}
