/**
 * @module modules/develop/hooks/use-recipe-sync
 * Giữ recipe trong store khớp với `pa-catalog`: nạp recipe khi mở ảnh, tự lưu sau 800 ms ngừng chỉnh, và lưu ngay khi
 * chuyển ảnh, rời màn, hoặc khi nơi khác sắp ghi recipe của nhiều ảnh (`core/lib/recipe-sync`). Mỗi lần lưu gồm ảnh đang
 * mở và mọi ảnh đã đổi cùng nó.
 */
import { defaultRecipe } from "@photo-auto/gl-pipeline";
import { type Query, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useRef } from "react";
import { deepEqual } from "@/core/lib/deep-equal";
import { editedMarksChanged, onSaveEdits } from "@/core/lib/recipe-sync";
import { getRecipe, recipeKeys, type StoredRecipe } from "@/modules/edited-photo";
import { engineKeys } from "@/modules/engine";
import { saveFollowers, saveRecipe } from "../api/develop.api";
import { developKeys } from "../api/develop.keys";
import type { Recipes } from "../lib/live-edit";
import { useDevelopStore } from "../store/develop.store";

/** Ngừng chỉnh chừng này thì tự lưu (ms). */
const AUTOSAVE_MS = 800;

/** Một lần lưu. */
interface SaveRequest {
  /** Recipe của từng ảnh cần lưu. */
  photos: Recipes;
  /** Ảnh đang mở lúc đó: lịch sử của nó ghi theo `label`. */
  open: number;
  /** Nhãn mục lịch sử của ảnh đang mở. */
  label: string;
}

/** Ghi xuống catalog. Ảnh đang mở ghi sau cùng: lỗi giữa chừng thì lịch sử của nó chưa có mục nào thừa. */
async function write({ photos, open, label }: SaveRequest): Promise<void> {
  const followers = new Map(photos);
  followers.delete(open);
  if (followers.size > 0) await saveFollowers(followers);
  const recipe = photos.get(open);
  if (recipe) await saveRecipe(open, recipe, label);
}

/** Cách lưu và tình trạng của recipe. */
export interface RecipeSync {
  /** Không đọc được recipe của ảnh đang mở. */
  error: Error | null;
  /** Đang ghi xuống catalog. */
  saving: boolean;
  /** Lưu những gì chưa lưu; lỗi thì báo qua `onError`. */
  save: () => void;
  /** Chờ mọi chỉnh sửa được lưu xong rồi mới làm tiếp; ném lỗi khi không lưu được. */
  flush: () => Promise<void>;
}

/**
 * Đồng bộ recipe của ảnh đang mở và các ảnh đi cùng nó. Gọi một lần ở gốc màn Chỉnh màu.
 * @param photoId ảnh cần mở
 * @param onError báo lỗi lưu cho người dùng
 */
export function useRecipeSync(photoId: number, onError: (message: string) => void): RecipeSync {
  const qc = useQueryClient();
  const { data, error, isSuccess } = useQuery({
    queryKey: recipeKeys.one(photoId),
    queryFn: () => getRecipe(photoId),
  });

  const { mutateAsync, isPending: saving } = useMutation({
    mutationKey: developKeys.saving(),
    // Các lần lưu chạy lần lượt, để bản cũ không về đích sau và đè lên bản mới.
    scope: { id: "develop-save" },
    mutationFn: write,
    // Rời ảnh rồi quay lại ngay thì phải thấy bản vừa chỉnh, dù nó chưa ghi xong.
    onMutate: async ({ photos }) => {
      await qc.cancelQueries({ queryKey: recipeKeys.all(), predicate: isOf(photos) });
      const updatedAt = Date.now();
      for (const [id, recipe] of photos) {
        qc.setQueryData<StoredRecipe | null>(recipeKeys.one(id), {
          schemaVersion: recipe.schema_version,
          engineVersion: recipe.engine_version,
          recipe,
          updatedAt,
        });
      }
    },
    onError: (e, { photos }) => {
      useDevelopStore.getState().markUnsaved(photos);
      onError(`Chưa lưu được chỉnh sửa: ${e.message}`);
    },
    onSettled: (_data, _error, { photos }) => {
      const predicate = isOf(photos);
      void qc.invalidateQueries({ queryKey: recipeKeys.all(), predicate });
      void qc.invalidateQueries({ queryKey: developKeys.histories(), predicate });
      // Lưới của màn Cảnh và số ảnh còn nền màu cũ cũng theo recipe.
      void qc.invalidateQueries({ queryKey: ["normalize", "results"] });
      void qc.invalidateQueries({ queryKey: engineKeys.all });
      editedMarksChanged(qc);
    },
  });

  /** Lần lưu gần nhất; không bao giờ lỗi, vì lỗi đã được báo ở trên. */
  const running = useRef<Promise<void>>(Promise.resolve());
  const saveNow = useCallback((): Promise<void> => {
    const { dirty, photoId: open, lastLabel: label, takeUnsaved } = useDevelopStore.getState();
    const photos: Recipes = dirty ? takeUnsaved() : new Map();
    if (open === null || photos.size === 0) return Promise.resolve();
    const done = mutateAsync({ photos, open, label });
    running.current = done.catch(() => {});
    return done;
  }, [mutateAsync]);
  const save = useCallback(() => void saveNow().catch(() => {}), [saveNow]);
  const flush = useCallback(async () => {
    await running.current;
    await saveNow();
  }, [saveNow]);

  useEffect(() => onSaveEdits(flush), [flush]);

  useEffect(() => {
    let timer = 0;
    const unsubscribe = useDevelopStore.subscribe((now, before) => {
      // Không xét `dirty`: lưu lỗi thì chờ lần chỉnh sau, không thử lại mãi.
      if (now.recipe === before.recipe && now.companions === before.companions) return;
      window.clearTimeout(timer);
      // Lần trước còn đang ghi thì chờ: những gì chỉnh trong lúc đó gom lại thành một lần lưu.
      const saveWhenIdle = () => void running.current.then(save);
      if (now.dirty) timer = window.setTimeout(saveWhenIdle, AUTOSAVE_MS);
    });
    return () => {
      window.clearTimeout(timer);
      unsubscribe();
    };
  }, [save]);

  // Chuyển ảnh hoặc rời màn: lưu ngay. Hàm dọn chạy trước khi ảnh mới được nạp vào store ở dưới.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `photoId` đổi là lúc phải lưu
  useEffect(() => save, [photoId, save]);
  useEffect(() => () => useDevelopStore.getState().release(), []);

  useEffect(() => {
    const { photoId: open, recipe, dirty, openCompanion, hydrate } = useDevelopStore.getState();
    // Ảnh đi cùng thì store đã có recipe, có khi mới hơn bản đã lưu.
    if ((open !== photoId && openCompanion(photoId)) || !isSuccess) return;
    const stored = data?.recipe ?? defaultRecipe();
    if (open === photoId) {
      // Đang chỉnh dở, hoặc bản vừa đọc có thể cũ hơn bản đang ghi: giữ nguyên store. Ghi xong thì recipe được đọc lại.
      const writing = qc.isMutating({
        mutationKey: developKeys.saving(),
        predicate: ({ state }) => (state.variables as SaveRequest).photos.has(photoId),
      });
      if (dirty || writing > 0 || deepEqual(stored, recipe)) return;
    }
    hydrate(photoId, stored);
  }, [photoId, isSuccess, data, qc]);

  return { error, saving, save, flush };
}

/** Chỉ những truy vấn của các ảnh này; id ảnh đứng thứ ba trong khoá ({@link developKeys}). */
const isOf =
  (photos: Recipes) =>
  ({ queryKey }: Query) =>
    photos.has(queryKey[2] as number);
