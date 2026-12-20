/**
 * @module modules/settings/hooks/use-ai-status
 * Hook đọc trạng thái AI và khởi động lại AI (React Query).
 */
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { aiStatusQuery, restartAi } from "../api/ai-status";
import { settingsKeys } from "../api/settings.keys";

/** Trạng thái AI, tự làm mới khi trang đang mở. */
export function useAiStatus() {
  return useQuery(aiStatusQuery());
}

/** Mutation khởi động lại AI. */
export function useRestartAi() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: restartAi,
    onSuccess: () => qc.invalidateQueries({ queryKey: settingsKeys.aiStatus() }),
  });
}
