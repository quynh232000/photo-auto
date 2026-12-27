/**
 * @module modules/normalize/components/photo-tile-provider
 * Bộ vẽ ảnh nhỏ cho các {@link PhotoTile} đặt ở màn của module khác. Mỗi màn bọc **một** provider, vì mỗi
 * provider giữ một ngữ cảnh WebGL.
 */
import { type ReactNode, useEffect, useState } from "react";
import { loadCreativeLut } from "../api/normalize.api";
import { TileRenderer } from "../lib/tile-renderer";
import { TileRendererContext } from "./photo-tile";

/** Cấp bộ vẽ cho mọi `PhotoTile` bên trong; giải phóng GPU khi rời màn. */
export function PhotoTileProvider({ children }: { children: ReactNode }) {
  const [renderer] = useState(() => new TileRenderer(loadCreativeLut));
  useEffect(() => () => renderer.dispose(), [renderer]);
  return <TileRendererContext value={renderer}>{children}</TileRendererContext>;
}
