/**
 * @module modules/delivery/components/finding-card
 * Một mục đáng nghi: ảnh, lý do và việc có thể làm.
 */
import type { ReactNode } from "react";
import { paAssetUrl } from "@/core/ipc";
import { Button } from "@/core/ui";
import { PhotoTile, type ScenePhotoView } from "@/modules/normalize";
import { basename, toneText } from "../lib/labels";
import type { DeliveryPhoto, Finding } from "../types";

/** Cỡ ô ảnh (px CSS). */
const TILE = { width: 252, height: 168 } as const;

/** Thuộc tính của {@link FindingCard}. */
export interface FindingCardProps {
  /** Mục cần hiện. */
  finding: Finding;
  /** Đang ghi một thay đổi: khoá các nút. */
  busy: boolean;
  /** Mở ảnh ở Chỉnh màu. */
  onOpen: (photoId: number) => void;
  /** Đánh dấu "cố ý". */
  onIgnore: () => void;
  /** Bỏ một ảnh khỏi bộ giao; không có thì không hiện nút. */
  onDrop?: (photo: DeliveryPhoto) => void;
  /** Thêm ảnh bị thiếu vào bộ giao; không có thì không hiện nút. */
  onAdd?: (photo: DeliveryPhoto) => void;
}

/** Thẻ của một mục đáng nghi. */
export function FindingCard(props: FindingCardProps) {
  const { finding, busy, onOpen, onIgnore, onDrop, onAdd } = props;
  const ignore = (
    <Button variant="ghost" disabled={busy} onClick={onIgnore}>
      Cố ý, đừng báo lại
    </Button>
  );
  switch (finding.kind) {
    case "tone": {
      const { id } = finding.photo.photo;
      return (
        <Card
          text={toneText(finding.issues)}
          actions={
            <>
              {ignore}
              <Button onClick={() => onOpen(id)}>Mở để sửa</Button>
            </>
          }
        >
          <Rendered view={finding.photo} caption="Ảnh này" onOpen={onOpen} />
          <Rendered view={finding.reference} caption="Cùng cảnh" onOpen={onOpen} />
        </Card>
      );
    }
    case "duplicate":
      return (
        <Card text={`${finding.photos.length} ảnh gần như giống nhau`} actions={ignore}>
          {finding.photos.map((photo) => (
            <Thumb key={photo.id} photo={photo} onOpen={onOpen}>
              {onDrop ? (
                <Button
                  variant="ghost"
                  disabled={busy}
                  aria-label={`Không giao ${basename(photo.sourcePath)}`}
                  onClick={() => onDrop(photo)}
                >
                  Không giao
                </Button>
              ) : null}
            </Thumb>
          ))}
        </Card>
      );
    case "forgotten": {
      const { photo, collection } = finding;
      return (
        <Card
          text={`Có trong "${collection}" nhưng ${photo.flag === "reject" ? "đang bị loại" : "không nằm trong bộ giao"}`}
          actions={
            <>
              {ignore}
              {onAdd ? (
                <Button disabled={busy} onClick={() => onAdd(photo)}>
                  Thêm vào bộ giao
                </Button>
              ) : null}
            </>
          }
        >
          <Thumb photo={photo} onOpen={onOpen} />
        </Card>
      );
    }
  }
}

/** Khung chung: lý do, nút, rồi các ảnh. */
function Card({
  text,
  actions,
  children,
}: {
  text: string;
  actions: ReactNode;
  children: ReactNode;
}) {
  return (
    <li className="bg-panel rounded-lg p-3">
      <div className="mb-2.5 flex items-center gap-2">
        <p className="min-w-0 flex-1 text-[13px] text-neutral-100">{text}</p>
        {actions}
      </div>
      <div className="flex flex-wrap gap-3">{children}</div>
    </li>
  );
}

/** Ảnh vẽ đúng như bản xuất, vì ảnh thu nhỏ của máy không cho thấy chỗ lệch. */
function Rendered({
  view,
  caption,
  onOpen,
}: {
  view: ScenePhotoView;
  caption: string;
  onOpen: (photoId: number) => void;
}) {
  const name = basename(view.photo.sourcePath);
  return (
    <figure style={{ width: TILE.width }}>
      <button
        type="button"
        title={`Mở ${name} ở Chỉnh màu`}
        onClick={() => onOpen(view.photo.id)}
        className="block overflow-hidden rounded"
      >
        <PhotoTile view={view} recipe={view.recipe} {...TILE} />
      </button>
      <figcaption className="mt-1.5 truncate text-[12px] text-neutral-400">
        <span className="text-neutral-200">{caption}</span> · {name}
      </figcaption>
    </figure>
  );
}

/** Ảnh thu nhỏ của máy, kèm nút riêng của ảnh. */
function Thumb({
  photo,
  onOpen,
  children,
}: {
  photo: DeliveryPhoto;
  onOpen: (photoId: number) => void;
  children?: ReactNode;
}) {
  const name = basename(photo.sourcePath);
  return (
    <figure style={{ width: TILE.width }}>
      <button
        type="button"
        title={`Mở ${name} ở Chỉnh màu`}
        onClick={() => onOpen(photo.id)}
        className="bg-well block overflow-hidden rounded"
      >
        <img
          src={paAssetUrl("thumbs", photo.fileHash)}
          alt={name}
          loading="lazy"
          style={TILE}
          className="object-contain"
        />
      </button>
      <figcaption className="mt-1 flex min-h-8 items-center gap-2 text-[12px] text-neutral-400">
        <span className="min-w-0 flex-1 truncate">{name}</span>
        {children}
      </figcaption>
    </figure>
  );
}
