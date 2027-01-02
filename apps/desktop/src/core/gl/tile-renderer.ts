/**
 * @module core/gl/tile-renderer
 * Vẽ hàng chục ảnh theo recipe của chúng và vẽ lại ngay khi recipe đổi: lưới của Thư viện và màn Cảnh, dải ảnh của màn
 * Chỉnh màu, ảnh xem lớn.
 *
 * Trình duyệt chỉ cho mở khoảng 16 ngữ cảnh WebGL, nên mọi ô dùng chung **một** canvas WebGL ẩn: vẽ
 * một ảnh vào góc canvas đó rồi chép ngay sang canvas 2D của ô. Mỗi ảnh chỉ tải một lần, giữ trên GPU theo LRU; kéo
 * thanh trượt chỉ chạy lại shader.
 *
 * Mọi yêu cầu vẽ trong một khung hình được gộp lại, và các ảnh dùng chung đường cong, HSL, LUT được
 * vẽ liền nhau để chỉ nướng LUT hiển thị một lần.
 */
import {
  cropOutputSize,
  displayLutKey,
  type EditRecipe,
  GlColorPipeline,
  type GpuImage,
  type Lut3DData,
  type LutRef,
  NOMINAL_BASELINE_EV,
  needsToneMask,
} from "@photo-auto/gl-pipeline";

/** Cạnh của canvas WebGL ẩn (px) nếu chỗ dùng không nói gì = cạnh dài nhất của ảnh đo (`MEASURE_EDGE` ở `pa-normalize`). */
const SURFACE_EDGE = 512;
/** Số ảnh giữ trên GPU nếu chỗ dùng không nói gì: ~0,7 MB mỗi ảnh đo, thêm ~1,4 MB nếu có mask. */
const MAX_IMAGES = 160;

/** Giới hạn của một {@link TileRenderer}. */
export interface TileRendererLimits {
  /** Số ảnh giữ trên GPU, kể cả ảnh không còn ô nào hiện. */
  maxImages?: number;
  /**
   * Cạnh dài nhất mà một ảnh được vẽ ra (px); ô lớn hơn thì hình được phóng lên. Mỗi lần chép sang ô tốn theo cỡ này,
   * nên chỗ có nhiều ô nhỏ không nên đặt lớn.
   */
  maxEdge?: number;
}

/** Cỡ của một hình (px). */
export interface PictureSize {
  /** Bề rộng. */
  width: number;
  /** Chiều cao. */
  height: number;
}

/** Tình trạng của một ô. */
export type TileStatus =
  /** Đang tải ảnh. */
  | "loading"
  /** Đã vẽ được. */
  | "ready"
  /** Ảnh không còn trong cache của dự án; với ảnh đo thì đo lại là có. */
  | "missing"
  /** Không tải hoặc không vẽ được. */
  | "failed";

/** Ảnh đo của một ảnh, tải từ `FrameServer` (ADR-09): dữ liệu tuyến tính, màu khớp ảnh xuất. */
export interface ProxySource {
  /** URL ảnh đo `RGB9E5`; mỗi cách đọc file gốc có một URL riêng. */
  url: string;
  /** URL mask Highlights / Shadows `RG32F`. */
  maskUrl: string;
  /** Nền phơi sáng của ảnh (EV), xem `SourceImage.baselineEv` của `@photo-auto/gl-pipeline`. */
  baselineEv: number;
}

/**
 * JPEG của máy, được đưa ngược về dữ liệu tuyến tính như bản nháp của màn Chỉnh màu: ảnh nào cũng có sẵn, màu gần đúng.
 */
export interface JpegSource {
  /** URL của JPEG. */
  jpegUrl: string;
}

/** Ảnh của một ô. */
export type TileSource = ProxySource | JpegSource;

/** Một ô đã gắn vào renderer. */
export interface Tile {
  /**
   * Vẽ ảnh theo `recipe`, căn giữa trong ô, ở khung hình kế tiếp.
   * @param recipe công thức chỉnh sửa (gồm cả vùng cắt)
   * @param width bề rộng ô (px màn hình thật)
   * @param height chiều cao ô (px màn hình thật)
   */
  draw: (recipe: EditRecipe, width: number, height: number) => void;
  /** Gỡ ô. Ảnh ở lại bộ nhớ đệm, trừ khi còn đang tải dở. */
  detach: () => void;
}

/** Một ảnh trong bộ nhớ đệm. */
interface Entry {
  source: TileSource;
  status: TileStatus;
  gpu: GpuImage | null;
  /** Mask đã được yêu cầu hay chưa; `ready` cả khi tải lỗi (vẽ với mask trung tính). */
  mask: "none" | "loading" | "ready";
  abort: AbortController;
  slots: Set<Slot>;
}

/** Yêu cầu vẽ gần nhất của một ô. */
interface Slot {
  canvas: HTMLCanvasElement;
  onStatus: (status: TileStatus) => void;
  onPaint: ((picture: PictureSize) => void) | undefined;
  entry: Entry;
  recipe: EditRecipe | null;
  width: number;
  height: number;
}

/** Khoá nhận dạng ảnh trong bộ nhớ đệm. */
const keyOf = (source: TileSource) =>
  "jpegUrl" in source ? source.jpegUrl : `${source.url} ${source.baselineEv}`;

/** Mảng nhị phân từ `FrameServer`; `null` khi máy chủ không có dữ liệu này. */
async function fetchArray(
  url: string,
  signal: AbortSignal,
): Promise<{ width: number; height: number; buffer: ArrayBuffer } | null> {
  const res = await fetch(url, { signal });
  if (res.status === 404) return null;
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return {
    width: Number(res.headers.get("X-Frame-Width")),
    height: Number(res.headers.get("X-Frame-Height")),
    buffer: await res.arrayBuffer(),
  };
}

/** JPEG đã giải mã, giữ nguyên mã sRGB trong file; `null` khi không có file. Người nhận phải gọi `close()`. */
async function fetchJpeg(url: string, signal: AbortSignal): Promise<ImageBitmap | null> {
  // Tham số riêng để không nhận lại bản thẻ `<img>` đã nhớ, vốn không cho WebGL đọc điểm ảnh.
  const res = await fetch(`${url}?gl`, { signal });
  if (!res.ok) return null;
  return createImageBitmap(await res.blob(), {
    colorSpaceConversion: "none",
    premultiplyAlpha: "none",
  });
}

/** Bộ vẽ ảnh nhỏ dùng chung cho một màn hình. */
export class TileRenderer {
  private readonly loadLut: (ref: LutRef) => Promise<Lut3DData | null>;
  private readonly maxImages: number;
  private readonly maxEdge: number;
  private surface: HTMLCanvasElement | null = null;
  private pipeline: GlColorPipeline | null = null;
  /** Theo thứ tự dùng gần đây: ảnh lâu không dùng nhất đứng đầu. */
  private readonly entries = new Map<string, Entry>();
  /** LUT theo hash; `null` = không đọc được, `undefined` = đang tải. */
  private readonly luts = new Map<string, Lut3DData | null | undefined>();
  private lutOnGpu: string | null = null;
  private readonly dirty = new Set<Slot>();
  private frame = 0;

  /**
   * Không cấp phát gì trên GPU cho tới khi có ảnh đầu tiên.
   * @param loadLut đọc LUT sáng tạo mà recipe tham chiếu; không đọc được thì ảnh vẽ không có LUT
   * @param limits số ảnh giữ lại và cỡ hình vẽ ra
   */
  constructor(
    loadLut: (ref: LutRef) => Promise<Lut3DData | null>,
    { maxImages = MAX_IMAGES, maxEdge = SURFACE_EDGE }: TileRendererLimits = {},
  ) {
    this.loadLut = loadLut;
    this.maxImages = maxImages;
    this.maxEdge = maxEdge;
  }

  /**
   * Gắn một ô và bắt đầu tải ảnh của nó nếu chưa có.
   * @param canvas canvas của ô; renderer tự đặt kích thước điểm ảnh
   * @param source ảnh cần vẽ
   * @param onStatus gọi ngay một lần, và mỗi khi tình trạng ảnh đổi
   * @param onPaint gọi sau mỗi lần ảnh lên canvas của ô, kèm cỡ hình sau khi cắt, tính theo điểm ảnh của ảnh nguồn
   */
  attach(
    canvas: HTMLCanvasElement,
    source: TileSource,
    onStatus: (status: TileStatus) => void,
    onPaint?: (picture: PictureSize) => void,
  ): Tile {
    const entry = this.acquire(source);
    const slot: Slot = { canvas, onStatus, onPaint, entry, recipe: null, width: 0, height: 0 };
    entry.slots.add(slot);
    onStatus(entry.status);
    return {
      draw: (recipe, width, height) => {
        slot.recipe = recipe;
        slot.width = width;
        slot.height = height;
        this.request(slot);
      },
      detach: () => {
        slot.entry.slots.delete(slot);
        this.dirty.delete(slot);
        if (slot.entry.slots.size === 0 && slot.entry.status === "loading") this.drop(slot.entry);
        this.evict();
      },
    };
  }

  /** Tải lại những ảnh lần trước không có hoặc tải lỗi. Gọi sau khi ảnh đo có thể vừa được dựng lại. */
  retry(): void {
    const entries = [...this.entries.values()];
    this.reload(entries.filter((e) => e.status === "missing" || e.status === "failed"));
  }

  /** Giải phóng mọi thứ trên GPU và dừng các lượt tải. Gắn ô mới sau đó vẫn dùng được. */
  dispose(): void {
    cancelAnimationFrame(this.frame);
    this.frame = 0;
    this.dirty.clear();
    for (const entry of [...this.entries.values()]) this.drop(entry);
    this.pipeline?.dispose();
    this.closeSurface();
  }

  /** Ảnh trong bộ nhớ đệm, đánh dấu là vừa dùng; chưa có thì bắt đầu tải. */
  private acquire(source: TileSource): Entry {
    const key = keyOf(source);
    const known = this.entries.get(key);
    if (known) {
      this.entries.delete(key);
      this.entries.set(key, known);
      return known;
    }
    const entry: Entry = {
      source,
      status: "loading",
      gpu: null,
      // JPEG không có mask: pipeline tính Vùng sáng, Vùng tối theo từng điểm ảnh, ở cỡ ô không thấy khác.
      mask: "jpegUrl" in source ? "ready" : "none",
      abort: new AbortController(),
      slots: new Set(),
    };
    this.entries.set(key, entry);
    void this.fill(entry);
    return entry;
  }

  /** Tải ảnh rồi đưa lên GPU. */
  private async fill(entry: Entry): Promise<void> {
    const { signal } = entry.abort;
    let status: TileStatus = "missing";
    try {
      entry.gpu = await this.load(entry.source, signal);
      if (signal.aborted) return;
      if (entry.gpu) status = "ready";
    } catch {
      if (signal.aborted) return;
      status = "failed";
    }
    entry.status = status;
    for (const slot of entry.slots) {
      slot.onStatus(status);
      this.request(slot);
    }
    this.evict();
  }

  /** Ảnh trên GPU của một nguồn; `null` khi nguồn không còn, hoặc đã huỷ. */
  private async load(source: TileSource, signal: AbortSignal): Promise<GpuImage | null> {
    if ("jpegUrl" in source) {
      const bitmap = await fetchJpeg(source.jpegUrl, signal);
      if (!bitmap) return null;
      try {
        return signal.aborted
          ? null
          : this.open().createImageFromDisplay(bitmap, NOMINAL_BASELINE_EV);
      } finally {
        bitmap.close();
      }
    }
    const image = await fetchArray(source.url, signal);
    if (!image || signal.aborted) return null;
    const { width, height, buffer } = image;
    const data = new Uint32Array(buffer);
    return this.open().createImage({ width, height, baselineEv: source.baselineEv, data });
  }

  /** Tải mask Highlights / Shadows của một ảnh đã có trên GPU. */
  private async fillMask(entry: Entry, maskUrl: string): Promise<void> {
    const { signal } = entry.abort;
    entry.mask = "loading";
    const mask = await fetchArray(maskUrl, signal).catch(() => null);
    if (signal.aborted) return;
    if (mask && entry.gpu) {
      const { width, height, buffer } = mask;
      this.open().setImageMask(entry.gpu, { width, height, data: new Float32Array(buffer) });
    }
    entry.mask = "ready";
    for (const slot of entry.slots) this.request(slot);
  }

  /** Tải một LUT sáng tạo, rồi vẽ lại các ô đang chờ nó. */
  private async fillLut(ref: LutRef): Promise<void> {
    this.luts.set(ref.hash, undefined);
    this.luts.set(ref.hash, await this.loadLut(ref).catch(() => null));
    for (const entry of this.entries.values()) {
      for (const slot of entry.slots) {
        if (slot.recipe?.lut_ref?.hash === ref.hash) this.request(slot);
      }
    }
  }

  /** Bỏ một ảnh khỏi bộ nhớ đệm. */
  private drop(entry: Entry): void {
    entry.abort.abort();
    if (entry.gpu) this.pipeline?.deleteImage(entry.gpu);
    entry.gpu = null;
    const key = keyOf(entry.source);
    if (this.entries.get(key) === entry) this.entries.delete(key);
  }

  /** Bỏ các ảnh rồi tải lại từ đầu những ảnh đang có ô hiện; ô vẽ lại theo recipe gần nhất của nó. */
  private reload(entries: Entry[]): void {
    const slots = entries.flatMap((entry) => [...entry.slots]);
    for (const entry of entries) this.drop(entry);
    for (const slot of slots) {
      slot.entry = this.acquire(slot.entry.source);
      slot.entry.slots.add(slot);
      slot.onStatus(slot.entry.status);
    }
  }

  /** Bỏ bớt ảnh lâu không dùng khi vượt `maxImages`; không bao giờ bỏ ảnh đang hiện. */
  private evict(): void {
    let excess = this.entries.size - this.maxImages;
    for (const entry of [...this.entries.values()]) {
      if (excess <= 0) return;
      if (entry.slots.size > 0) continue;
      this.drop(entry);
      excess -= 1;
    }
  }

  /** Hẹn vẽ một ô ở khung hình kế tiếp. */
  private request(slot: Slot): void {
    this.dirty.add(slot);
    if (this.frame === 0) this.frame = requestAnimationFrame(() => this.flush());
  }

  /** Vẽ mọi ô đã đủ dữ liệu. Ô còn thiếu sẽ được hẹn lại khi dữ liệu của nó tới. */
  private flush(): void {
    this.frame = 0;
    const jobs = [...this.dirty]
      .filter((slot) => this.isComplete(slot))
      .map((slot) => ({ slot, key: slot.recipe ? displayLutKey(slot.recipe) : "" }));
    this.dirty.clear();
    jobs.sort((a, b) => (a.key < b.key ? -1 : a.key > b.key ? 1 : 0));
    for (const { slot } of jobs) this.paint(slot);
  }

  /** Đã có đủ ảnh, mask và LUT mà recipe cần; thiếu gì thì bắt đầu tải thứ đó. */
  private isComplete({ entry, recipe }: Slot): boolean {
    if (!entry.gpu || !recipe) return false;
    let complete = true;
    if (needsToneMask(recipe) && entry.mask !== "ready" && "maskUrl" in entry.source) {
      if (entry.mask === "none") void this.fillMask(entry, entry.source.maskUrl);
      complete = false;
    }
    if (recipe.lut_ref) {
      if (!this.luts.has(recipe.lut_ref.hash)) void this.fillLut(recipe.lut_ref);
      if (this.luts.get(recipe.lut_ref.hash) === undefined) complete = false;
    }
    return complete;
  }

  /** Vẽ một ô: ảnh vào góc canvas WebGL, rồi chép sang canvas 2D của ô. */
  private paint({ canvas, onPaint, entry, recipe, width, height }: Slot): void {
    const ctx = canvas.getContext("2d");
    const { gpu } = entry;
    if (!ctx || !gpu || !recipe) return;
    const pipeline = this.open();
    if (!this.surface) return;
    if (recipe.lut_ref) this.bindLut(pipeline, recipe.lut_ref.hash);
    pipeline.bindImage(gpu);
    pipeline.setCrop(recipe.crop);

    const full = cropOutputSize(recipe.crop, gpu.width, gpu.height);
    const fit = Math.min(width / full.width, height / full.height);
    // Texture thu nhỏ quá 2 lần sẽ bị răng cưa: ô nhỏ hơn mức đó thì vẽ lớn hơn rồi thu nhỏ khi chép.
    const scale = Math.min(
      Math.max(fit, 0.5),
      1,
      this.maxEdge / full.width,
      this.maxEdge / full.height,
    );
    const w = Math.max(1, Math.round(full.width * scale));
    const h = Math.max(1, Math.round(full.height * scale));
    pipeline.render(recipe, { width: w, height: h });

    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    } else {
      ctx.clearRect(0, 0, width, height);
    }
    const shownW = Math.round(full.width * fit);
    const shownH = Math.round(full.height * fit);
    const x = Math.round((width - shownW) / 2);
    const y = Math.round((height - shownH) / 2);
    ctx.drawImage(this.surface, 0, this.maxEdge - h, w, h, x, y, shownW, shownH);
    onPaint?.(full);
  }

  /** Đưa LUT sáng tạo lên GPU nếu chưa phải là LUT đang có. */
  private bindLut(pipeline: GlColorPipeline, hash: string): void {
    if (this.lutOnGpu === hash) return;
    pipeline.uploadCreativeLut(this.luts.get(hash) ?? null);
    this.lutOnGpu = hash;
  }

  /**
   * Pipeline màu trên canvas ẩn, tạo khi cần lần đầu.
   * @throws khi máy không hỗ trợ WebGL2
   */
  private open(): GlColorPipeline {
    if (this.pipeline) return this.pipeline;
    const surface = document.createElement("canvas");
    surface.width = this.maxEdge;
    surface.height = this.maxEdge;
    this.pipeline = new GlColorPipeline(surface);
    this.surface = surface;
    surface.addEventListener("webglcontextlost", this.recover);
    return this.pipeline;
  }

  /** Trả ngữ cảnh WebGL ngay thay vì chờ bộ dọn rác. */
  private closeSurface(): void {
    this.surface?.removeEventListener("webglcontextlost", this.recover);
    this.surface?.getContext("webgl2")?.getExtension("WEBGL_lose_context")?.loseContext();
    this.surface = null;
    this.pipeline = null;
    this.lutOnGpu = null;
  }

  /** Driver đồ hoạ khởi động lại làm mất mọi texture: tải lại các ảnh đang hiện trên ngữ cảnh mới. */
  private readonly recover = () => {
    this.closeSurface();
    this.reload([...this.entries.values()]);
  };
}
