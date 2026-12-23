/**
 * @module modules/normalize/components/photo-tile
 * Một ảnh nhỏ được vẽ trực tiếp theo recipe (không phải JPEG của máy ảnh), dùng cho lưới và ảnh đại
 * diện của cảnh. Mọi ô trong màn dùng chung bộ vẽ lấy từ {@link TileRendererContext}.
 */
import type { EditRecipe } from "@photo-auto/gl-pipeline";
import { createContext, use, useEffect, useRef, useState } from "react";
import { basename } from "../lib/labels";
import type { Tile, TileRenderer, TileStatus } from "../lib/tile-renderer";
import type { ScenePhotoView } from "../types";

/** Bộ vẽ dùng chung của màn hình; `null` khi nằm ngoài màn Cảnh. */
export const TileRendererContext = createContext<TileRenderer | null>(null);

/** Thuộc tính của {@link PhotoTile}. */
export interface PhotoTileProps {
  /** Ảnh cần vẽ. */
  view: ScenePhotoView;
  /** Recipe để vẽ; giữ nguyên tham chiếu khi không đổi để không vẽ lại thừa. */
  recipe: EditRecipe;
  /** Bề rộng ô (px CSS). */
  width: number;
  /** Chiều cao ô (px CSS). */
  height: number;
}

/** Lời nhắn thay cho ảnh khi không vẽ được. */
const PROBLEM: Partial<Record<TileStatus, string>> = {
  missing: "Mất ảnh đo, bấm Cân lại",
  failed: "Không vẽ được ảnh",
};

/** Ảnh vẽ theo recipe, căn giữa trong ô `width × height`. */
export function PhotoTile({ view, recipe, width, height }: PhotoTileProps) {
  const renderer = use(TileRendererContext);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const tileRef = useRef<Tile | null>(null);
  const [status, setStatus] = useState<TileStatus>("loading");
  const { proxyUrl, proxyMaskUrl } = view;
  const { fileHash, sourcePath } = view.photo;

  useEffect(() => {
    if (!renderer || !canvasRef.current) return;
    const source = { key: fileHash, url: proxyUrl, maskUrl: proxyMaskUrl };
    const tile = renderer.attach(canvasRef.current, source, setStatus);
    tileRef.current = tile;
    return () => {
      tileRef.current = null;
      tile.detach();
    };
  }, [renderer, fileHash, proxyUrl, proxyMaskUrl]);

  // Chạy sau effect gắn ô, nên ô vừa gắn nhận recipe ngay.
  // biome-ignore lint/correctness/useExhaustiveDependencies: gắn lại ô (đổi renderer hoặc ảnh) thì phải vẽ lại
  useEffect(() => {
    const ratio = window.devicePixelRatio;
    tileRef.current?.draw(recipe, Math.round(width * ratio), Math.round(height * ratio));
  }, [recipe, width, height, renderer, fileHash, proxyUrl, proxyMaskUrl]);

  const problem = PROBLEM[status];
  return (
    <span className="bg-well relative block overflow-hidden" style={{ width, height }}>
      <canvas
        ref={canvasRef}
        role="img"
        aria-label={basename(sourcePath)}
        style={{ width, height }}
        className={`block transition-opacity duration-100 ${status === "ready" ? "opacity-100" : "opacity-0"}`}
      />
      {problem ? (
        <span className="absolute inset-0 flex items-center justify-center px-3 text-center text-[12px] leading-4 text-neutral-500">
          {problem}
        </span>
      ) : null}
    </span>
  );
}
