/**
 * @module modules/develop/components/develop-workspace
 * Không gian làm việc của màn hình Develop (`/develop/:photoId`). Bố cục theo các app chỉnh
 * ảnh chuyên nghiệp:
 *
 * ```
 * ┌──────────────── Toolbar ────────────────┐
 * │ (dải nhắc chuyển nền màu, khi cần)          │
 * │ Panel trái │     Ảnh (canvas)  │ Panel phải │
 * │ Preset     │                   │ Histogram  │
 * │ Lịch sử    ├─ Trước/Sau · zoom ┤ Công cụ    │
 * ├──────────────── Filmstrip ──────────────┤
 * ```
 *
 * Đồng bộ recipe với `pa-catalog`: tự lưu sau 800 ms ngừng chỉnh, và lưu ngay khi chuyển ảnh hoặc rời màn hình.
 * Bố cục giữ nguyên khi chuyển ảnh; hình của ảnh kề được tải sẵn (`hooks/use-photo-sources`).
 *
 * Component này không đọc `recipe` đang kéo, để kéo thanh trượt chỉ dựng lại vùng ảnh và panel phải.
 *
 * Phím tắt mặc định (khai báo ở `lib/shortcuts`, người dùng đổi được): `←`/`→` ảnh trước/sau, `\` Trước/Sau toàn ảnh, `Y` thanh quét Trước/Sau,
 * `Z` Vừa khung ↔ 100%, `Ctrl+Z`/`Ctrl+Y`,
 * `Ctrl+Shift+C`/`V` sao chép/dán chỉnh sửa, `Ctrl+Shift+R` đặt lại, `Ctrl+Shift+E` xuất, `Tab` ẩn/hiện hai panel,
 * `F6` filmstrip, `F7` panel trái, `F8` panel phải, `Esc` về màn trước, `R` công cụ Cắt & Xoay,
 * `Q` công cụ Xoá vật thể, `A` tự động chỉnh sáng, `I` ống hút cân bằng trắng.
 * Khi đang mở công cụ Cắt, `Esc`, mũi tên và `\` thuộc về công cụ Cắt (xem `hooks/use-crop-keys`);
 * công cụ Xoá vật thể chỉ giữ `Esc` và phím cọ (xem `hooks/use-retouch-keys`).
 */
import {
  defaultRecipe,
  type EditRecipe,
  mergeEffects,
  retouchOf,
  type SkinFace,
  type SkinLevel,
  skinOf,
  withEffects,
} from "@photo-auto/gl-pipeline";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useMemo, useState } from "react";
import { useLocation, useNavigate } from "react-router";
import { hasModifier, isTyping, pressed, sliderOwns } from "@/core/hotkeys";
import type { BackState, BackTarget } from "@/core/lib/back-target";
import { deepEqual } from "@/core/lib/deep-equal";
import {
  copyRecipeToClipboard,
  getCopiedRecipe,
  subscribeRecipeClipboard,
} from "@/core/lib/recipe-clipboard";
import { EngineBanner, engineKeys } from "@/modules/engine";
import {
  PersonSkinDialog,
  type PersonSkinDialogProps,
  SkinBatchDialog,
} from "@/modules/skin-batch";
import {
  applyToScene,
  deletePreset,
  getRecipe,
  importXmpPresets,
  listHistory,
  listPresets,
  listProjectPhotos,
  loadHistoryRecipe,
  onPresetUploaded,
  savePreset,
  saveRecipe,
  writeSidecar,
} from "../api/develop.api";
import { developKeys } from "../api/develop.keys";
import { useCreativeLutSync } from "../hooks/use-creative-lut-sync";
import { usePhotoSources } from "../hooks/use-photo-sources";
import { applyAutoTone } from "../lib/auto-edit";
import { pasteAreas } from "../lib/local-geometry";
import { uprightSize } from "../lib/photo-source";
import { DEVELOP_COMMANDS, WHILE_CROPPING } from "../lib/shortcuts";
import { pasteLevel } from "../lib/skin-people";
import { xmpReport } from "../lib/xmp-report";
import { useDevelopStore, withLocal } from "../store/develop.store";
import type { DevelopPhoto, StoredRecipe } from "../types";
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
/** Ngừng chỉnh chừng này thì tự lưu (ms). */
const AUTOSAVE_MS = 800;
/** Thông báo ngắn hiện ít nhất chừng này (ms); câu dài thì lâu hơn, đủ để đọc hết. */
const TOAST_MS = 2400;
const TOAST_MS_PER_CHAR = 80;

const NO_PHOTOS: DevelopPhoto[] = [];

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

/** Chỉnh sửa chưa lưu trong store; `null` khi không có gì để lưu. */
function pendingSave(): SaveRequest | null {
  const { photoId, recipe, dirty, lastLabel } = useDevelopStore.getState();
  return dirty && photoId !== null ? { photoId, recipe, label: lastLabel } : null;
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
  /** Hộp thoại áp mức da cho nhiều ảnh đang mở, với mức của ảnh lúc bấm. */
  const [skinBatch, setSkinBatch] = useState<{ photoId: number; skin: SkinLevel } | null>(null);
  const [personSkin, setPersonSkin] = useState<Omit<PersonSkinDialogProps, "onClose"> | null>(null);
  /** Hướng chuyển ảnh gần nhất: ảnh kề phía đó được tải sẵn trước. */
  const [direction, setDirection] = useState<1 | -1>(1);

  const dirty = useDevelopStore((s) => s.dirty);
  const canUndo = useDevelopStore((s) => s.past.length > 0);
  const canRedo = useDevelopStore((s) => s.future.length > 0);
  const frame = useDevelopStore((s) => s.frame);
  const hydrate = useDevelopStore((s) => s.hydrate);
  const updateRecipe = useDevelopStore((s) => s.updateRecipe);
  const markSaved = useDevelopStore((s) => s.markSaved);
  const undo = useDevelopStore((s) => s.undo);
  const redo = useDevelopStore((s) => s.redo);

  useEffect(() => subscribeRecipeClipboard(() => setHasClipboard(getCopiedRecipe() !== null)), []);

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    const shown = Math.max(TOAST_MS, msg.length * TOAST_MS_PER_CHAR);
    window.setTimeout(() => setToast((cur) => (cur === msg ? null : cur)), shown);
  }, []);

  // Gửi preset lên server chạy nền ở Rust: chỉ báo khi lỗi, gửi được thì im lặng.
  useEffect(() => {
    const unsubscribe = onPresetUploaded(({ sent, total, error }) => {
      if (error) showToast(`Gửi preset lên server: được ${sent}/${total}, lỗi: ${error}`);
    });
    return () => void unsubscribe.then((off) => off());
  }, [showToast]);

  // ── Dữ liệu ──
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
    queryFn: listProjectPhotos,
    staleTime: 30_000,
  });

  const allPhotos = photosQuery.data ?? NO_PHOTOS;
  const visiblePhotos = useMemo(() => {
    if (filter === "pick") return allPhotos.filter((p) => p.flag === "pick");
    if (filter === "rated") return allPhotos.filter((p) => p.rating > 0);
    return allPhotos;
  }, [allPhotos, filter]);
  const currentIndex = visiblePhotos.findIndex((p) => p.id === photoId);
  const photo = useMemo(() => allPhotos.find((p) => p.id === photoId), [allPhotos, photoId]);
  const fileName = photo ? basename(photo.sourcePath) : `Ảnh #${photoId}`;

  const nearby = useMemo(() => {
    if (!photo) return NO_PHOTOS;
    const around = currentIndex < 0 ? [] : [currentIndex + direction, currentIndex - direction];
    return [photo, ...around.flatMap((i) => visiblePhotos[i] ?? [])];
  }, [photo, visiblePhotos, currentIndex, direction]);
  const sources = usePhotoSources(nearby);

  const problem =
    photosQuery.error?.message ??
    recipeQuery.error?.message ??
    (photosQuery.isSuccess && !photo ? "ảnh này không còn trong dự án" : null);

  // ── Lưu ──
  /** Đọc lại những gì phụ thuộc recipe của một ảnh, kể cả lưới của màn Cảnh nếu nó đang hiện. */
  const refreshRecipe = (id: number) => {
    void qc.invalidateQueries({ queryKey: developKeys.recipe(id) });
    void qc.invalidateQueries({ queryKey: developKeys.history(id) });
    void qc.invalidateQueries({ queryKey: ["normalize", "results"] });
    void qc.invalidateQueries({ queryKey: engineKeys.all });
  };
  const {
    mutate: mutateSave,
    mutateAsync: saveNow,
    isPending: saving,
  } = useMutation({
    // Các lần lưu chạy lần lượt, để bản cũ không về đích sau và đè lên bản mới.
    scope: { id: "develop-save" },
    mutationFn: (r: SaveRequest) => saveRecipe(r.photoId, r.recipe, r.label),
    // Rời ảnh rồi quay lại ngay thì phải thấy bản vừa chỉnh, dù nó chưa ghi xong.
    onMutate: async ({ photoId: id, recipe }) => {
      await qc.cancelQueries({ queryKey: developKeys.recipe(id) });
      qc.setQueryData<StoredRecipe | null>(developKeys.recipe(id), {
        schemaVersion: recipe.schema_version,
        engineVersion: recipe.engine_version,
        recipe,
        updatedAt: Date.now(),
      });
    },
    onSuccess: (_seq, r) => {
      // Người dùng kéo tiếp trong lúc đang ghi thì recipe mới vẫn chưa được lưu.
      if (useDevelopStore.getState().recipe === r.recipe) markSaved();
    },
    onError: (e) => showToast(`Chưa lưu được chỉnh sửa: ${e.message}`),
    onSettled: (_seq, _error, r) => refreshRecipe(r.photoId),
  });
  const save = useCallback(() => {
    const pending = pendingSave();
    if (pending) mutateSave(pending);
  }, [mutateSave]);
  /** Lưu chỉnh sửa đang chờ rồi mới làm tiếp; ném lỗi khi không lưu được. */
  const flush = useCallback(async () => {
    const pending = pendingSave();
    if (pending) await saveNow(pending);
  }, [saveNow]);

  const sidecarMut = useMutation({
    mutationFn: async () => {
      await flush();
      return writeSidecar(photoId);
    },
    onSuccess: (path) => showToast(`Đã ghi ${basename(path)}`),
    onError: (err) => showToast(`Lỗi ghi sidecar: ${err.message}`),
  });

  useEffect(() => {
    if (!recipeQuery.isSuccess) return;
    const stored = recipeQuery.data?.recipe ?? defaultRecipe();
    const current = useDevelopStore.getState();
    // Đọc lại recipe vừa tự lưu, hoặc đang chỉnh dở: giữ nguyên store để không mất Hoàn tác.
    const upToDate = current.dirty || deepEqual(stored, current.recipe);
    if (current.photoId === photoId && upToDate) return;
    hydrate(photoId, stored);
  }, [photoId, recipeQuery.isSuccess, recipeQuery.data, hydrate]);

  useEffect(() => {
    let timer = 0;
    const unsubscribe = useDevelopStore.subscribe((now, before) => {
      if (now.recipe === before.recipe && now.dirty === before.dirty) return;
      window.clearTimeout(timer);
      if (now.dirty) timer = window.setTimeout(save, AUTOSAVE_MS);
    });
    return () => {
      window.clearTimeout(timer);
      unsubscribe();
    };
  }, [save]);

  // Chuyển ảnh hoặc rời màn hình: lưu ngay thay đổi đang chờ. Hàm dọn chạy trước khi recipe của ảnh mới được nạp
  // vào store.
  // biome-ignore lint/correctness/useExhaustiveDependencies: `photoId` đổi là lúc phải lưu
  useEffect(
    () => () => {
      const pending = pendingSave();
      if (!pending) return;
      markSaved();
      mutateSave(pending);
    },
    [photoId, mutateSave, markSaved],
  );
  useEffect(() => () => useDevelopStore.getState().release(), []);

  /** Đưa phơi sáng và cân bằng trắng chỉnh tay của ảnh này thành chỉnh chung cho cả cảnh. */
  const applyEditsToScene = async () => {
    try {
      await flush();
      const applied = await applyToScene(photoId);
      if (useDevelopStore.getState().photoId === photoId) hydrate(photoId, applied);
      // Recipe của mọi ảnh trong cảnh vừa đổi.
      for (const queryKey of [developKeys.recipes(), developKeys.histories()]) {
        qc.removeQueries({ queryKey, type: "inactive" });
        void qc.invalidateQueries({ queryKey });
      }
      refreshRecipe(photoId);
      showToast("Đã áp cho cả cảnh");
    } catch (e) {
      showToast(e instanceof Error ? e.message : String(e));
    }
  };

  /**
   * Mở hộp thoại áp mức da cho nhiều ảnh. Lưu trước, để mức của ảnh này cũng được tính là đã áp; đóng công cụ đang mở,
   * vì phím của nó sẽ tranh với hộp thoại.
   * @param open mở hộp thoại nào, sau khi đã lưu
   */
  const openSkinDialog = async (open: () => void) => {
    const store = useDevelopStore.getState();
    if (store.cropMode) store.finishCrop();
    if (store.retouchMode) store.finishRetouch();
    if (store.waistMode) store.finishWaist();
    if (store.localMode) store.finishLocal();
    if (store.whiteMode) store.finishWhite();
    try {
      await flush();
      open();
    } catch {
      // `flush` đã báo lỗi lưu.
    }
  };
  const openSkinBatch = () =>
    openSkinDialog(() => {
      // Chỉ mang mức chung: mức riêng đi theo từng người, qua hộp thoại kia.
      const { smooth, even } = skinOf(useDevelopStore.getState().recipe);
      setSkinBatch({ photoId, skin: { smooth, even } });
    });
  const openPersonSkin = ({ at }: SkinFace, skin: SkinLevel) =>
    openSkinDialog(() => setPersonSkin({ of: { photoId, at }, skin }));

  /** Đọc lại danh sách preset, ở đây và ở Thư viện. */
  const refreshPresets = async () => {
    await qc.invalidateQueries({ queryKey: developKeys.presets() });
    await qc.invalidateQueries({ queryKey: ["library", "presets"] });
  };

  /** Chuyển sang ảnh khác. */
  const goToPhoto = useCallback(
    (id: number) => {
      if (id === photoId) return;
      const index = visiblePhotos.findIndex((p) => p.id === id);
      if (index >= 0 && currentIndex >= 0) setDirection(index > currentIndex ? 1 : -1);
      void navigate(`/develop/${id}`, { state });
    },
    [photoId, visiblePhotos, currentIndex, navigate, state],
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
    save();
    onExport(photoId, fileName);
  }, [onExport, photoId, fileName, save]);

  const togglePanel = useCallback((panel: keyof PanelVisibility) => {
    setPanels((p) => ({ ...p, [panel]: !p[panel] }));
  }, []);

  const copyEdits = useCallback(() => {
    copyRecipeToClipboard(useDevelopStore.getState().recipe);
    showToast("Đã sao chép chỉnh sửa");
  }, [showToast]);

  const autoTone = useCallback(() => {
    const result = applyAutoTone();
    if (result === "changed") showToast("Đã tự động chỉnh sáng, Ctrl+Z để bỏ");
    else if (result === "fine") showToast("Ánh sáng đã ổn, không cần chỉnh");
    else showToast("Chờ ảnh mở xong rồi thử lại");
  }, [showToast]);

  const pasteEdits = useCallback(() => {
    const copied = getCopiedRecipe();
    if (!copied) return;
    // Kết quả cân theo cảnh, nền màu, vật đã xoá, vùng tự vẽ và mức da từng người là của riêng từng ảnh: dán không
    // được mang theo của ảnh nguồn.
    updateRecipe(
      (own) => ({
        ...withEffects(withLocal(copied, pasteAreas(copied, own)), mergeEffects(copied, own)),
        normalize: own.normalize,
        engine_version: own.engine_version,
        retouch_ops: [...retouchOf(own)],
        skin: pasteLevel(copied, own),
      }),
      "Dán chỉnh sửa",
      true,
    );
    showToast("Đã dán chỉnh sửa");
  }, [updateRecipe, showToast]);

  // ── Phím tắt ──
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (isTyping(e.target)) return;
      // Thanh trượt được chọn bằng phím Tab thì mũi tên chỉnh giá trị và Tab chuyển focus như bình thường.
      if (sliderOwns(e)) return;
      const store = useDevelopStore.getState();
      // Công cụ Cắt tự xử lý phím của nó (hooks/use-crop-keys, pha capture), ở đây chỉ còn vài lệnh chung.
      const command = pressed(e, store.cropMode ? WHILE_CROPPING : DEVELOP_COMMANDS);
      if (command) {
        const action: (() => void) | undefined = {
          undo: store.undo,
          redo: store.redo,
          copy: copyEdits,
          paste: pasteEdits,
          reset: store.resetRecipe,
          export: openExport,
          autoTone,
          before: store.toggleBeforeMode,
          panels: () =>
            setPanels((p) => {
              const show = !(p.left || p.right);
              return { ...p, left: show, right: show };
            }),
          filmstrip: () => togglePanel("filmstrip"),
          leftPanel: () => togglePanel("left"),
          rightPanel: () => togglePanel("right"),
          // Thuộc về vùng xem (`develop-canvas`).
          white: undefined,
          crop: undefined,
          retouch: undefined,
          waist: undefined,
          local: undefined,
          split: undefined,
          zoom: undefined,
        }[command];
        if (!action) return;
        e.preventDefault();
        action();
      } else if (store.cropMode || hasModifier(e)) {
        // Để hệ thống xử lý.
      } else if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
        if (e.target instanceof HTMLInputElement) return;
        e.preventDefault();
        stepPhoto(e.key === "ArrowLeft" ? -1 : 1);
      } else if (e.key === "Escape") {
        if (store.skinByPerson) store.setSkinByPerson(false);
        else void navigate(back.path);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [navigate, back.path, copyEdits, pasteEdits, autoTone, stepPhoto, togglePanel, openExport]);

  // Bấm nút bằng chuột xong thì nhả focus: phím tắt tiếp theo không làm hiện viền quanh nút cũ, và `Enter` hay
  // phím cách không bấm lại nó. Bấm bằng bàn phím (`detail` = 0) thì giữ focus như thường.
  useEffect(() => {
    const onClick = (e: globalThis.MouseEvent) => {
      const active = document.activeElement;
      if (e.detail > 0 && active instanceof HTMLButtonElement) active.blur();
    };
    window.addEventListener("click", onClick, { capture: true });
    return () => window.removeEventListener("click", onClick, { capture: true });
  }, []);

  const size = frame?.photoId === photoId ? frame.size : null;
  const sourceSize = useMemo(() => {
    const upright = photo ? uprightSize(photo) : null;
    return upright && upright.width > 0 && upright.height > 0 ? upright : size;
  }, [photo, size]);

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
        onSave={save}
        onExport={openExport}
      />
      <EngineBanner before={flush} />

      <div className="flex min-h-0 flex-1">
        {panels.left && (
          <DevelopLeftPanel
            presets={presetsQuery.data ?? []}
            history={historyQuery.data ?? []}
            hasClipboard={hasClipboard}
            onRestoreHistory={(seq) => void handleRestoreHistory(seq)}
            onSavePreset={async (name, includeWb) => {
              await savePreset(name, includeWb, useDevelopStore.getState().recipe);
              await refreshPresets();
              showToast(`Đã lưu preset "${name}"`);
            }}
            onImportXmp={async (folderMode) => {
              try {
                const report = await importXmpPresets(folderMode);
                if (!report) return;
                await refreshPresets();
                showToast(xmpReport(report));
              } catch (e) {
                showToast(`Chưa nhập được preset: ${e instanceof Error ? e.message : e}`);
              }
            }}
            onDeletePreset={(id) => {
              deletePreset(id)
                .then(refreshPresets)
                .catch((e) => showToast(`Chưa xoá được preset: ${e.message ?? e}`));
            }}
            onCopy={copyEdits}
            onPaste={pasteEdits}
          />
        )}

        <DevelopCanvas sources={sources} sourceSize={sourceSize} problem={problem} />

        {panels.right && (
          <DevelopControls
            size={size}
            sourceSize={sourceSize}
            onAutoTone={autoTone}
            onApplyToScene={() => void applyEditsToScene()}
            onApplySkin={() => void openSkinBatch()}
            onApplyPersonSkin={(face, skin) => void openPersonSkin(face, skin)}
            photo={photo ?? null}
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
      {personSkin ? <PersonSkinDialog {...personSkin} onClose={() => setPersonSkin(null)} /> : null}
      {skinBatch ? <SkinBatchDialog from={skinBatch} onClose={() => setSkinBatch(null)} /> : null}
    </div>
  );
}
