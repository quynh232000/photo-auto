/**
 * @module modules/develop/components/develop-filmstrip
 * Filmstrip dưới cùng của Develop: nơi duy nhất để chuyển ảnh khi đang chỉnh.
 * Bên trái là nút ảnh trước/sau (phím ← →) và vị trí; giữa là dải thumbnail
 * (giữ tỉ lệ ảnh, có cờ, sao, nhãn màu); bên phải là bộ lọc nhanh Tất cả / Pick / Có sao.
 */
import { memo, useEffect, useRef } from "react";
import { paAssetUrl } from "@/core/ipc";
import type { DevelopPhotoListItem } from "../types";

/** Bộ lọc nhanh của filmstrip. */
export type FilmstripFilter = "all" | "pick" | "rated";

/** Thuộc tính của {@link DevelopFilmstrip}. */
export interface DevelopFilmstripProps {
  /** ID ảnh đang chỉnh. */
  currentPhotoId: number;
  /** Ảnh hiển thị (đã lọc). */
  photos: DevelopPhotoListItem[];
  /** Tổng số ảnh trong dự án (chưa lọc). */
  totalCount: number;
  /** Bộ lọc đang chọn. */
  filter: FilmstripFilter;
  /** Đổi bộ lọc. */
  onFilterChange: (filter: FilmstripFilter) => void;
  /** Chọn ảnh khác. */
  onSelectPhoto: (id: number) => void;
  /** Sang ảnh trước (`-1`) hoặc ảnh sau (`1`). */
  onStep: (dir: -1 | 1) => void;
}

const FILTERS: ReadonlyArray<{ value: FilmstripFilter; label: string; title: string }> = [
  { value: "all", label: "Tất cả", title: "Mọi ảnh trong dự án" },
  { value: "pick", label: "Pick", title: "Chỉ ảnh đã Pick" },
  { value: "rated", label: "★", title: "Chỉ ảnh có từ 1 sao" },
];

const LABEL_COLORS: Record<string, string> = {
  red: "bg-red-500",
  yellow: "bg-yellow-400",
  green: "bg-emerald-500",
  blue: "bg-blue-500",
  purple: "bg-purple-500",
};

/** Trích tên file từ đường dẫn. */
function basename(path: string): string {
  const idx = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return idx >= 0 ? path.slice(idx + 1) : path;
}

/** Một ô thumbnail trong filmstrip (memo để không vẽ lại cả dải khi đổi ảnh). */
const FilmstripThumb = memo(function FilmstripThumb({
  photo,
  index,
  isCurrent,
  onSelect,
}: {
  photo: DevelopPhotoListItem;
  index: number;
  isCurrent: boolean;
  onSelect: (id: number) => void;
}) {
  const ref = useRef<HTMLButtonElement>(null);
  const labelClass = LABEL_COLORS[photo.colorLabel];

  useEffect(() => {
    if (isCurrent) ref.current?.scrollIntoView({ block: "nearest", inline: "center" });
  }, [isCurrent]);

  return (
    <button
      ref={ref}
      type="button"
      onClick={() => onSelect(photo.id)}
      title={basename(photo.sourcePath)}
      className={`group relative flex h-full w-[92px] shrink-0 flex-col overflow-hidden rounded-sm border transition-colors ${
        isCurrent
          ? "border-neutral-300 bg-[#3a3a40]"
          : "border-transparent bg-[#26262b] hover:bg-[#303035]"
      } ${photo.flag === "reject" ? "opacity-40" : ""}`}
    >
      <div className="flex h-3.5 items-center justify-between px-1 text-[8.5px] leading-none">
        <span className={isCurrent ? "text-neutral-300" : "text-neutral-600"}>{index + 1}</span>
        {photo.flag === "pick" && <span className="text-emerald-400">⚑</span>}
        {photo.flag === "reject" && <span className="text-red-400">✕</span>}
      </div>
      <div className="flex min-h-0 flex-1 items-center justify-center px-1">
        <img
          src={paAssetUrl("thumbs", photo.fileHash)}
          alt=""
          loading="lazy"
          draggable={false}
          className={`max-h-full max-w-full object-contain transition-[filter] ${
            isCurrent ? "" : "brightness-[.8] group-hover:brightness-100"
          }`}
        />
      </div>
      <div className="flex h-3.5 items-center justify-center text-[8px] leading-none tracking-tighter text-neutral-400">
        {photo.rating > 0 ? "★".repeat(photo.rating) : ""}
      </div>
      {labelClass && <span className={`absolute right-0 bottom-0 left-0 h-[2px] ${labelClass}`} />}
    </button>
  );
});

/** Filmstrip điều hướng ảnh trong Develop. */
export const DevelopFilmstrip = memo(function DevelopFilmstrip({
  currentPhotoId,
  photos,
  totalCount,
  filter,
  onFilterChange,
  onSelectPhoto,
  onStep,
}: DevelopFilmstripProps) {
  const index = photos.findIndex((p) => p.id === currentPhotoId);
  const current = index >= 0 ? photos[index] : undefined;

  return (
    <div className="flex h-[104px] shrink-0 flex-col border-t border-black/50 bg-[#1b1b1f]">
      {/* Thanh thông tin trên dải ảnh */}
      <div className="flex h-6 shrink-0 items-center gap-2 border-b border-neutral-800/60 px-2 text-[10.5px]">
        <NavBtn title="Ảnh trước (←)" disabled={index <= 0} onClick={() => onStep(-1)}>
          <path d="M10 3L5 8l5 5" />
        </NavBtn>
        <NavBtn
          title="Ảnh sau (→)"
          disabled={index < 0 || index >= photos.length - 1}
          onClick={() => onStep(1)}
        >
          <path d="M6 3l5 5-5 5" />
        </NavBtn>
        <span className="text-neutral-400">
          {filter === "all" ? "Tất cả ảnh" : filter === "pick" ? "Ảnh đã Pick" : "Ảnh có sao"}
          <span className="text-neutral-600">
            {" "}
            · {photos.length}
            {filter !== "all" ? ` / ${totalCount}` : ""} ảnh
          </span>
        </span>
        {current && (
          <span className="truncate text-neutral-500">
            / <span className="text-neutral-300">{basename(current.sourcePath)}</span>
          </span>
        )}

        <div className="flex-1" />

        <span className="text-neutral-600">Lọc</span>
        <div className="flex rounded bg-[#121215] p-px">
          {FILTERS.map((f) => (
            <button
              key={f.value}
              type="button"
              title={f.title}
              onClick={() => onFilterChange(f.value)}
              className={`rounded-[3px] px-2 py-px transition-colors ${
                filter === f.value
                  ? "bg-neutral-700/80 text-neutral-100"
                  : "text-neutral-500 hover:text-neutral-300"
              }`}
            >
              {f.label}
            </button>
          ))}
        </div>
      </div>

      {/* Dải thumbnail */}
      <div className="filmstrip-scroll flex min-h-0 flex-1 items-stretch gap-1 overflow-x-auto px-2 py-1.5">
        {photos.map((photo, i) => (
          <FilmstripThumb
            key={photo.id}
            photo={photo}
            index={i}
            isCurrent={photo.id === currentPhotoId}
            onSelect={onSelectPhoto}
          />
        ))}
        {photos.length === 0 && (
          <span className="self-center px-2 text-[10.5px] text-neutral-600">
            Không có ảnh nào khớp bộ lọc.
          </span>
        )}
      </div>
    </div>
  );
});

/** Nút ← → nhỏ. */
function NavBtn({
  children,
  title,
  disabled,
  onClick,
}: {
  children: React.ReactNode;
  title: string;
  disabled: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      title={title}
      disabled={disabled}
      onClick={onClick}
      className="flex h-5 w-5 items-center justify-center rounded text-neutral-400 transition-colors hover:bg-neutral-800 hover:text-neutral-100 disabled:opacity-25 disabled:hover:bg-transparent"
    >
      <svg
        className="h-3 w-3"
        viewBox="0 0 16 16"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
      >
        {children}
      </svg>
    </button>
  );
}
