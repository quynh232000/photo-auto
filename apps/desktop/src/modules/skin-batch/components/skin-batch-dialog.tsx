/**
 * @module modules/skin-batch/components/skin-batch-dialog
 * Hộp thoại áp mức da cho nhiều ảnh. Hai cách dùng:
 *
 * - từ màn Chỉnh màu ({@link SkinBatchDialogProps.from} là ảnh đang mở): lấy mức của ảnh đó, chọn nhóm ảnh để áp;
 * - từ vùng chọn ở Thư viện: nhóm ảnh đã có, chỉnh mức ngay trong hộp thoại.
 *
 * Nút chính luôn nói rõ bao nhiêu ảnh sẽ đổi. Áp xong thì hộp thoại đóng, việc còn lại hiện ở `SkinBatchDock`.
 */
import type { SkinLevel } from "@photo-auto/gl-pipeline";
import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { Button, IconButton, SliderRow } from "@/core/ui";
import { useApplySkin, useSkinTargets } from "../hooks/use-skin-batch";
import { commonSkin, isOn, planSkin, SUGGESTED } from "../lib/plan";
import type { SkinTargets } from "../types";

/** Thuộc tính của {@link SkinBatchDialog}. */
export interface SkinBatchDialogProps {
  /** Lấy mức từ ảnh đang mở, hoặc áp cho các ảnh đã chọn sẵn. */
  from: { photoId: number; skin: SkinLevel } | { photoIds: number[] };
  /** Đóng hộp thoại. */
  onClose: () => void;
}

/** Nhóm ảnh để áp. */
type Scope = "scene" | "picked" | "all";

const SCOPES: ReadonlyArray<{ scope: Scope; label: string; empty: string }> = [
  { scope: "scene", label: "Ảnh cùng cảnh", empty: "Ảnh này chưa thuộc cảnh nào" },
  { scope: "picked", label: "Ảnh đã Giữ", empty: "Chưa có ảnh nào được Giữ" },
  { scope: "all", label: "Mọi ảnh, trừ ảnh đã loại", empty: "Dự án chưa có ảnh" },
];

const NONE: SkinTargets = { scene: [], picked: [], all: [], edited: [], personal: [] };

/** Mức áp gần nhất trong phiên, để lần sau ở Thư viện mở ra đã có sẵn. */
let lastUsed: SkinLevel = SUGGESTED;

const count = (n: number) => n.toLocaleString("vi-VN");

/** Hộp thoại áp mức da; gắn vào cây khi mở, gỡ ra khi đóng. */
export function SkinBatchDialog({ from, onClose }: SkinBatchDialogProps) {
  const open = "photoId" in from ? from : null;
  const ref = useRef<HTMLDialogElement>(null);
  const targets = useSkinTargets(open?.photoId ?? null);
  const apply = useApplySkin();
  const [chosen, setChosen] = useState<Scope | null>(null);
  const [touched, setTouched] = useState<SkinLevel | null>(null);

  useEffect(() => {
    const dialog = ref.current;
    dialog?.showModal();
    // Bấm vào chỗ trống của hộp thoại thì focus về `body`: phím tắt của màn bên dưới vẫn không được chạy.
    const swallow = (e: globalThis.KeyboardEvent) => {
      if (!dialog?.contains(e.target as Node)) e.stopPropagation();
    };
    window.addEventListener("keydown", swallow, { capture: true });
    return () => window.removeEventListener("keydown", swallow, { capture: true });
  }, []);

  const found = targets.data ?? NONE;
  // Một mình ảnh đang mở thì không phải là nhóm.
  const usable = ({ scope }: { scope: Scope }) => found[scope].some((id) => id !== open?.photoId);
  const scope = chosen ?? SCOPES.find(usable)?.scope ?? "all";
  const photoIds = "photoIds" in from ? from.photoIds : found[scope];
  const skin = open?.skin ?? touched ?? commonSkin(photoIds, found.edited) ?? lastUsed;
  const { changing, replaced } = planSkin(photoIds, found.edited, skin);
  /** Số ảnh đã đúng mức, để hiểu vì sao nút ghi ít ảnh hơn nhóm đang chọn. */
  const settled = photoIds.length - changing.length;
  /** Số ảnh sẽ đổi mà có người mang mức riêng. */
  const personal = changing.filter((id) => found.personal.includes(id)).length;
  const on = isOn(skin);
  const n = count(changing.length);

  const submit = () =>
    apply.mutate(
      { photoIds: changing, skin },
      {
        onSuccess: () => {
          if (on) lastUsed = skin;
          onClose();
        },
      },
    );

  const note = !targets.isSuccess
    ? null
    : changing.length === 0
      ? on
        ? "Các ảnh này đã có đúng mức da đang chọn."
        : "Các ảnh này chưa chỉnh da nên không có gì để tắt."
      : [
          on && replaced > 0 ? `${count(replaced)} ảnh đang có mức da khác sẽ đổi theo.` : "",
          on && settled > 0 ? `${count(settled)} ảnh đã đúng mức này.` : "",
          personal > 0 ? `${count(personal)} ảnh có người chỉnh riêng, mức riêng giữ nguyên.` : "",
        ].join(" ");
  const error = targets.error ?? apply.error;

  return (
    <dialog
      ref={ref}
      aria-labelledby="skin-batch-title"
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      onKeyDown={(e: KeyboardEvent) => e.nativeEvent.stopPropagation()}
      onPointerDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
      className="m-auto w-[380px] rounded-xl bg-transparent p-0 text-neutral-200 opacity-100 transition-opacity duration-150 backdrop:bg-black/50 starting:opacity-0"
    >
      <div className="bg-panel rounded-xl border border-neutral-700/60">
        <header className="flex items-center justify-between pt-3 pr-2.5 pl-5">
          <h2 id="skin-batch-title" className="text-[15px] font-medium text-neutral-50">
            {open ? "Áp mức da cho nhiều ảnh" : `Chỉnh da ${count(photoIds.length)} ảnh đã chọn`}
          </h2>
          <IconButton icon="close" label="Đóng (Esc)" onClick={onClose} />
        </header>

        <div className="px-5 pt-2 pb-4">
          {open ? (
            <>
              <p className="text-neutral-400 tabular-nums">
                Theo ảnh đang mở: Làm mịn {Math.round(skin.smooth)}, Đều màu {Math.round(skin.even)}
              </p>
              <fieldset className="mt-3 flex flex-col gap-0.5" disabled={!targets.isSuccess}>
                <legend className="sr-only">Áp cho</legend>
                {SCOPES.map((s) => (
                  <ScopeRow
                    key={s.scope}
                    label={s.label}
                    hint={targets.isSuccess && found[s.scope].length === 0 ? s.empty : undefined}
                    total={targets.isSuccess ? found[s.scope].length : null}
                    checked={targets.isSuccess && scope === s.scope}
                    disabled={!usable(s)}
                    onSelect={() => setChosen(s.scope)}
                  />
                ))}
              </fieldset>
            </>
          ) : (
            <div className="flex flex-col gap-1.5">
              <SliderRow
                label="Làm mịn"
                value={skin.smooth}
                min={0}
                max={100}
                onChange={(smooth) => setTouched({ ...skin, smooth })}
                onReset={() => setTouched({ ...skin, smooth: 0 })}
              />
              <SliderRow
                label="Đều màu"
                value={skin.even}
                min={0}
                max={100}
                onChange={(even) => setTouched({ ...skin, even })}
                onReset={() => setTouched({ ...skin, even: 0 })}
              />
            </div>
          )}
          <p className="mt-3 min-h-5 text-[12.5px] leading-5 text-neutral-400">{note}</p>
          {error ? (
            <p role="alert" className="text-[12.5px] [overflow-wrap:anywhere] text-red-300">
              Chưa áp được: {error.message}
            </p>
          ) : null}
          <div className="mt-3 flex justify-end gap-2">
            <Button variant="ghost" onClick={onClose}>
              Huỷ
            </Button>
            <Button
              variant="primary"
              disabled={!targets.isSuccess || changing.length === 0 || apply.isPending}
              onClick={submit}
            >
              {apply.isPending
                ? "Đang áp…"
                : changing.length === 0
                  ? "Áp"
                  : on
                    ? `Áp cho ${n} ảnh`
                    : `Tắt chỉnh da ${n} ảnh`}
            </Button>
          </div>
        </div>
      </div>
    </dialog>
  );
}

/** Thuộc tính của {@link ScopeRow}. */
interface ScopeRowProps {
  /** Tên nhóm ảnh. */
  label: string;
  /** Vì sao nhóm rỗng. */
  hint: string | undefined;
  /** Số ảnh; `null` khi chưa đọc xong. */
  total: number | null;
  /** Đang chọn. */
  checked: boolean;
  /** Không chọn được. */
  disabled: boolean;
  /** Gọi khi chọn nhóm này. */
  onSelect: () => void;
}

/** Một nhóm ảnh trong danh sách chọn. */
function ScopeRow({ label, hint, total, checked, disabled, onSelect }: ScopeRowProps) {
  return (
    <label
      className={`-mx-2 flex h-9 items-center gap-2.5 rounded-md px-2 transition-colors ${
        disabled ? "text-neutral-600" : "hover:bg-raised cursor-pointer"
      } ${checked ? "bg-raised text-neutral-50" : ""}`}
    >
      <input
        type="radio"
        name="skin-batch-scope"
        checked={checked}
        disabled={disabled}
        onChange={onSelect}
        className="m-0"
      />
      <span className="flex-1">{hint ?? label}</span>
      {hint ? null : (
        <span className="text-neutral-400 tabular-nums">{total === null ? "" : count(total)}</span>
      )}
    </label>
  );
}
