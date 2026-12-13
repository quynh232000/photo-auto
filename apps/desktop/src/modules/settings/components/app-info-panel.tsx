/**
 * @module modules/settings/components/app-info-panel
 * Khối "Thông tin ứng dụng": tên sản phẩm (từ brand), phiên bản, OS, kiến trúc, kiểu build.
 */
import { brand } from "@/core/config";
import { useAppInfo } from "../hooks/use-app-info";
import { InfoRow } from "./internal/info-row";

/** Hiển thị thông tin bản app đang chạy; lỗi IPC hiện thành dòng báo lỗi. */
export function AppInfoPanel() {
  const { data, isLoading, error } = useAppInfo();
  return (
    <div className="max-w-md rounded-lg border border-neutral-800 p-4">
      <h2 className="mb-2 font-medium">Thông tin ứng dụng</h2>
      {isLoading ? <p className="text-neutral-400">Đang tải…</p> : null}
      {error ? <p className="text-red-400">{error.message}</p> : null}
      {data ? (
        <dl className="text-sm">
          <InfoRow label="Sản phẩm" value={brand.productName} />
          <InfoRow label="Phiên bản" value={data.version} />
          <InfoRow label="Hệ điều hành" value={`${data.os} (${data.arch})`} />
          <InfoRow label="Kiểu build" value={data.profile} />
        </dl>
      ) : null}
    </div>
  );
}
