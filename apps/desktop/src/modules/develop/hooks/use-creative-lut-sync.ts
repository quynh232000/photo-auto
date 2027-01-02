/**
 * @module modules/develop/hooks/use-creative-lut-sync
 * Giữ LUT sáng tạo trên GPU khớp với `recipe.lut_ref.hash`: mở ảnh, áp preset, dán recipe,
 * hoàn tác/làm lại hay nạp lịch sử đều đổi `lut_ref`, hook tự đọc LUT tương ứng trong kho của
 * dự án (`lutQuery` của `modules/edited-photo`). Kết quả cache trong React Query theo hash nên mỗi LUT chỉ đọc một lần.
 */
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { type CreativeLut, lutQuery, recipeKeys } from "@/modules/edited-photo";
import { useDevelopStore } from "../store/develop.store";

/**
 * Trả hàm ghi sẵn một LUT vừa chọn vào cache React Query, để hoàn tác/làm lại qua lại giữa các
 * LUT không phải đọc lại từ đĩa.
 */
export function useSeedLutCache(): (lut: CreativeLut) => void {
  const qc = useQueryClient();
  return (lut) => qc.setQueryData(recipeKeys.lut(lut.hash), lut);
}

/**
 * Đồng bộ `creativeLut` (store Develop) với `recipe.lut_ref.hash`. Gọi một lần ở gốc màn Develop.
 * Lỗi (LUT không có trong dự án, recipe cũ dạng `local:<tên>`) ghi vào `creativeLutError` và bỏ LUT
 * khỏi GPU, để preview không hiển thị màu khác với file xuất.
 */
export function useCreativeLutSync(): void {
  const hash = useDevelopStore((s) => s.recipe.lut_ref?.hash ?? null);
  const name = useDevelopStore((s) => s.recipe.lut_ref?.name ?? "");
  const loadedHash = useDevelopStore((s) => s.creativeLut?.hash ?? null);
  const setCreativeLut = useDevelopStore((s) => s.setCreativeLut);
  const setCreativeLutError = useDevelopStore((s) => s.setCreativeLutError);

  const query = useQuery({
    ...lutQuery({ hash: hash ?? "", name }),
    enabled: hash !== null && hash !== loadedHash,
  });

  useEffect(() => {
    if (hash === null) {
      if (loadedHash !== null) setCreativeLut(null);
      setCreativeLutError(null);
      return;
    }
    if (hash === loadedHash) {
      setCreativeLutError(null);
      return;
    }
    if (query.data && query.data.hash === hash) {
      setCreativeLut(query.data);
      setCreativeLutError(null);
    } else if (query.error) {
      setCreativeLut(null);
      setCreativeLutError({ hash, message: query.error.message });
    }
  }, [hash, loadedHash, query.data, query.error, setCreativeLut, setCreativeLutError]);
}
