/**
 * @module modules/develop/components/base-info
 * Nền màu của ảnh đang mở, đứng cạnh nhãn "Tông": cho biết Phơi sáng 0 đang ở đâu so với dữ liệu trong RAW
 * (05-pipeline-spec §2 bước 3), hoặc vì sao ảnh này không có nền đó.
 */
import { engineOf } from "@photo-auto/gl-pipeline";
import { useEngineStore } from "@/modules/engine";
import { useDevelopStore } from "../store/develop.store";
import type { DevelopPhoto } from "../types";

/** Thuộc tính của {@link BaseInfo}. */
export interface BaseInfoProps {
  /** Ảnh đang mở; `null` khi chưa đọc được danh sách ảnh. */
  photo: DevelopPhoto | null;
}

/** Nền phơi sáng của ảnh; ẩn khi chưa biết. Ảnh dùng nền cũ thì là nút mở lại lời mời chuyển nền. */
export function BaseInfo({ photo }: BaseInfoProps) {
  const outdated = useDevelopStore((s) => engineOf(s.recipe) === 1);
  const baselineEv = useDevelopStore(({ frame, photoId }) =>
    frame && frame.photoId === photoId ? frame.baselineEv : null,
  );
  const reopen = useEngineStore((s) => s.reopen);

  if (outdated) {
    return (
      <button
        type="button"
        onClick={reopen}
        title="Ảnh này còn dùng nền màu cũ, tối hơn JPEG của máy. Bấm để mở lại lời mời chuyển cả dự án sang nền mới."
        className="text-amber-400/90 underline decoration-dotted underline-offset-2 transition-colors hover:text-amber-300"
      >
        Nền màu cũ
      </button>
    );
  }
  if (photo?.decodeSupport === "preview_only") {
    return (
      <span title="Ảnh này không có RAW đọc được nên chỉnh trên JPEG của máy. Vùng cháy trắng và vùng tối kéo lại được ít hơn.">
        Chỉnh trên JPEG
      </span>
    );
  }
  if (baselineEv === null) return null;
  const ev = `${baselineEv < 0 ? "" : "+"}${baselineEv.toFixed(2)} EV`;
  return (
    <span
      title={`Dữ liệu RAW tối hơn ảnh JPEG mà máy hiện. App đã tự nâng ${ev} để Phơi sáng 0 sáng bằng JPEG của máy.`}
      className="tabular-nums"
    >
      Nền {ev}
    </span>
  );
}
