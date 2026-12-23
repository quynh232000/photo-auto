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
 * và lưu ngay khi chuyển ảnh hoặc rời màn hình). Bố cục giữ nguyên khi chuyển ảnh, chỉ vùng ảnh hiện
 * trạng thái đang tải.
 *
 * Phím tắt: `←`/`→` ảnh trước/sau, `\` Trước/Sau toàn ảnh, `Y` thanh quét Trước/Sau,
 * `Z` Vừa khung ↔ 100%, `Ctrl+Z`/`Ctrl+Y`,
 * `Ctrl+Shift+C`/`V` sao chép/dán chỉnh sửa, `Ctrl+Shift+R` đặt lại, `Ctrl+Shift+E` xuất, `Tab` ẩn/hiện hai panel,
 * `F6` filmstrip, `F7` panel trái, `F8` panel phải, `Esc` về màn trước, `R` công cụ Cắt & Xoay.
 * Khi đang mở công cụ Cắt, `Esc`, mũi tên và `\` thuộc về công cụ Cắt (xem `develop-canvas`).
 */
import { defaultRecipe, type EditRecipe } from "@photo-auto/gl-pipeline";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useLocation, useNavigate } from "react-router";
import type { BackState, BackTarget } from "@/core/lib/back-target";
import { deepEqual } from "@/core/lib/deep-equal";
import {
  copyRecipeToClipboard,
  getCopiedRecipe,
  subscribeRecipeClipboard,
} from "@/core/lib/recipe-clipboard";
import {
  applyToScene,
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

/** Nơi quay về khi màn được mở mà không nói rõ từ đâu. */
const LIBRARY: BackTarget = { path: "/library", label: "Thư viện" };

/** Trích tên file từ đường dẫn. */
function basename(path: string): string {
  const idx = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
  return idx >= 0 ? path.slice(idx + 1) : path;
}

/** Một lần lưu recipe, gắn sẵn ảnh để kết quả không lẫn sang ảnh mở sau đó. */
interface SaveRequest {
  /** Ảnh được lưu. */
  photoId: number;
  /** Recipe lúc bấm lưu. */
  recipe: EditRecipe;
  /** Nhãn mục lịch sử. */
  label: string;
}

/** Màn hình Develop chỉnh màu real-time cho một ảnh. */
export function DevelopWorkspace({ photoId, onExport }: DevelopWorkspaceProps) {
  const navigate = useNavigate();
  const { state } = useLocation() as { state: BackState | null };
  const back = state?.from ?? LIBRARY;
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
  /** Đọc lại những gì phụ thuộc recipe của một ảnh, kể cả lưới của màn Cảnh nếu nó đang hiện. */
  const refreshRecipe = (id: number) => {
    void qc.invalidateQueries({ queryKey: developKeys.recipe(id) });
    void qc.invalidateQueries({ queryKey: developKeys.history(id) });
    void qc.invalidateQueries({ queryKey: ["normalize", "results"] });
  };
  const {
    mutate: mutateSave,
    mutateAsync: saveNow,
    isPending: saving,
  } = useMutation({
    // Các lần lưu chạy lần lượt, để bản cũ không về đích sau và đè lên bản mới.
    scope: { id: "develop-save" },
    mutationFn: (r: SaveRequest) => saveRecipe(r.photoId, r.recipe, r.label),
    onSuccess: (_seq, r) => {
      // Người dùng kéo tiếp trong lúc đang ghi thì recipe mới vẫn chưa được lưu.
      if (useDevelopStore.getState().recipe === r.recipe) markSaved();
      refreshRecipe(r.photoId);
    },
  });
  /** Lưu recipe của ảnh đang mở; bỏ qua khi lần lưu trước chưa xong (bộ hẹn giờ sẽ lưu lại). */
  const save = useCallback(
    (next: EditRecipe, label: string) => {
      if (!saving) mutateSave({ photoId, recipe: next, label });
    },
    [saving, mutateSave, photoId],
  );

  const sidecarMut = useMutation({
    mutationFn: () => writeSidecar(photoId),
    onSuccess: (path) => showToast(`Đã ghi ${basename(path)}`),
    onError: (err) => showToast(`Lỗi ghi sidecar: ${err.message}`),
  });

  /** Ảnh có recipe đang nằm trong store; khác `photoId` nghĩa là chưa nạp recipe của ảnh mới. */
  const hydratedPhoto = useRef<number | null>(null);
  useEffect(() => {
    if (!recipeQuery.isSuccess) return;
    const stored = recipeQuery.data?.recipe ?? defaultRecipe();
    const current = useDevelopStore.getState();
    // Đọc lại recipe vừa tự lưu, hoặc đang chỉnh dở: giữ nguyên store để không mất Hoàn tác.
    const upToDate = current.dirty || deepEqual(stored, current.recipe);
    if (hydratedPhoto.current === photoId && upToDate) return;
    hydratedPhoto.current = photoId;
    hydrate(stored);
  }, [photoId, recipeQuery.isSuccess, recipeQuery.data, hydrate]);

  // Tự lưu sau 800 ms kể từ thay đổi cuối cùng.
  useEffect(() => {
    if (!dirty) return;
    const timer = window.setTimeout(() => save(recipe, lastLabel), 800);
    return () => window.clearTimeout(timer);
  }, [dirty, recipe, lastLabel, save]);

  // Chuyển ảnh hoặc rời màn hình: lưu ngay thay đổi đang chờ vào đúng ảnh vừa chỉnh. Hàm dọn chạy
  // trước khi recipe của ảnh mới được nạp vào store.
  useEffect(
    () => () => {
      const pending = useDevelopStore.getState();
      if (!pending.dirty) return;
      pending.markSaved();
      mutateSave({ photoId, recipe: pending.recipe, label: pending.lastLabel });
    },
    [photoId, mutateSave],
  );

  /** Đưa phơi sáng và cân bằng trắng chỉnh tay của ảnh này thành chỉnh chung cho cả cảnh. */
  const applyEditsToScene = async () => {
    try {
      const pending = useDevelopStore.getState();
      if (pending.dirty) {
        await saveNow({ photoId, recipe: pending.recipe, label: pending.lastLabel });
      }
      const applied = await applyToScene(photoId);
      if (hydratedPhoto.current === photoId) hydrate(applied);
      // Recipe của mọi ảnh trong cảnh vừa đổi.
      qc.removeQueries({ queryKey: developKeys.recipes(), type: "inactive" });
      qc.removeQueries({ queryKey: developKeys.histories(), type: "inactive" });
      refreshRecipe(photoId);
      showToast("Đã áp cho cả cảnh");
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e));
    }
  };

  /** Chuyển sang ảnh khác. */
  const goToPhoto = useCallback(
    (id: number) => {
      if (id !== photoId) void navigate(`/develop/${id}`, { state });
    },
    [photoId, navigate, state],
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
    const pending = useDevelopStore.getState();
    if (pending.dirty) save(pending.recipe, pending.lastLabel);
    onExport(photoId, fileName);
  }, [onExport, photoId, fileName, save]);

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
    // Kết quả cân theo cảnh là của riêng từng ảnh: dán không được mang theo của ảnh nguồn.
    updateRecipe((prev) => ({ ...copied, normalize: prev.normalize }), "Dán chỉnh sửa", true);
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
        void navigate(back.path);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [navigate, back.path, copyEdits, pasteEdits, stepPhoto, togglePanel, openExport]);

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
    <div className="bg-canvas flex h-full flex-col overflow-hidden text-neutral-200 select-none">
      <DevelopToolbar
        fileName={fileName}
        position={currentIndex >= 0 ? currentIndex + 1 : null}
        total={visiblePhotos.length}
        toast={toast}
        dirty={dirty}
        saving={saving}
        canUndo={canUndo}
        canRedo={canRedo}
        panels={panels}
        sidecarBusy={sidecarMut.isPending}
        backLabel={back.label}
        onBack={() => void navigate(back.path)}
        onUndo={undo}
        onRedo={redo}
        onTogglePanel={togglePanel}
        onSidecar={() => sidecarMut.mutate()}
        onSave={() => save(recipe, lastLabel)}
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
            onApplyToScene={() => void applyEditsToScene()}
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
