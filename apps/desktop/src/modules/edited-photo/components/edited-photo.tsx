/**
 * @module modules/edited-photo/components/edited-photo
 * Một ảnh theo đúng chỉnh sửa của nó. Recipe không làm đổi gì thì hiện thẳng JPEG của máy; có đổi, kể cả mới chỉ được
 * cân theo cảnh, thì vẽ lại theo recipe trên bộ vẽ chung của màn ({@link EditedPhotoProvider}).
 *
 * Không bao giờ chớp hình sai: chưa biết recipe thì để trống, và hình cũ ở lại tới khi hình mới sẵn sàng.
 */
import type { EditRecipe } from "@photo-auto/gl-pipeline";
import { memo, useEffect, useRef, useState } from "react";
import type { PictureSize, Tile, TileStatus } from "@/core/gl";
import { paAssetUrl } from "@/core/ipc";
import { usePhotoRecipe } from "../hooks/use-photo-recipe";
import { lookOf } from "../lib/look";
import type { LiveRecipes, PhotoSize, PhotoToDraw, ShownPicture } from "../types";
import { useTileRenderer } from "./edited-photo-provider";

/** Thuộc tính của {@link EditedPhoto}. Các đối tượng và hàm phải giữ nguyên tham chiếu giữa các lần dựng. */
export interface EditedPhotoProps {
  /** Ảnh cần vẽ. */
  photo: PhotoToDraw;
  /** Cỡ hình; mặc định là ảnh nhỏ. */
  size?: PhotoSize;
  /** Hiện JPEG của máy thay vì bản đã chỉnh, để so. */
  original?: boolean;
  /** Recipe đang chỉnh dở, nếu màn này có; thắng bản đã lưu. */
  live?: LiveRecipes;
  /** Tên ảnh cho trình đọc màn hình. */
  alt?: string;
  /** Lớp CSS thêm cho hình, vd. làm mờ ảnh bị loại. */
  className?: string;
  /** Hình vừa lên màn hình, hoặc vừa đổi giữa ảnh gốc và bản đã chỉnh. */
  onShown?: (picture: ShownPicture) => void;
}

/** Cỡ ô hoặc recipe đổi liên tục (kéo thanh trượt) thì vẽ lại nhiều nhất một lần trong khoảng này (ms). */
const REDRAW_MS = 80;

const PICTURE = "absolute inset-0 h-full w-full object-contain";

/** Ảnh đặt vừa khít và căn giữa trong khung chứa. Khung phải có cỡ xác định, và mỗi ảnh một `key` riêng. */
export const EditedPhoto = memo(function EditedPhoto({
  photo: { id, fileHash, decodeSupport },
  size = "thumbs",
  original = false,
  live,
  alt = "",
  className = "",
  onShown,
}: EditedPhotoProps) {
  const renderer = useTileRenderer(size);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const saved = usePhotoRecipe(id);
  const jpegUrl = paAssetUrl(size, fileHash);
  /** Recipe đang được vẽ; `null` khi ảnh trông như JPEG của máy. */
  const lookRef = useRef<EditRecipe | null>(null);
  /** Ảnh khác JPEG của máy; `undefined` khi chưa biết. */
  const [differs, setDiffers] = useState<boolean>();
  /** Hình của ảnh đã chỉnh trên canvas. */
  const [painted, setPainted] = useState<ShownPicture | null>(null);
  /** Đã có lúc phải hiện JPEG của máy. Từ đó giữ luôn thẻ `<img>`, để qua lại không phải tải lại. */
  const [usesJpeg, setUsesJpeg] = useState(false);
  const [jpeg, setJpeg] = useState<ShownPicture | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    let tile: Tile | null = null;
    let timer = 0;
    let last: { recipe: EditRecipe | null; width: number; height: number } | null = null;

    const show = (look: EditRecipe | null) => {
      // Canvas còn hình của lần chỉnh trước, đã bỏ: đợi vẽ xong hình mới.
      if (look && !lookRef.current) setPainted(null);
      lookRef.current = look;
      setDiffers(look !== null);
    };
    const onStatus = (status: TileStatus) => {
      if (status === "missing" || status === "failed") show(null);
    };
    const onPaint = ({ width, height }: PictureSize) => {
      // Lượt vẽ hẹn từ trước có thể xong sau khi ảnh đã trở về như gốc.
      if (!lookRef.current) return;
      setPainted((before) =>
        before?.width === width && before.height === height
          ? before
          : { width, height, original: false },
      );
    };

    const draw = () => {
      timer = 0;
      const recipe = live?.now(id) ?? saved;
      if (recipe === undefined) return;
      const ratio = window.devicePixelRatio;
      const width = Math.round(canvas.clientWidth * ratio);
      const height = Math.round(canvas.clientHeight * ratio);
      if (last?.recipe === recipe && last.width === width && last.height === height) return;
      last = { recipe, width, height };
      const look = lookOf({ decodeSupport }, recipe, size);
      show(look);
      if (!look || width === 0 || height === 0) return;
      tile ??= renderer.attach(canvas, { jpegUrl }, onStatus, onPaint);
      tile.draw(look, width, height);
    };
    const redrawSoon = () => {
      timer ||= window.setTimeout(draw, REDRAW_MS);
    };

    draw();
    const unsubscribe = live?.subscribe(redrawSoon);
    const observer = new ResizeObserver(redrawSoon);
    observer.observe(canvas);
    return () => {
      unsubscribe?.();
      observer.disconnect();
      window.clearTimeout(timer);
      tile?.detach();
    };
  }, [id, decodeSupport, size, saved, live, renderer, jpegUrl]);

  const wantsJpeg = original || differs === false;
  if (wantsJpeg && !usesJpeg) setUsesJpeg(true);
  const showsJpeg = jpeg !== null && (wantsJpeg || (differs === true && !painted));
  const shown = showsJpeg ? jpeg : painted;
  useEffect(() => {
    if (shown) onShown?.(shown);
  }, [shown, onShown]);

  const keepJpeg = ({ naturalWidth, naturalHeight }: HTMLImageElement) =>
    setJpeg({ width: naturalWidth, height: naturalHeight, original: true });

  return (
    <span className={`relative block h-full w-full ${className}`}>
      {usesJpeg ? (
        <img
          src={jpegUrl}
          alt={showsJpeg ? alt : ""}
          decoding="async"
          draggable={false}
          onLoad={(e) => keepJpeg(e.currentTarget)}
          // Mất file ảnh nhỏ: để trình duyệt hiện tên ảnh thay cho hình.
          onError={(e) => keepJpeg(e.currentTarget)}
          className={`${PICTURE} ${showsJpeg ? "" : "invisible"}`}
        />
      ) : null}
      <canvas
        ref={canvasRef}
        role="img"
        aria-label={alt}
        aria-hidden={showsJpeg || !painted || alt === ""}
        className={`${PICTURE} ${shown && !showsJpeg ? "" : "invisible"}`}
      />
    </span>
  );
});
