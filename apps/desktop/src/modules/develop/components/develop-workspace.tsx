/**
 * @module modules/develop/components/develop-workspace
 * Không gian làm việc chính của màn hình Develop (`/develop/:photoId`):
 * tải ảnh làm việc `RGBA16F`, đồng bộ recipe với `pa-catalog` (tự động lưu sau 800 ms
 * ngừng kéo thanh trượt), phím tắt `\` (Trước/Sau), `Ctrl+Z`/`Ctrl+Y` và `Esc` về Thư viện.
 */
import { defaultRecipe } from "@photo-auto/gl-pipeline";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { useNavigate } from "react-router";
import { EmptyState } from "@/core/ui";
import {
  getRecipe,
  listHistory,
  loadHistoryRecipe,
  prepareFrame,
  saveRecipe,
} from "../api/develop.api";
import { developKeys } from "../api/develop.keys";
import { useDevelopStore } from "../store/develop.store";
import { DevelopCanvas } from "./develop-canvas";
import { DevelopControls } from "./develop-controls";

/** Thuộc tính của {@link DevelopWorkspace}. */
export interface DevelopWorkspaceProps {
  /** Định danh ảnh cần chỉnh sửa. */
  photoId: number;
}

function basename(path: string): string {
  const idx = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return idx >= 0 ? path.slice(idx + 1) : path;
}

/** Màn hình Develop chỉnh màu real-time cho một ảnh. */
export function DevelopWorkspace({ photoId }: DevelopWorkspaceProps) {
  const navigate = useNavigate();
  const qc = useQueryClient();

  const recipe = useDevelopStore((s) => s.recipe);
  const dirty = useDevelopStore((s) => s.dirty);
  const lastLabel = useDevelopStore((s) => s.lastLabel);
  const hydrate = useDevelopStore((s) => s.hydrate);
  const markSaved = useDevelopStore((s) => s.markSaved);

  const frameQuery = useQuery({
    queryKey: developKeys.frame(photoId),
    queryFn: () => prepareFrame(photoId),
    staleTime: 60_000,
  });

  const recipeQuery = useQuery({
    queryKey: developKeys.recipe(photoId),
    queryFn: () => getRecipe(photoId),
  });

  const historyQuery = useQuery({
    queryKey: developKeys.history(photoId),
    queryFn: () => listHistory(photoId),
  });

  const saveMut = useMutation({
    mutationFn: () => saveRecipe(photoId, recipe, lastLabel),
    onSuccess: () => {
      markSaved();
      void qc.invalidateQueries({ queryKey: developKeys.recipe(photoId) });
      void qc.invalidateQueries({ queryKey: developKeys.history(photoId) });
    },
  });

  // Nạp recipe vào store khi mở ảnh mới.
  useEffect(() => {
    if (recipeQuery.isSuccess) {
      hydrate(recipeQuery.data?.recipe ?? defaultRecipe());
    }
  }, [recipeQuery.isSuccess, recipeQuery.data, hydrate]);

  // Tự động lưu debounce 800 ms sau khi ngừng kéo thanh trượt.
  useEffect(() => {
    if (!dirty) return;
    const timer = window.setTimeout(() => {
      if (!saveMut.isPending) {
        saveMut.mutate();
      }
    }, 800);
    return () => window.clearTimeout(timer);
  }, [dirty, saveMut]);

  // Phím tắt màn hình Develop.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
      const store = useDevelopStore.getState();
      if (e.key === "\\") {
        e.preventDefault();
        store.toggleBeforeMode();
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") {
        e.preventDefault();
        if (e.shiftKey) store.redo();
        else store.undo();
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "y") {
        e.preventDefault();
        store.redo();
      } else if (e.key === "Escape") {
        void navigate("/library");
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [navigate]);

  const handleRestoreHistory = async (seq: number) => {
    const restored = await loadHistoryRecipe(photoId, seq);
    hydrate(restored);
  };

  if (frameQuery.isPending) {
    return (
      <div className="flex h-full items-center justify-center text-sm text-neutral-400">
        Đang giải mã RAW sang ảnh làm việc (Rec.2020 f16)...
      </div>
    );
  }

  if (frameQuery.isError) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-4 p-6">
        <EmptyState title="Không mở được ảnh trong Develop">{frameQuery.error.message}</EmptyState>
        <button
          type="button"
          onClick={() => void navigate("/library")}
          className="rounded border border-neutral-700 px-3 py-1.5 text-xs text-neutral-200 hover:bg-neutral-800"
        >
          ← Quay lại Thư viện
        </button>
      </div>
    );
  }

  const frame = frameQuery.data;

  return (
    <div className="flex h-full flex-col overflow-hidden">
      <header className="flex items-center justify-between border-b border-neutral-800 bg-neutral-950 px-4 py-2 text-xs">
        <div className="flex items-center gap-3">
          <button
            type="button"
            onClick={() => void navigate("/library")}
            className="rounded border border-neutral-700 px-2.5 py-1 text-neutral-200 hover:bg-neutral-800"
          >
            ← Thư viện (Esc)
          </button>
          <span className="font-medium text-neutral-100">{basename(frame.photo.sourcePath)}</span>
          <span className="text-neutral-500">
            {frame.width}×{frame.height} · Rec.2020 f16
          </span>
        </div>
        <div className="text-neutral-400">
          {[frame.photo.cameraModel, frame.photo.lens].filter(Boolean).join(" · ")}
        </div>
      </header>

      <div className="flex flex-1 overflow-hidden">
        <DevelopCanvas frame={frame} />
        <DevelopControls
          history={historyQuery.data ?? []}
          onRestoreHistory={handleRestoreHistory}
          onSaveNow={() => saveMut.mutate()}
          saving={saveMut.isPending}
        />
      </div>
    </div>
  );
}
