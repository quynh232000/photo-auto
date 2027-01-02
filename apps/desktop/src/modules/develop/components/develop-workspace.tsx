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
 * ├───────── Filmstrip · nhóm ảnh ──────────┤
 * ```
 *
 * Recipe được đồng bộ với `pa-catalog` ở `hooks/use-recipe-sync`. Bố cục giữ nguyên khi chuyển ảnh; hình của ảnh kề được
 * tải sẵn (`hooks/use-photo-sources`).
 *
 * Chọn nhiều ảnh ở filmstrip (`hooks/use-photo-group`) thì áp được chỉnh sửa của ảnh đang mở cho cả nhóm
 * (`hooks/use-group-apply`), hoặc bật Chỉnh cùng lúc để kéo thanh trượt nào là cả nhóm đổi theo
 * (`hooks/use-companions`).
 *
 * Component này không đọc `recipe` đang kéo, để kéo thanh trượt chỉ dựng lại vùng ảnh và panel phải.
 *
 * Phím tắt mặc định (khai báo ở `lib/shortcuts`, người dùng đổi được): `←`/`→` ảnh trước/sau, `\` Trước/Sau toàn ảnh, `Y` thanh quét Trước/Sau,
 * `Z` Vừa khung ↔ 100%, `Ctrl+Z`/`Ctrl+Y`,
 * `Ctrl+Shift+C`/`V` sao chép/dán chỉnh sửa, `Ctrl+Shift+R` đặt lại, `Ctrl+Shift+E` xuất, `Tab` ẩn/hiện hai panel,
 * `Ctrl+A` chọn mọi ảnh ở filmstrip, `Ctrl+Shift+S` áp cho nhóm, `Ctrl+Shift+A` Chỉnh cùng lúc,
 * `F6` filmstrip, `F7` panel trái, `F8` panel phải, `Esc` bỏ nhóm rồi về màn trước, `R` công cụ Cắt & Xoay,
 * `Q` công cụ Xoá vật thể, `A` tự động chỉnh sáng, `I` ống hút cân bằng trắng.
 * Khi đang mở công cụ Cắt, `Esc`, mũi tên và `\` thuộc về công cụ Cắt (xem `hooks/use-crop-keys`);
 * công cụ Xoá vật thể chỉ giữ `Esc` và phím cọ (xem `hooks/use-retouch-keys`).
 */
import { type SkinFace, type SkinLevel, skinOf } from "@photo-auto/gl-pipeline";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useEffectEvent, useMemo, useState } from "react";
import { useLocation, useNavigate } from "react-router";
import { hasModifier, isTyping, pressed, sliderOwns } from "@/core/hotkeys";
import type { BackState, BackTarget } from "@/core/lib/back-target";
import { copyEdits, getCopiedEdits, subscribeCopiedEdits } from "@/core/lib/recipe-clipboard";
import { recipesChanged } from "@/core/lib/recipe-sync";
import { useCardInset } from "@/core/ui";
import { partNames, usePartsStore } from "@/modules/batch-edit";
import { EngineBanner } from "@/modules/engine";
import {
  PersonSkinDialog,
  type PersonSkinDialogProps,
  SkinBatchDialog,
} from "@/modules/skin-batch";
import {
  applyToScene,
  deletePreset,
  importXmpPresets,
  listHistory,
  listPresets,
  listProjectPhotos,
  loadHistoryRecipe,
  onPresetUploaded,
  savePreset,
  writeSidecar,
} from "../api/develop.api";
import { developKeys } from "../api/develop.keys";
import { useCompanions } from "../hooks/use-companions";
import { useCreativeLutSync } from "../hooks/use-creative-lut-sync";
import { useGroupApply } from "../hooks/use-group-apply";
import { type PickMode, usePhotoGroup } from "../hooks/use-photo-group";
import { usePhotoSources } from "../hooks/use-photo-sources";
import { useRecipeSync } from "../hooks/use-recipe-sync";
import { applyAutoTone } from "../lib/auto-edit";
import { basename } from "../lib/basename";
import { editedParts, sharesCrop, takeParts } from "../lib/parts";
import { aspectOf, uprightSize } from "../lib/photo-source";
import { DEVELOP_COMMANDS, WHILE_CROPPING } from "../lib/shortcuts";
import { xmpReport } from "../lib/xmp-report";
import { useDevelopStore } from "../store/develop.store";
import type { DevelopPhoto } from "../types";
import { DevelopCanvas } from "./develop-canvas";
import { DevelopControls } from "./develop-controls";
import { DevelopFilmstrip, type FilmstripFilter } from "./develop-filmstrip";
import { DevelopLeftPanel } from "./develop-left-panel";
import { DevelopToolbar, type PanelVisibility } from "./develop-toolbar";
import { GroupBar, LiveBanner } from "./group-bar";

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
/** Thông báo ngắn hiện ít nhất chừng này (ms); câu dài thì lâu hơn, đủ để đọc hết. */
const TOAST_MS = 2400;
const TOAST_MS_PER_CHAR = 80;

/** Chỗ các panel quanh vùng ảnh chiếm (px), để thẻ nổi đứng trong vùng ảnh: panel phải, filmstrip, thanh xem ảnh. */
const RIGHT_PANEL = 300;
const FILMSTRIP = 112;
const VIEW_BAR = 32;

const NO_PHOTOS: DevelopPhoto[] = [];
const NO_IDS: readonly number[] = [];

/** Màn hình Develop chỉnh màu real-time cho một ảnh. */
export function DevelopWorkspace({ photoId, onExport }: DevelopWorkspaceProps) {
  const navigate = useNavigate();
  const { state } = useLocation() as { state: BackState | null };
  const back = state?.from ?? LIBRARY;
  const qc = useQueryClient();
  useCreativeLutSync();
  const [hasClipboard, setHasClipboard] = useState(() => getCopiedEdits() !== null);
  const [toast, setToast] = useState<string | null>(null);
  const [panels, setPanels] = useState<PanelVisibility>({
    left: true,
    right: true,
    filmstrip: true,
  });
  useCardInset(panels.right ? RIGHT_PANEL : 0, VIEW_BAR + (panels.filmstrip ? FILMSTRIP : 0));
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

  useEffect(() => subscribeCopiedEdits(() => setHasClipboard(getCopiedEdits() !== null)), []);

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
  const { error: recipeError, saving, save, flush } = useRecipeSync(photoId, showToast);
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

  const group = usePhotoGroup(visiblePhotos, photoId);
  const { photos: grouped, others, clear: clearGroup, pick: pickInGroup } = group;
  const companions = useCompanions(photoId, group.live ? others : NO_IDS, flush);
  const { apply, applying } = useGroupApply(flush, showToast);

  /** Các ảnh đi qua được bằng `←` `→`: đang chọn nhóm thì chỉ trong nhóm. */
  const path = grouped.length > 0 ? grouped : visiblePhotos;
  const nearby = useMemo(() => {
    if (!photo) return NO_PHOTOS;
    const at = path.findIndex((p) => p.id === photo.id);
    const around = at < 0 ? [] : [at + direction, at - direction];
    return [photo, ...around.flatMap((i) => path[i] ?? [])];
  }, [photo, path, direction]);
  const sources = usePhotoSources(nearby);

  const problem =
    photosQuery.error?.message ??
    recipeError?.message ??
    (photosQuery.isSuccess && !photo ? "ảnh này không còn trong dự án" : null);

  const sidecarMut = useMutation({
    mutationFn: async () => {
      await flush();
      return writeSidecar(photoId);
    },
    onSuccess: (path) => showToast(`Đã ghi ${basename(path)}`),
    onError: (err) => showToast(`Lỗi ghi sidecar: ${err.message}`),
  });

  /** Đưa phơi sáng và cân bằng trắng chỉnh tay của ảnh này thành chỉnh chung cho cả cảnh. */
  const applyEditsToScene = async () => {
    try {
      await flush();
      const applied = await applyToScene(photoId);
      if (useDevelopStore.getState().photoId === photoId) hydrate(photoId, applied);
      // Recipe của mọi ảnh trong cảnh vừa đổi.
      recipesChanged(qc);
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

  /** Chuyển sang ảnh khác; ảnh ngoài nhóm đang chọn thì bỏ nhóm. */
  const goToPhoto = useCallback(
    (id: number) => {
      if (id === photoId) return;
      if (!others.includes(id)) clearGroup();
      const index = visiblePhotos.findIndex((p) => p.id === id);
      if (index >= 0 && currentIndex >= 0) setDirection(index > currentIndex ? 1 : -1);
      void navigate(`/develop/${id}`, { state });
    },
    [photoId, others, clearGroup, visiblePhotos, currentIndex, navigate, state],
  );
  const pickPhoto = useCallback(
    (id: number, mode: PickMode) => (mode === "open" ? goToPhoto(id) : pickInGroup(id, mode)),
    [goToPhoto, pickInGroup],
  );

  const stepPhoto = useCallback(
    (dir: -1 | 1) => {
      const at = path.findIndex((p) => p.id === photoId);
      const next = path[at < 0 ? 0 : at + dir];
      if (next) goToPhoto(next.id);
      else if (path !== visiblePhotos) showToast("Hết nhóm đang chọn. Bấm Esc để bỏ chọn nhóm");
    },
    [path, photoId, visiblePhotos, goToPhoto, showToast],
  );

  /** Mở hộp thoại Xuất; lưu chỉnh sửa đang chờ trước để file xuất có recipe mới nhất. */
  const openExport = useCallback(() => {
    save();
    onExport(photoId, fileName);
  }, [onExport, photoId, fileName, save]);

  const togglePanel = useCallback((panel: keyof PanelVisibility) => {
    setPanels((p) => ({ ...p, [panel]: !p[panel] }));
  }, []);

  const copy = useCallback(() => {
    const { recipe } = useDevelopStore.getState();
    copyEdits({ recipe, aspect: photo ? aspectOf(photo) : null });
    showToast("Đã sao chép chỉnh sửa");
  }, [photo, showToast]);

  const autoTone = useCallback(() => {
    const result = applyAutoTone();
    if (result === "changed") showToast("Đã tự động chỉnh sáng, Ctrl+Z để bỏ");
    else if (result === "fine") showToast("Ánh sáng đã ổn, không cần chỉnh");
    else showToast("Chờ ảnh mở xong rồi thử lại");
  }, [showToast]);

  const paste = useCallback(() => {
    const copied = getCopiedEdits();
    if (!copied) return;
    const { parts } = usePartsStore.getState();
    if (parts.length === 0) return showToast("Chưa chọn phần nào để dán");
    const { recipe: from, aspect } = copied;
    const cropFits = from.crop === null || sharesCrop(aspect, photo ? aspectOf(photo) : null);
    const fitting = parts.filter((part) => part !== "crop" || cropFits);
    updateRecipe((own) => takeParts(own, from, fitting), "Dán chỉnh sửa", true);
    const unpicked = editedParts(from).filter((part) => !parts.includes(part));
    const left = [
      ...(unpicked.length > 0 ? [partNames(unpicked).toLowerCase()] : []),
      ...(fitting.length < parts.length ? ["khung cắt vì ảnh này khác chiều hoặc khác tỉ lệ"] : []),
    ];
    showToast(left.length > 0 ? `Đã dán, trừ ${left.join(" và ")}` : "Đã dán chỉnh sửa");
  }, [photo, updateRecipe, showToast]);

  // ── Nhóm ảnh ──
  /** Hoàn tác hoặc làm lại; bước đó đổi cả ảnh không hiện trên màn thì báo số ảnh. */
  const travel = useCallback(
    (to: "undo" | "redo") => {
      const photos = useDevelopStore.getState()[to]();
      if (photos === 0) return;
      showToast(`${to === "undo" ? "Đã hoàn tác" : "Đã làm lại"} ở ${photos} ảnh khác`);
    },
    [showToast],
  );
  const undo = useCallback(() => travel("undo"), [travel]);
  const redo = useCallback(() => travel("redo"), [travel]);

  /** Chạy một lệnh của nhóm, hoặc chỉ cách chọn nhóm khi chưa có. */
  const withGroup = (run: () => void) => {
    if (others.length > 0) run();
    else showToast("Chọn nhiều ảnh trước: giữ Ctrl hoặc Shift rồi bấm ở dải ảnh");
  };
  const applyToGroup = () => {
    if (photo && !applying) void apply(photo, fileName, others);
  };

  // ── Phím tắt ──
  const onKeyDown = useEffectEvent((e: KeyboardEvent) => {
    if (isTyping(e.target)) return;
    // Thanh trượt được chọn bằng phím Tab thì mũi tên chỉnh giá trị và Tab chuyển focus như bình thường.
    if (sliderOwns(e)) return;
    const store = useDevelopStore.getState();
    // Công cụ Cắt tự xử lý phím của nó (hooks/use-crop-keys, pha capture), ở đây chỉ còn vài lệnh chung.
    const command = pressed(e, store.cropMode ? WHILE_CROPPING : DEVELOP_COMMANDS);
    if (command) {
      const action: (() => void) | undefined = {
        undo,
        redo,
        copy,
        paste,
        reset: store.resetRecipe,
        selectAll: () => group.select(visiblePhotos.map((p) => p.id)),
        apply: () => withGroup(applyToGroup),
        live: () => withGroup(group.toggleLive),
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
      else if (others.length > 0) clearGroup();
      else void navigate(back.path);
    }
  });
  useEffect(() => {
    const listener = (e: KeyboardEvent) => onKeyDown(e);
    window.addEventListener("keydown", listener);
    return () => window.removeEventListener("keydown", listener);
  }, []);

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
    updateRecipe(() => restored, `Quay về mốc #${seq}`, true, "none");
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
            onCopy={copy}
            onPaste={paste}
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
            banner={
              group.live ? (
                <LiveBanner
                  photos={others.length + 1}
                  ready={companions.ready}
                  error={companions.error?.message ?? null}
                  onStop={group.toggleLive}
                />
              ) : null
            }
          />
        )}
      </div>

      {panels.filmstrip && (
        <DevelopFilmstrip
          currentPhotoId={photoId}
          photos={visiblePhotos}
          group={grouped}
          groupBar={
            <GroupBar
              photoId={photoId}
              strip={visiblePhotos}
              group={group}
              applying={applying}
              onApply={applyToGroup}
            />
          }
          totalCount={allPhotos.length}
          filter={filter}
          onFilterChange={setFilter}
          onPick={pickPhoto}
          onStep={stepPhoto}
        />
      )}
      {personSkin ? <PersonSkinDialog {...personSkin} onClose={() => setPersonSkin(null)} /> : null}
      {skinBatch ? <SkinBatchDialog from={skinBatch} onClose={() => setSkinBatch(null)} /> : null}
    </div>
  );
}
