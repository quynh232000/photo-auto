/**
 * @module modules/settings/hooks/use-app-info
 * Hook đọc thông tin bản app (React Query, cache vĩnh viễn trong phiên).
 */
import { useQuery } from "@tanstack/react-query";
import { appInfoQuery } from "../api/get-app-info";

/** Trả về trạng thái query `app_info` (`data`, `isLoading`, `error`…). */
export function useAppInfo() {
  return useQuery(appInfoQuery());
}
