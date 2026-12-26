/**
 * @module modules/develop/components/waist-panel
 * Mục "Bóp eo" ở panel phải: mở công cụ (`W`), mức bóp và tầm ảnh hưởng của đường đang chọn. Kẻ và chọn đường eo làm
 * thẳng trên ảnh ({@link WaistOverlay}).
 */
import { retouchOf, type WaistOp } from "@photo-auto/gl-pipeline";
import { useMemo, useRef, useState } from "react";
import { Button, Icon, Kbd, PERCENT, SliderRow } from "@/core/ui";
import { DEFAULT_AMOUNT, DEFAULT_REACH, REACH_RANGE } from "../lib/waist-geometry";
import { useDevelopStore } from "../store/develop.store";
import { CollapsibleSection } from "./collapsible-section";
import { Working } from "./retouch-panel";

/** Mục Bóp eo. `ready`: đã có ảnh để kẻ. */
export function WaistPanel({ ready }: { ready: boolean }) {
  const all = useDevelopStore((s) => retouchOf(s.recipe));
  const ops = useMemo(() => all.filter((op) => op.kind === "waist"), [all]);
  const active = useDevelopStore((s) => s.waistMode);
  const selected = useDevelopStore((s) => s.retouchSelected);
  const busy = useDevelopStore((s) => s.waistMode && s.retouchStatus.busy);
  const updateRecipe = useDevelopStore((s) => s.updateRecipe);
  const enterWaist = useDevelopStore((s) => s.enterWaist);
  const finishWaist = useDevelopStore((s) => s.finishWaist);
  const op = ops.find((op) => op.id === selected);

  return (
    <CollapsibleSection
      title="Bóp eo"
      modified={ops.length > 0}
      trailing={busy && <Working>Đang bóp…</Working>}
      onReset={() =>
        updateRecipe(
          (p) => ({ ...p, retouch_ops: retouchOf(p).filter((op) => op.kind !== "waist") }),
          "Bỏ mọi chỗ bóp eo",
          true,
        )
      }
    >
      {active ? (
        <div className="flex flex-col gap-3">
          {op ? (
            <Sliders op={op} />
          ) : (
            <p className="text-[12px] leading-4 text-neutral-400">
              Kéo một đường ngang chỗ eo, từ mép người bên này sang mép bên kia. Ảnh nhiều người thì
              kẻ cho từng người.
            </p>
          )}
          <div className="flex items-center justify-between">
            <Count count={ops.length} />
            <Button variant="primary" onClick={finishWaist} title="Đóng công cụ (Enter)">
              Xong
            </Button>
          </div>
        </div>
      ) : (
        <div className="flex flex-col gap-2">
          <button
            type="button"
            disabled={!ready}
            onClick={enterWaist}
            className="flex items-center justify-center gap-2 rounded-md border border-neutral-700/70 bg-neutral-800/70 py-1.5 text-[13px] text-neutral-200 transition-colors hover:border-neutral-600 hover:bg-neutral-700/70 disabled:opacity-40"
          >
            <Icon name="waist" className="h-3.5 w-3.5" />
            Bóp eo
            <Kbd>W</Kbd>
          </button>
          <div className="text-center">
            <Count count={ops.length} />
          </div>
        </div>
      )}
    </CollapsibleSection>
  );
}

/** Hai thanh trượt của đường đang chọn. Ảnh đổi theo ngay trong lúc kéo mức bóp. */
function Sliders({ op }: { op: WaistOp }) {
  const updateRecipe = useDevelopStore((s) => s.updateRecipe);
  const updateWaist = useDevelopStore((s) => s.updateWaist);
  return (
    <div className="flex flex-col gap-1.5">
      <SliderRow
        label="Mức bóp"
        hint="100 là eo hẹp đi 12%"
        value={op.amount}
        min={0}
        max={100}
        onCommitStart={() => updateRecipe((p) => p, "Bóp eo", true)}
        onChange={(amount) => updateWaist(op.id, { amount }, `Bóp eo ${amount}`)}
        onReset={() => updateWaist(op.id, { amount: DEFAULT_AMOUNT }, "Đặt lại mức bóp eo", true)}
      />
      <ReachSlider key={op.id} op={op} />
    </div>
  );
}

/** Tầm ảnh hưởng: đổi thì phải dựng lại nền, nên chỉ áp khi thả tay. */
function ReachSlider({ op }: { op: WaistOp }) {
  const updateWaist = useDevelopStore((s) => s.updateWaist);
  const [live, setLive] = useState<number | null>(null);
  // Ô gõ số báo giá trị rồi báo xong ngay trong một lượt, lúc `live` chưa kịp đổi.
  const latest = useRef<number | null>(null);
  const change = (reach: number | null) => {
    latest.current = reach;
    setLive(reach);
  };
  return (
    <SliderRow
      label="Tầm ảnh hưởng"
      hint="Phần thân phía trên và phía dưới eo thon theo tới đâu"
      value={live ?? op.reach}
      min={REACH_RANGE.min}
      max={REACH_RANGE.max}
      step={0.05}
      unit={PERCENT}
      display={`${Math.round((live ?? op.reach) * 100)}%`}
      origin={DEFAULT_REACH}
      onChange={change}
      onCommitEnd={() => {
        const reach = latest.current;
        if (reach !== null && reach !== op.reach) {
          updateWaist(op.id, { reach }, "Tầm ảnh hưởng của bóp eo", true);
        }
        change(null);
      }}
      onReset={() => {
        change(null);
        updateWaist(op.id, { reach: DEFAULT_REACH }, "Đặt lại tầm ảnh hưởng", true);
      }}
    />
  );
}

/** Số chỗ đã bóp. */
function Count({ count }: { count: number }) {
  return (
    <span className="text-[12px] text-neutral-500 tabular-nums">
      {count > 0 ? `Đã bóp ${count} chỗ` : "Chưa bóp eo"}
    </span>
  );
}
