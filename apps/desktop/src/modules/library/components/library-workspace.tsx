/**
 * @module modules/library/components/library-workspace
 * Không gian làm việc chính của màn hình Thư viện (W1): điều phối màn chào dự án, thanh
 * công cụ, lời nhắc khôi phục sidecar, lưới ảnh ảo hoá, chế độ xem lớn, màn duyệt nhóm, sự kiện job nền và
 * phím tắt. Lưới và ảnh xem lớn dùng chung một bộ vẽ ảnh đã chỉnh.
 */
import { useCallback, useMemo, useState } from "react";
import { Button, EmptyState, useCardInset } from "@/core/ui";
import { BurstReview, useScoreMap } from "@/modules/culling";
import { EditedPhotoProvider } from "@/modules/edited-photo";
import { useHoldOriginal } from "../hooks/use-hold-original";
import {
  useCurrentProject,
  useJobEvents,
  usePhotos,
  useSetFlag,
  useSources,
} from "../hooks/use-library";
import { useLibraryShortcuts } from "../hooks/use-library-shortcuts";
import { hasActiveFilter, useLibraryStore } from "../store/library.store";
import { LibraryToolbar, useImportFolder } from "./library-toolbar";
import { PhotoGrid } from "./photo-grid";
import { PhotoLoupe } from "./photo-loupe";
import { ProjectWelcome } from "./project-welcome";
import { SelectionBar } from "./selection-bar";
import { SidecarRestoreBanner } from "./sidecar-restore-banner";

/** Thuộc tính của {@link LibraryWorkspace}. */
export interface LibraryWorkspaceProps {
  /** Mở hộp thoại Xuất (module `export`, nối ở tầng `app`) cho bộ sưu tập đang xem, nếu có. */
  onExport: (collectionId?: number) => void;
}

/** Chỗ của thanh thao tác với ảnh đang chọn, ở dưới lưới (px). */
const SELECTION_BAR_SPACE = 64;

/** Thành phần chính của route `/library`. */
export function LibraryWorkspace({ onExport }: LibraryWorkspaceProps) {
  const [columns, setColumns] = useState(4);
  const filter = useLibraryStore((s) => s.filter);
  const loupePhotoId = useLibraryStore((s) => s.loupePhotoId);
  const burstReviewId = useLibraryStore((s) => s.burstReviewId);
  const setBurstReviewId = useLibraryStore((s) => s.setBurstReviewId);
  const showOriginal = useLibraryStore((s) => s.showOriginal);

  const clearFilters = useLibraryStore((s) => s.clearFilters);
  const importFolder = useImportFolder();

  const projectQuery = useCurrentProject();
  const project = projectQuery.data ?? null;
  const hasProject = project !== null;

  useJobEvents(hasProject);
  const sourcesQuery = useSources(hasProject);
  const photosQuery = usePhotos(filter, hasProject);

  const photos = photosQuery.data?.items ?? [];
  const totalPhotos = photosQuery.data?.total ?? 0;
  const orderedIds = useMemo(() => photos.map((p) => p.id), [photos]);

  const scores = useScoreMap(hasProject);
  const burstOf = useCallback((id: number) => scores.get(id)?.burstId ?? null, [scores]);
  const { mutate: mutateFlag } = useSetFlag();

  useLibraryShortcuts(orderedIds, columns, burstOf, hasProject);
  useHoldOriginal(hasProject);
  useCardInset(0, SELECTION_BAR_SPACE);

  if (projectQuery.isPending) {
    return (
      <div className="flex h-full items-center justify-center text-sm text-neutral-400">
        Đang kiểm tra dự án...
      </div>
    );
  }

  if (projectQuery.isError) {
    return (
      <div className="p-6">
        <EmptyState title="Không kết nối được Rust core">{projectQuery.error.message}</EmptyState>
      </div>
    );
  }

  if (!project) {
    return <ProjectWelcome />;
  }

  return (
    <EditedPhotoProvider>
      <div className="flex h-full flex-col overflow-hidden">
        <LibraryToolbar
          project={project}
          totalPhotos={totalPhotos}
          sources={sourcesQuery.data ?? []}
          onExport={onExport}
        />
        <SidecarRestoreBanner enabled={hasProject} />

        {photosQuery.isPending ? (
          <div className="flex-1" />
        ) : photos.length > 0 ? (
          <div className="relative flex min-h-0 flex-1 flex-col">
            <PhotoGrid photos={photos} scores={scores} onColumnsChange={setColumns} />
            <SelectionBar photos={photos} />
            {showOriginal ? (
              <span
                role="status"
                className="pointer-events-none absolute top-3 left-1/2 z-20 -translate-x-1/2 rounded-md bg-black/80 px-3 py-1.5 text-[13px] text-neutral-100"
              >
                Đang xem ảnh gốc
              </span>
            ) : null}
          </div>
        ) : (
          <div className="min-h-0 flex-1 p-6">
            {hasActiveFilter(filter) ? (
              <EmptyState
                icon="filter"
                title="Không có ảnh nào khớp bộ lọc"
                action={<Button onClick={clearFilters}>Xoá lọc</Button>}
              />
            ) : (
              <EmptyState
                icon="import"
                title="Dự án chưa có ảnh"
                action={
                  <Button
                    variant="primary"
                    icon="import"
                    disabled={importFolder.isPending}
                    onClick={() => void importFolder.run()}
                  >
                    Nhập ảnh
                  </Button>
                }
              >
                Chọn thư mục chứa ảnh RAW hoặc JPEG. Ảnh gốc chỉ được đọc, không bị di chuyển hay
                sửa.
                {importFolder.error ? (
                  <p className="mt-2 text-red-300">{importFolder.error}</p>
                ) : null}
              </EmptyState>
            )}
          </div>
        )}

        {loupePhotoId !== null && <PhotoLoupe photos={photos} photoId={loupePhotoId} />}
        {burstReviewId !== null && (
          <BurstReview
            burstId={burstReviewId}
            onChangeBurst={setBurstReviewId}
            onClose={() => setBurstReviewId(null)}
            onSetFlag={(ids, flag) => mutateFlag({ ids, flag })}
          />
        )}
      </div>
    </EditedPhotoProvider>
  );
}
