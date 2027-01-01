/**
 * @module modules/develop/components/retouch-panel
 * Tuỳ chọn của công cụ Xoá vật thể khi đang mở: cỡ cọ, số vùng đã xoá và nút khôi phục tất cả. Mở công cụ bằng nút ở
 * {@link ToolStrip} hoặc phím `Q`; tô và chọn từng vùng làm thẳng trên ảnh ({@link RetouchOverlay}).
 */
import { retouchOf } from "@photo-auto/gl-pipeline";
import { Button, SliderRow } from "@/core/ui";
import { brushToSlider, DEFAULT_BRUSH, sliderToBrush } from "../lib/retouch-geometry";
import { useDevelopStore } from "../store/develop.store";
import { CollapsibleSection } from "./collapsible-section";

/** Mục Xoá vật thể; chỉ gắn vào cây khi công cụ đang mở. */
export function RetouchPanel() {
  const count = useDevelopStore(
    (s) => retouchOf(s.recipe).filter((op) => op.kind === "inpaint").length,
  );
  const radius = useDevelopStore((s) => s.brushRadius);
  const busy = useDevelopStore((s) => s.retouchStatus.busy && !s.waistMode);
  const updateRecipe = useDevelopStore((s) => s.updateRecipe);
  const finishRetouch = useDevelopStore((s) => s.finishRetouch);
  const setBrushRadius = useDevelopStore((s) => s.setBrushRadius);

  return (
    <CollapsibleSection
      title="Xoá vật thể"
      modified={count > 0}
      trailing={busy && count > 0 && <Working />}
      onReset={() =>
        updateRecipe(
          (p) => ({ ...p, retouch_ops: retouchOf(p).filter((op) => op.kind !== "inpaint") }),
          "Khôi phục mọi vật đã xoá",
          true,
        )
      }
    >
      <div className="flex flex-col gap-3">
        <SliderRow
          label="Cỡ cọ"
          hint="Lăn chuột trên ảnh, hoặc phím [ và ]"
          value={brushToSlider(radius)}
          min={0}
          max={100}
          onChange={(v) => setBrushRadius(sliderToBrush(v))}
          onReset={() => setBrushRadius(DEFAULT_BRUSH)}
        />
        <p className="text-[12px] leading-4 text-neutral-400">
          Tô lên vật cần xoá, hoặc khoanh một vòng quanh nó. Tô cả bóng của vật để nền liền mạch
          hơn.
        </p>
        <div className="flex items-center justify-between">
          <Count count={count} />
          <Button variant="primary" onClick={finishRetouch} title="Đóng công cụ (Enter)">
            Xong
          </Button>
        </div>
      </div>
    </CollapsibleSection>
  );
}

/** Số vùng đã xoá. */
function Count({ count }: { count: number }) {
  return (
    <span className="text-[12px] text-neutral-500 tabular-nums">
      {count > 0 ? `Đã xoá ${count} vùng` : "Chưa xoá vật nào"}
    </span>
  );
}

/** Báo đang làm việc, trên thanh tiêu đề để các mục bên dưới không bị đẩy đi. Hiện chậm một nhịp để không nháy. */
export function Working({ children = "Đang xoá…" }: { children?: string }) {
  return (
    <span
      role="status"
      className="flex items-center gap-1.5 text-[11.5px] leading-4 text-neutral-400 transition-opacity delay-150 duration-150 starting:opacity-0"
    >
      <span className="border-t-lamp-500 h-3 w-3 shrink-0 animate-spin rounded-full border-2 border-neutral-700" />
      {children}
    </span>
  );
}
