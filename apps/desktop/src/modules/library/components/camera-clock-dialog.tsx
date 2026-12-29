/**
 * @module modules/library/components/camera-clock-dialog
 * Hộp thoại chỉnh lệch giờ giữa các máy ảnh. Mở kèm hai ảnh chụp cùng một lúc bằng hai máy thì app tự tính độ
 * lệch; không có thì người dùng gõ tay. Chỉ lưu khi người dùng bấm Lưu, và file gốc không đổi.
 */
import { type KeyboardEvent, useEffect, useRef, useState } from "react";
import { paAssetUrl } from "@/core/ipc";
import { Button, IconButton } from "@/core/ui";
import { useCameras, useSetCameraClocks } from "../hooks/use-cameras";
import { cameraKey, formatOffset, parseOffset, photoCameraKey } from "../lib/clock";
import { basename } from "../lib/format";
import type { CameraBody, Photo } from "../types";

/** Thuộc tính của {@link CameraClockDialog}. */
export interface CameraClockDialogProps {
  /** Hai ảnh của hai máy khác nhau mà người dùng cho là chụp cùng lúc. */
  pair?: readonly [Photo, Photo];
  /** Đóng hộp thoại. */
  onClose: () => void;
}

const TIME = new Intl.DateTimeFormat("vi-VN", { dateStyle: "short", timeStyle: "medium" });
const showTime = (unix: number) => TIME.format(unix * 1000);

/** Hộp thoại chỉnh giờ; gắn vào cây khi mở, gỡ ra khi đóng. */
export function CameraClockDialog({ pair, onClose }: CameraClockDialogProps) {
  const ref = useRef<HTMLDialogElement>(null);
  const camerasQuery = useCameras();
  const cameras = camerasQuery.data ?? [];
  const save = useSetCameraClocks();
  /** Độ lệch đang gõ, theo khoá máy; máy chưa sửa thì không có. */
  const [drafts, setDrafts] = useState<Readonly<Record<string, string>>>({});

  useEffect(() => {
    const dialog = ref.current;
    dialog?.showModal();
    // Bấm vào chỗ trống của hộp thoại thì focus về `body`: phím tắt của lưới ảnh vẫn không được chạy.
    const swallow = (e: globalThis.KeyboardEvent) => {
      if (!dialog?.contains(e.target as Node)) e.stopPropagation();
    };
    window.addEventListener("keydown", swallow, { capture: true });
    return () => window.removeEventListener("keydown", swallow, { capture: true });
  }, []);

  const textOf = (c: CameraBody) => drafts[cameraKey(c)] ?? formatOffset(c.offsetS);
  const rows = cameras.map((camera) => ({ camera, offset: parseOffset(textOf(camera)) }));
  const invalid = rows.some((r) => r.offset === null);
  const changes = rows.flatMap(({ camera: { make, model, serial, offsetS }, offset }) =>
    offset === null || offset === offsetS ? [] : [{ make, model, serial, offsetS: offset }],
  );

  /** Giữ giờ máy của `keep`, chỉnh máy của `move` để hai ảnh trùng giờ, tính cả phần đang gõ dở. */
  const align = (keep: Photo, move: Photo) => {
    const rowOf = (p: Photo) => rows.find((r) => cameraKey(r.camera) === photoCameraKey(p));
    const kept = rowOf(keep);
    const moved = rowOf(move);
    if (!kept || !moved || keep.captureTime === null || move.captureTime === null) return;
    const keptOffset = kept.offset ?? kept.camera.offsetS;
    const keptTime = keep.captureTime - kept.camera.offsetS + keptOffset;
    const offset = keptTime - (move.captureTime - moved.camera.offsetS);
    setDrafts((d) => ({ ...d, [cameraKey(moved.camera)]: formatOffset(offset) }));
  };

  return (
    <dialog
      ref={ref}
      aria-labelledby="camera-clock-title"
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      onKeyDown={(e: KeyboardEvent) => e.nativeEvent.stopPropagation()}
      className="m-auto w-[min(720px,94vw)] rounded-xl bg-transparent p-0 text-neutral-200 opacity-100 transition-opacity duration-150 backdrop:bg-black/50 starting:opacity-0"
    >
      <div className="bg-panel flex max-h-[88vh] flex-col rounded-xl border border-neutral-700/60 text-[13px]">
        <header className="flex shrink-0 items-center justify-between pt-3 pr-2.5 pb-2 pl-5">
          <h2 id="camera-clock-title" className="text-[15px] font-medium text-neutral-50">
            Chỉnh giờ máy ảnh
          </h2>
          <IconButton icon="close" label="Đóng (Esc)" onClick={onClose} />
        </header>

        <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-5">
          {pair ? (
            <section>
              <p className="mb-2 text-neutral-400">
                Hai ảnh này chụp cùng một lúc. Đồng hồ máy nào đúng?
              </p>
              <div className="grid grid-cols-2 gap-3">
                {pair.map((photo, i) => (
                  <div key={photo.id} className="flex min-w-0 flex-col gap-1.5">
                    <img
                      src={paAssetUrl("thumbs", photo.fileHash)}
                      alt={basename(photo.sourcePath)}
                      className="bg-well h-40 w-full rounded-md object-contain"
                    />
                    <span className="truncate text-neutral-400">
                      {[photo.cameraModel, photo.bodySerial, basename(photo.sourcePath)]
                        .filter(Boolean)
                        .join(" · ")}
                    </span>
                    <Button onClick={() => align(photo, i === 0 ? pair[1] : pair[0])}>
                      Theo giờ máy này
                    </Button>
                  </div>
                ))}
              </div>
            </section>
          ) : (
            <p className="text-neutral-400">
              Cách nhanh nhất: đóng hộp thoại, chọn hai ảnh chụp cùng một lúc bằng hai máy (Ctrl +
              bấm), rồi bấm <b className="font-medium text-neutral-200">Khớp giờ</b>.
            </p>
          )}

          {camerasQuery.error ? (
            <p role="alert" className="text-red-300">
              Không đọc được danh sách máy: {camerasQuery.error.message}
            </p>
          ) : null}
          <ul className="flex flex-col gap-2">
            {rows.map(({ camera, offset }) => {
              const key = cameraKey(camera);
              const shift = (offset ?? camera.offsetS) - camera.offsetS;
              const name = camera.model || camera.make || "Không rõ máy";
              return (
                <li key={key} className="bg-well flex items-center gap-3 rounded-md px-3 py-2">
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-neutral-100">
                      {name}
                      {camera.serial ? (
                        <span className="text-neutral-500"> · số {camera.serial}</span>
                      ) : null}
                    </p>
                    <p className="text-[12px] text-neutral-400 tabular-nums">
                      {camera.photoCount.toLocaleString("vi-VN")} ảnh ·{" "}
                      {showTime(camera.firstTime + shift)} – {showTime(camera.lastTime + shift)}
                    </p>
                  </div>
                  <input
                    type="text"
                    aria-label={`Độ lệch giờ của ${name} ${camera.serial}`}
                    aria-invalid={offset === null}
                    title="Giờ:phút:giây cộng thêm vào đồng hồ máy, vd. +0:05:30 hoặc -1:00:00"
                    value={textOf(camera)}
                    onChange={(e) => setDrafts((d) => ({ ...d, [key]: e.target.value }))}
                    className={`bg-panel h-8 w-28 rounded-md border px-2 text-right text-neutral-100 tabular-nums outline-none ${
                      offset === null
                        ? "border-red-400"
                        : "border-neutral-700/70 focus:border-neutral-500"
                    }`}
                  />
                </li>
              );
            })}
          </ul>
        </div>

        <footer className="mt-3 flex shrink-0 items-center gap-2 border-t border-black/50 px-5 py-3">
          <span className="min-w-0 flex-1 text-[12.5px]">
            {save.error ? (
              <span role="alert" className="text-red-300">
                Chưa lưu được: {save.error.message}
              </span>
            ) : invalid ? (
              <span className="text-red-300">Gõ dạng giờ:phút:giây, vd. +0:05:30.</span>
            ) : (
              <span className="text-neutral-500">
                Chỉ đổi giờ trong dự án. File gốc và giờ ghi trong ảnh xuất giữ nguyên.
              </span>
            )}
          </span>
          <Button variant="ghost" onClick={onClose}>
            Huỷ
          </Button>
          <Button
            variant="primary"
            disabled={invalid || changes.length === 0 || save.isPending}
            onClick={() => save.mutate(changes, { onSuccess: onClose })}
          >
            {save.isPending ? "Đang lưu…" : "Lưu"}
          </Button>
        </footer>
      </div>
    </dialog>
  );
}
