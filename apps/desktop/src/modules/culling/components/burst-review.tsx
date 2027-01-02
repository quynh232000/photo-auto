/**
 * @module modules/culling/components/burst-review
 * Màn duyệt một nhóm chụp liên tiếp: xem các ảnh cạnh nhau kèm điểm và lý do, đổi cờ, sang nhóm
 * khác. Phím: ←/→ chọn ảnh, ↑/↓ đổi nhóm, `Esc` đóng; các lệnh còn lại đổi phím được, xem `lib/shortcuts`.
 */
import { useCallback, useEffect, useMemo, useState } from "react";
import { type Command, hasModifier, pressed, useKeyHints } from "@/core/hotkeys";
import { paAssetUrl } from "@/core/ipc";
import { Button, IconButton, Kbd } from "@/core/ui";
import { useBurst, useCullingOverview, useScoreMap } from "../hooks/use-culling";
import { explainParts, explainSuggestion, scorePoints } from "../lib/reasons";
import { BURST_COMMANDS } from "../lib/shortcuts";
import type { BurstPhoto, CullingFlag } from "../types";
import { FlagBadge } from "./flag-badge";

/** Thuộc tính của {@link BurstReview}. */
export interface BurstReviewProps {
  /** Nhóm đang duyệt. */
  burstId: number;
  /** Sang nhóm khác. */
  onChangeBurst: (burstId: number) => void;
  /** Đóng màn duyệt. */
  onClose: () => void;
  /** Đặt cờ của người dùng cho các ảnh. */
  onSetFlag: (ids: number[], flag: CullingFlag) => void;
}

const basename = (path: string) => path.split(/[\\/]/).pop() ?? path;

/** Số cột cho `n` ảnh: 2–4 ảnh hai cột, tới 9 ảnh ba cột, nhiều hơn bốn cột. */
const columnsFor = (n: number) => (n <= 4 ? 2 : n <= 9 ? 3 : 4);

/** Cửa sổ phủ toàn màn hình duyệt một nhóm. */
export function BurstReview({ burstId, onChangeBurst, onClose, onSetFlag }: BurstReviewProps) {
  const { data, isPending, error } = useBurst(burstId);
  const overview = useCullingOverview().data;
  const scores = useScoreMap();
  const photos = useMemo(() => data?.photos ?? [], [data]);
  const [pickedActive, setActive] = useState<number | null>(null);
  const [single, setSingle] = useState(false);
  const { hint, keyOf } = useKeyHints();

  /** Mọi nhóm theo id (id = ảnh đầu nhóm, nên gần đúng thứ tự nhập). */
  const burstIds = useMemo(() => {
    const ids = new Set<number>();
    for (const s of overview?.scores ?? []) if (s.burstId !== null) ids.add(s.burstId);
    return [...ids].sort((a, b) => a - b);
  }, [overview]);
  const position = burstIds.indexOf(burstId);

  // Mở nhóm thì trỏ sẵn vào ảnh tốt nhất; ảnh đã chọn ở nhóm trước không còn trong danh sách.
  const best = photos.find((p) => scores.get(p.id)?.isBest);
  const active = photos.find((p) => p.id === pickedActive) ?? best ?? photos[0];

  /** Giữ một ảnh và loại mọi ảnh còn lại trong nhóm. */
  const keepOnly = useCallback(
    (photo: BurstPhoto) => {
      onSetFlag([photo.id], "pick");
      const others = photos.filter((p) => p.id !== photo.id).map((p) => p.id);
      if (others.length > 0) onSetFlag(others, "reject");
    },
    [photos, onSetFlag],
  );

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const index = photos.findIndex((p) => p.id === active?.id);
      const move = (delta: number) => {
        const next = photos[index + delta];
        if (next) setActive(next.id);
      };
      const jump = (delta: number) => {
        const next = burstIds[position + delta];
        if (next !== undefined) onChangeBurst(next);
      };
      const flag = (f: CullingFlag) => {
        if (active) onSetFlag([active.id], f);
      };
      const actions: Record<keyof typeof BURST_COMMANDS, () => void> = {
        pick: () => flag("pick"),
        reject: () => flag("reject"),
        none: () => flag("none"),
        keepOnly: () => {
          if (active) keepOnly(active);
        },
        single: () => setSingle((v) => !v),
      };
      const fixed: Record<string, () => void> = {
        ArrowLeft: () => move(-1),
        ArrowRight: () => move(1),
        ArrowUp: () => jump(-1),
        ArrowDown: () => jump(1),
        Escape: onClose,
      };
      const command = pressed(e, BURST_COMMANDS);
      const action = command ? actions[command] : hasModifier(e) ? undefined : fixed[e.key];
      if (!action) return;
      e.preventDefault();
      action();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [photos, active, burstIds, position, onChangeBurst, onClose, onSetFlag, keepOnly]);

  const shown = single && active ? [active] : photos;
  const columns = single ? 1 : columnsFor(photos.length);

  return (
    <div data-shortcuts="burst" className="bg-canvas fixed inset-0 z-50 flex flex-col">
      <header className="bg-panel flex flex-wrap items-center gap-x-3 gap-y-2 px-4 py-2">
        <div className="flex items-center">
          <IconButton
            icon="up"
            label="Nhóm trước (↑)"
            disabled={position <= 0}
            onClick={() => onChangeBurst(burstIds[position - 1] ?? burstId)}
          />
          <IconButton
            icon="down"
            label="Nhóm sau (↓)"
            disabled={position < 0 || position >= burstIds.length - 1}
            onClick={() => onChangeBurst(burstIds[position + 1] ?? burstId)}
          />
        </div>
        <h2 className="text-base font-semibold text-neutral-50 tabular-nums">
          Nhóm {position + 1} trong {burstIds.length}
        </h2>
        <span className="text-[13px] text-neutral-400">{photos.length} ảnh chụp liên tiếp</span>
        <div className="ml-auto flex items-center gap-1.5">
          <Button aria-pressed={single} onClick={() => setSingle((v) => !v)} title="Space">
            {single ? "Xem cả nhóm" : "Xem một ảnh"}
          </Button>
          {active ? (
            <Button
              variant="primary"
              icon="check"
              onClick={() => keepOnly(active)}
              title={hint(
                "Giữ ảnh đang chọn và loại mọi ảnh còn lại trong nhóm",
                BURST_COMMANDS.keepOnly,
              )}
            >
              Chỉ giữ ảnh này
            </Button>
          ) : null}
          <IconButton icon="close" label="Đóng (Esc)" onClick={onClose} />
        </div>
      </header>

      {error ? <p className="p-4 text-red-300">{error.message}</p> : null}
      {!error && !isPending && photos.length === 0 ? (
        <p className="p-4 text-neutral-400">Nhóm này không còn sau lần lọc mới nhất.</p>
      ) : null}

      <div
        className="grid min-h-0 flex-1 gap-3 overflow-auto p-3"
        style={{
          gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))`,
          gridAutoRows: shown.length <= columns ? "minmax(0, 1fr)" : "minmax(240px, 1fr)",
        }}
      >
        {shown.map((photo) => {
          const score = scores.get(photo.id);
          const isActive = photo.id === active?.id;
          return (
            <button
              key={photo.id}
              type="button"
              onClick={() => setActive(photo.id)}
              onDoubleClick={() => {
                setActive(photo.id);
                setSingle((v) => !v);
              }}
              className={`flex min-h-0 flex-col overflow-hidden rounded-lg text-left transition-shadow ${
                isActive ? "ring-lamp-400 ring-2" : "ring-1 ring-neutral-800 hover:ring-neutral-600"
              }`}
            >
              <span className="bg-well relative block min-h-0 w-full flex-1">
                <img
                  src={paAssetUrl("previews", photo.fileHash)}
                  alt={basename(photo.sourcePath)}
                  draggable={false}
                  className={`absolute inset-0 h-full w-full object-contain ${
                    photo.flag === "reject" && !single ? "opacity-40 grayscale" : ""
                  }`}
                />
                <span className="absolute top-2 left-2">
                  <FlagBadge flag={photo.flag} byAi={photo.flagSource === "ai"} />
                </span>
              </span>
              <span className="bg-panel flex w-full items-center justify-between gap-2 px-3 py-1.5 text-[13px]">
                <span className="truncate text-neutral-300">{basename(photo.sourcePath)}</span>
                {score ? (
                  <span
                    title={explainParts(score)}
                    className={`shrink-0 tabular-nums ${score.isBest ? "font-medium text-emerald-400" : "text-neutral-400"}`}
                  >
                    {scorePoints(score)} điểm · {explainSuggestion(score)}
                  </span>
                ) : null}
              </span>
            </button>
          );
        })}
      </div>

      <footer className="bg-panel flex flex-wrap items-center gap-x-5 gap-y-1 px-4 py-2 text-[13px] text-neutral-400">
        {HINTS.map(([sources, label]) => {
          const keys = sources.map((k) => (typeof k === "string" ? k : keyOf(k)));
          return keys.includes(null) ? null : (
            <span key={label} className="flex items-center gap-1.5">
              {keys.map((k) => (k ? <Kbd key={k}>{k}</Kbd> : null))}
              {label}
            </span>
          );
        })}
      </footer>
    </div>
  );
}

/** Các phím hay dùng nhất, nhắc ở chân màn: lệnh, hoặc các phím cố định. */
const HINTS: ReadonlyArray<[ReadonlyArray<string | Command>, string]> = [
  [[BURST_COMMANDS.pick], "Giữ"],
  [[BURST_COMMANDS.reject], "Loại"],
  [[BURST_COMMANDS.keepOnly], "Chỉ giữ ảnh này"],
  [["←", "→"], "Chọn ảnh"],
  [["↑", "↓"], "Đổi nhóm"],
  [["?"], "Mọi phím tắt"],
];
