/**
 * @module modules/library/components/library-toolbar
 * Đầu trang Thư viện, ba hàng: (1) tên dự án, nhập và xuất ảnh; (2) các bước chọn ảnh theo thứ tự
 * Phân tích AI → Lọc tự động → Duyệt nhóm; (3) bộ lọc lưới. Chỉ việc nên làm tiếp theo mang màu
 * nhấn, để người dùng luôn biết bấm vào đâu.
 */
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { Button, Icon, IconButton } from "@/core/ui";
import { CullingBar, useCullingOverview } from "@/modules/culling";
import { pickFolder } from "../api/library.api";
import { libraryKeys } from "../api/library.keys";
import { useAnalysisProgress } from "../hooks/use-analysis";
import { useCloseProject, useImportSource } from "../hooks/use-library";
import { hasActiveFilter, useLibraryStore } from "../store/library.store";
import type { OpenProjectInfo, Source } from "../types";
import { AnalysisControl } from "./analysis-control";
import { LibraryFilters } from "./library-filters";

/** Thuộc tính của {@link LibraryToolbar}. */
export interface LibraryToolbarProps {
  /** Thông tin dự án đang mở. */
  project: OpenProjectInfo;
  /** Tổng số ảnh khớp bộ lọc hiện tại. */
  totalPhotos: number;
  /** Danh sách thư mục nguồn đã nhập. */
  sources: Source[];
  /** Mở hộp thoại Xuất (module `export`, nối ở tầng `app`). */
  onExport: () => void;
}

/** Chọn thư mục rồi xếp hàng nhập; `error` là lỗi của lần gần nhất. */
export function useImportFolder() {
  const [error, setError] = useState<string | null>(null);
  const mutation = useImportSource();
  const run = async () => {
    setError(null);
    try {
      const folder = await pickFolder("Chọn thư mục chứa ảnh RAW / JPEG");
      if (folder) await mutation.mutateAsync(folder);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  return { run, error, isPending: mutation.isPending };
}

/** Thanh điều khiển và lọc của màn hình Thư viện. */
export function LibraryToolbar({ project, totalPhotos, sources, onExport }: LibraryToolbarProps) {
  const qc = useQueryClient();
  const filter = useLibraryStore((s) => s.filter);
  const importProgress = useLibraryStore((s) => s.importProgress);
  const setBurstReviewId = useLibraryStore((s) => s.setBurstReviewId);
  const analysis = useAnalysisProgress().data;
  const scored = useCullingOverview().data?.scores.length ?? 0;
  const importFolder = useImportFolder();
  const closeMut = useCloseProject();

  const total = analysis?.total ?? 0;
  const analyzed = analysis?.analyzed ?? 0;
  /** Đã đi hết các bước chọn ảnh: việc tiếp theo là xuất. */
  const readyToExport = total > 0 && analyzed >= total && scored >= analyzed;
  const count = (n: number) => n.toLocaleString("vi-VN");

  return (
    <header className="shrink-0 border-b border-black/60">
      <div className="bg-panel flex min-h-13 flex-wrap items-center gap-x-3 gap-y-2 px-4 py-2">
        <h1 className="truncate text-base font-semibold text-neutral-50">{project.name}</h1>
        <span className="text-[13px] text-neutral-400 tabular-nums">
          {hasActiveFilter(filter) && total > 0
            ? `${count(totalPhotos)} trong ${count(total)} ảnh`
            : `${count(totalPhotos)} ảnh`}
        </span>
        {importProgress !== null ? (
          <span className="text-lamp-300 flex items-center gap-2 text-[13px]" role="status">
            Đang nhập {Math.round(importProgress * 100)}%
            <span className="h-1 w-24 overflow-hidden rounded-full bg-neutral-700">
              <span
                className="bg-lamp-400 block h-full transition-all"
                style={{ width: `${Math.round(importProgress * 100)}%` }}
              />
            </span>
          </span>
        ) : null}
        <div className="ml-auto flex items-center gap-1.5">
          <Button
            icon="import"
            disabled={importFolder.isPending}
            onClick={() => void importFolder.run()}
          >
            {importFolder.isPending ? "Đang xếp hàng…" : "Nhập ảnh"}
          </Button>
          <Button
            icon="export"
            variant={readyToExport ? "primary" : "secondary"}
            disabled={total === 0}
            onClick={onExport}
          >
            Xuất ảnh
          </Button>
          <IconButton
            icon="eject"
            label="Đóng dự án"
            disabled={closeMut.isPending}
            onClick={() => closeMut.mutate()}
          />
        </div>
      </div>

      {importFolder.error ? (
        <p role="alert" className="bg-red-950/60 px-4 py-2 text-[13px] text-red-300">
          {importFolder.error}
        </p>
      ) : null}

      {total > 0 ? (
        <>
          <div className="bg-bar flex min-h-11 flex-wrap items-center gap-x-3 gap-y-1.5 px-4 py-1.5 text-[13px]">
            <AnalysisControl />
            {analyzed > 0 ? <Icon name="right" className="h-3 w-3 text-neutral-600" /> : null}
            <CullingBar
              analyzed={analyzed}
              analyzing={(analysis?.pending ?? 0) > 0}
              isNext={analyzed >= total}
              onApplied={() => void qc.invalidateQueries({ queryKey: libraryKeys.photosRoot() })}
              onReview={setBurstReviewId}
            />
          </div>
          <LibraryFilters sources={sources} hasScores={scored > 0} />
        </>
      ) : null}
    </header>
  );
}
