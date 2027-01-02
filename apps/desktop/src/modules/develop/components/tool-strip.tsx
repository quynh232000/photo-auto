/**
 * @module modules/develop/components/tool-strip
 * Hàng nút công cụ vẽ thẳng lên ảnh, đứng yên dưới histogram: Cắt (`R`), Xoá vật thể (`Q`), Bóp eo (`W`),
 * Từng vùng (`M`). Bấm để mở, bấm lại để xong. Tuỳ chọn của công cụ đang mở hiện ở đầu phần cuộn bên dưới. Chấm màu: ảnh này đã dùng công cụ đó.
 */
import { localOf, retouchOf } from "@photo-auto/gl-pipeline";
import { useKeyHints } from "@/core/hotkeys";
import { Icon, type IconName } from "@/core/ui";
import { DEVELOP_COMMANDS } from "../lib/shortcuts";
import { useDevelopStore } from "../store/develop.store";

/** Hàng nút công cụ. `ready`: đã có ảnh để làm việc. */
export function ToolStrip({ ready }: { ready: boolean }) {
  const { hint } = useKeyHints();
  const ops = useDevelopStore((s) => retouchOf(s.recipe));
  const cropped = useDevelopStore((s) => s.recipe.crop !== null);
  const cropMode = useDevelopStore((s) => s.cropMode);
  const retouchMode = useDevelopStore((s) => s.retouchMode);
  const waistMode = useDevelopStore((s) => s.waistMode);
  const localMode = useDevelopStore((s) => s.localMode);
  const areas = useDevelopStore((s) => localOf(s.recipe).length);
  const busy = useDevelopStore((s) => s.retouchStatus.busy);
  const finding = useDevelopStore((s) => s.personStatus.state === "loading");
  const {
    enterCrop,
    finishCrop,
    enterRetouch,
    finishRetouch,
    enterWaist,
    finishWaist,
    enterLocal,
    finishLocal,
  } = useDevelopStore.getState();
  const erased = ops.filter((op) => op.kind === "inpaint").length;
  const waists = ops.length - erased;

  return (
    <div className="grid grid-cols-4 gap-1.5 border-b border-neutral-800/70 px-3 py-2">
      <ToolButton
        icon="crop"
        label="Cắt"
        title={`${hint("Cắt và xoay ảnh", DEVELOP_COMMANDS.crop)}${cropped ? "\nẢnh này đã cắt" : ""}`}
        active={cropMode}
        used={cropped}
        disabled={!ready}
        onClick={cropMode ? finishCrop : enterCrop}
      />
      <ToolButton
        icon="eraser"
        label="Xoá vật"
        title={`${hint("Xoá vật thể thừa", DEVELOP_COMMANDS.retouch)}${erased > 0 ? `\nĐã xoá ${erased} vùng` : ""}`}
        active={retouchMode}
        used={erased > 0}
        busy={busy && erased > 0 && !waistMode}
        disabled={!ready}
        onClick={retouchMode ? finishRetouch : enterRetouch}
      />
      <ToolButton
        icon="waist"
        label="Bóp eo"
        title={`${hint("Bóp eo", DEVELOP_COMMANDS.waist)}${waists > 0 ? `\nĐã bóp ${waists} chỗ` : ""}`}
        active={waistMode}
        used={waists > 0}
        busy={busy && waists > 0 && !retouchMode}
        disabled={!ready}
        onClick={waistMode ? finishWaist : enterWaist}
      />
      <ToolButton
        icon="local"
        label="Từng vùng"
        title={`${hint("Chỉnh riêng người, nền hoặc một chỗ trong ảnh", DEVELOP_COMMANDS.local)}${areas > 0 ? `\nĐang có ${areas} vùng` : ""}`}
        active={localMode}
        used={areas > 0}
        busy={finding}
        disabled={!ready}
        onClick={localMode ? finishLocal : enterLocal}
      />
    </div>
  );
}

/** Thuộc tính của {@link ToolButton}. */
interface ToolButtonProps {
  /** Biểu tượng. */
  icon: IconName;
  /** Nhãn dưới biểu tượng. */
  label: string;
  /** Giải thích khi rê chuột, kèm phím tắt. */
  title: string;
  /** Công cụ đang mở. */
  active: boolean;
  /** Ảnh này đã dùng công cụ. */
  used: boolean;
  /** Đang dựng kết quả. */
  busy?: boolean;
  /** Chưa có ảnh. */
  disabled: boolean;
  /** Mở hoặc đóng công cụ. */
  onClick: () => void;
}

/** Một nút công cụ. */
function ToolButton({
  icon,
  label,
  title,
  active,
  used,
  busy = false,
  disabled,
  onClick,
}: ToolButtonProps) {
  return (
    <button
      type="button"
      aria-pressed={active}
      title={title}
      disabled={disabled}
      onClick={onClick}
      className={`relative flex flex-col items-center gap-1 rounded-md py-1.5 text-[11.5px] whitespace-nowrap transition-colors disabled:opacity-40 ${
        active
          ? "bg-lamp-500/15 text-lamp-300"
          : "bg-neutral-800/70 text-neutral-300 hover:bg-neutral-700/70 hover:text-neutral-100"
      }`}
    >
      <Icon name={icon} />
      {label}
      {busy ? (
        <span className="border-t-lamp-500 absolute top-1.5 right-1.5 h-2.5 w-2.5 animate-spin rounded-full border-2 border-neutral-700" />
      ) : used ? (
        <span className="bg-lamp-400 absolute top-1.5 right-1.5 h-1.5 w-1.5 rounded-full" />
      ) : null}
    </button>
  );
}
