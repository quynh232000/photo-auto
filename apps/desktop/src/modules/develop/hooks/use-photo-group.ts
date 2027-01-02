/**
 * @module modules/develop/hooks/use-photo-group
 * Nhóm ảnh đang chọn ở dải ảnh, để áp chỉnh sửa hoặc chỉnh cùng lúc. Nhóm luôn có ảnh đang mở; bấm vào ảnh ngoài nhóm là
 * bỏ nhóm.
 */
import { useCallback, useMemo, useState } from "react";
import type { DevelopPhoto } from "../types";

/** Cách bấm vào một ảnh ở dải: mở ảnh, thêm bớt khỏi nhóm (`Ctrl`), chọn từ ảnh đang mở tới đó (`Shift`). */
export type PickMode = "open" | "toggle" | "range";

/** Nhóm ảnh và các thao tác trên nó. */
export interface PhotoGroup {
  /** Mọi ảnh trong nhóm theo thứ tự ở dải, kể cả ảnh đang mở; rỗng khi không chọn nhóm nào. */
  photos: readonly DevelopPhoto[];
  /** Id các ảnh trong nhóm, trừ ảnh đang mở. */
  others: readonly number[];
  /** Đang bật Chỉnh cùng lúc. */
  live: boolean;
  /** Bật hoặc tắt Chỉnh cùng lúc; chưa chọn nhóm thì không làm gì. */
  toggleLive: () => void;
  /** Thêm hoặc bớt một ảnh, hoặc chọn một dải ảnh. */
  pick: (id: number, mode: Exclude<PickMode, "open">) => void;
  /** Chọn ảnh đang mở cùng những ảnh này, thay cho nhóm cũ. */
  select: (ids: Iterable<number>) => void;
  /** Bỏ nhóm và tắt Chỉnh cùng lúc. */
  clear: () => void;
}

const NO_IDS: ReadonlySet<number> = new Set();

/**
 * Nhóm ảnh của dải.
 * @param strip ảnh đang hiện ở dải, theo thứ tự. Ảnh bị bộ lọc ẩn đi thì không tính là trong nhóm
 * @param photoId ảnh đang mở
 */
export function usePhotoGroup(strip: readonly DevelopPhoto[], photoId: number): PhotoGroup {
  const [picked, setPicked] = useState(NO_IDS);
  const [wantsLive, setWantsLive] = useState(false);

  const photos = useMemo(() => {
    const members = strip.filter(({ id }) => id === photoId || picked.has(id));
    return members.some(({ id }) => id !== photoId) ? members : [];
  }, [strip, picked, photoId]);
  const others = useMemo(
    () => photos.map(({ id }) => id).filter((id) => id !== photoId),
    [photos, photoId],
  );
  const live = wantsLive && others.length > 0;

  const clear = useCallback(() => {
    setPicked(NO_IDS);
    setWantsLive(false);
  }, []);
  const select = useCallback(
    (ids: Iterable<number>) => setPicked(new Set(ids).add(photoId)),
    [photoId],
  );
  const pick = useCallback(
    (id: number, mode: Exclude<PickMode, "open">) => {
      if (id === photoId) return;
      if (mode === "range") {
        const at = (wanted: number) => strip.findIndex((p) => p.id === wanted);
        const to = at(id);
        // Ảnh đang mở bị bộ lọc ẩn đi thì chỉ chọn ảnh vừa bấm.
        const from = at(photoId) < 0 ? to : at(photoId);
        select(strip.slice(Math.min(from, to), Math.max(from, to) + 1).map((p) => p.id));
        return;
      }
      const next = new Set(others);
      if (!next.delete(id)) next.add(id);
      if (next.size > 0) select(next);
      else clear();
    },
    [strip, photoId, others, select, clear],
  );
  const toggleLive = () => setWantsLive(!live && others.length > 0);

  return { photos, others, live, toggleLive, pick, select, clear };
}
