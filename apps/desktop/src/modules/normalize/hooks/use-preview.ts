/**
 * @module modules/normalize/hooks/use-preview
 * Recipe để vẽ ảnh trong màn Cảnh: recipe đã lưu, cộng phần người dùng đang kéo, theo chế độ xem
 * trước / sau khi cân.
 */
import type { EditRecipe } from "@photo-auto/gl-pipeline";
import { useCallback } from "react";
import { restrengthRecipe, shiftRecipe, withoutNormalize } from "../lib/preview";
import { useNormalizeStore } from "../store/normalize.store";
import type { SceneOffsets } from "../types";

/**
 * Hàm dựng recipe để vẽ. Nó đổi tham chiếu đúng khi có thứ làm hình đổi, nên dùng được làm phụ thuộc
 * của `useMemo`; ảnh không bị ảnh hưởng nhận lại chính recipe của nó và không phải vẽ lại.
 * @param savedStrength độ mạnh chung đang lưu của dự án
 * @returns `(recipe, sceneId, applied)` với `applied` là phần chỉnh của cảnh đã nằm trong `recipe`
 */
export function usePreview(savedStrength: number) {
  const before = useNormalizeStore((s) => s.before);
  const draft = useNormalizeStore((s) => s.draft);
  const strength = useNormalizeStore((s) => s.settingsDraft?.strength) ?? savedStrength;
  return useCallback(
    (recipe: EditRecipe, sceneId: number, applied: SceneOffsets): EditRecipe => {
      if (before) return withoutNormalize(recipe);
      const wanted = draft?.sceneId === sceneId ? { ...applied, ...draft.offsets } : applied;
      return restrengthRecipe(shiftRecipe(recipe, applied, wanted), savedStrength, strength);
    },
    [before, draft, strength, savedStrength],
  );
}
