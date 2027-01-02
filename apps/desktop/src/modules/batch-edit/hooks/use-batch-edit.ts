/**
 * @module modules/batch-edit/hooks/use-batch-edit
 * Hook React Query: áp chỉnh sửa hoặc preset cho nhiều ảnh, hoàn tác cả lượt, đọc các lượt gần nhất. Mọi lệnh ghi đều
 * lưu chỉnh sửa đang dở trước, và báo các màn đọc lại recipe sau khi xong.
 */
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import type { CopiedEdits } from "@/core/lib/recipe-clipboard";
import { recipesChanged, savePendingEdits } from "@/core/lib/recipe-sync";
import { applyEdits, applyPreset, listBatchEdits, undoBatchEdit } from "../api/batch-edit.api";
import { batchEditKeys } from "../api/batch-edit.keys";
import type { BatchEditReport, EditPart } from "../types";

/** Một lượt áp chỉnh sửa của một ảnh. */
export interface ApplyEditsRequest {
  /** Các ảnh nhận. */
  photoIds: readonly number[];
  /** Chỉnh sửa của ảnh nguồn. */
  source: CopiedEdits;
  /** Những phần mang theo. */
  parts: readonly EditPart[];
  /** Việc đang làm, ghi vào lịch sử của từng ảnh. */
  label: string;
  /** Chạy ngay sau khi ghi xong, trước khi các màn đọc lại recipe. */
  onWritten?: () => Promise<void>;
}

/** Một lệnh ghi recipe của nhiều ảnh. */
function useRecipeWrite<Request, Reply>(run: (request: Request) => Promise<Reply>) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: async (request: Request) => {
      await savePendingEdits();
      return run(request);
    },
    onSuccess: () => {
      recipesChanged(qc);
      void qc.invalidateQueries({ queryKey: batchEditKeys.all });
    },
  });
}

/** Áp các phần đã chọn của một ảnh cho nhiều ảnh. */
export const useApplyEdits = () =>
  useRecipeWrite(async ({ photoIds, source, parts, label, onWritten }: ApplyEditsRequest) => {
    const result = await applyEdits(photoIds, source, parts, label);
    await onWritten?.();
    return result;
  });

/** Áp một preset cho nhiều ảnh. */
export const useApplyPreset = () =>
  useRecipeWrite(({ photoIds, id }: { photoIds: readonly number[]; id: string }) =>
    applyPreset(photoIds, id),
  );

/** Hoàn tác một lượt áp. */
export const useUndoBatchEdit = () => useRecipeWrite(undoBatchEdit);

const NO_REPORTS: readonly BatchEditReport[] = [];

/** Các lượt áp gần nhất, mới nhất trước. Chưa mở dự án thì là danh sách rỗng. */
export const useBatchEdits = (): readonly BatchEditReport[] =>
  useQuery({ queryKey: batchEditKeys.reports(), queryFn: listBatchEdits }).data ?? NO_REPORTS;
