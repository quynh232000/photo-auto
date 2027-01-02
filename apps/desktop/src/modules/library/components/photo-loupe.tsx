/**
 * @module modules/library/components/photo-loupe
 * Chế độ xem lớn một ảnh theo đúng chỉnh sửa của nó (vẽ từ preview 2048 px), kèm thanh EXIF và nút gắn
 * cờ/sao/nhãn nhanh. Mở bằng `Space` / `Enter` hoặc nhấp đúp trên lưới; giữ nút hoặc phím Ảnh gốc để so. Ảnh đã phân
 * tích AI thì hiện thêm khung mặt (bật/tắt được) và các số đo; đã lọc tự động thì hiện điểm và lý do gợi ý.
 */
import { type ReactNode, useEffect, useState } from "react";
import { useNavigate } from "react-router";
import { useKeyHints } from "@/core/hotkeys";
import { Button, Icon, IconButton } from "@/core/ui";
import { explainParts, explainSuggestion, scorePoints, useScoreMap } from "@/modules/culling";
import { lookOf, type ShownPicture, undrawnParts, usePhotoRecipe } from "@/modules/edited-photo";
import { usePhotoAnalysis } from "../hooks/use-analysis";
import { boxInCrop } from "../lib/crop-box";
import { basename, formatShutter } from "../lib/format";
import { LIBRARY_COMMANDS } from "../lib/shortcuts";
import { useLibraryStore } from "../store/library.store";
import type { Photo } from "../types";
import { FaceOverlay } from "./face-overlay";
import { LoupeStage } from "./loupe-stage";
import { PhotoMarks } from "./photo-marks";

/** Thuộc tính của {@link PhotoLoupe}. */
export interface PhotoLoupeProps {
  /** Danh sách ảnh hiện tại để chuyển trước/sau. */
  photos: Photo[];
  /** Id ảnh đang mở xem lớn. */
  photoId: number;
}

/** Cửa sổ phủ toàn màn hình xem lớn một ảnh. */
export function PhotoLoupe({ photos, photoId }: PhotoLoupeProps) {
  const { hint } = useKeyHints();
  const setLoupePhotoId = useLibraryStore((s) => s.setLoupePhotoId);
  const selectSingle = useLibraryStore((s) => s.selectSingle);
  const setBurstReviewId = useLibraryStore((s) => s.setBurstReviewId);
  const showOriginal = useLibraryStore((s) => s.showOriginal);
  const navigate = useNavigate();

  const [showFaces, setShowFaces] = useState(true);
  const analysis = usePhotoAnalysis(photoId).data;
  const faces = analysis?.faces ?? [];
  const quality = analysis?.quality;
  const score = useScoreMap().get(photoId);
  const recipe = usePhotoRecipe(photoId) ?? null;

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

  const burstId = score?.burstId ?? null;
  const differs = lookOf(photo, recipe, "previews") !== null;
  const undrawn = recipe ? undrawnParts(photo, recipe) : [];

  /** Khung mặt, đặt lại theo vùng cắt khi đang hiện bản đã chỉnh. */
  const faceBoxes = (picture: ShownPicture): ReactNode => {
    if (!showFaces || faces.length === 0) return null;
    const crop = picture.original ? null : recipe?.crop;
    const placed = crop
      ? faces.map((f) => ({ ...f, bbox: boxInCrop(f.bbox, crop, picture) }))
      : faces;
    return <FaceOverlay faces={placed} />;
  };

  return (
    <div className="bg-canvas fixed inset-0 z-50 flex flex-col">
      <header className="bg-panel flex items-center gap-3 px-4 py-2">
        <h2 className="truncate text-base font-semibold text-neutral-50">
          {basename(photo.sourcePath)}
        </h2>
        <span className="shrink-0 text-[13px] text-neutral-400 tabular-nums">
          {index + 1} / {photos.length}
        </span>
        <span className="min-w-0 flex-1 truncate text-[13px] text-neutral-400">
          {exifParts.join(" · ") || "Không có thông số chụp"}
        </span>
        {undrawn.length > 0 ? (
          <span
            title="Mở Chỉnh màu để xem đủ. Ảnh xuất ra vẫn có đủ."
            className="min-w-0 truncate text-[13px] text-neutral-400"
          >
            Chưa hiện ở đây: {undrawn.join(", ")}
          </span>
        ) : null}
        <div className="flex items-center gap-1.5">
          {score && burstId !== null ? (
            <Button
              icon="stack"
              title={hint("Duyệt nhóm chụp liên tiếp", LIBRARY_COMMANDS.burst)}
              onClick={() => {
                setLoupePhotoId(null);
                setBurstReviewId(burstId);
              }}
            >
              Nhóm {score.burstSize} ảnh
            </Button>
          ) : null}
          <OriginalButton disabled={!differs} />
          <Button
            icon="sliders"
            title={hint("Chỉnh màu", LIBRARY_COMMANDS.develop)}
            onClick={() => {
              setLoupePhotoId(null);
              void navigate(`/develop/${photo.id}`);
            }}
          >
            Chỉnh màu
          </Button>
          <IconButton icon="close" label="Đóng (Esc)" onClick={() => setLoupePhotoId(null)} />
        </div>
      </header>

      <div className="relative flex min-h-0 flex-1 items-center justify-center overflow-hidden p-4">
        <LoupeArrow dir="left" disabled={index <= 0} onClick={() => go(-1)} />
        <LoupeStage photos={photos} photo={photo} original={showOriginal} overlay={faceBoxes} />
        <LoupeArrow dir="right" disabled={index >= photos.length - 1} onClick={() => go(1)} />
      </div>

      <footer className="bg-panel flex flex-wrap items-center justify-between gap-x-6 gap-y-2 px-4 py-2 text-[13px]">
        <PhotoMarks photos={[photo]} />
        <div className="flex items-center gap-4 text-neutral-400">
          {score ? (
            <span title={explainParts(score)} className="text-neutral-200">
              {scorePoints(score)} điểm · {explainSuggestion(score)}
            </span>
          ) : null}
          {quality ? (
            <span title="Số đo thô của AI, dùng để so các ảnh với nhau" className="tabular-nums">
              Nét {Math.round(quality.sharpness)} · cháy {percent(quality.highlightClip)} · bệt{" "}
              {percent(quality.shadowClip)}
            </span>
          ) : null}
          {faces.length > 0 ? (
            <button
              type="button"
              aria-pressed={showFaces}
              title={showFaces ? "Ẩn khung mặt" : "Hiện khung mặt"}
              onClick={() => setShowFaces((v) => !v)}
              className={`flex h-8 items-center gap-1.5 rounded-md px-2.5 transition-colors ${
                showFaces ? "bg-neutral-700 text-neutral-50" : "hover:bg-raised"
              }`}
            >
              <Icon name="face" />
              {faces.length} mặt
            </button>
          ) : null}
        </div>
      </footer>
    </div>
  );
}

/** Tỉ lệ 0..1 → phần trăm một số lẻ, dấu phẩy kiểu Việt. */
const percent = (ratio: number) =>
  `${(ratio * 100).toLocaleString("vi-VN", { maximumFractionDigits: 1 })}%`;

/** Nút phải giữ để xem ảnh gốc. */
function OriginalButton({ disabled }: { disabled: boolean }) {
  const { hint } = useKeyHints();
  const showOriginal = useLibraryStore((s) => s.showOriginal);
  const setShowOriginal = useLibraryStore((s) => s.setShowOriginal);
  // Đang giữ mà nút bị gỡ (`Esc`, sang Chỉnh màu) thì không nhận được lần thả chuột.
  useEffect(() => () => setShowOriginal(false), [setShowOriginal]);
  return (
    <Button
      icon="compare"
      aria-pressed={showOriginal}
      disabled={disabled}
      title={hint("Giữ để xem ảnh gốc", LIBRARY_COMMANDS.original)}
      className={showOriginal ? "bg-neutral-600" : ""}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        setShowOriginal(true);
      }}
      onLostPointerCapture={() => setShowOriginal(false)}
    >
      Ảnh gốc
    </Button>
  );
}

/** Nút chuyển ảnh ở mép trái/phải. */
function LoupeArrow({
  dir,
  disabled,
  onClick,
}: {
  dir: "left" | "right";
  disabled: boolean;
  onClick: () => void;
}) {
  const label = dir === "left" ? "Ảnh trước (←)" : "Ảnh sau (→)";
  return (
    <button
      type="button"
      title={label}
      aria-label={label}
      disabled={disabled}
      onClick={onClick}
      className={`hover:bg-raised absolute z-10 flex h-11 w-11 items-center justify-center rounded-full bg-black/60 text-neutral-200 transition-colors disabled:opacity-0 ${
        dir === "left" ? "left-4" : "right-4"
      }`}
    >
      <Icon name={dir} className="h-5 w-5" />
    </button>
  );
}
