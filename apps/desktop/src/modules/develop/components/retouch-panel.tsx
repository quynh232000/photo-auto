/**
 * @module modules/develop/components/retouch-panel
 * Mục "Xoá vật thể" ở panel phải: mở công cụ (`Q`), cỡ cọ, số vùng đã xoá và nút khôi phục tất cả. Tô và chọn từng
 * vùng làm thẳng trên ảnh ({@link RetouchOverlay}).
 */
import { retouchOf } from "@photo-auto/gl-pipeline";
import { Button, Icon, Kbd, SliderRow } from "@/core/ui";
import { brushToSlider, DEFAULT_BRUSH, sliderToBrush } from "../lib/retouch-geometry";
import { useDevelopStore } from "../store/develop.store";
import { CollapsibleSection } from "./collapsible-section";

/** Mục Xoá vật thể. `ready`: đã có ảnh để tô. */
export function RetouchPanel({ ready }: { ready: boolean }) {
  const count = useDevelopStore(
    (s) => retouchOf(s.recipe).filter((op) => op.kind === "inpaint").length,
  );
  const active = useDevelopStore((s) => s.retouchMode);
  const radius = useDevelopStore((s) => s.brushRadius);
  const busy = useDevelopStore((s) => s.retouchStatus.busy && !s.waistMode);
  const updateRecipe = useDevelopStore((s) => s.updateRecipe);
  const enterRetouch = useDevelopStore((s) => s.enterRetouch);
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
      {active ? (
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
      ) : (
        <div className="flex flex-col gap-2">
          <button
            type="button"
            disabled={!ready}
            onClick={enterRetouch}
            className="flex items-center justify-center gap-2 rounded-md border border-neutral-700/70 bg-neutral-800/70 py-1.5 text-[13px] text-neutral-200 transition-colors hover:border-neutral-600 hover:bg-neutral-700/70 disabled:opacity-40"
          >
            <Icon name="eraser" className="h-3.5 w-3.5" />
            Xoá vật thể
            <Kbd>Q</Kbd>
          </button>
          <div className="text-center">
            <Count count={count} />
          </div>
        </div>
      )}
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
