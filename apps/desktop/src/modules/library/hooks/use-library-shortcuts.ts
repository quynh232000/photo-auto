/**
 * @module modules/library/hooks/use-library-shortcuts
 * Phím tắt chuẩn photographer cho lưới ảnh và chế độ xem lớn:
 * - `P` (Pick), `X` (Reject), `U` (bỏ cờ)
 * - `0`–`5` (sao), `6`–`9` (nhãn Đỏ/Vàng/Lục/Lam), `Shift+0` (bỏ nhãn màu)
 * - `G` (duyệt nhóm chụp liên tiếp của ảnh đang trỏ)
 * - Mũi tên trái/phải/lên/xuống (di chuyển ảnh đang trỏ)
 * - `Space` / `Enter` (bật/tắt chế độ xem lớn Loupe), `Escape` (đóng Loupe / bỏ chọn)
 */
import { useEffect } from "react";
import { useNavigate } from "react-router";
import { hasModifier, pressed } from "@/core/hotkeys";
import { FLAG_COMMANDS } from "@/modules/culling";
import { LABEL_COMMANDS, LIBRARY_COMMANDS, RATING_COMMANDS } from "../lib/shortcuts";
import { useLibraryStore } from "../store/library.store";
import { useSetColorLabel, useSetFlag, useSetRating } from "./use-library";

/** Kiểm tra sự kiện bàn phím có đang xảy ra trong ô nhập liệu hay không. */
function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target instanceof HTMLInputElement && target.type === "checkbox") return false;
  const tag = target.tagName;
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target.isContentEditable;
}

/** Lệnh gắn cờ, xem và mở ảnh; gắn sao và nhãn tra riêng vì tên của chúng là giá trị cần gắn. */
const COMMANDS = { ...FLAG_COMMANDS, ...LIBRARY_COMMANDS };

/**
 * Gắn phím tắt cho màn hình Thư viện. Nghỉ khi màn duyệt nhóm đang mở (màn đó có phím riêng).
 * @param orderedIds danh sách id ảnh theo thứ tự đang hiển thị trên lưới
 * @param columns số cột hiện tại của lưới (dùng cho phím mũi tên lên/xuống)
 * @param burstOf tra nhóm chụp liên tiếp của một ảnh (`null` = ảnh lẻ hoặc chưa lọc)
 * @param enabled bật khi đã mở dự án và có ảnh
 */
export function useLibraryShortcuts(
  orderedIds: number[],
  columns: number,
  burstOf: (photoId: number) => number | null,
  enabled: boolean,
) {
  const navigate = useNavigate();
  const setFlagMut = useSetFlag();
  const setRatingMut = useSetRating();
  const setLabelMut = useSetColorLabel();

  useEffect(() => {
    if (!enabled) return;

    const onKeyDown = (e: KeyboardEvent) => {
      if (isEditableTarget(e.target)) return;

      const state = useLibraryStore.getState();
      if (state.burstReviewId !== null) return;
      const targets =
        state.loupePhotoId !== null
          ? [state.loupePhotoId]
          : state.selectedIds.length > 0
            ? state.selectedIds
            : state.activeId !== null
              ? [state.activeId]
              : [];

      const key = e.key;

      const plain = !hasModifier(e);

      if (plain && key === "Escape") {
        if (state.loupePhotoId !== null) {
          state.setLoupePhotoId(null);
        } else {
          state.clearSelection();
        }
        return;
      }

      if (
        plain &&
        (key === "ArrowRight" || key === "ArrowLeft" || key === "ArrowDown" || key === "ArrowUp")
      ) {
        if (orderedIds.length === 0) return;
        e.preventDefault();
        const currentId = state.loupePhotoId ?? state.activeId ?? orderedIds[0];
        const idx = currentId !== undefined ? orderedIds.indexOf(currentId) : -1;
        const step =
          key === "ArrowRight"
            ? 1
            : key === "ArrowLeft"
              ? -1
              : key === "ArrowDown"
                ? Math.max(1, columns)
                : -Math.max(1, columns);
        const nextIdx = idx === -1 ? 0 : Math.max(0, Math.min(orderedIds.length - 1, idx + step));
        const nextId = orderedIds[nextIdx];
        if (nextId !== undefined) {
          state.selectSingle(nextId);
          if (state.loupePhotoId !== null) {
            state.setLoupePhotoId(nextId);
          }
        }
        return;
      }

      const command = pressed(e, COMMANDS);

      if (command === "loupe") {
        if (orderedIds.length === 0) return;
        e.preventDefault();
        if (state.loupePhotoId !== null) {
          state.setLoupePhotoId(null);
        } else {
          const targetId = state.activeId ?? state.selectedIds[0] ?? orderedIds[0];
          if (targetId !== undefined) {
            state.selectSingle(targetId);
            state.setLoupePhotoId(targetId);
          }
        }
        return;
      }

      // Phím phải giữ: `use-hold-original` lo.
      if (command === "original") return;

      if (targets.length === 0) return;

      if (command === "develop") {
        const targetId = state.loupePhotoId ?? state.activeId ?? state.selectedIds[0];
        if (targetId !== undefined) {
          e.preventDefault();
          state.setLoupePhotoId(null);
          void navigate(`/develop/${targetId}`);
        }
        return;
      }

      if (command === "burst") {
        const targetId = state.loupePhotoId ?? state.activeId ?? state.selectedIds[0];
        const burstId = targetId !== undefined ? burstOf(targetId) : null;
        if (burstId !== null) {
          e.preventDefault();
          state.setLoupePhotoId(null);
          state.setBurstReviewId(burstId);
        }
        return;
      }

      if (command) {
        e.preventDefault();
        setFlagMut.mutate({ ids: targets, flag: command });
        return;
      }

      const rating = pressed(e, RATING_COMMANDS);
      if (rating) {
        e.preventDefault();
        setRatingMut.mutate({ ids: targets, rating: Number(rating) });
        return;
      }

      const label = pressed(e, LABEL_COMMANDS);
      if (label) {
        e.preventDefault();
        setLabelMut.mutate({ ids: targets, label });
      }
    };

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [orderedIds, columns, burstOf, enabled, navigate, setFlagMut, setRatingMut, setLabelMut]);
}
