/**
 * @module modules/develop/components/skin-section
 * Mục "Da" ở panel phải: làm mịn da và đều màu da. Chỉ tác động lên da của những người có khuôn mặt trong ảnh;
 * mắt, môi, tóc và áo được giữ nguyên.
 *
 * Vùng da do AI tìm một lần cho mỗi ảnh (khoảng một giây ở lần đầu). Rê chuột vào mục này đã bắt đầu tìm, nên khi
 * kéo thanh trượt thường không phải chờ.
 *
 * Bật "Từng người" thì hai thanh trượt chỉnh một người: chọn bằng ảnh đại diện ở đây, hoặc bấm vào khuôn mặt trên ảnh
 * (`skin-overlay`). Ai chưa có mức riêng thì theo mức chung của ảnh. Mức của một người áp được cho mọi ảnh có người đó
 * (`PersonSkinDialog`).
 */
import {
  type EditRecipe,
  hasSkinRetouch,
  type SkinFace,
  type SkinLevel,
  type SkinRetouch,
  skinOf,
} from "@photo-auto/gl-pipeline";
import { useEffect, useMemo, useRef } from "react";
import { Button, SliderRow } from "@/core/ui";
import { clearPerson, leftToRight, levelOf, setPerson } from "../lib/skin-people";
import { useDevelopStore } from "../store/develop.store";
import { CollapsibleSection } from "./collapsible-section";
import { SkinPeople } from "./skin-people-picker";

/** Thuộc tính của {@link SkinSection}. */
export interface SkinSectionProps {
  /** Recipe đang chỉnh. */
  recipe: EditRecipe;
  /** Mã băm của ảnh đang mở, để lấy ảnh đại diện từng người; `null` khi chưa biết. */
  fileHash: string | null;
  /** Bắt đầu một thao tác kéo (ghi mốc Hoàn tác). */
  onCommitStart: () => void;
  /** Sửa recipe. */
  onEdit: (updater: (prev: EditRecipe) => EditRecipe, label: string) => void;
  /** Mở hộp thoại áp mức da của ảnh này cho nhiều ảnh. */
  onApplyToMany: () => void;
  /** Mở hộp thoại áp mức da của một người cho mọi ảnh có người đó. */
  onApplyToPerson: (face: SkinFace, skin: SkinLevel) => void;
}

/** Rê chuột lâu chừng này trong mục thì mới tìm vùng da (ms), để lướt ngang qua không bắt máy làm việc. */
const HOVER_MS = 200;

const SLIDERS: ReadonlyArray<{ key: keyof SkinLevel; label: string; hint: string }> = [
  {
    key: "smooth",
    label: "Làm mịn",
    hint: "Giảm vết thâm, nếp loang và lỗ chân lông; giữ nốt ruồi và đường nét của mặt.",
  },
  {
    key: "even",
    label: "Đều màu",
    hint: "Giảm mảng đỏ, vàng không đều trên da; giữ má hồng.",
  },
];

/** Mục chỉnh da. */
export function SkinSection({
  recipe,
  fileHash,
  onCommitStart,
  onEdit,
  onApplyToMany,
  onApplyToPerson,
}: SkinSectionProps) {
  const status = useDevelopStore((s) => s.skinStatus);
  const requestSkin = useDevelopStore((s) => s.requestSkin);
  const byPerson = useDevelopStore((s) => s.skinByPerson);
  const setSkinByPerson = useDevelopStore((s) => s.setSkinByPerson);
  const selected = useDevelopStore((s) => s.skinFace);
  const hover = useRef(0);
  useEffect(() => () => window.clearTimeout(hover.current), []);

  const place = status.state === "ready" ? status.place : null;
  const faces = useMemo(() => (place ? leftToRight(place) : []), [place]);
  const person = byPerson ? (faces.find((f) => f.index === selected) ?? null) : null;
  /** Đã biết ảnh không có từ hai người trở lên. */
  const alone = status.state === "no-face" || (place !== null && faces.length < 2);
  /** Đã bật Từng người nhưng chưa tìm xong khuôn mặt: chưa biết thanh trượt sẽ chỉnh ai. */
  const waiting = byPerson && person === null;

  const skin = skinOf(recipe);
  const shown = person && place ? levelOf(skin, person.face, place) : { ...skin, own: false };
  const personal = skin.people?.length ?? 0;
  /** Người đang chọn chưa có mức nào để áp. Mức riêng bằng 0 vẫn áp được: đó là tắt chỉnh da cho người này. */
  const unset = !shown.own && shown.smooth === 0 && shown.even === 0;

  const editSkin = (change: (skin: SkinRetouch) => SkinRetouch, label: string) =>
    onEdit((p) => ({ ...p, skin: change(skinOf(p)) }), label);
  const set = (change: Partial<SkinLevel>, label: string) =>
    person && place
      ? editSkin(
          (s) => setPerson(s, person.face, place, change),
          `${label} (người ${person.number})`,
        )
      : editSkin((s) => ({ ...s, ...change }), label);

  return (
    <CollapsibleSection
      id="skin"
      title="Da"
      modified={hasSkinRetouch(recipe) || personal > 0}
      trailing={
        <>
          {status.state === "loading" && <Searching />}
          <button
            type="button"
            aria-pressed={byPerson}
            disabled={alone && !byPerson}
            title={
              alone
                ? "Ảnh này không có từ hai khuôn mặt đủ rõ trở lên"
                : byPerson
                  ? "Trở lại chỉnh chung cả ảnh (Esc)"
                  : "Chỉnh riêng từng người trong ảnh"
            }
            onClick={() => setSkinByPerson(!byPerson)}
            className={`rounded px-2 py-0.5 text-[12px] whitespace-nowrap transition-colors disabled:opacity-40 ${
              byPerson
                ? "bg-lamp-500/15 text-lamp-300"
                : "text-neutral-400 enabled:hover:bg-neutral-800 enabled:hover:text-neutral-100"
            }`}
          >
            Từng người
          </button>
        </>
      }
      onReset={() => {
        onCommitStart();
        editSkin(() => ({ smooth: 0, even: 0 }), "Đặt lại Da");
      }}
    >
      {byPerson ? <SkinPeople place={place} faces={faces} skin={skin} fileHash={fileHash} /> : null}
      <div
        className={`flex flex-col gap-1.5 transition-opacity duration-150 ${waiting ? "opacity-40" : ""}`}
        inert={waiting}
        onPointerEnter={() => {
          // Lần trước lỗi thì để người dùng tự bấm Thử lại.
          if (status.state === "idle") hover.current = window.setTimeout(requestSkin, HOVER_MS);
        }}
        onPointerLeave={() => window.clearTimeout(hover.current)}
      >
        {SLIDERS.map(({ key, label, hint }) => (
          <SliderRow
            key={`${key}-${person?.index ?? "all"}`}
            label={label}
            hint={hint}
            value={shown[key]}
            min={0}
            max={100}
            onCommitStart={onCommitStart}
            onChange={(v) => set({ [key]: v }, `${label} da ${v}`)}
            onReset={() => {
              onCommitStart();
              // Của một người thì "mặc định" là mức chung của ảnh.
              set({ [key]: person ? skin[key] : 0 }, `Đặt lại ${label.toLowerCase()} da`);
            }}
          />
        ))}
      </div>
      {person && place ? (
        <LevelNote
          text={shown.own ? "Mức riêng của người này" : "Đang theo mức chung của ảnh"}
          action={shown.own ? "Về mức chung" : null}
          onAction={() => {
            onCommitStart();
            editSkin(
              (s) => clearPerson(s, person.face, place),
              `Da về mức chung (người ${person.number})`,
            );
          }}
        />
      ) : !byPerson && personal > 0 ? (
        <LevelNote
          text={`${personal} người có mức riêng`}
          action="Bỏ mức riêng"
          onAction={() => {
            onCommitStart();
            editSkin(({ smooth, even }) => ({ smooth, even }), "Bỏ mức da riêng");
          }}
        />
      ) : null}
      {status.state === "no-face" ? (
        <p role="status" className="mt-2 text-[12px] leading-4 text-neutral-400">
          Ảnh này không có khuôn mặt đủ rõ nên không có da để chỉnh.
        </p>
      ) : status.state === "error" ? (
        <div role="alert" className="mt-2 flex flex-col items-start gap-2">
          <p className="w-full text-[12px] leading-4 [overflow-wrap:anywhere] text-red-300 select-text">
            Không tìm được vùng da: {status.message}
          </p>
          <Button onClick={requestSkin}>Thử lại</Button>
        </div>
      ) : null}
      {byPerson ? (
        <Button
          className="mt-2.5 w-full"
          disabled={person === null || unset}
          title={
            unset
              ? "Kéo Làm mịn hoặc Đều màu cho người này trước"
              : "Tìm người đang chọn ở các ảnh khác và áp cùng mức da"
          }
          onClick={() => {
            if (person) onApplyToPerson(person.face, { smooth: shown.smooth, even: shown.even });
          }}
        >
          Áp cho người này ở mọi ảnh…
        </Button>
      ) : (
        <Button className="mt-2.5 w-full" onClick={onApplyToMany}>
          Áp cho nhiều ảnh…
        </Button>
      )}
    </CollapsibleSection>
  );
}

/** Dòng dưới hai thanh trượt: mức đang hiện là của ai, và nút bỏ mức riêng. */
function LevelNote({
  text,
  action,
  onAction,
}: {
  text: string;
  action: string | null;
  onAction: () => void;
}) {
  return (
    <div className="mt-1.5 flex min-h-5 items-center justify-between gap-2 text-[12px] leading-5 text-neutral-400">
      <span className="truncate">{text}</span>
      {action ? (
        <button
          type="button"
          onClick={onAction}
          className="text-lamp-300 hover:text-lamp-200 shrink-0 transition-colors hover:underline"
        >
          {action}
        </button>
      ) : null}
    </div>
  );
}

/**
 * Báo đang tìm da, nằm trên thanh tiêu đề để các mục bên dưới không bị đẩy đi khi đang kéo. Hiện chậm một nhịp
 * để không nháy khi vùng da đã có sẵn.
 */
function Searching() {
  return (
    <span
      role="status"
      className="flex items-center gap-1.5 text-[11.5px] leading-4 text-neutral-400 transition-opacity delay-150 duration-150 starting:opacity-0"
    >
      <span className="border-t-lamp-500 h-3 w-3 shrink-0 animate-spin rounded-full border-2 border-neutral-700" />
      Đang tìm vùng da…
    </span>
  );
}
