/**
 * @module modules/edited-photo/components/edited-photo-provider
 * Bộ vẽ cho các {@link EditedPhoto} của một màn. Mỗi màn bọc **một** provider, vì mỗi bộ vẽ giữ một ngữ cảnh WebGL; rời
 * màn thì GPU được trả lại.
 */
import { createContext, type ReactNode, use, useEffect, useState } from "react";
import { TileRenderer } from "@/core/gl";
import { useLutLoader } from "../hooks/use-lut-loader";
import type { PhotoSize } from "../types";

/** Số ảnh nhỏ giữ trên GPU nếu màn không nói gì: đủ vài khung nhìn của lưới, để cuộn qua lại không phải tải lại. */
const MAX_THUMBS = 240;
/** Số ảnh lớn giữ trên GPU (~30 MB mỗi ảnh): ảnh đang xem, hai ảnh kề, và ảnh vừa rời. */
const MAX_PREVIEWS = 4;
/** Cạnh dài của ảnh xem trước (px), cũng là cỡ lớn nhất mà ảnh xem lớn được vẽ ra. */
const PREVIEW_EDGE = 2048;

const RenderersContext = createContext<Record<PhotoSize, TileRenderer> | null>(null);

/** Thuộc tính của {@link EditedPhotoProvider}. */
export interface EditedPhotoProviderProps {
  /** Số ảnh nhỏ giữ trên GPU. */
  maxThumbs?: number;
  /** Màn chứa các {@link EditedPhoto}. */
  children: ReactNode;
}

/** Cấp bộ vẽ cho mọi `EditedPhoto` bên trong. Chưa có ảnh nào phải vẽ thì chưa tốn gì trên GPU. */
export function EditedPhotoProvider({
  maxThumbs = MAX_THUMBS,
  children,
}: EditedPhotoProviderProps) {
  const loadLut = useLutLoader();
  const [renderers] = useState(() => ({
    thumbs: new TileRenderer(loadLut, { maxImages: maxThumbs }),
    previews: new TileRenderer(loadLut, { maxImages: MAX_PREVIEWS, maxEdge: PREVIEW_EDGE }),
  }));
  useEffect(
    () => () => {
      renderers.thumbs.dispose();
      renderers.previews.dispose();
    },
    [renderers],
  );
  return <RenderersContext value={renderers}>{children}</RenderersContext>;
}

/**
 * Bộ vẽ cho ảnh cỡ `size` của màn đang đứng.
 * @throws khi nằm ngoài {@link EditedPhotoProvider}
 */
export function useTileRenderer(size: PhotoSize): TileRenderer {
  const renderers = use(RenderersContext);
  if (!renderers) throw new Error("EditedPhoto phải nằm trong EditedPhotoProvider");
  return renderers[size];
}
