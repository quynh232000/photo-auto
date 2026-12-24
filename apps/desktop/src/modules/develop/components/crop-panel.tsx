/**
 * @module modules/develop/components/crop-panel
 * Mục "Cắt & Xoay" ở panel phải của Develop.
 *
 * - Khi đóng công cụ: nút mở (`R`) và tóm tắt vùng cắt hiện tại (kích thước xuất, tỉ lệ, góc).
 * - Khi mở: chọn tỉ lệ (Tự do, Gốc, 1:1, 5:4, 4:3, 3:2, 7:5, 16:9) và đảo dọc/ngang (`X`),
 *   thanh Căn thẳng ±45°, xoay 90° trái/phải, lưới hướng dẫn (`O`), kích thước file xuất,
 *   Đặt lại / Huỷ (`Esc`) / Xong (`Enter`).
 *
 * Thao tác trực tiếp trên ảnh nằm ở {@link CropOverlay}.
 */
import type { CropRect } from "@photo-auto/gl-pipeline";
import { useRef } from "react";
import { SliderRow } from "@/core/ui";
import {
  ASPECTS,
  applyRatio,
  boxToCrop,
  cropToBox,
  fullCrop,
  lockedRatio,
  MAX_STRAIGHTEN,
  quarterOf,
  quarterTurn,
  ratioLabel,
  rotateCrop,
  type Size,
  swapOrientation,
} from "../lib/crop-geometry";
import { type CropGuide, useDevelopStore } from "../store/develop.store";
import { CollapsibleSection } from "./collapsible-section";

/** Thuộc tính của {@link CropPanel}. */
export interface CropPanelProps {
  /** Kích thước ảnh làm việc (px, đã xoay theo EXIF); `null` khi chưa tải. */
  size: Size | null;
  /** Kích thước ảnh gốc cùng hướng (px), để hiện kích thước file xuất. */
  sourceSize: Size | null;
}

/** Nhãn lưới hướng dẫn. */
const GUIDE_LABELS: Record<CropGuide, string> = {
  thirds: "Một phần ba",
  grid: "Lưới",
  golden: "Tỉ lệ vàng",
  diagonal: "Đường chéo",
  none: "Không",
};

/** Kích thước file xuất và mô tả ngắn của một vùng cắt. */
function describe(crop: CropRect, source: Size): { w: number; h: number; text: string } {
  const w = Math.max(1, Math.round(crop.w * source.width));
  const h = Math.max(1, Math.round(crop.h * source.height));
  const parts = [`${w} × ${h} px`, ratioLabel(w, h)];
  if (Math.abs(crop.angle) > 0.05) {
    parts.push(`${crop.angle > 0 ? "+" : ""}${crop.angle.toFixed(1)}°`);
  }
  return { w, h, text: parts.join(" · ") };
}

/** Mục Cắt & Xoay của panel phải. */
export function CropPanel({ size, sourceSize }: CropPanelProps) {
  const recipe = useDevelopStore((s) => s.recipe);
  const cropMode = useDevelopStore((s) => s.cropMode);
  const aspect = useDevelopStore((s) => s.cropAspect);
  const guide = useDevelopStore((s) => s.cropGuide);
  const updateRecipe = useDevelopStore((s) => s.updateRecipe);
  const enterCrop = useDevelopStore((s) => s.enterCrop);
  const finishCrop = useDevelopStore((s) => s.finishCrop);
  const cancelCrop = useDevelopStore((s) => s.cancelCrop);
  const setCropAspect = useDevelopStore((s) => s.setCropAspect);
  const cycleCropGuide = useDevelopStore((s) => s.cycleCropGuide);

  /** Vùng cắt lúc bắt đầu kéo thanh Căn thẳng (để khung nở lại khi xoay về). */
  const straightenBase = useRef<CropRect | null>(null);
  /** Thay đổi kế tiếp của thanh Căn thẳng mở đầu một thao tác mới, nên phải ghi mốc Undo. */
  const commitNext = useRef(false);

  const crop = recipe.crop ?? fullCrop();
  const source = sourceSize ?? size;
  const info = source ? describe(crop, source) : null;
  const quarter = quarterOf(crop.angle);
  const fine = crop.angle - quarter * 90;

  const setCrop = (next: CropRect | null, label: string, commit = true) =>
    updateRecipe((p) => ({ ...p, crop: next }), label, commit);

  const chooseAspect = (id: (typeof ASPECTS)[number]["id"]) => {
    setCropAspect(id);
    if (!size) return;
    const box = cropToBox(crop, size);
    const ratio = lockedRatio(id, box, size);
    if (ratio === null) return;
    const next = applyRatio(box, crop.angle, size, ratio);
    setCrop(boxToCrop(next, crop.angle, size), `Tỉ lệ ${id}`);
  };

  const swap = () => {
    if (!size) return;
    const next = swapOrientation(cropToBox(crop, size), crop.angle, size);
    setCrop(boxToCrop(next, crop.angle, size), "Đảo hướng khung cắt");
  };

  return (
    <CollapsibleSection
      title="Cắt & Xoay"
      modified={recipe.crop !== null}
      onReset={() => setCrop(null, "Bỏ cắt")}
    >
      {!cropMode ? (
        <div className="flex flex-col gap-2">
          <button
            type="button"
            disabled={!size}
            onClick={enterCrop}
            className="flex items-center justify-center gap-2 rounded-md border border-neutral-700/70 bg-neutral-800/70 py-1.5 text-[13px] text-neutral-200 transition-colors hover:border-neutral-600 hover:bg-neutral-700/70 disabled:opacity-40"
          >
            <CropIcon />
            Cắt & xoay ảnh
            <kbd className="rounded bg-black/40 px-1 text-[11px] text-neutral-400 tabular-nums">
              R
            </kbd>
          </button>
          <p className="text-center text-[12px] text-neutral-500 tabular-nums">
            {recipe.crop && info ? info.text : "Chưa cắt"}
          </p>
        </div>
      ) : (
        <div className="flex flex-col gap-3">
          {/* Tỉ lệ */}
          <div>
            <div className="mb-1.5 flex items-center justify-between">
              <span className="text-[12px] text-neutral-400">Tỉ lệ</span>
              <button
                type="button"
                onClick={swap}
                title="Đảo dọc ↔ ngang (X)"
                className="flex items-center gap-1 rounded px-1.5 py-0.5 text-[12px] text-neutral-400 hover:bg-neutral-800 hover:text-neutral-100"
              >
                <svg
                  className="h-3.5 w-3.5"
                  viewBox="0 0 16 16"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.4"
                  aria-hidden="true"
                >
                  <rect x="2" y="5" width="8" height="6" rx="0.8" />
                  <rect x="9" y="2" width="5" height="9" rx="0.8" strokeDasharray="1.6 1.4" />
                </svg>
                Đảo hướng
              </button>
            </div>
            <div className="grid grid-cols-4 gap-1">
              {ASPECTS.map((a) => (
                <button
                  key={a.id}
                  type="button"
                  onClick={() => chooseAspect(a.id)}
                  className={`rounded px-1 py-1 text-[12px] transition-colors ${
                    aspect === a.id
                      ? "bg-lamp-600/25 text-lamp-200 ring-lamp-500/50 ring-1"
                      : "bg-neutral-800/80 text-neutral-400 hover:bg-neutral-700 hover:text-neutral-100"
                  }`}
                >
                  {a.label}
                </button>
              ))}
            </div>
          </div>

          {/* Căn thẳng */}
          <SliderRow
            label="Căn thẳng"
            value={fine}
            min={-MAX_STRAIGHTEN}
            max={MAX_STRAIGHTEN}
            step={0.1}
            display={`${fine > 0 ? "+" : ""}${fine.toFixed(1)}°`}
            onCommitStart={() => {
              straightenBase.current = crop;
              commitNext.current = true;
            }}
            onChange={(v) => {
              if (!size) return;
              const base = straightenBase.current ?? crop;
              setCrop(
                rotateCrop(base, quarter * 90 + v, size),
                `Căn thẳng ${v.toFixed(1)}°`,
                commitNext.current,
              );
              commitNext.current = false;
            }}
            onReset={() => size && setCrop(rotateCrop(crop, quarter * 90, size), "Bỏ căn thẳng")}
          />

          {/* Xoay 90° + lưới */}
          <div className="flex items-center gap-1.5">
            <IconBtn
              title="Xoay trái 90°"
              onClick={() => size && setCrop(quarterTurn(crop, -1, size), "Xoay trái 90°")}
            >
              <path d="M3 7V3.5M3 3.5h3.5M3 3.5A5.5 5.5 0 1 1 2.6 9" />
            </IconBtn>
            <IconBtn
              title="Xoay phải 90°"
              onClick={() => size && setCrop(quarterTurn(crop, 1, size), "Xoay phải 90°")}
            >
              <path d="M13 7V3.5M13 3.5H9.5M13 3.5A5.5 5.5 0 1 0 13.4 9" />
            </IconBtn>
            <div className="flex-1" />
            <button
              type="button"
              onClick={cycleCropGuide}
              title="Đổi lưới hướng dẫn (O)"
              className="flex items-center gap-1.5 rounded px-2 py-1 text-[12px] text-neutral-400 hover:bg-neutral-800 hover:text-neutral-100"
            >
              <svg
                className="h-3.5 w-3.5"
                viewBox="0 0 16 16"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.2"
                aria-hidden="true"
              >
                <rect x="2" y="2" width="12" height="12" />
                <path d="M6 2v12M10 2v12M2 6h12M2 10h12" opacity="0.7" />
              </svg>
              {GUIDE_LABELS[guide]}
            </button>
          </div>

          {info && (
            <div className="rounded-md bg-black/25 px-2.5 py-1.5 text-center text-[12px] text-neutral-300 tabular-nums">
              {info.text}
            </div>
          )}

          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => setCrop(null, "Đặt lại vùng cắt")}
              className="rounded px-2 py-1 text-[12.5px] text-neutral-400 hover:bg-neutral-800 hover:text-neutral-100"
            >
              Đặt lại
            </button>
            <div className="flex-1" />
            <button
              type="button"
              onClick={cancelCrop}
              title="Huỷ thay đổi (Esc)"
              className="rounded-md px-3 py-1 text-[12.5px] text-neutral-300 hover:bg-neutral-800"
            >
              Huỷ
            </button>
            <button
              type="button"
              onClick={finishCrop}
              title="Áp vùng cắt (Enter)"
              className="bg-lamp-400 hover:bg-lamp-300 rounded-md px-3.5 py-1 text-[12.5px] font-medium text-neutral-950"
            >
              Xong
            </button>
          </div>
          <p className="text-[11px] leading-relaxed text-neutral-500">
            Kéo góc/cạnh để đổi cỡ (Shift giữ tỉ lệ, Alt quanh tâm), kéo trong khung để di chuyển,
            kéo ngoài khung để xoay. Mũi tên dịch khung (Shift ×10).
          </p>
        </div>
      )}
    </CollapsibleSection>
  );
}

/** Biểu tượng công cụ Cắt. */
function CropIcon() {
  return (
    <svg
      className="h-3.5 w-3.5"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      aria-hidden="true"
    >
      <path d="M4 1.5V12h10.5M1.5 4H12v10.5" />
    </svg>
  );
}

/** Nút biểu tượng vuông nhỏ (SVG 16×16 trong `children`). */
function IconBtn({
  title,
  onClick,
  children,
}: {
  title: string;
  onClick: () => void;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      title={title}
      onClick={onClick}
      className="flex h-7 w-8 items-center justify-center rounded-md bg-neutral-800/80 text-neutral-300 transition-colors hover:bg-neutral-700 hover:text-white"
    >
      <svg
        className="h-4 w-4"
        viewBox="0 0 16 16"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
      >
        {children}
      </svg>
    </button>
  );
}
