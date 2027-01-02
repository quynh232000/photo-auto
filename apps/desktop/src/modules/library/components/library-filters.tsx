/**
 * @module modules/library/components/library-filters
 * Hàng lọc của Thư viện: cờ (kèm số ảnh), sao tối thiểu, nhãn màu, đã chỉnh hay chưa, điểm AI, thu gọn nhóm, thư mục
 * nguồn, bộ sưu tập, danh sách khách gửi, giờ máy ảnh (khi có từ hai máy), và thanh chỉnh cỡ ô lưới.
 */
import { useState } from "react";
import { Button, Icon, IconButton, Segmented, TileSizeSlider } from "@/core/ui";
import { useCameras } from "../hooks/use-cameras";
import { useCollections, useDeleteCollection } from "../hooks/use-collections";
import { useEditedCounts, useFlagCounts } from "../hooks/use-library";
import { COLOR_LABELS } from "../lib/format";
import { hasActiveFilter, useLibraryStore } from "../store/library.store";
import type { Flag, Source } from "../types";
import { CameraClockDialog } from "./camera-clock-dialog";
import { ClientListDialog } from "./client-list-dialog";

/** Thuộc tính của {@link LibraryFilters}. */
export interface LibraryFiltersProps {
  /** Danh sách thư mục nguồn đã nhập. */
  sources: Source[];
  /** Đã có ảnh được phân tích AI (mới hiện các lọc theo điểm và nhóm). */
  hasScores: boolean;
}

const FLAG_OPTIONS: ReadonlyArray<{ value: Flag | "all"; label: string }> = [
  { value: "all", label: "Tất cả" },
  { value: "pick", label: "Giữ" },
  { value: "reject", label: "Loại" },
  { value: "none", label: "Chưa chọn" },
];

/** Số ảnh trong ngoặc; chưa đếm xong thì để trống. */
const inBrackets = (n: number | undefined) =>
  n === undefined ? "" : ` (${n.toLocaleString("vi-VN")})`;

const SELECT =
  "h-8 rounded-md bg-well px-2 text-[13px] text-neutral-300 outline-none hover:text-neutral-100";

/** Hàng lọc và cỡ ô lưới. */
export function LibraryFilters({ sources, hasScores }: LibraryFiltersProps) {
  const filter = useLibraryStore((s) => s.filter);
  const tileSize = useLibraryStore((s) => s.tileSize);
  const setFlagFilter = useLibraryStore((s) => s.setFlagFilter);
  const setMinRating = useLibraryStore((s) => s.setMinRatingFilter);
  const setColorLabel = useLibraryStore((s) => s.setColorLabelFilter);
  const setSource = useLibraryStore((s) => s.setSourceFilter);
  const setMinScore = useLibraryStore((s) => s.setMinScoreFilter);
  const setEdited = useLibraryStore((s) => s.setEditedFilter);
  const setCollapse = useLibraryStore((s) => s.setCollapseBursts);
  const clearFilters = useLibraryStore((s) => s.clearFilters);
  const setTileSize = useLibraryStore((s) => s.setTileSize);
  const setCollection = useLibraryStore((s) => s.setCollectionFilter);
  const counts = useFlagCounts(filter).data;
  const editedCounts = useEditedCounts(filter).data;
  const collections = useCollections().data ?? [];
  const current = collections.find((c) => c.id === filter.collectionId);
  const deleteMut = useDeleteCollection();
  const [listOpen, setListOpen] = useState(false);
  const cameraCount = useCameras().data?.length ?? 0;
  const [clockOpen, setClockOpen] = useState(false);

  /** Hỏi lại rồi xoá bộ sưu tập đang xem. */
  const removeCurrent = () => {
    if (!current) return;
    const question = `Xoá bộ sưu tập "${current.name}"? Ảnh vẫn còn trong dự án.`;
    if (!window.confirm(question)) return;
    deleteMut.mutate(current.id, { onSuccess: () => setCollection(undefined) });
  };

  return (
    <div className="flex flex-wrap items-center gap-x-4 gap-y-2 px-4 py-2">
      <Segmented
        value={filter.flag ?? "all"}
        onChange={(v) => setFlagFilter(v === "all" ? undefined : v)}
        options={FLAG_OPTIONS.map((o) => ({ ...o, count: counts?.[o.value] }))}
      />

      <div className="flex items-center" title="Chỉ hiện ảnh từ số sao này trở lên">
        {[1, 2, 3, 4, 5].map((star) => (
          <button
            key={star}
            type="button"
            aria-label={`Từ ${star} sao trở lên`}
            aria-pressed={filter.minRating === star}
            onClick={() => setMinRating(filter.minRating === star ? undefined : star)}
            className={`px-0.5 text-lg leading-none transition-colors ${
              (filter.minRating ?? 0) >= star
                ? "text-lamp-400"
                : "text-neutral-600 hover:text-neutral-400"
            }`}
          >
            ★
          </button>
        ))}
      </div>

      <div className="flex items-center gap-1">
        {COLOR_LABELS.map((c) => {
          const active = filter.colorLabel === c.value;
          return (
            <button
              key={c.value}
              type="button"
              title={`Chỉ hiện nhãn ${c.label.toLowerCase()}`}
              aria-label={`Chỉ hiện nhãn ${c.label.toLowerCase()}`}
              aria-pressed={active}
              onClick={() => setColorLabel(active ? undefined : c.value)}
              className="group/dot flex h-6 w-5 items-center justify-center"
            >
              <span
                className={`h-3 w-3 rounded-full ${c.dotClass} ${
                  active
                    ? "ring-offset-canvas ring-2 ring-white ring-offset-2"
                    : "opacity-50 group-hover/dot:opacity-100"
                }`}
              />
            </button>
          );
        })}
      </div>

      <select
        aria-label="Đã chỉnh hay chưa"
        title="Ảnh mới chỉ được cân theo cảnh thì tính là chưa chỉnh"
        value={filter.edited === undefined ? "" : String(filter.edited)}
        onChange={(e) => {
          setEdited(e.target.value ? e.target.value === "true" : undefined);
          e.currentTarget.blur();
        }}
        className={SELECT}
      >
        <option value="">Đã và chưa chỉnh</option>
        <option value="true">Đã chỉnh{inBrackets(editedCounts?.edited)}</option>
        <option value="false">Chưa chỉnh{inBrackets(editedCounts?.untouched)}</option>
      </select>

      {hasScores ? (
        <>
          <select
            aria-label="Điểm AI tối thiểu"
            value={filter.minScore ?? ""}
            onChange={(e) => {
              setMinScore(e.target.value ? Number(e.target.value) : undefined);
              e.currentTarget.blur();
            }}
            className={SELECT}
          >
            <option value="">Mọi điểm AI</option>
            {[50, 60, 70, 80, 90].map((v) => (
              <option key={v} value={v / 100}>
                Điểm từ {v}
              </option>
            ))}
          </select>
          <button
            type="button"
            aria-pressed={filter.collapseBursts ?? false}
            onClick={() => setCollapse(!filter.collapseBursts)}
            title="Mỗi nhóm chụp liên tiếp chỉ hiện ảnh tốt nhất và ảnh được giữ"
            className={`flex h-8 items-center gap-1.5 rounded-md px-2.5 text-[13px] transition-colors ${
              filter.collapseBursts
                ? "bg-neutral-700 text-neutral-50"
                : "hover:bg-raised text-neutral-400 hover:text-neutral-100"
            }`}
          >
            <Icon name="stack" />
            Thu gọn nhóm
          </button>
        </>
      ) : null}

      {sources.length > 1 ? (
        <select
          aria-label="Thư mục nguồn"
          value={filter.sourceId ?? ""}
          onChange={(e) => {
            setSource(e.target.value ? Number(e.target.value) : undefined);
            e.currentTarget.blur();
          }}
          className={`${SELECT} max-w-52`}
        >
          <option value="">Mọi thư mục ({sources.length})</option>
          {sources.map((src) => (
            <option key={src.id} value={src.id}>
              {src.path}
            </option>
          ))}
        </select>
      ) : null}

      <div className="flex items-center gap-1">
        {collections.length > 0 ? (
          <select
            aria-label="Bộ sưu tập"
            value={filter.collectionId ?? ""}
            onChange={(e) => {
              setCollection(e.target.value ? Number(e.target.value) : undefined);
              e.currentTarget.blur();
            }}
            className={`${SELECT} max-w-52`}
          >
            <option value="">Mọi bộ sưu tập</option>
            {collections.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name} ({c.photoCount.toLocaleString("vi-VN")})
              </option>
            ))}
          </select>
        ) : null}
        {current ? (
          <IconButton
            icon="close"
            label={`Xoá bộ sưu tập "${current.name}"`}
            disabled={deleteMut.isPending}
            onClick={removeCurrent}
          />
        ) : null}
        <Button
          variant="ghost"
          icon="list"
          title="Dán mã ảnh hoặc thả ảnh khách gửi để tìm ra đúng những ảnh đó"
          onClick={() => setListOpen(true)}
        >
          Danh sách khách gửi
        </Button>
        {cameraCount > 1 ? (
          <Button
            variant="ghost"
            icon="clock"
            title="Chỉnh đồng hồ các máy cho khớp nhau để ảnh xếp đúng thứ tự"
            onClick={() => setClockOpen(true)}
          >
            Giờ máy ảnh
          </Button>
        ) : null}
      </div>
      {clockOpen ? <CameraClockDialog onClose={() => setClockOpen(false)} /> : null}
      {listOpen ? <ClientListDialog onClose={() => setListOpen(false)} /> : null}

      {hasActiveFilter(filter) ? (
        <Button variant="ghost" onClick={clearFilters}>
          Xoá lọc
        </Button>
      ) : null}

      <TileSizeSlider
        value={tileSize}
        min={140}
        max={320}
        onChange={setTileSize}
        className="ml-auto"
      />
    </div>
  );
}
