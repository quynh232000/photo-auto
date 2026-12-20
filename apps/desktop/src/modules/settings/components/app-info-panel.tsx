/**
 * @module modules/settings/components/app-info-panel
 * Khối "Thông tin ứng dụng": tên sản phẩm (từ brand), phiên bản, OS, kiến trúc, kiểu build.
 */
import { brand } from "@/core/config";
import { PanelCard } from "@/core/ui";
import { useAppInfo } from "../hooks/use-app-info";
import { InfoRow } from "./internal/info-row";

/** Hiển thị thông tin bản app đang chạy; lỗi IPC hiện thành dòng báo lỗi. */
export function AppInfoPanel() {
  const { data, isLoading, error } = useAppInfo();
  return (
    <PanelCard
      icon="info"
      title="Thông tin ứng dụng"
      description="Gửi kèm các dòng này khi báo lỗi."
    >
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
    </PanelCard>
  );
}
