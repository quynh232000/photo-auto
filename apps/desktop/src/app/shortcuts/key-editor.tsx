/**
 * @module app/shortcuts/key-editor
 * Phần đổi phím của một dòng: gỡ từng phím, bấm phím mới để thêm, xử lý phím đã có lệnh khác dùng, về mặc định.
 */
import { type Combo, type Command, comboText, keysOf, sameCombo, useKeymap } from "@/core/hotkeys";
import { Button, Icon, IconButton } from "@/core/ui";
import { type Holder, holdersOf } from "./screens";

/** Việc đổi phím đang làm dở; cả bảng chỉ có một. */
export interface Draft {
  /** Dòng đang đổi. */
  rowKey: string;
  /** Lệnh đang đổi. */
  command: Command;
  /** Tổ hợp vừa bấm, đang chờ người dùng đồng ý lấy từ lệnh khác; `null` khi còn chờ bấm phím. */
  combo: Combo | null;
  /** Các lệnh đang giữ tổ hợp đó. */
  holders: ReadonlyArray<Holder>;
  /** Vì sao phím vừa bấm không gán được. */
  problem: string | null;
}

/**
 * Gán thêm một tổ hợp cho lệnh, và gỡ nó khỏi những lệnh đang giữ.
 * @param command lệnh nhận phím
 * @param combo tổ hợp
 */
export function assign(command: Command, combo: Combo): void {
  const { overrides, setKeys } = useKeymap.getState();
  const own = keysOf(command, overrides);
  setKeys([
    [command, own.some((c) => sameCombo(c, combo)) ? own : [...own, combo]],
    ...without(combo, holdersOf(command, combo, overrides)),
  ]);
}

/** Phím của các lệnh đang giữ `combo` sau khi gỡ nó ra. */
function without(combo: Combo, holders: ReadonlyArray<Holder>) {
  const { overrides } = useKeymap.getState();
  return holders.map(
    ({ command }) =>
      [command, keysOf(command, overrides).filter((c) => !sameCombo(c, combo))] as const,
  );
}

/**
 * Đưa một lệnh về phím mặc định; lệnh khác đang giữ các phím đó thì mất chúng.
 * @returns các lệnh vừa mất phím
 */
function resetCommand(command: Command): Holder[] {
  const { setKeys } = useKeymap.getState();
  const lost: Holder[] = [];
  for (const combo of command.keys) {
    const holders = holdersOf(command, combo, useKeymap.getState().overrides);
    setKeys(without(combo, holders));
    lost.push(...holders);
  }
  setKeys([[command, command.keys]]);
  return lost;
}

/** Tên các lệnh, kèm màn của chúng. */
const names = (holders: ReadonlyArray<Holder>) =>
  holders.map((h) => `“${h.command.label}” (${h.screen})`).join(", ");

/** Thuộc tính của {@link KeyEditor}. */
export interface KeyEditorProps {
  /** Khoá của dòng, phân biệt khi một lệnh hiện ở nhiều màn. */
  rowKey: string;
  /** Lệnh. */
  command: Command;
  /** Việc đang làm dở trên đúng dòng này, nếu có. */
  draft: Draft | null;
  /** Bắt đầu, đổi hoặc bỏ việc đang làm dở. */
  onDraft: (draft: Draft | null) => void;
  /** Báo một câu cho người dùng ở chân bảng. */
  onNotice: (text: string | null) => void;
}

/** Các phím của một lệnh, kèm nút gỡ, thêm và về mặc định. */
export function KeyEditor({ rowKey, command, draft, onDraft, onNotice }: KeyEditorProps) {
  const overrides = useKeymap((s) => s.overrides);
  const setKeys = useKeymap((s) => s.setKeys);
  const keys = keysOf(command, overrides);
  const recording = draft !== null && draft.combo === null;

  return (
    <div className="flex flex-col items-end gap-1.5">
      <div className="flex flex-wrap items-center justify-end gap-1.5">
        {keys.map((combo) => (
          <span
            key={comboText(combo)}
            className="bg-raised inline-flex h-6 items-center rounded border border-neutral-600/70 pl-2 text-[12px] font-medium text-neutral-200"
          >
            {comboText(combo)}
            <button
              type="button"
              aria-label={`Gỡ phím ${comboText(combo)} khỏi ${command.label}`}
              title="Gỡ phím này"
              onClick={() => {
                onDraft(null);
                onNotice(null);
                setKeys([[command, keys.filter((c) => !sameCombo(c, combo))]]);
              }}
              className="flex h-full w-6 items-center justify-center rounded-r text-neutral-400 hover:bg-neutral-700 hover:text-neutral-100"
            >
              <Icon name="close" className="h-3 w-3" />
            </button>
          </span>
        ))}
        {command.fixed?.map((combo) => (
          <LockedKey key={comboText(combo)} combo={combo} />
        ))}
        <button
          type="button"
          aria-pressed={recording}
          aria-label={`Thêm phím cho ${command.label}`}
          onClick={() => {
            onNotice(null);
            onDraft(
              recording ? null : { rowKey, command, combo: null, holders: [], problem: null },
            );
          }}
          className={`h-6 rounded border border-dashed px-2 text-[12px] transition-colors ${
            recording
              ? "border-lamp-400 bg-lamp-500/15 text-lamp-300"
              : "border-neutral-600 text-neutral-400 hover:border-neutral-400 hover:text-neutral-100"
          }`}
        >
          {recording ? "Bấm phím mới…" : "Thêm"}
        </button>
        <IconButton
          icon="undo"
          label={`Về phím mặc định: ${command.keys.map(comboText).join(", ") || "không có"}`}
          disabled={!(command.id in overrides)}
          className="-my-1"
          onClick={() => {
            onDraft(null);
            const lost = resetCommand(command);
            onNotice(lost.length > 0 ? `Đã lấy lại phím từ ${names(lost)}.` : null);
          }}
        />
      </div>

      {recording ? (
        <p role="status" className="text-[12px] text-neutral-400">
          {draft.problem ? <span className="text-amber-300">{draft.problem} </span> : null}
          Bấm Esc để thôi.
        </p>
      ) : null}
      {draft?.combo ? (
        <div
          role="alert"
          className="flex flex-wrap items-center justify-end gap-2 text-[12.5px] text-amber-300"
        >
          <span>
            {comboText(draft.combo)} đang dùng cho {names(draft.holders)}.
          </span>
          <Button
            onClick={() => {
              if (draft.combo) assign(command, draft.combo);
              onDraft(null);
            }}
          >
            Chuyển sang lệnh này
          </Button>
          <Button variant="ghost" onClick={() => onDraft(null)}>
            Thôi
          </Button>
        </div>
      ) : null}
    </div>
  );
}

/** Phím cố định, không gỡ được. */
export function LockedKey({ combo }: { combo: Combo }) {
  return (
    <span
      title="Phím cố định, không đổi được"
      className="inline-flex h-6 items-center gap-1 rounded border border-neutral-700/70 px-2 text-[12px] text-neutral-400"
    >
      <Icon name="lock" className="h-3 w-3" />
      {comboText(combo)}
    </span>
  );
}
