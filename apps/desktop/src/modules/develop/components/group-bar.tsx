/**
 * @module modules/develop/components/group-bar
 * Chỉnh nhiều ảnh một lượt ở màn Chỉnh màu: thanh trên dải ảnh để chọn nhóm, áp chỉnh sửa cho cả nhóm và bật Chỉnh cùng
 * lúc ({@link GroupBar}), và dòng nhắc ở đầu panel phải khi thanh trượt đang đổi nhiều ảnh ({@link LiveBanner}).
 */
import { useQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import { useKeyHints } from "@/core/hotkeys";
import { Icon, IconButton } from "@/core/ui";
import { PartsMenu, partNames, usePartsStore } from "@/modules/batch-edit";
import { listScenePhotos } from "../api/develop.api";
import { developKeys } from "../api/develop.keys";
import type { PhotoGroup } from "../hooks/use-photo-group";
import { DEVELOP_COMMANDS } from "../lib/shortcuts";
import type { DevelopPhoto } from "../types";
import { QuickButton } from "./section-header";

const count = (n: number) => n.toLocaleString("vi-VN");

/** Thuộc tính của {@link GroupBar}. */
export interface GroupBarProps {
  /** Ảnh đang mở. */
  photoId: number;
  /** Ảnh đang hiện ở dải. */
  strip: readonly DevelopPhoto[];
  /** Nhóm đang chọn. */
  group: PhotoGroup;
  /** Đang áp cho cả nhóm. */
  applying: boolean;
  /** Áp chỉnh sửa của ảnh đang mở cho cả nhóm. */
  onApply: () => void;
}

/** Thanh nhóm ảnh. */
export function GroupBar({ photoId, strip, group, applying, onApply }: GroupBarProps) {
  const { hint } = useKeyHints();
  const parts = usePartsStore((s) => s.parts);
  const { others, live } = group;

  if (others.length === 0) {
    return (
      <>
        <span className="min-w-0 truncate text-neutral-500">
          Giữ Ctrl hoặc Shift rồi bấm để chọn nhiều ảnh
        </span>
        <SceneButton photoId={photoId} strip={strip} onSelect={group.select} />
      </>
    );
  }

  return (
    <>
      <span className="shrink-0 font-medium text-neutral-100 tabular-nums">
        Đang chọn {count(others.length + 1)} ảnh
      </span>
      <QuickButton
        icon="stack"
        disabled={applying || parts.length === 0}
        title={
          parts.length === 0
            ? "Chọn ít nhất một phần để mang theo"
            : hint("Mang chỉnh sửa của ảnh đang mở sang các ảnh còn lại", DEVELOP_COMMANDS.apply)
        }
        onClick={onApply}
      >
        {applying ? "Đang áp…" : `Áp cho ${count(others.length)} ảnh còn lại`}
      </QuickButton>
      <PartsMenu
        trigger={(toggle, open) => (
          <QuickButton
            icon="list"
            active={open}
            disabled={false}
            title={parts.length > 0 ? partNames(parts) : "Chưa chọn phần nào"}
            onClick={toggle}
          >
            Mang theo {parts.length} phần
          </QuickButton>
        )}
      />
      <QuickButton
        icon="link"
        active={live}
        disabled={false}
        title={hint(
          live
            ? "Thôi chỉnh cùng lúc, chỉ chỉnh ảnh đang mở"
            : "Kéo thanh trượt nào thì cả nhóm đổi theo",
          DEVELOP_COMMANDS.live,
        )}
        onClick={group.toggleLive}
      >
        Chỉnh cùng lúc
      </QuickButton>
      <IconButton
        icon="close"
        label="Bỏ chọn nhóm (Esc)"
        className="h-6 w-6"
        onClick={group.clear}
      />
    </>
  );
}

/** Nút chọn mọi ảnh cùng cảnh với ảnh đang mở. */
function SceneButton({
  photoId,
  strip,
  onSelect,
}: {
  photoId: number;
  strip: readonly DevelopPhoto[];
  onSelect: (ids: number[]) => void;
}) {
  const scene = useQuery({
    queryKey: developKeys.scene(photoId),
    queryFn: () => listScenePhotos(photoId),
  }).data;
  const members = useMemo(() => {
    const ids = new Set(scene);
    return strip.map(({ id }) => id).filter((id) => id !== photoId && ids.has(id));
  }, [scene, strip, photoId]);

  const title =
    members.length > 0
      ? "Chọn mọi ảnh chụp cùng cảnh với ảnh này"
      : scene && scene.length > 0
        ? "Không có ảnh nào khác của cảnh này ở dải ảnh"
        : "Ảnh này chưa thuộc cảnh nào. Mở màn Cảnh để app chia ảnh theo cảnh";
  return (
    <QuickButton
      icon="scene"
      disabled={members.length === 0}
      title={title}
      onClick={() => onSelect(members)}
    >
      Chọn cả cảnh{members.length > 0 ? ` (${count(members.length + 1)})` : ""}
    </QuickButton>
  );
}

/** Thuộc tính của {@link LiveBanner}. */
export interface LiveBannerProps {
  /** Số ảnh đang chỉnh cùng lúc, kể cả ảnh đang mở. */
  photos: number;
  /** Mọi ảnh đã đổi theo được; `false` khi còn đang đọc chỉnh sửa của chúng. */
  ready: boolean;
  /** Không đọc được chỉnh sửa của các ảnh kia. */
  error: string | null;
  /** Tắt Chỉnh cùng lúc. */
  onStop: () => void;
}

/** Dòng nhắc rằng thanh trượt đang đổi nhiều ảnh. */
export function LiveBanner({ photos, ready, error, onStop }: LiveBannerProps) {
  const text = error
    ? `Chưa chỉnh cùng lúc được: ${error}`
    : ready
      ? `Đang chỉnh cùng lúc ${count(photos)} ảnh`
      : "Đang chuẩn bị các ảnh…";
  return (
    <div
      role="status"
      title="Khung cắt, vật đã xoá, bóp eo, vùng chỉnh riêng và mức da từng người vẫn chỉ đổi ở ảnh đang mở"
      className="border-lamp-900/60 bg-lamp-950/60 text-lamp-200 flex shrink-0 items-center gap-2 border-b py-1 pr-1.5 pl-3 text-[12.5px]"
    >
      <Icon name="link" className="h-3.5 w-3.5" />
      <span className="min-w-0 flex-1 truncate">{text}</span>
      <button
        type="button"
        onClick={onStop}
        className="hover:bg-lamp-900/60 shrink-0 rounded px-2 py-0.5 transition-colors"
      >
        Tắt
      </button>
    </div>
  );
}
