/**
 * @module modules/develop/components/develop-workspace
 * Không gian làm việc của màn hình Develop (`/develop/:photoId`). Bố cục theo các app chỉnh
 * ảnh chuyên nghiệp:
 *
 * ```
 * ┌──────────────── Toolbar ────────────────┐
 * │ Panel trái │     Ảnh (canvas)  │ Panel phải │
 * │ Preset     │                   │ Histogram  │
 * │ Lịch sử    ├─ Trước/Sau · zoom ┤ Công cụ    │
 * ├──────────────── Filmstrip ──────────────┤
 * ```
 *
 * Tải ảnh làm việc `RGBA16F`, đồng bộ recipe với `pa-catalog` (tự lưu sau 800 ms ngừng chỉnh,
 * và lưu ngay trước khi chuyển ảnh). Bố cục giữ nguyên khi chuyển ảnh, chỉ vùng ảnh hiện
 * trạng thái đang tải.
 *
 * Phím tắt: `←`/`→` ảnh trước/sau, `\` Trước/Sau toàn ảnh, `Y` thanh quét Trước/Sau,
 * `Z` Vừa khung ↔ 100%, `Ctrl+Z`/`Ctrl+Y`,
 * `Ctrl+Shift+C`/`V` sao chép/dán chỉnh sửa, `Ctrl+Shift+R` đặt lại, `Ctrl+Shift+E` xuất, `Tab` ẩn/hiện hai panel,
 * `F6` filmstrip, `F7` panel trái, `F8` panel phải, `Esc` về Thư viện, `R` công cụ Cắt & Xoay.
 * Khi đang mở công cụ Cắt, `Esc`, mũi tên và `\` thuộc về công cụ Cắt (xem `develop-canvas`).
 */
import { defaultRecipe } from "@photo-auto/gl-pipeline";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router";
import {
  copyRecipeToClipboard,
  getCopiedRecipe,
  subscribeRecipeClipboard,
} from "@/core/lib/recipe-clipboard";
import {
  deletePreset,
  getRecipe,
  importXmpPresets,
  listHistory,
  listPresets,
  listProjectPhotos,
  loadHistoryRecipe,
  prepareFrame,
  savePreset,
  saveRecipe,
  writeSidecar,
} from "../api/develop.api";
import { developKeys } from "../api/develop.keys";
import { useCreativeLutSync } from "../hooks/use-creative-lut-sync";
import { useDevelopStore } from "../store/develop.store";
import { DevelopCanvas } from "./develop-canvas";
import { DevelopControls } from "./develop-controls";
import { DevelopFilmstrip, type FilmstripFilter } from "./develop-filmstrip";
import { DevelopLeftPanel } from "./develop-left-panel";
import { DevelopToolbar, type PanelVisibility } from "./develop-toolbar";

/** Thuộc tính của {@link DevelopWorkspace}. */
export interface DevelopWorkspaceProps {
  /** Định danh ảnh cần chỉnh sửa. */
  photoId: number;
  /**
   * Mở hộp thoại Xuất (do lớp `app` nối với module `export`).
   * @param currentPhotoId ảnh đang chỉnh
   * @param currentFileName tên file ảnh đang chỉnh (để hiện tên file ví dụ)
   */
  onExport: (currentPhotoId: number, currentFileName: string) => void;
}

/** Trích tên file từ đường dẫn. */
function basename(path: string): string {
  const idx = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return idx >= 0 ? path.slice(idx + 1) : path;
}

/** Màn hình Develop chỉnh màu real-time cho một ảnh. */
export function DevelopWorkspace({ photoId, onExport }: DevelopWorkspaceProps) {
  const navigate = useNavigate();
  const qc = useQueryClient();
  useCreativeLutSync();
  const [hasClipboard, setHasClipboard] = useState(() => getCopiedRecipe() !== null);
  const [toast, setToast] = useState<string | null>(null);
  const [panels, setPanels] = useState<PanelVisibility>({
    left: true,
    right: true,
    filmstrip: true,
  });
  const [filter, setFilter] = useState<FilmstripFilter>("all");

  const recipe = useDevelopStore((s) => s.recipe);
  const dirty = useDevelopStore((s) => s.dirty);
  const lastLabel = useDevelopStore((s) => s.lastLabel);
  const canUndo = useDevelopStore((s) => s.past.length > 0);
  const canRedo = useDevelopStore((s) => s.future.length > 0);
  const hydrate = useDevelopStore((s) => s.hydrate);
  const updateRecipe = useDevelopStore((s) => s.updateRecipe);
  const markSaved = useDevelopStore((s) => s.markSaved);
  const undo = useDevelopStore((s) => s.undo);
  const redo = useDevelopStore((s) => s.redo);

  useEffect(() => subscribeRecipeClipboard(() => setHasClipboard(getCopiedRecipe() !== null)), []);

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    window.setTimeout(() => setToast((cur) => (cur === msg ? null : cur)), 2400);
  }, []);

  // ── Dữ liệu ──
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
  const presetsQuery = useQuery({
    queryKey: developKeys.presets(),
    queryFn: listPresets,
  });
  const photosQuery = useQuery({
    queryKey: developKeys.photoList(),
    queryFn: () => listProjectPhotos(500),
    staleTime: 30_000,
  });

  const allPhotos = photosQuery.data ?? [];
  const visiblePhotos = useMemo(() => {
    if (filter === "pick") return allPhotos.filter((p) => p.flag === "pick");
    if (filter === "rated") return allPhotos.filter((p) => p.rating > 0);
    return allPhotos;
  }, [allPhotos, filter]);
  const currentIndex = visiblePhotos.findIndex((p) => p.id === photoId);
  const currentListItem = allPhotos.find((p) => p.id === photoId);

  const frame = frameQuery.data ?? null;
  const fileName = frame
    ? basename(frame.photo.sourcePath)
    : currentListItem
      ? basename(currentListItem.sourcePath)
      : `Ảnh #${photoId}`;

  // ── Lưu ──
  const saveMut = useMutation({
    mutationFn: () => saveRecipe(photoId, recipe, lastLabel),
    onSuccess: () => {
      markSaved();
      void qc.invalidateQueries({ queryKey: developKeys.recipe(photoId) });
      void qc.invalidateQueries({ queryKey: developKeys.history(photoId) });
    },
  });

  const sidecarMut = useMutation({
    mutationFn: () => writeSidecar(photoId),
    onSuccess: (path) => showToast(`Đã ghi ${basename(path)}`),
    onError: (err) => showToast(`Lỗi ghi sidecar: ${err.message}`),
  });

  useEffect(() => {
    if (recipeQuery.isSuccess) {
      hydrate(recipeQuery.data?.recipe ?? defaultRecipe());
    }
  }, [recipeQuery.isSuccess, recipeQuery.data, hydrate]);

  useEffect(() => {
    if (!dirty) return;
    const timer = window.setTimeout(() => {
      if (!saveMut.isPending) saveMut.mutate();
    }, 800);
    return () => window.clearTimeout(timer);
  }, [dirty, saveMut]);

  /**
   * Chuyển sang ảnh khác. Lưu ngay chỉnh sửa đang chờ của ảnh hiện tại (gắn đúng `photoId`
   * hiện tại) để bộ hẹn giờ tự lưu không ghi nhầm recipe cũ vào ảnh mới.
   */
  const goToPhoto = useCallback(
    (id: number) => {
      if (id === photoId) return;
      const state = useDevelopStore.getState();
      if (state.dirty) {
        const pendingRecipe = state.recipe;
        const pendingLabel = state.lastLabel;
        const fromId = photoId;
        state.markSaved();
        void saveRecipe(fromId, pendingRecipe, pendingLabel).then(() => {
          void qc.invalidateQueries({ queryKey: developKeys.recipe(fromId) });
          void qc.invalidateQueries({ queryKey: developKeys.history(fromId) });
        });
      }
      void navigate(`/develop/${id}`);
    },
    [photoId, navigate, qc],
  );

  const stepPhoto = useCallback(
    (dir: -1 | 1) => {
      if (visiblePhotos.length === 0) return;
      const nextIndex =
        currentIndex < 0 ? 0 : Math.min(visiblePhotos.length - 1, Math.max(0, currentIndex + dir));
      const next = visiblePhotos[nextIndex];
      if (next) goToPhoto(next.id);
    },
    [visiblePhotos, currentIndex, goToPhoto],
  );

  /** Mở hộp thoại Xuất; lưu chỉnh sửa đang chờ trước để file xuất có recipe mới nhất. */
  const openExport = useCallback(() => {
    if (useDevelopStore.getState().dirty && !saveMut.isPending) saveMut.mutate();
    onExport(photoId, fileName);
  }, [onExport, photoId, fileName, saveMut]);

  const togglePanel = useCallback((panel: keyof PanelVisibility) => {
    setPanels((p) => ({ ...p, [panel]: !p[panel] }));
  }, []);

  const copyEdits = useCallback(() => {
    copyRecipeToClipboard(useDevelopStore.getState().recipe);
    showToast("Đã sao chép chỉnh sửa");
  }, [showToast]);

  const pasteEdits = useCallback(() => {
    const copied = getCopiedRecipe();
    if (!copied) return;
    updateRecipe(() => copied, "Dán chỉnh sửa", true);
    showToast("Đã dán chỉnh sửa");
  }, [updateRecipe, showToast]);

  // ── Phím tắt ──
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const t = e.target;
      if (t instanceof HTMLInputElement && t.type !== "range" && t.type !== "checkbox") return;
      if (t instanceof HTMLTextAreaElement) return;
      const store = useDevelopStore.getState();
      const mod = e.ctrlKey || e.metaKey;
      const key = e.key.toLowerCase();

      if (mod && key === "z") {
        e.preventDefault();
        if (e.shiftKey) store.redo();
        else store.undo();
      } else if (mod && key === "y") {
        e.preventDefault();
        store.redo();
      } else if (mod && e.shiftKey && key === "c") {
        e.preventDefault();
        copyEdits();
      } else if (mod && e.shiftKey && key === "v") {
        e.preventDefault();
        pasteEdits();
      } else if (mod && e.shiftKey && key === "e") {
        e.preventDefault();
        openExport();
      } else if (mod && e.shiftKey && key === "r") {
        e.preventDefault();
        store.resetRecipe();
      } else if (mod || e.altKey) {
        // Các tổ hợp khác để hệ thống xử lý.
      } else if (store.cropMode) {
        // Công cụ Cắt tự xử lý phím của nó (develop-canvas, pha capture).
      } else if (e.key === "\\") {
        e.preventDefault();
        store.toggleBeforeMode();
      } else if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
        // Thanh trượt đang focus thì để mũi tên chỉnh giá trị.
        if (t instanceof HTMLInputElement) return;
        e.preventDefault();
        stepPhoto(e.key === "ArrowLeft" ? -1 : 1);
      } else if (e.key === "Tab") {
        // Đang focus thanh trượt thì để Tab chuyển focus như bình thường.
        if (t instanceof HTMLInputElement) return;
        e.preventDefault();
        setPanels((p) => {
          const show = !(p.left || p.right);
          return { ...p, left: show, right: show };
        });
      } else if (e.key === "F6") {
        e.preventDefault();
        togglePanel("filmstrip");
      } else if (e.key === "F7") {
        e.preventDefault();
        togglePanel("left");
      } else if (e.key === "F8") {
        e.preventDefault();
        togglePanel("right");
      } else if (e.key === "Escape") {
        void navigate("/library");
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [navigate, copyEdits, pasteEdits, stepPhoto, togglePanel, openExport]);

  const size = frame ? { width: frame.width, height: frame.height } : null;
  const sourceSize = useMemo(() => {
    if (!frame) return null;
    const { width, height, orientation } = frame.photo;
    if (!width || !height) return { width: frame.width, height: frame.height };
    // EXIF orientation 5–8 xoay 90°: đổi chiều để khớp ảnh làm việc.
    return orientation >= 5 && orientation <= 8
      ? { width: height, height: width }
      : { width, height };
  }, [frame]);

  const handleRestoreHistory = async (seq: number) => {
    const restored = await loadHistoryRecipe(photoId, seq);
    updateRecipe(() => restored, `Quay về mốc #${seq}`, true);
  };

  return (
    <div className="flex h-full flex-col overflow-hidden bg-[#121214] text-neutral-200 select-none">
      <DevelopToolbar
        fileName={fileName}
        position={currentIndex >= 0 ? currentIndex + 1 : null}
        total={visiblePhotos.length}
        toast={toast}
        dirty={dirty}
        saving={saveMut.isPending}
        canUndo={canUndo}
        canRedo={canRedo}
        panels={panels}
        sidecarBusy={sidecarMut.isPending}
        onBack={() => void navigate("/library")}
        onUndo={undo}
        onRedo={redo}
        onTogglePanel={togglePanel}
        onSidecar={() => sidecarMut.mutate()}
        onSave={() => saveMut.mutate()}
        onExport={openExport}
      />

      <div className="flex min-h-0 flex-1">
        {panels.left && (
          <DevelopLeftPanel
            presets={presetsQuery.data ?? []}
            history={historyQuery.data ?? []}
            hasClipboard={hasClipboard}
            onRestoreHistory={(seq) => void handleRestoreHistory(seq)}
            onSavePreset={async (name, includeWb) => {
              await savePreset(name, includeWb, useDevelopStore.getState().recipe);
              await qc.invalidateQueries({ queryKey: developKeys.presets() });
              showToast(`Đã lưu preset "${name}"`);
            }}
            onImportXmp={async (folderMode) => {
              const count = await importXmpPresets(folderMode);
              if (count > 0) {
                await qc.invalidateQueries({ queryKey: developKeys.presets() });
                await qc.invalidateQueries({ queryKey: ["library", "presets"] });
                showToast(`Đã nhập ${count} preset .xmp`);
              }
            }}
            onDeletePreset={(id) => {
              void deletePreset(id).then(() =>
                qc.invalidateQueries({ queryKey: developKeys.presets() }),
              );
            }}
            onCopy={copyEdits}
            onPaste={pasteEdits}
          />
        )}

        <DevelopCanvas
          frame={frame}
          frameError={frameQuery.isError ? frameQuery.error.message : null}
          sourceSize={sourceSize}
        />

        {panels.right && (
          <DevelopControls
            size={size}
            sourceSize={sourceSize}
            shot={
              frame
                ? {
                    iso: frame.photo.iso,
                    focalMm: frame.photo.focalMm,
                    aperture: frame.photo.aperture,
                    shutterS: frame.photo.shutterS,
                  }
                : null
            }
          />
        )}
      </div>

      {panels.filmstrip && (
        <DevelopFilmstrip
          currentPhotoId={photoId}
          photos={visiblePhotos}
          totalCount={allPhotos.length}
          filter={filter}
          onFilterChange={setFilter}
          onSelectPhoto={goToPhoto}
          onStep={stepPhoto}
        />
      )}
    </div>
  );
}
