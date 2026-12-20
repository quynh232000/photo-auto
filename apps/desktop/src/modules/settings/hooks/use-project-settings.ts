/**
 * @module modules/settings/hooks/use-project-settings
 * Hook đọc và sửa thiết lập dự án đang mở (React Query).
 */
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { projectSettingsQuery, setProjectSettings } from "../api/project-settings";
import { settingsKeys } from "../api/settings.keys";
import type { ProjectSettings } from "../types";

/** Trạng thái query thiết lập dự án (`error` khi chưa mở dự án). */
export function useProjectSettings() {
  return useQuery(projectSettingsQuery());
}

/** Mutation sửa một phần thiết lập; ghi kết quả trả về thẳng vào cache. */
export function useUpdateProjectSettings() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (patch: Partial<ProjectSettings>) => setProjectSettings(patch),
    onSuccess: (next) => qc.setQueryData(settingsKeys.projectSettings(), next),
  });
}
