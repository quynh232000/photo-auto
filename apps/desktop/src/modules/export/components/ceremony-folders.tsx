/**
 * @module modules/export/components/ceremony-folders
 * Xem trước các thư mục con khi xuất chia theo phần lễ: tên thư mục, số ảnh, và lời nhắc khi còn ảnh chưa đặt phần lễ.
 */
import type { CeremonyFolder } from "../types";

/** Thuộc tính của {@link CeremonyFolders}. */
export interface CeremonyFoldersProps {
  /** Các thư mục sẽ có; `undefined` khi đang đọc hoặc đọc lỗi. */
  folders: CeremonyFolder[] | undefined;
  /** Lỗi khi đọc danh sách, `null` nếu không có. */
  error: unknown;
}

/** Danh sách thư mục con sẽ được tạo, mỗi dòng một thư mục. */
export function CeremonyFolders({ folders, error }: CeremonyFoldersProps) {
  if (error) {
    return (
      <p className="mt-2 pl-6 text-[12px] text-red-400">
        Không xem trước được thư mục: {error instanceof Error ? error.message : String(error)}
      </p>
    );
  }
  if (!folders) return null;
  const unassigned = folders.find((f) => f.unassigned);
  return (
    <div className="mt-2 pl-6 text-[12px]">
      {unassigned ? (
        <p className="mb-1.5 text-amber-400/90">
          {folders.length === 1 ? "Chưa ảnh nào" : `${unassigned.photos} ảnh chưa`} được đặt phần
          lễ. Đặt ở màn Cảnh, mục Phần lễ.
        </p>
      ) : null}
      <ul className="bg-well max-h-40 overflow-y-auto rounded-md px-2.5 py-1.5">
        {folders.map((f) => (
          <li key={f.name} className="flex justify-between gap-3 py-0.5">
            <span className={`truncate ${f.unassigned ? "text-neutral-500" : "text-neutral-300"}`}>
              {f.name}
            </span>
            <span className="shrink-0 text-neutral-500 tabular-nums">{f.photos} ảnh</span>
          </li>
        ))}
      </ul>
    </div>
  );
}
