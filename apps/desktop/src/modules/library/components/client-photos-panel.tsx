/**
 * @module modules/library/components/client-photos-panel
 * Tab "Theo ảnh" của hộp thoại tìm ảnh khách chọn: thả ảnh khách gửi (đã nén, đổi màu, cắt, chụp màn hình), app tìm
 * ảnh gốc theo nội dung. Ảnh khách luôn hiện cạnh ảnh tìm được để người dùng so bằng mắt trước khi lưu.
 */
import { useState } from "react";
import { paAssetUrl } from "@/core/ipc";
import { Button, ProgressBar } from "@/core/ui";
import { pickClientPhotos } from "../api/client-photos.api";
import type { ClientPhotoSearch } from "../hooks/use-client-photos";
import { basename } from "../lib/format";
import type { ImageMatch } from "../types";
import { Group, pickClass, Thumbs } from "./match-results";

/** Thuộc tính của {@link ClientPhotosPanel}. */
export interface ClientPhotosPanelProps {
  /** Lượt tìm đang có. */
  search: ClientPhotoSearch;
  /** Đang kéo file trên cửa sổ. */
  dragging: boolean;
  /** Id các ảnh đang chọn. */
  picked: ReadonlySet<number>;
  /** Chọn hoặc bỏ chọn một ảnh. */
  onToggle: (id: number) => void;
}

const count = (n: number) => n.toLocaleString("vi-VN");

/** Vùng thả ảnh và kết quả. */
export function ClientPhotosPanel({ search, dragging, picked, onToggle }: ClientPhotosPanelProps) {
  const { results, waiting, running, skipped, error } = search;
  const [pickError, setPickError] = useState<string | null>(null);
  const choose = async () => {
    setPickError(null);
    try {
      await search.add(await pickClientPhotos());
    } catch (e) {
      setPickError(e instanceof Error ? e.message : String(e));
    }
  };

  const broken = results.filter((r) => r.error !== null);
  const withStatus = (status: ImageMatch["status"]) =>
    results.filter((r) => r.error === null && r.status === status);
  const found = withStatus("found");
  const review = withStatus("review");
  const missing = withStatus("missing");
  const last = results.at(-1);
  const total = results.length + waiting;
  const problem = error ?? pickError;

  return (
    <>
      <div className="flex w-[260px] shrink-0 flex-col gap-2 text-[13px]">
        <div
          className={`flex min-h-0 flex-1 flex-col items-center justify-center gap-3 rounded-md border border-dashed p-4 text-center ${
            dragging ? "border-lamp-400 bg-neutral-700/40" : "bg-well border-neutral-600"
          }`}
        >
          <p className="text-neutral-200">Kéo ảnh khách gửi, hoặc cả thư mục, vào đây</p>
          <p className="text-[12px] text-neutral-500">
            Nhận JPG, PNG, WebP. Ảnh đã nén, đổi màu, cắt hay chụp màn hình đều được.
          </p>
          <Button
            variant={total === 0 ? "primary" : "secondary"}
            onClick={() => {
              void choose();
            }}
          >
            Chọn ảnh…
          </Button>
        </div>
        {waiting > 0 ? (
          <div className="flex items-center gap-2">
            <div className="min-w-0 flex-1">
              <p role="status" className="mb-1 text-neutral-300 tabular-nums">
                {running ? "Đang tìm" : "Đã dừng"} {count(results.length)}/{count(total)}
              </p>
              <ProgressBar value={results.length / total} className="w-full" />
            </div>
            <Button variant="ghost" onClick={running ? search.stop : search.resume}>
              {running ? "Dừng" : "Tìm tiếp"}
            </Button>
          </div>
        ) : null}
      </div>

      <div className="min-h-0 min-w-0 flex-1 overflow-y-auto pr-1 text-[13px]">
        <div className="flex flex-col gap-5">
          {problem ? (
            <p role="alert" className="text-red-300">
              Chưa tìm được: {problem}
            </p>
          ) : null}
          {last && last.searchable < last.total ? (
            <p className="text-amber-300">
              Chỉ tìm trong {count(last.searchable)}/{count(last.total)} ảnh đã Phân tích AI. Phân
              tích nốt rồi tìm lại để không sót.
            </p>
          ) : null}
          {results.length === 0 && !problem ? (
            <p className="text-neutral-500">
              App tìm ảnh gốc theo nội dung, rồi đặt ảnh khách cạnh ảnh tìm được để bạn kiểm lại
              trước khi lưu. Cần Phân tích AI trước.
            </p>
          ) : null}

          {missing.length > 0 ? (
            <Group
              title={`Không thấy (${count(missing.length)})`}
              tone="text-red-300"
              hint="Ảnh không có trong dự án, hoặc bị cắt quá nhiều."
            >
              <div className="grid grid-cols-[repeat(auto-fill,minmax(112px,1fr))] gap-2">
                {missing.map((m) => (
                  <ClientThumb key={m.path} match={m} />
                ))}
              </div>
            </Group>
          ) : null}
          {review.length > 0 ? (
            <Group
              title={`Cần xem lại (${count(review.length)})`}
              tone="text-amber-300"
              hint="Bên trái là ảnh khách gửi. Bấm vào ảnh đúng; không có ảnh nào đúng thì bỏ qua."
            >
              <div className="flex flex-col gap-3">
                {review.map((m) => (
                  <div key={m.path} className="flex gap-3">
                    <div className="w-[112px] shrink-0 pt-0.5">
                      <ClientThumb match={m} />
                    </div>
                    <div className="min-w-0 flex-1">
                      <Thumbs photos={m.photos} picked={picked} onToggle={onToggle} />
                    </div>
                  </div>
                ))}
              </div>
            </Group>
          ) : null}
          {found.length > 0 ? (
            <Group
              title={`Chắc chắn (${count(found.length)})`}
              tone="text-emerald-300"
              hint="Trái là ảnh khách gửi, phải là ảnh gốc. Cặp nào sai thì bấm để bỏ."
            >
              <div className="grid grid-cols-[repeat(auto-fill,minmax(220px,1fr))] gap-2 p-0.5">
                {found.map((m) => (
                  <Pair key={m.path} match={m} picked={picked} onToggle={onToggle} />
                ))}
              </div>
            </Group>
          ) : null}
          {broken.length > 0 ? (
            <Group title={`Không đọc được (${count(broken.length)})`} tone="text-red-300">
              <ul className="flex flex-col gap-1 [overflow-wrap:anywhere] text-neutral-300">
                {broken.map((m) => (
                  <li key={m.path}>
                    {basename(m.path)}: {m.error}
                  </li>
                ))}
              </ul>
            </Group>
          ) : null}
          {skipped.length > 0 ? (
            <p className="text-[12px] [overflow-wrap:anywhere] text-neutral-500">
              Bỏ qua file app chưa đọc được: {skipped.join(", ")}. Ảnh HEIC thì đổi sang JPG rồi thả
              lại.
            </p>
          ) : null}
        </div>
      </div>
    </>
  );
}

/** Ảnh khách gửi kèm tên file. */
function ClientThumb({ match }: { match: ImageMatch }) {
  return (
    <figure title={match.path}>
      <img
        src={match.thumb}
        alt="Ảnh khách gửi"
        draggable={false}
        className="bg-well h-20 w-full rounded-md object-contain"
      />
      <figcaption className="truncate px-1.5 py-1 text-[12px] text-neutral-400">
        {basename(match.path)}
      </figcaption>
    </figure>
  );
}

/** Thuộc tính của {@link Pair}. */
interface PairProps {
  /** Kết quả chắc chắn. */
  match: ImageMatch;
  /** Id các ảnh đang chọn. */
  picked: ReadonlySet<number>;
  /** Chọn hoặc bỏ chọn một ảnh. */
  onToggle: (id: number) => void;
}

/** Ảnh khách gửi cạnh ảnh gốc, bấm để chọn hoặc bỏ. */
function Pair({ match, picked, onToggle }: PairProps) {
  const photo = match.photos[0];
  if (!photo) return null;
  const name = basename(photo.sourcePath);
  return (
    <button
      type="button"
      aria-pressed={picked.has(photo.id)}
      title={`${match.path}\n${photo.sourcePath}`}
      onClick={() => onToggle(photo.id)}
      className={pickClass(picked.has(photo.id))}
    >
      <span className="bg-well grid h-24 grid-cols-2 gap-px">
        <img
          src={match.thumb}
          alt="Ảnh khách gửi"
          draggable={false}
          className="h-24 w-full object-contain"
        />
        <img
          src={paAssetUrl("thumbs", photo.fileHash)}
          alt="Ảnh gốc"
          loading="lazy"
          decoding="async"
          draggable={false}
          className="h-24 w-full object-contain"
        />
      </span>
      <span className="block truncate px-1.5 py-1 text-[12px] text-neutral-200">{name}</span>
    </button>
  );
}
