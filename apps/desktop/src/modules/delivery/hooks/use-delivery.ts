/**
 * @module modules/delivery/hooks/use-delivery
 * Hook React Query của màn Soát lỗi: đọc kết quả và các thao tác trên từng mục.
 */
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  checkDelivery,
  getOpenProject,
  ignoreFinding,
  listCollections,
  restoreIgnored,
} from "../api/delivery.api";
import { deliveryKeys } from "../api/delivery.keys";
import type { DeliveryTarget } from "../types";

/** Dự án đang mở. */
export function useOpenProject() {
  return useQuery({ queryKey: deliveryKeys.project(), queryFn: getOpenProject });
}

/** Các bộ sưu tập của dự án. */
export function useCollections() {
  return useQuery({ queryKey: deliveryKeys.collections(), queryFn: listCollections });
}

/** Kết quả soát bộ ảnh `target`. Tự soát lại mỗi lần vào màn, vì ảnh có thể vừa được sửa ở màn khác. */
export function useReport(root: string, target: DeliveryTarget) {
  return useQuery({
    queryKey: deliveryKeys.report(root, target),
    queryFn: () => checkDelivery(target),
  });
}

/** Các thao tác ghi của màn; xong thì soát lại. */
export function useDeliveryActions() {
  const qc = useQueryClient();
  const recheck = () => qc.invalidateQueries({ queryKey: deliveryKeys.reports() });
  /** Đánh dấu "cố ý". */
  const ignore = useMutation({ mutationFn: ignoreFinding, onSuccess: recheck });
  /** Báo lại các mục đã đánh dấu "cố ý". */
  const restore = useMutation({ mutationFn: restoreIgnored, onSuccess: recheck });
  /** Chạy một thay đổi trên bộ giao (bỏ ảnh, thêm ảnh, hoàn tác). */
  const change = useMutation({
    mutationFn: (run: () => Promise<unknown>) => run(),
    onSuccess: recheck,
  });
  return { ignore, restore, change };
}
