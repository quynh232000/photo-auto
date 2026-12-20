/**
 * @module modules/settings/components/project-settings-panel
 * Khối "Dự án" trong trang Cài đặt: thiết lập riêng của dự án đang mở. Hiện có công tắc tự ghi
 * sidecar `.pa.json` cạnh ảnh gốc mỗi lần lưu chỉnh sửa (ADR-04, mặc định tắt).
 */
import { useProjectSettings, useUpdateProjectSettings } from "../hooks/use-project-settings";

/** Khối thiết lập dự án; chưa mở dự án thì hiện lời nhắc thay vì công tắc. */
export function ProjectSettingsPanel() {
  const { data, isLoading, error } = useProjectSettings();
  const update = useUpdateProjectSettings();
  return (
    <div className="max-w-md rounded-lg border border-neutral-800 p-4">
      <h2 className="mb-2 font-medium">Dự án</h2>
      {isLoading ? <p className="text-neutral-400">Đang tải…</p> : null}
      {error ? (
        <p className="text-sm text-neutral-400">
          Mở một dự án ở Thư viện để chỉnh thiết lập dự án.
        </p>
      ) : null}
      {data ? (
        <label className="flex items-start gap-2.5 text-sm">
          <input
            type="checkbox"
            checked={data.sidecarAutoWrite}
            disabled={update.isPending}
            onChange={(e) => update.mutate({ sidecarAutoWrite: e.target.checked })}
            className="mt-0.5 accent-sky-500"
          />
          <span>
            Tự ghi file <span className="font-mono">.pa.json</span> cạnh ảnh gốc
            <span className="mt-0.5 block text-xs text-neutral-500">
              Mỗi lần lưu chỉnh sửa, ghi một bản sao công thức chỉnh vào thư mục ảnh gốc (không đụng
              file ảnh). Dùng để khôi phục khi mất dự án hoặc mở thư mục ảnh ở máy khác.
            </span>
          </span>
        </label>
      ) : null}
      {update.error ? <p className="mt-2 text-sm text-red-400">{update.error.message}</p> : null}
    </div>
  );
}
