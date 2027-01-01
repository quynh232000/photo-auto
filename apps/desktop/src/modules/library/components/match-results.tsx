/**
 * @module modules/library/components/match-results
 * Phần hiện kết quả dùng chung khi tìm ảnh khách chọn, theo mã hoặc theo ảnh: nhóm kết quả và dãy ảnh bấm để chọn.
 */
import type { ReactNode } from "react";
import { paAssetUrl } from "@/core/ipc";
import { basename } from "../lib/format";
import type { Photo } from "../types";

/** Thuộc tính của {@link Group}. */
export interface GroupProps {
  /** Tiêu đề kèm số lượng. */
  title: string;
  /** Lớp màu chữ của tiêu đề. */
  tone: string;
  /** Giải thích ngắn. */
  hint?: string | undefined;
  /** Nội dung nhóm. */
  children: ReactNode;
}

/** Một nhóm kết quả. */
export function Group({ title, tone, hint, children }: GroupProps) {
  return (
    <section>
      <h3 className={`font-medium ${tone}`}>{title}</h3>
      {hint ? <p className="mt-0.5 text-[12px] text-neutral-500">{hint}</p> : null}
      <div className="mt-2">{children}</div>
    </section>
  );
}

/** Lớp của nút chọn ảnh theo trạng thái chọn. */
export const pickClass = (on: boolean) =>
  `overflow-hidden rounded-md text-left transition-colors ${
    on ? "ring-lamp-400 bg-neutral-700 ring-2" : "bg-raised opacity-60 hover:opacity-100"
  }`;

/** Thuộc tính của {@link Thumbs}. */
export interface ThumbsProps {
  /** Ảnh cần hiện. */
  photos: Photo[];
  /** Id các ảnh đang chọn. */
  picked: ReadonlySet<number>;
  /** Chọn hoặc bỏ chọn một ảnh. */
  onToggle: (id: number) => void;
}

/** Dãy ảnh nhỏ bấm để chọn hoặc bỏ. */
export function Thumbs({ photos, picked, onToggle }: ThumbsProps) {
  return (
    <div className="grid grid-cols-[repeat(auto-fill,minmax(112px,1fr))] gap-2 p-0.5">
      {photos.map((p) => (
        <button
          key={p.id}
          type="button"
          aria-pressed={picked.has(p.id)}
          title={p.sourcePath}
          onClick={() => onToggle(p.id)}
          className={pickClass(picked.has(p.id))}
        >
          <img
            src={paAssetUrl("thumbs", p.fileHash)}
            alt=""
            loading="lazy"
            decoding="async"
            draggable={false}
            className="bg-well h-20 w-full object-contain"
          />
          <span className="block truncate px-1.5 py-1 text-[12px] text-neutral-200">
            {basename(p.sourcePath)}
          </span>
        </button>
      ))}
    </div>
  );
}
