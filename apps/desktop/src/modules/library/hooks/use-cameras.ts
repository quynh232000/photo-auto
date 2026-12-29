/**
 * @module modules/library/hooks/use-cameras
 * Hook React Query cho các thân máy trong dự án và việc chỉnh lệch giờ.
 */
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { listCameras, setCameraClocks } from "../api/cameras.api";
import { libraryKeys } from "../api/library.keys";

/** Các thân máy của dự án đang mở. Nằm dưới khoá lưới ảnh nên tự làm mới khi nhập thêm ảnh. */
export function useCameras() {
  return useQuery({ queryKey: libraryKeys.cameras(), queryFn: listCameras });
}

/** Lưu độ lệch giờ. Thứ tự ảnh đổi ở mọi màn (Thư viện, Cảnh, Soát lỗi) nên làm mới tất cả. */
export function useSetCameraClocks() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: setCameraClocks,
    onSuccess: () => void qc.invalidateQueries(),
  });
}
