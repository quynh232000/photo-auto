/**
 * @module modules/develop/components/develop-canvas
 * Vùng xem ảnh của Develop: canvas WebGL2 vẽ ảnh đang mở theo recipe đang chỉnh, vẽ lại ngay khi recipe đổi.
 *
 * - **Chuyển ảnh:** JPEG của máy lên trước (vài chục ms) rồi chuyển êm sang ảnh giải mã từ RAW; ảnh kề được tải
 *   sẵn (`lib/photo-images`). Trong lúc chờ, ảnh cũ ở nguyên trong khung của nó, tới khi ảnh mới vẽ được thì khung
 *   và hình đổi cùng lúc.
 * - **Độ nét:** canvas lớn bằng chỗ ảnh chiếm trên màn hình, tính cả tỉ lệ điểm ảnh của màn hình, nên thu nhỏ
 *   không răng cưa. Phóng quá 100% thì canvas giữ cỡ ảnh làm việc.
 * - **Vùng cắt:** khung là vùng đã cắt. Khi mở công cụ Cắt (`R`) thì vẽ toàn bộ ảnh đã xoay (hình bao, `viewCrop`)
 *   và phủ {@link CropOverlay} lên trên; Vừa khung tính theo ảnh xoay bội 90° nên khi căn thẳng, ảnh xoay tại chỗ
 *   chứ không co giãn.
 * - **Bóp eo** (`W`): phủ {@link WaistOverlay} lên khung đang xem, như Xoá vật thể.
 * - **Xoá vật thể** (`Q`): phủ {@link RetouchOverlay} lên khung đang xem; phóng to và di chuyển như thường. Các vùng đã
 *   xoá được dựng ở đây mỗi khi recipe đổi, kể cả lúc công cụ đóng (hoàn tác, mở ảnh khác).
 * - **Chỉnh từng vùng** (`M`): phủ {@link LocalOverlay} để tô cọ và kéo hình; vùng đang chọn được GPU tô đỏ khi chưa chỉnh gì,
 *   đang tô, hoặc khi người dùng muốn xem. Mask người tải ở đây khi recipe cần.
 * - **Chỉnh da từng người:** phủ {@link SkinOverlay} để bấm chọn khuôn mặt.
 * - **So sánh Trước/Sau:** toàn ảnh (`\`), hoặc thanh quét (`Y`, {@link CompareSplit}). "Trước" là ảnh chưa chỉnh gì
 *   trên cùng engine màu.
 * - **Xem thử preset:** rê chuột vào một ô preset thì vẽ theo preset đó, recipe thật giữ nguyên.
 *
 * Phóng to và di chuyển ở `hooks/use-zoom`, vẽ ở `hooks/use-painter`, phím hai công cụ ở `hooks/use-crop-keys` và
 * `hooks/use-retouch-keys`.
 */
import {
  type CropRect,
  cropOutputSize,
  FULL_CROP,
  hasSkinRetouch,
  isLocalActive,
  localOf,
  needsPersonMask,
  retouchOf,
} from "@photo-auto/gl-pipeline";
import {
  type MouseEvent,
  type ReactNode,
  useEffect,
  useEffectEvent,
  useMemo,
  useRef,
  useState,
} from "react";
import { isTyping, pressed, sliderOwns } from "@/core/hotkeys";
import { deepEqual } from "@/core/lib/deep-equal";
import { Button } from "@/core/ui";
import { prepareRetouch } from "../api/develop.api";
import { useCropKeys } from "../hooks/use-crop-keys";
import { useGpu, usePhotoImage } from "../hooks/use-gpu";
import { useLocalTool } from "../hooks/use-local-tool";
import { type Painting, usePainter } from "../hooks/use-painter";
import { useRetouchBrush } from "../hooks/use-retouch-brush";
import { useRetouchKeys } from "../hooks/use-retouch-keys";
import { useWaistLine } from "../hooks/use-waist-line";
import { useZoom } from "../hooks/use-zoom";
import { quarterOf, rotatedBounds, type Size, viewCrop } from "../lib/crop-geometry";
import { PERSON_IDLE, RETOUCH_IDLE, SKIN_IDLE } from "../lib/photo-images";
import type { PhotoSource } from "../lib/photo-source";
import { DEVELOP_COMMANDS } from "../lib/shortcuts";
import { useDevelopStore } from "../store/develop.store";
import { CompareSplit } from "./compare-split";
import { CropOverlay } from "./crop-overlay";
import { LocalOverlay } from "./local-overlay";
import { RetouchActions, RetouchOverlay } from "./retouch-overlay";
import { SkinOverlay } from "./skin-overlay";
import { ViewBar } from "./view-bar";
import { WaistActions, WaistOverlay } from "./waist-overlay";
import { WhitePicker } from "./white-picker";

/** Thuộc tính của {@link DevelopCanvas}. */
export interface DevelopCanvasProps {
  /** Nguồn hình của ảnh đang mở, rồi các ảnh kề để tải sẵn; rỗng khi chưa đọc xong recipe. */
  sources: readonly PhotoSource[];
  /** Kích thước ảnh gốc cùng hướng (px), để hiện kích thước file xuất; `null` khi không biết. */
  sourceSize: Size | null;
  /** Lý do không mở được ảnh, trước cả khi tải hình; `null` khi ổn. */
  problem: string | null;
}

/** Khung đang hiện, tính bằng px ảnh làm việc. */
interface View {
  /** Kích thước cả ảnh. */
  size: Size;
  /** Phần ảnh được vẽ, `null` = cả ảnh. */
  crop: CropRect | null;
  /** Kích thước phần được vẽ. */
  content: Size;
  /** Kích thước dùng để tính Vừa khung. */
  fit: Size;
}

/** Mở công cụ Xoá vật thể, hoặc dừng ở một ảnh khi công cụ đang mở, chừng này thì mới nạp sẵn (ms). */
const RETOUCH_PREPARE_MS = 200;

const NOTHING: Size = { width: 0, height: 0 };

/** Khung cho một ảnh: vùng đã cắt, hoặc cả ảnh đã xoay khi đang mở công cụ Cắt. */
function viewOf({ width, height }: Size, saved: CropRect | null, cropping: boolean): View {
  const size = { width, height };
  const angle = saved?.angle ?? 0;
  const crop = cropping ? viewCrop(angle, size) : saved;
  const content = cropOutputSize(crop, width, height);
  const fit = cropping ? rotatedBounds(quarterOf(angle) * 90, size) : content;
  return { size, crop, content, fit };
}

/** Vùng xem ảnh WebGL2 kèm thanh Trước/Sau, phóng to và công cụ Cắt. */
export function DevelopCanvas({ sources, sourceSize, problem }: DevelopCanvasProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const fadeRef = useRef<HTMLCanvasElement>(null);
  const beforeRef = useRef<HTMLCanvasElement>(null);
  const viewportRef = useRef<HTMLDivElement>(null);
  const stageRef = useRef<HTMLDivElement>(null);
  const [split, setSplit] = useState(false);
  const [sweeping, setSweeping] = useState(false);

  const recipePhoto = useDevelopStore((s) => s.photoId);
  const recipe = useDevelopStore((s) => s.recipe);
  const creativeLut = useDevelopStore((s) => s.creativeLut);
  const lutError = useDevelopStore((s) => s.creativeLutError);
  const beforeMode = useDevelopStore((s) => s.beforeMode);
  const toggleBeforeMode = useDevelopStore((s) => s.toggleBeforeMode);
  const cropMode = useDevelopStore((s) => s.cropMode);
  const cropAspect = useDevelopStore((s) => s.cropAspect);
  const cropGuide = useDevelopStore((s) => s.cropGuide);
  const updateRecipe = useDevelopStore((s) => s.updateRecipe);
  const enterCrop = useDevelopStore((s) => s.enterCrop);
  const finishCrop = useDevelopStore((s) => s.finishCrop);
  const setFrame = useDevelopStore((s) => s.setFrame);
  const retouchMode = useDevelopStore((s) => s.retouchMode);
  const enterRetouch = useDevelopStore((s) => s.enterRetouch);
  const waistMode = useDevelopStore((s) => s.waistMode);
  const enterWaist = useDevelopStore((s) => s.enterWaist);
  const localMode = useDevelopStore((s) => s.localMode);
  const enterLocal = useDevelopStore((s) => s.enterLocal);
  const localSelected = useDevelopStore((s) => s.localSelected);
  const localShown = useDevelopStore((s) => s.localShown);
  const whiteMode = useDevelopStore((s) => s.whiteMode);
  const enterWhite = useDevelopStore((s) => s.enterWhite);
  const setReadScene = useDevelopStore((s) => s.setReadScene);
  const setRenderThumb = useDevelopStore((s) => s.setRenderThumb);
  const previewed = useDevelopStore((s) => s.preview);
  /** Preset đang rê chuột vào, vẽ thay cho recipe thật. */
  const preview = previewed?.of === recipe ? previewed : null;
  /** Khung ngoài của vùng xem, nơi đặt dòng hướng dẫn của ống hút. */
  const [hintHost, setHintHost] = useState<HTMLDivElement | null>(null);
  /** Công cụ vẽ lên ảnh đang mở, không kể Cắt. */
  const tool = retouchMode ? "retouch" : waistMode ? "waist" : localMode ? "local" : null;

  // ── Hình của ảnh đang mở ──
  const { gpu, error: gpuError } = useGpu(canvasRef);
  useEffect(() => gpu?.images.focus(sources), [gpu, sources]);
  const source = sources[0] ?? null;
  const image = usePhotoImage(gpu?.images ?? null, source?.key ?? null);

  const lutHash = recipe.lut_ref?.hash ?? null;
  const lut = lutHash !== null && creativeLut?.hash === lutHash ? creativeLut.lut : null;
  const lutReady = lutHash === null || lut !== null || lutError?.hash === lutHash;
  const picture = image.full ?? image.draft;
  /** Đủ mọi thứ để vẽ đúng ảnh đang mở. Chưa đủ thì để yên hình đang có. */
  const live = picture !== null && source?.photoId === recipePhoto && lutReady;
  const opening = live && image.full === null;

  // Khung chỉ đổi khi vẽ được ảnh mới. Trùng giá trị thì giữ đối tượng cũ, để không vẽ lại thừa.
  const [view, setView] = useState<View | null>(null);
  if (live && source && picture) {
    const size = image.full ?? source.expectedSize ?? picture;
    const next = viewOf(size, recipe.crop, cropMode);
    if (!deepEqual(next, view)) setView(next);
  }

  // ── Vẽ ──
  const zoom = useZoom({
    viewportRef,
    stageRef,
    fit: view?.fit ?? NOTHING,
    content: view?.content ?? NOTHING,
    cropping: cropMode,
  });
  const { devicePixelRatio } = window;
  const content = view?.content ?? NOTHING;
  const bufferWidth = Math.max(
    1,
    Math.min(content.width, Math.round(zoom.width * devicePixelRatio)),
  );
  const bufferHeight = Math.max(
    1,
    Math.min(content.height, Math.round(zoom.height * devicePixelRatio)),
  );
  const key = source?.key ?? null;
  const crop = view?.crop ?? null;
  const areas = localOf(recipe);
  const area = (localMode && areas.find((a) => a.id === localSelected)) || null;
  const shaping = localMode && live && !beforeMode;
  const localTool = useLocalTool({
    active: shaping,
    photoId: recipePhoto,
    size: view?.size ?? NOTHING,
    crop,
    content,
    area,
  });
  // Vùng chưa chỉnh gì thì chưa thấy được trên ảnh: tô đỏ để biết nó phủ tới đâu. Bắt đầu chỉnh thì bỏ ra cho dễ nhìn màu.
  const shownArea =
    area && (localShown || localTool.drawing !== null || !isLocalActive(area)) ? area.id : null;
  const painting = useMemo<Painting | null>(
    () =>
      live && key !== null
        ? {
            key,
            image,
            recipe: preview?.recipe ?? recipe,
            lut: preview ? preview.lut : lut,
            crop,
            width: bufferWidth,
            height: bufferHeight,
            before: beforeMode && !preview,
            split: split && !cropMode && tool === null,
            shownArea,
          }
        : null,
    [
      live,
      key,
      image,
      recipe,
      lut,
      preview,
      crop,
      bufferWidth,
      bufferHeight,
      beforeMode,
      split,
      cropMode,
      tool,
      shownArea,
    ],
  );
  usePainter(gpu, { canvasRef, fadeRef, beforeRef }, painting);

  // Có JPEG của máy là đã cắt được: vùng cắt tính theo tỉ lệ ảnh nên không đổi khi ảnh RAW lên thay.
  const { width, height } = view?.size ?? NOTHING;
  const baselineEv = image.full?.baselineEv ?? null;
  useEffect(() => {
    if (live && recipePhoto !== null) {
      setFrame({ photoId: recipePhoto, size: { width, height }, baselineEv });
    }
  }, [live, recipePhoto, width, height, baselineEv, setFrame]);

  // Nút Tự động và ống hút cân bằng trắng đọc điểm ảnh của đúng ảnh đang hiện.
  useEffect(() => {
    if (!gpu || !live || !picture) return;
    setReadScene((maxEdge) => gpu.pipeline.readScene(picture, maxEdge));
    return () => setReadScene(null);
  }, [gpu, live, picture, setReadScene]);
  // Các ô preset vẽ từ đúng hình này. `image` đổi khi có bản nét hơn, mask, da, hay vật vừa xoá: ô phải vẽ lại.
  useEffect(() => {
    const shown = image.full ?? image.draft;
    if (!gpu || !live || !shown) return;
    setRenderThumb((next, nextLut, edge) =>
      gpu.pipeline.renderThumbnail(shown, next, nextLut, edge),
    );
    return () => setRenderThumb(null);
  }, [gpu, live, image, setRenderThumb]);

  // ── Vật thể đã xoá ──
  const ops = retouchOf(recipe);
  const erased = useMemo(() => ops.filter((op) => op.kind === "inpaint"), [ops]);
  const waists = useMemo(() => ops.filter((op) => op.kind === "waist"), [ops]);
  const retouchRetries = useDevelopStore((s) => s.retouchRetries);
  const setRetouchStatus = useDevelopStore((s) => s.setRetouchStatus);
  const removeRetouch = useDevelopStore((s) => s.removeRetouch);
  const retryRetouch = useDevelopStore((s) => s.retryRetouch);
  const triesRef = useRef(retouchRetries);
  useEffect(() => {
    if (!live || key === null) return;
    gpu?.images.retouch(key, ops, retouchRetries !== triesRef.current);
    triesRef.current = retouchRetries;
  }, [gpu, live, key, ops, retouchRetries]);
  const retouchStatus = live ? image.retouch : RETOUCH_IDLE;
  useEffect(() => setRetouchStatus(retouchStatus), [retouchStatus, setRetouchStatus]);
  const brushing = retouchMode && live && !beforeMode;
  const brush = useRetouchBrush({
    active: brushing,
    photoId: recipePhoto,
    size: view?.size ?? NOTHING,
    crop,
    content,
  });
  const pulling = waistMode && live && !beforeMode;
  const line = useWaistLine({
    active: pulling,
    photoId: recipePhoto,
    size: view?.size ?? NOTHING,
    crop,
    content,
    scale: zoom.scale,
  });
  const { panning, pinsHidden } = useRetouchKeys(
    tool,
    localMode ? localTool : waistMode ? line : brush,
  );
  // Nạp sẵn ảnh cỡ gốc và model trong lúc người dùng còn đang tô.
  const engineVersion = recipe.engine_version;
  const canPrepare = (retouchMode || waistMode) && live && image.full !== null;
  useEffect(() => {
    if (!canPrepare || recipePhoto === null) return;
    const timer = window.setTimeout(() => {
      // Không nạp trước được thì lần xoá thật sẽ báo lỗi.
      prepareRetouch(recipePhoto, engineVersion).catch(() => {});
    }, RETOUCH_PREPARE_MS);
    return () => window.clearTimeout(timer);
  }, [canPrepare, recipePhoto, engineVersion]);

  // ── Vùng da ──
  // Tìm khi recipe cần, hoặc sớm hơn khi người dùng vừa rê tới mục Da.
  const skinRequests = useDevelopStore((s) => s.skinRequests);
  const setSkinStatus = useDevelopStore((s) => s.setSkinStatus);
  const skinByPerson = useDevelopStore((s) => s.skinByPerson);
  const skinWanted = live && image.full !== null && (skinRequests > 0 || hasSkinRetouch(recipe));
  // biome-ignore lint/correctness/useExhaustiveDependencies: mỗi lần `skinRequests` tăng là một lần thử lại
  useEffect(() => {
    if (skinWanted && key !== null) gpu?.images.loadSkin(key);
  }, [gpu, key, skinWanted, skinRequests]);
  const skinStatus = live ? image.skin : SKIN_IDLE;
  useEffect(() => setSkinStatus(skinStatus), [skinStatus, setSkinStatus]);
  // ── Mask người ──
  // Tìm ngay khi người dùng thêm vùng Người hoặc Nền, hay mở ảnh đã có vùng đó.
  const personRetries = useDevelopStore((s) => s.personRetries);
  const retryPerson = useDevelopStore((s) => s.retryPerson);
  const setPersonStatus = useDevelopStore((s) => s.setPersonStatus);
  const personWanted =
    live &&
    image.full !== null &&
    (needsPersonMask(recipe) || (localMode && areas.some((a) => a.shape.kind === "person")));
  // biome-ignore lint/correctness/useExhaustiveDependencies: mỗi lần `personRetries` tăng là một lần thử lại
  useEffect(() => {
    if (personWanted && key !== null) gpu?.images.loadPerson(key);
  }, [gpu, key, personWanted, personRetries]);
  const personStatus = live ? image.person : PERSON_IDLE;
  useEffect(() => setPersonStatus(personStatus), [personStatus, setPersonStatus]);

  /** Các khuôn mặt để bấm chọn, khi đang chỉnh da từng người và không có gì khác chiếm vùng xem. */
  const picking =
    skinByPerson &&
    !cropMode &&
    !whiteMode &&
    tool === null &&
    !beforeMode &&
    !split &&
    skinStatus.state === "ready"
      ? skinStatus.place
      : null;

  // ── Phím ──
  const toggleSplit = () => {
    setSplit((on) => !on);
    setSweeping(false);
    if (beforeMode) toggleBeforeMode();
  };
  const onKeyDown = useEffectEvent((e: KeyboardEvent) => {
    if (cropMode || isTyping(e.target) || sliderOwns(e)) return;
    const actions: Partial<Record<keyof typeof DEVELOP_COMMANDS, () => void>> = {
      zoom: () => zoom.toggle(),
      split: tool === null ? toggleSplit : undefined,
      crop: live ? enterCrop : undefined,
      retouch: live ? enterRetouch : undefined,
      waist: live ? enterWaist : undefined,
      local: live ? enterLocal : undefined,
      white: live ? enterWhite : undefined,
    };
    const command = pressed(e, DEVELOP_COMMANDS);
    const action = command ? actions[command] : undefined;
    if (!action) return;
    e.preventDefault();
    action();
  });
  useEffect(() => {
    const listener = (e: KeyboardEvent) => onKeyDown(e);
    window.addEventListener("keydown", listener);
    return () => window.removeEventListener("keydown", listener);
  }, []);
  useCropKeys(cropMode, view?.size ?? NOTHING, zoom.scale);

  const onDoubleClick = (e: MouseEvent<HTMLElement>) => {
    const box = e.currentTarget.getBoundingClientRect();
    zoom.toggle({
      fx: (e.clientX - box.left) / box.width,
      fy: (e.clientY - box.top) / box.height,
    });
  };

  const failure = problem ?? gpuError ?? (live ? null : image.error);
  const comparing =
    view !== null && !failure && !cropMode && (beforeMode || (split && tool === null));
  const fullSize = sourceSize ?? view?.size;
  const retry = key === null ? undefined : () => gpu?.images.retry(key);

  return (
    <div
      data-shortcuts={cropMode ? "crop" : (tool ?? undefined)}
      className="bg-canvas relative flex min-w-0 flex-1 flex-col overflow-hidden"
    >
      <div ref={setHintHost} className="relative min-h-0 flex-1">
        <div
          ref={viewportRef}
          className={`absolute inset-0 ${
            zoom.zoom === "fit"
              ? "overflow-hidden"
              : `overflow-auto ${zoom.panning ? "cursor-grabbing" : "cursor-grab"}`
          }`}
          {...zoom.viewportProps}
        >
          <div className="flex min-h-full w-max min-w-full items-center justify-center p-4">
            <div
              ref={stageRef}
              // Ảnh mới thường lên sau vài chục ms: chỉ khi lâu hơn mới giấu ảnh cũ đi.
              className={`group/stage shrink-0 transition-opacity ${
                live ? "opacity-100 duration-0" : "opacity-0 delay-150 duration-150"
              } ${
                cropMode
                  ? "absolute top-1/2 left-1/2 -translate-x-1/2 -translate-y-1/2"
                  : "relative shadow-[0_4px_24px_rgba(0,0,0,0.6)]"
              }`}
              style={{
                width: zoom.width,
                height: zoom.height,
                imageRendering: zoom.scale > 1 ? "pixelated" : "auto",
              }}
            >
              <canvas
                ref={canvasRef}
                onDoubleClick={onDoubleClick}
                className={`block h-full w-full ${zoom.zoom === "fit" && !cropMode ? "cursor-zoom-in" : ""}`}
              />
              <canvas
                ref={fadeRef}
                className="pointer-events-none absolute inset-0 h-full w-full opacity-0"
              />
              <CompareSplit
                beforeCanvasRef={beforeRef}
                visible={comparing && !beforeMode}
                auto={sweeping}
                onAutoStop={() => setSweeping(false)}
              />
              {cropMode && live && view ? (
                <CropOverlay
                  size={view.size}
                  sourceSize={sourceSize ?? view.size}
                  scale={zoom.scale}
                  crop={recipe.crop ?? FULL_CROP}
                  aspect={cropAspect}
                  guide={cropGuide}
                  onChange={(value, commit, label) =>
                    updateRecipe((p) => ({ ...p, crop: value }), label, commit, "none")
                  }
                  onCommit={finishCrop}
                />
              ) : null}
              {picking && view ? (
                <SkinOverlay
                  place={picking}
                  size={view.size}
                  crop={view.crop}
                  content={view.content}
                  scale={zoom.scale}
                  onDoubleClick={onDoubleClick}
                />
              ) : null}
              {brushing && view ? (
                <RetouchOverlay
                  size={view.size}
                  crop={view.crop}
                  content={view.content}
                  scale={zoom.scale}
                  ops={erased}
                  brush={brush}
                  panning={panning}
                  pinsHidden={pinsHidden}
                />
              ) : null}
              {shaping && area && view ? (
                <LocalOverlay
                  size={view.size}
                  crop={view.crop}
                  content={view.content}
                  scale={zoom.scale}
                  area={area}
                  tool={localTool}
                  panning={panning}
                />
              ) : null}
              {whiteMode && live && !beforeMode && view ? (
                <WhitePicker
                  size={view.size}
                  crop={view.crop}
                  content={view.content}
                  hintHost={hintHost}
                />
              ) : null}
              {pulling && view ? (
                <WaistOverlay
                  size={view.size}
                  crop={view.crop}
                  content={view.content}
                  scale={zoom.scale}
                  ops={waists}
                  line={line}
                  panning={panning}
                  hidden={pinsHidden}
                />
              ) : null}
            </div>
          </div>
        </div>

        {comparing ? (
          <>
            <CompareLabel className="left-3">Trước</CompareLabel>
            {beforeMode ? null : <CompareLabel className="right-3">Sau</CompareLabel>}
          </>
        ) : null}

        {preview ? (
          <CompareLabel className="left-1/2 -translate-x-1/2">Xem thử: {preview.name}</CompareLabel>
        ) : null}

        {failure ? (
          <Failure onRetry={problem || gpuError ? undefined : retry}>
            Không mở được ảnh: {failure}
          </Failure>
        ) : live ? null : (
          <Spinner />
        )}

        {live && image.error && !image.full ? (
          <div className="absolute inset-x-0 bottom-3 flex justify-center px-4">
            <div
              role="alert"
              className="bg-bar/95 flex max-w-2xl items-center gap-3 rounded-lg py-1.5 pr-1.5 pl-3.5 text-[12.5px] text-neutral-200 shadow-lg"
            >
              <span>
                <span className="text-red-300">Không mở được file gốc: {image.error}.</span> Đang
                hiện ảnh JPEG của máy.
              </span>
              <Button onClick={retry}>Thử lại</Button>
            </div>
          </div>
        ) : retouchStatus.error ? (
          <RetouchFailure
            message={retouchStatus.error.message}
            opId={retouchStatus.error.opId}
            waist={waists.some((op) => op.id === retouchStatus.error?.opId)}
            onRemove={removeRetouch}
            onRetry={retryRetouch}
          />
        ) : personWanted && personStatus.state === "error" ? (
          <div className="pointer-events-none absolute inset-x-0 bottom-3 flex justify-center px-4">
            <div
              role="alert"
              className="bg-bar/95 pointer-events-auto flex max-w-2xl items-center gap-3 rounded-lg py-1.5 pr-1.5 pl-3.5 text-[12.5px] text-neutral-200 shadow-lg"
            >
              <span className="min-w-0 [overflow-wrap:anywhere] select-text">
                <span className="text-red-300">Chưa tìm được người trong ảnh:</span>{" "}
                {personStatus.message}
              </span>
              <Button onClick={retryPerson}>Thử lại</Button>
            </div>
          </div>
        ) : brushing && !brush.drawing ? (
          <RetouchActions ops={erased} />
        ) : pulling && !line.draft ? (
          <WaistActions ops={waists} />
        ) : null}
      </div>

      <ViewBar
        zoom={zoom}
        cropping={cropMode}
        tool={tool}
        opening={opening && !image.error}
        output={fullSize ? cropOutputSize(recipe.crop, fullSize.width, fullSize.height) : null}
        cropped={recipe.crop !== null}
        before={beforeMode}
        onToggleBefore={() => {
          if (!beforeMode) setSweeping(false);
          toggleBeforeMode();
        }}
        split={split}
        onToggleSplit={toggleSplit}
        sweeping={sweeping}
        onToggleSweeping={() => setSweeping((on) => !on)}
      />
    </div>
  );
}

/** Nhãn "Trước" / "Sau" ở góc vùng xem. */
function CompareLabel({ className, children }: { className: string; children: ReactNode }) {
  return (
    <span
      className={`pointer-events-none absolute top-3 rounded-full bg-black/65 px-3 py-1 text-[12px] font-medium text-neutral-100 backdrop-blur-sm ${className}`}
    >
      {children}
    </span>
  );
}

/** Vòng quay giữa vùng xem, chỉ hiện khi đã chờ quá 150 ms để không nháy lúc chuyển ảnh. */
function Spinner() {
  return (
    <div
      role="status"
      className="pointer-events-none absolute inset-0 flex flex-col items-center justify-center gap-2 transition-opacity delay-150 duration-150 starting:opacity-0"
    >
      <span className="border-t-lamp-500 h-5 w-5 animate-spin rounded-full border-2 border-neutral-700" />
      <span className="text-[12.5px] text-neutral-500">Đang mở ảnh…</span>
    </div>
  );
}

/** Báo một phép sửa chưa dựng được, ở dưới vùng xem. */
function RetouchFailure({
  message,
  opId,
  waist,
  onRemove,
  onRetry,
}: {
  message: string;
  opId: string | null;
  waist: boolean;
  onRemove: (id: string) => void;
  onRetry: () => void;
}) {
  return (
    <div className="pointer-events-none absolute inset-x-0 bottom-3 flex justify-center px-4">
      <div
        role="alert"
        className="bg-bar/95 pointer-events-auto flex max-w-2xl items-center gap-2 rounded-lg py-1.5 pr-1.5 pl-3.5 text-[12.5px] text-neutral-200 shadow-lg"
      >
        <span className="mr-1 min-w-0 [overflow-wrap:anywhere] select-text">
          <span className="text-red-300">
            {waist ? "Chưa bóp được eo:" : "Chưa xoá được vật thể:"}
          </span>{" "}
          {message}
        </span>
        {opId !== null ? (
          <Button variant="ghost" onClick={() => onRemove(opId)}>
            {waist ? "Bỏ đường này" : "Bỏ vùng này"}
          </Button>
        ) : null}
        <Button onClick={onRetry}>Thử lại</Button>
      </div>
    </div>
  );
}

/** Lỗi thay cho cả vùng xem. */
function Failure({ onRetry, children }: { onRetry?: () => void; children: ReactNode }) {
  return (
    <div className="absolute inset-0 flex items-center justify-center p-6">
      <div
        role="alert"
        className="flex max-w-md flex-col items-start gap-3 rounded-lg border border-red-900/50 bg-red-950/40 p-4 text-[12.5px] leading-5 text-red-200"
      >
        <span className="select-text">{children}</span>
        {onRetry ? <Button onClick={onRetry}>Thử lại</Button> : null}
      </div>
    </div>
  );
}
