/**
 * @module modules/library/components/photo-loupe
 * Chế độ xem lớn một ảnh (preview 2048 px qua `pa://`), kèm thanh EXIF và nút gắn
 * cờ/sao/nhãn nhanh. Mở bằng `Space` / `Enter` hoặc nhấp đúp trên lưới. Ảnh đã phân tích AI thì
 * hiện thêm khung mặt (bật/tắt được) và các số đo.
 */
import { useState } from "react";
import { paAssetUrl } from "@/core/ipc";
import { usePhotoAnalysis } from "../hooks/use-analysis";
import { useSetColorLabel, useSetFlag, useSetRating } from "../hooks/use-library";
import { basename, COLOR_LABELS, formatShutter } from "../lib/format";
import { useLibraryStore } from "../store/library.store";
import type { Photo } from "../types";
import { FaceOverlay } from "./face-overlay";

/** Thuộc tính của {@link PhotoLoupe}. */
export interface PhotoLoupeProps {
  /** Danh sách ảnh hiện tại để chuyển trước/sau. */
  photos: Photo[];
  /** Id ảnh đang mở xem lớn. */
  photoId: number;
}

/** Cửa sổ phủ toàn màn hình xem preview 2048 px của một ảnh. */
export function PhotoLoupe({ photos, photoId }: PhotoLoupeProps) {
  const setLoupePhotoId = useLibraryStore((s) => s.setLoupePhotoId);
  const selectSingle = useLibraryStore((s) => s.selectSingle);

  const setFlagMut = useSetFlag();
  const setRatingMut = useSetRating();
  const setLabelMut = useSetColorLabel();
  const [showFaces, setShowFaces] = useState(true);
  const analysis = usePhotoAnalysis(photoId).data;
  const faces = analysis?.faces ?? [];
  const quality = analysis?.quality;

  const index = photos.findIndex((p) => p.id === photoId);
  const photo = index >= 0 ? photos[index] : undefined;
  if (!photo) return null;

  const go = (delta: number) => {
    const next = photos[index + delta];
    if (!next) return;
    selectSingle(next.id);
    setLoupePhotoId(next.id);
  };

  const exifParts = [
    photo.cameraModel || photo.cameraMake,
    photo.lens,
    photo.focalMm ? `${Math.round(photo.focalMm)}mm` : null,
    photo.aperture ? `f/${Number(photo.aperture.toFixed(1))}` : null,
    formatShutter(photo.shutterS),
    photo.iso ? `ISO ${Math.round(photo.iso)}` : null,
    photo.width > 0 && photo.height > 0 ? `${photo.width}×${photo.height}` : null,
  ].filter(Boolean);

  return (
    <div className="fixed inset-0 z-50 flex flex-col bg-neutral-950/95">
      <header className="flex items-center justify-between border-b border-neutral-800 px-4 py-2.5 text-xs">
        <div className="flex items-center gap-3">
          <span className="font-medium text-neutral-100">{basename(photo.sourcePath)}</span>
          <span className="text-neutral-400">
            {index + 1} / {photos.length}
          </span>
        </div>
        <button
          type="button"
          onClick={() => setLoupePhotoId(null)}
          className="rounded border border-neutral-700 px-2.5 py-1 text-neutral-200 hover:bg-neutral-800"
        >
          Đóng (Esc)
        </button>
      </header>

      <div className="relative flex flex-1 items-center justify-center overflow-hidden p-4">
        <button
          type="button"
          disabled={index <= 0}
          onClick={() => go(-1)}
          aria-label="Ảnh trước"
          className="absolute left-4 z-10 rounded-full bg-neutral-900/80 px-3 py-2 text-sm text-neutral-200 hover:bg-neutral-800 disabled:opacity-25"
        >
          ←
        </button>

        {/* Khung cha co theo đúng kích thước ảnh để khung mặt đặt theo phần trăm. */}
        <div className="relative grid max-h-full max-w-full grid-rows-[minmax(0,1fr)]">
          <img
            src={paAssetUrl("previews", photo.fileHash)}
            alt={basename(photo.sourcePath)}
            className="block max-h-[calc(100vh-8rem)] max-w-full"
          />
          {showFaces && faces.length > 0 ? <FaceOverlay faces={faces} /> : null}
        </div>

        <button
          type="button"
          disabled={index >= photos.length - 1}
          onClick={() => go(1)}
          aria-label="Ảnh tiếp"
          className="absolute right-4 z-10 rounded-full bg-neutral-900/80 px-3 py-2 text-sm text-neutral-200 hover:bg-neutral-800 disabled:opacity-25"
        >
          →
        </button>
      </div>

      <footer className="flex flex-wrap items-center justify-between gap-3 border-t border-neutral-800 px-4 py-2.5 text-xs">
        <div className="flex items-center gap-3">
          <div className="flex items-center gap-1">
            <button
              type="button"
              onClick={() =>
                setFlagMut.mutate({
                  ids: [photo.id],
                  flag: photo.flag === "pick" ? "none" : "pick",
                })
              }
              className={`rounded px-2 py-1 ${
                photo.flag === "pick"
                  ? "bg-emerald-600 text-white"
                  : "border border-neutral-700 text-neutral-300 hover:bg-neutral-800"
              }`}
            >
              Pick (P)
            </button>
            <button
              type="button"
              onClick={() =>
                setFlagMut.mutate({
                  ids: [photo.id],
                  flag: photo.flag === "reject" ? "none" : "reject",
                })
              }
              className={`rounded px-2 py-1 ${
                photo.flag === "reject"
                  ? "bg-red-600 text-white"
                  : "border border-neutral-700 text-neutral-300 hover:bg-neutral-800"
              }`}
            >
              Reject (X)
            </button>
          </div>

          <div className="flex items-center gap-0.5">
            {[1, 2, 3, 4, 5].map((star) => (
              <button
                key={star}
                type="button"
                onClick={() =>
                  setRatingMut.mutate({
                    ids: [photo.id],
                    rating: photo.rating === star ? 0 : star,
                  })
                }
                className={`text-base leading-none ${
                  photo.rating >= star
                    ? "text-amber-400"
                    : "text-neutral-600 hover:text-neutral-400"
                }`}
              >
                ★
              </button>
            ))}
          </div>

          <div className="flex items-center gap-1.5">
            {COLOR_LABELS.map((c) => (
              <button
                key={c.value}
                type="button"
                title={c.label}
                onClick={() =>
                  setLabelMut.mutate({
                    ids: [photo.id],
                    label: photo.colorLabel === c.value ? "none" : c.value,
                  })
                }
                className={`h-3.5 w-3.5 rounded-full ${c.dotClass} ${
                  photo.colorLabel === c.value
                    ? "ring-2 ring-white ring-offset-1 ring-offset-neutral-950"
                    : "opacity-45 hover:opacity-100"
                }`}
              />
            ))}
          </div>
        </div>

        <div className="flex items-center gap-3 text-neutral-400">
          {quality ? (
            <span title="Số đo thô của AI, dùng để so các ảnh với nhau">
              Nét {Math.round(quality.sharpness)} · cháy {(quality.highlightClip * 100).toFixed(1)}%
              · đen {(quality.shadowClip * 100).toFixed(1)}%
            </span>
          ) : null}
          {faces.length > 0 ? (
            <button
              type="button"
              aria-pressed={showFaces}
              onClick={() => setShowFaces((v) => !v)}
              className={`rounded border px-2 py-1 ${
                showFaces
                  ? "border-sky-500 text-sky-300"
                  : "border-neutral-700 text-neutral-300 hover:bg-neutral-800"
              }`}
            >
              {faces.length} mặt
            </button>
          ) : null}
          <span>{exifParts.join(" · ") || "Không có EXIF"}</span>
        </div>
      </footer>
    </div>
  );
}
