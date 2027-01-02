/**
 * @module modules/edited-photo/hooks/use-photo-recipe
 * Recipe đã lưu của một ảnh.
 */
import type { EditRecipe } from "@photo-auto/gl-pipeline";
import { useQuery } from "@tanstack/react-query";
import { getRecipe } from "../api/recipe.api";
import { recipeKeys } from "../api/recipe.keys";

/**
 * Theo dõi recipe đã lưu của một ảnh.
 * @param photoId định danh ảnh
 * @returns `undefined` khi chưa đọc xong; `null` khi ảnh chưa có recipe, hoặc không đọc được
 */
export function usePhotoRecipe(photoId: number): EditRecipe | null | undefined {
  const { data, isPending } = useQuery({
    queryKey: recipeKeys.one(photoId),
    queryFn: () => getRecipe(photoId),
  });
  return isPending ? undefined : (data?.recipe ?? null);
}
