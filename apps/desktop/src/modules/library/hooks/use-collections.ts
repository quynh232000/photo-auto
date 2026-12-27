/**
 * @module modules/library/hooks/use-collections
 * Hook React Query cho bộ sưu tập ảnh và tìm ảnh theo danh sách mã khách gửi.
 */
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  addToCollection,
  createCollection,
  deleteCollection,
  listCollections,
  matchCodes,
  removeFromCollection,
} from "../api/collections.api";
import { libraryKeys } from "../api/library.keys";

/** Các bộ sưu tập của dự án đang mở. */
export function useCollections() {
  return useQuery({ queryKey: libraryKeys.collections(), queryFn: listCollections });
}

/** Tìm ảnh theo danh sách mã. */
export function useMatchCodes() {
  return useMutation({ mutationFn: matchCodes });
}

/** Mutation làm đổi bộ sưu tập: xong thì làm mới danh sách bộ sưu tập và lưới ảnh. */
function useCollectionChange<TArgs, TResult>(mutationFn: (args: TArgs) => Promise<TResult>) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: () => {
      void qc.invalidateQueries({ queryKey: libraryKeys.collections() });
      void qc.invalidateQueries({ queryKey: libraryKeys.photosRoot() });
    },
  });
}

/** Nơi lưu ảnh: bộ sưu tập đã có, hoặc bộ mới tên `name`. */
export type CollectionTarget = { id: number } | { name: string };

/** Lưu ảnh vào bộ sưu tập đã có hoặc bộ mới; trả id bộ sưu tập. */
export function useSaveToCollection() {
  return useCollectionChange(
    async ({ target, ids }: { target: CollectionTarget; ids: number[] }): Promise<number> => {
      if ("name" in target) return createCollection(target.name, ids);
      await addToCollection(target.id, ids);
      return target.id;
    },
  );
}

/** Bỏ ảnh khỏi bộ sưu tập. */
export function useRemoveFromCollection() {
  return useCollectionChange(({ id, ids }: { id: number; ids: number[] }) =>
    removeFromCollection(id, ids),
  );
}

/** Xoá bộ sưu tập (ảnh giữ nguyên). */
export function useDeleteCollection() {
  return useCollectionChange(deleteCollection);
}
