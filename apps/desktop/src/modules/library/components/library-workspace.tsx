/**
 * @module modules/library/components/library-workspace
 * Không gian làm việc chính của màn hình Thư viện (W1): điều phối màn chào dự án, thanh
 * công cụ, lời nhắc khôi phục sidecar, lưới ảnh ảo hoá, chế độ xem lớn, sự kiện job nền và
 * phím tắt.
 */
import { useMemo, useState } from "react";
import { EmptyState } from "@/core/ui";
import {
  useCurrentProject,
  useJobCounts,
  useJobEvents,
  usePhotos,
  useSources,
} from "../hooks/use-library";
import { useLibraryShortcuts } from "../hooks/use-library-shortcuts";
import { useLibraryStore } from "../store/library.store";
import { LibraryToolbar } from "./library-toolbar";
import { PhotoGrid } from "./photo-grid";
import { PhotoLoupe } from "./photo-loupe";
import { ProjectWelcome } from "./project-welcome";
import { SidecarRestoreBanner } from "./sidecar-restore-banner";

/** Thành phần chính của route `/library`. */
export function LibraryWorkspace() {
  const [columns, setColumns] = useState(4);
  const filter = useLibraryStore((s) => s.filter);
  const loupePhotoId = useLibraryStore((s) => s.loupePhotoId);

  const projectQuery = useCurrentProject();
  const project = projectQuery.data ?? null;
  const hasProject = project !== null;

  useJobEvents(hasProject);
  const sourcesQuery = useSources(hasProject);
  const photosQuery = usePhotos(filter, hasProject);
  const jobCountsQuery = useJobCounts(hasProject);

  const photos = photosQuery.data?.items ?? [];
  const totalPhotos = photosQuery.data?.total ?? 0;
  const orderedIds = useMemo(() => photos.map((p) => p.id), [photos]);

  useLibraryShortcuts(orderedIds, columns, hasProject);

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
    <div className="flex h-full flex-col overflow-hidden">
      <LibraryToolbar
        project={project}
        totalPhotos={totalPhotos}
        sources={sourcesQuery.data ?? []}
        jobCounts={jobCountsQuery.data}
      />
      <SidecarRestoreBanner enabled={hasProject} />

      {photos.length === 0 ? (
        <div className="flex flex-1 items-center justify-center p-6">
          <EmptyState
            title={totalPhotos === 0 ? "Chưa có ảnh nào trong dự án" : "Không có ảnh khớp bộ lọc"}
          >
            Bấm <strong>+ Nhập thư mục</strong> ở góc trên để quét ảnh RAW / JPEG và tạo thumbnail
            tự động.
          </EmptyState>
        </div>
      ) : (
        <PhotoGrid photos={photos} onColumnsChange={setColumns} />
      )}

      {loupePhotoId !== null && <PhotoLoupe photos={photos} photoId={loupePhotoId} />}
    </div>
  );
}
