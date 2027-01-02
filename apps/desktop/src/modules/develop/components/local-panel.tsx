/**
 * @module modules/develop/components/local-panel
 * Tuỳ chọn của công cụ Chỉnh từng vùng khi đang mở: thêm vùng, chọn vùng trong danh sách, các thanh trượt và cọ của vùng
 * đang chọn. Mở công cụ bằng nút ở {@link ToolStrip} hoặc phím `M`; tô và kéo hình làm thẳng trên ảnh
 * ({@link LocalOverlay}).
 */
import {
  type LocalArea,
  type LocalValues,
  localOf,
  MAX_LOCAL_AREAS,
  withLocal,
} from "@photo-auto/gl-pipeline";
import type { ReactNode } from "react";
import { useKeyHints } from "@/core/hotkeys";
import { Button, Icon, type IconName, PERCENT, SliderRow } from "@/core/ui";
import {
  areaName,
  DEFAULT_FEATHER,
  DEFAULT_LOCAL_BRUSH,
  kindOf,
  LOCAL_NAMES,
  type LocalKind,
  newArea,
} from "../lib/local-geometry";
import { brushToSlider, sliderToBrush } from "../lib/retouch-geometry";
import { TOOL_COMMANDS } from "../lib/shortcuts";
import { type LocalBrush, useDevelopStore } from "../store/develop.store";
import { CollapsibleSection } from "./collapsible-section";
import { Working } from "./section-header";

/** Các loại vùng thêm được, theo thứ tự hay dùng. */
const KINDS: ReadonlyArray<{ kind: LocalKind; icon: IconName; title: string }> = [
  { kind: "person", icon: "face", title: "App tự tìm mọi người trong ảnh" },
  { kind: "background", icon: "scene", title: "Mọi thứ trừ người" },
  { kind: "brush", icon: "brush", title: "Tự tô lên chỗ cần chỉnh" },
  {
    kind: "linear",
    icon: "gradient",
    title: "Đậm ở một phía rồi nhạt dần, hợp với trời và nền đất",
  },
  {
    kind: "radial",
    icon: "circle",
    title: "Một vùng tròn hoặc bầu dục, hợp với khuôn mặt hay bó hoa",
  },
];

const ICONS = Object.fromEntries(KINDS.map(({ kind, icon }) => [kind, icon])) as Record<
  LocalKind,
  IconName
>;

/** Các thanh trượt của một vùng. */
const SLIDERS: ReadonlyArray<{
  key: keyof LocalValues;
  label: string;
  hint: string;
  limit: number;
  step: number;
  track?: string;
}> = [
  { key: "exposure", label: "Sáng", hint: "Vùng này sáng lên hoặc tối đi", limit: 2, step: 0.05 },
  {
    key: "contrast",
    label: "Tương phản",
    hint: "Chênh lệch giữa chỗ sáng và chỗ tối trong vùng",
    limit: 100,
    step: 1,
  },
  {
    key: "warmth",
    label: "Ấm, lạnh",
    hint: "Sang phải vàng hơn, sang trái xanh hơn",
    limit: 100,
    step: 1,
    track: "linear-gradient(to right, #4a7fd4, #8a8a8a, #e0a03c)",
  },
  {
    key: "saturation",
    label: "Độ màu",
    hint: "Kéo hết sang trái là đen trắng",
    limit: 100,
    step: 1,
  },
];

/** Mục Chỉnh từng vùng; chỉ gắn vào cây khi công cụ đang mở. */
export function LocalPanel() {
  const areas = useDevelopStore((s) => localOf(s.recipe));
  const selected = useDevelopStore((s) => s.localSelected);
  const crop = useDevelopStore((s) => s.recipe.crop);
  const size = useDevelopStore((s) => s.frame?.size ?? null);
  const finding = useDevelopStore((s) => s.personStatus.state === "loading");
  const { updateRecipe, addLocal, selectLocal, removeLocal, finishLocal } =
    useDevelopStore.getState();
  const area = areas.find((a) => a.id === selected);
  const full = areas.length >= MAX_LOCAL_AREAS;

  return (
    <CollapsibleSection
      title="Chỉnh từng vùng"
      modified={areas.length > 0}
      trailing={finding && <Working>Đang tìm…</Working>}
      onReset={() => updateRecipe((p) => withLocal(p, []), "Bỏ mọi vùng chỉnh", true, "none")}
    >
      <div className="flex flex-col gap-3">
        <div className="flex gap-1">
          {KINDS.map(({ kind, icon, title }) => (
            <button
              key={kind}
              type="button"
              title={full ? `Mỗi ảnh tối đa ${MAX_LOCAL_AREAS} vùng` : title}
              disabled={full || size === null}
              onClick={() => size && addLocal(newArea(kind, crop, size))}
              className="flex flex-auto flex-col items-center gap-1 rounded-md bg-neutral-800/70 px-1 py-1.5 text-[11px] whitespace-nowrap text-neutral-300 transition-colors hover:bg-neutral-700/70 hover:text-neutral-100 disabled:opacity-40"
            >
              <Icon name={icon} />
              {LOCAL_NAMES[kind]}
            </button>
          ))}
        </div>

        {areas.length > 0 ? (
          <ul className="flex flex-col gap-0.5">
            {areas.map((a) => (
              <AreaRow
                key={a.id}
                area={a}
                name={areaName(a, areas)}
                selected={a.id === selected}
                onSelect={() => selectLocal(a.id === selected ? null : a.id)}
                onRemove={() => removeLocal(a.id)}
              />
            ))}
          </ul>
        ) : (
          <p className="text-[12px] leading-4 text-neutral-400">
            Chọn một loại vùng ở trên, rồi kéo thanh trượt để chỉnh riêng chỗ đó. Phần còn lại của
            ảnh giữ nguyên.
          </p>
        )}

        {area ? <AreaControls key={area.id} area={area} /> : null}

        <div className="flex items-center justify-between">
          <span className="text-[12px] text-neutral-500 tabular-nums">
            {areas.length > 0 ? `${areas.length} vùng` : "Chưa có vùng nào"}
          </span>
          <Button variant="primary" onClick={finishLocal} title="Đóng công cụ (Enter)">
            Xong
          </Button>
        </div>
      </div>
    </CollapsibleSection>
  );
}

/** Một vùng trong danh sách. */
function AreaRow({
  area,
  name,
  selected,
  onSelect,
  onRemove,
}: {
  area: LocalArea;
  name: string;
  selected: boolean;
  onSelect: () => void;
  onRemove: () => void;
}) {
  const { hint } = useKeyHints();
  return (
    <li
      className={`group/area flex items-center rounded-md transition-colors ${
        selected
          ? "bg-lamp-500/15 text-lamp-300"
          : "text-neutral-300 hover:bg-neutral-800 hover:text-neutral-100"
      }`}
    >
      <button
        type="button"
        aria-pressed={selected}
        onClick={onSelect}
        className="flex h-7 min-w-0 flex-1 items-center gap-2 px-2 text-left text-[12.5px]"
      >
        <Icon name={ICONS[kindOf(area)]} className="h-3.5 w-3.5" />
        {name}
      </button>
      <button
        type="button"
        aria-label={`Bỏ vùng ${name}`}
        title={hint("Bỏ vùng này", TOOL_COMMANDS.remove)}
        onClick={onRemove}
        className={`flex h-7 w-7 items-center justify-center rounded-md text-neutral-400 transition-opacity group-hover/area:opacity-100 hover:text-neutral-100 focus-visible:opacity-100 ${
          selected ? "" : "opacity-0"
        }`}
      >
        <Icon name="close" className="h-3 w-3" />
      </button>
    </li>
  );
}

/** Thanh trượt, cọ và cách xem của vùng đang chọn. */
function AreaControls({ area }: { area: LocalArea }) {
  const { hint } = useKeyHints();
  const brush = useDevelopStore((s) => s.localBrush);
  const radius = useDevelopStore((s) => s.localRadius);
  const shown = useDevelopStore((s) => s.localShown);
  const noOne = useDevelopStore((s) => s.personStatus.state === "no-one");
  const { updateRecipe, updateLocal, setLocalBrush, setLocalRadius, toggleLocalShown } =
    useDevelopStore.getState();
  const startEdit = (label: string) => () => updateRecipe((p) => p, label, true, "none");
  const { shape } = area;
  const empty = shape.kind === "brush" && !area.invert && area.strokes.length === 0;
  const pick = (kind: LocalBrush) => () => setLocalBrush(brush === kind ? null : kind);

  return (
    <div className="flex flex-col gap-3">
      {shape.kind === "person" && noOne ? (
        <p role="status" className="text-lamp-300 text-[12px] leading-4">
          Không thấy ai trong ảnh này. Dùng cọ để tô chỗ cần chỉnh.
        </p>
      ) : null}
      {empty ? (
        <p role="status" className="text-[12px] leading-4 text-neutral-400">
          Tô lên ảnh chỗ cần chỉnh trước, rồi kéo các thanh bên dưới.
        </p>
      ) : null}
      <div className="flex flex-col gap-1.5">
        {SLIDERS.map(({ key, label, hint, limit, step, track }) => {
          const show = (v: number) => (step < 1 ? `${v > 0 ? "+" : ""}${v.toFixed(2)}` : undefined);
          const display = show(area[key]);
          return (
            <SliderRow
              key={key}
              label={label}
              hint={hint}
              value={area[key]}
              min={-limit}
              max={limit}
              step={step}
              {...(display === undefined ? {} : { display })}
              {...(track === undefined ? {} : { track })}
              onCommitStart={startEdit(`${label} của vùng`)}
              onChange={(v) =>
                updateLocal(area.id, { [key]: v }, `${label} của vùng ${show(v) ?? v}`)
              }
              onReset={() =>
                updateLocal(area.id, { [key]: 0 }, `Đặt lại ${label.toLowerCase()} của vùng`, true)
              }
            />
          );
        })}
        {shape.kind === "radial" ? (
          <SliderRow
            label="Mép mềm"
            hint="Vùng tan dần ra mép nhiều hay ít"
            value={shape.feather}
            min={0}
            max={1}
            step={0.01}
            unit={PERCENT}
            display={`${Math.round(shape.feather * 100)}%`}
            onCommitStart={startEdit("Mép mềm của vùng")}
            onChange={(feather) =>
              updateLocal(area.id, { shape: { ...shape, feather } }, "Mép mềm của vùng")
            }
            onReset={() =>
              updateLocal(
                area.id,
                { shape: { ...shape, feather: DEFAULT_FEATHER } },
                "Đặt lại mép mềm của vùng",
                true,
              )
            }
          />
        ) : null}
      </div>

      <div className="flex flex-col gap-2">
        <div className="grid grid-cols-2 gap-1.5">
          <Toggle
            on={brush === "add"}
            icon="brush"
            title="Tô lên ảnh để thêm chỗ đó vào vùng"
            onClick={pick("add")}
          >
            Tô thêm
          </Toggle>
          <Toggle
            on={brush === "erase"}
            icon="eraser"
            title="Tô lên ảnh để bỏ chỗ đó khỏi vùng"
            onClick={pick("erase")}
          >
            Bớt đi
          </Toggle>
          <Toggle
            on={shown}
            icon="inspect"
            title={hint("Tô đỏ để xem vùng phủ tới đâu", TOOL_COMMANDS.marks)}
            onClick={toggleLocalShown}
          >
            Xem vùng
          </Toggle>
          {/* Người và Nền đã là hai vùng ngược nhau, mỗi vùng có nút riêng. */}
          {shape.kind === "person" ? null : (
            <Toggle
              on={area.invert}
              icon="local"
              title="Chỉnh phần nằm ngoài vùng thay vì bên trong"
              onClick={() =>
                updateLocal(area.id, { invert: !area.invert }, "Đảo ngược vùng chỉnh", true)
              }
            >
              Đảo ngược
            </Toggle>
          )}
        </div>
        {brush !== null ? (
          <SliderRow
            label="Cỡ cọ"
            hint="Lăn chuột trên ảnh, hoặc phím [ và ]"
            value={brushToSlider(radius)}
            min={0}
            max={100}
            onChange={(v) => setLocalRadius(sliderToBrush(v))}
            onReset={() => setLocalRadius(DEFAULT_LOCAL_BRUSH)}
          />
        ) : null}
      </div>
    </div>
  );
}

/** Nút bật, tắt có biểu tượng. */
function Toggle({
  on,
  icon,
  title,
  onClick,
  children,
}: {
  on: boolean;
  icon: IconName;
  title: string;
  onClick: () => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      aria-pressed={on}
      title={title}
      onClick={onClick}
      className={`flex h-7 items-center justify-center gap-1.5 rounded-md text-[12px] transition-colors ${
        on
          ? "bg-lamp-500/15 text-lamp-300"
          : "bg-neutral-800/70 text-neutral-300 hover:bg-neutral-700/70 hover:text-neutral-100"
      }`}
    >
      <Icon name={icon} className="h-3.5 w-3.5" />
      {children}
    </button>
  );
}
