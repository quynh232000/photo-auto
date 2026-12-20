/**
 * @module modules/settings/components/internal/info-row
 * Một dòng nhãn–giá trị trong bảng thông tin. Riêng tư trong module.
 */

/** Thuộc tính của {@link InfoRow}. */
interface InfoRowProps {
  /** Nhãn bên trái. */
  label: string;
  /** Giá trị bên phải. */
  value: string;
}

/** Dòng nhãn–giá trị. */
export function InfoRow({ label, value }: InfoRowProps) {
  return (
    <div className="flex justify-between gap-8 py-1.5">
      <dt className="text-neutral-400">{label}</dt>
      <dd className="tabular-nums">{value}</dd>
    </div>
  );
}
