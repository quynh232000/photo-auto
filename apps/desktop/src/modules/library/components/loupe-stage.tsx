/**
 * @module modules/library/components/loupe-stage
 * Vùng ảnh của chế độ xem lớn. Mỗi ảnh là một lớp phủ kín vùng này. Lớp đang xem ở lại tới khi ảnh kế tiếp vẽ xong, nên
 * chuyển ảnh không chớp trống; xem được ảnh nào rồi thì hai ảnh kề nó được dựng sẵn ở lớp ẩn.
 */
import { type ReactNode, useCallback, useEffect, useState } from "react";
import { EditedPhoto, type ShownPicture } from "@/modules/edited-photo";
import { basename } from "../lib/format";
import type { Photo } from "../types";

/** Thuộc tính của {@link LoupeStage}. */
export interface LoupeStageProps {
  /** Các ảnh lật qua lại được. */
  photos: readonly Photo[];
  /** Ảnh đang xem. */
  photo: Photo;
  /** Hiện ảnh gốc thay vì bản đã chỉnh. */
  original: boolean;
  /** Lớp phủ đặt trùng khít lên hình của ảnh đang xem. */
  overlay: (picture: ShownPicture) => ReactNode;
}

/** Nhận hình của một ảnh; `null` khi lớp của nó bị gỡ. */
type KeepPicture = (photoId: number, picture: ShownPicture | null) => void;

/** Ảnh đang xem, vừa khít vùng chứa. */
export function LoupeStage({ photos, photo, original, overlay }: LoupeStageProps) {
  /** Hình đã vẽ xong của từng lớp, theo id ảnh. */
  const [pictures, setPictures] = useState<ReadonlyMap<number, ShownPicture>>(new Map());
  /** Ảnh đang ở trên màn hình. */
  const [visible, setVisible] = useState(photo.id);
  /** Ảnh đang chờ vẽ xong để đưa lên. Xong nó mới tới ảnh mới nhất, nên giữ phím mũi tên vẫn thấy ảnh chạy qua. */
  const [next, setNext] = useState(photo.id);

  const keep = useCallback<KeepPicture>((id, picture) => {
    setPictures((before) => {
      const after = new Map(before);
      if (picture) after.set(id, picture);
      else after.delete(id);
      return after;
    });
  }, []);

  const ready = pictures.has(next);
  const gone = photos.every((p) => p.id !== next);
  if (ready && visible !== next) setVisible(next);
  if ((ready || gone) && next !== photo.id) setNext(photo.id);

  const wanted = new Set([visible, next]);
  if (ready) {
    const index = photos.indexOf(photo);
    for (const near of [photos[index + 1], photos[index - 1]]) if (near) wanted.add(near.id);
  }
  const picture = visible === photo.id ? pictures.get(visible) : undefined;

  return (
    <div className="relative h-full w-full">
      {photos
        .filter((p) => wanted.has(p.id))
        .map((p) => (
          <Layer key={p.id} photo={p} hidden={p.id !== visible} original={original} keep={keep} />
        ))}
      {picture && picture.width > 0 ? <Fitted {...picture}>{overlay(picture)}</Fitted> : null}
    </div>
  );
}

/** Một ảnh phủ kín vùng xem; `hidden` thì vẫn vẽ nhưng không thấy. */
function Layer({
  photo,
  hidden,
  original,
  keep,
}: {
  photo: Photo;
  hidden: boolean;
  original: boolean;
  keep: KeepPicture;
}) {
  const { id } = photo;
  const onShown = useCallback((picture: ShownPicture) => keep(id, picture), [id, keep]);
  useEffect(() => () => keep(id, null), [id, keep]);
  return (
    <div className={`absolute inset-0 ${hidden ? "invisible" : ""}`}>
      <EditedPhoto
        photo={photo}
        size="previews"
        original={original}
        alt={basename(photo.sourcePath)}
        onShown={onShown}
      />
    </div>
  );
}

/** Khung trùng khít với hình tỉ lệ `width : height` đặt vừa trong vùng xem. Không bắt chuột. */
function Fitted({
  width,
  height,
  children,
}: {
  width: number;
  height: number;
  children: ReactNode;
}) {
  return (
    <div className="[container-type:size] pointer-events-none absolute inset-0 grid place-items-center">
      <div
        className="relative"
        style={{
          width: `min(100cqw, ${(100 * width) / height}cqh)`,
          height: `min(100cqh, ${(100 * height) / width}cqw)`,
        }}
      >
        {children}
      </div>
    </div>
  );
}
