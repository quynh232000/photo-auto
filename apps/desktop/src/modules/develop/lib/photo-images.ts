/**
 * @module modules/develop/lib/photo-images
 * Hình của ảnh đang mở và các ảnh kề nó, giữ sẵn trên GPU để chuyển ảnh không phải chờ.
 *
 * Mỗi ảnh có tới hai bản (xem {@link PhotoSource}): bản nháp từ JPEG, rồi bản đầy đủ từ file gốc. Thứ tự tải
 * sau mỗi lần chuyển ảnh:
 * 1. bản nháp của ảnh đang mở, rồi của các ảnh kề (~20 ms mỗi ảnh);
 * 2. bản đầy đủ của ảnh đang mở; người dùng đang lướt nhanh thì chờ họ dừng, để máy không giải mã hàng loạt RAW
 *    chẳng ai xem;
 * 3. người dùng ở yên một lúc thì tới bản đầy đủ của các ảnh kề.
 *
 * Bản đồ làm mịn da chỉ tải khi có người cần ({@link PhotoImages.loadSkin}), và sống cùng bản đầy đủ của ảnh.
 *
 * Mask người ({@link PhotoImages.loadPerson}), cho phần chỉnh riêng Người và Nền, cũng vậy.
 *
 * Vật thể đã xoá và eo đã bóp ({@link PhotoImages.retouch}) dán thẳng lên bản đầy đủ. Mở một ảnh đã xoá vật từ trước thì miếng vá
 * lấy từ cache và dán xong mới cho ảnh lên màn hình, nên không thấy vật vừa xoá nháy qua.
 *
 * Lượt tải dở của ảnh vẫn còn cần thì chạy tiếp chứ không bắt đầu lại. Ảnh lâu không xem bị bỏ khi vượt
 * {@link MAX_BYTES}.
 */
import type { GlColorPipeline, GpuImage, RetouchOp, SkinPlace } from "@photo-auto/gl-pipeline";
import { deepEqual } from "@/core/lib/deep-equal";
import type { PhotoSource, RetouchPixels } from "./photo-source";

/** Bản đồ làm mịn da của một ảnh đang ở bước nào. */
export type SkinStatus =
  /** Chưa ai cần tới. */
  | { readonly state: "idle" }
  /** Đang tìm vùng da. */
  | { readonly state: "loading" }
  /** Đã nằm trên GPU cùng bản đầy đủ; `place` cho biết trong ảnh có những khuôn mặt nào. */
  | { readonly state: "ready"; readonly place: SkinPlace }
  /** Ảnh không có khuôn mặt nào. */
  | { readonly state: "no-face" }
  /** Không tìm được; `message` hiện được cho người dùng. */
  | { readonly state: "error"; readonly message: string };

/** Mask người của một ảnh đang ở bước nào. */
export type PersonStatus =
  /** Chưa ai cần tới. */
  | { readonly state: "idle" }
  /** Đang tìm người. */
  | { readonly state: "loading" }
  /** Đã nằm trên GPU cùng bản đầy đủ. */
  | { readonly state: "ready" }
  /** Trong ảnh không có ai; mask trống đã nằm trên GPU, nên Nền là cả ảnh. */
  | { readonly state: "no-one" }
  /** Không tìm được; `message` hiện được cho người dùng. */
  | { readonly state: "error"; readonly message: string };

/** Việc xoá vật thể trên bản đầy đủ của một ảnh. */
export interface RetouchStatus {
  /** Các lần xoá đang có trên hình. */
  readonly shown: readonly RetouchOp[];
  /** Đang dựng phần còn lại. */
  readonly busy: boolean;
  /** Lần xoá không dựng được và lý do, hiện được cho người dùng. */
  readonly error: { readonly opId: string | null; readonly message: string } | null;
  /** Định danh những lần bóp eo có mép người không rõ, nên xem kỹ. */
  readonly unclear: readonly string[];
}

/** Hình hiện có của một ảnh. Mỗi thay đổi là một đối tượng mới, nên so được bằng tham chiếu. */
export interface PhotoImage {
  /** Bản nháp. Khi bản đầy đủ của ảnh đang mở vừa tới, bản nháp còn đó cho tới {@link PhotoImages.dropDraft}. */
  readonly draft: GpuImage | null;
  /** Bản đầy đủ. */
  readonly full: GpuImage | null;
  /** Lý do không tải được bản đầy đủ. */
  readonly error: string | null;
  /** Bản đồ làm mịn da của bản đầy đủ. */
  readonly skin: SkinStatus;
  /** Mask người của bản đầy đủ. */
  readonly person: PersonStatus;
  /** Các vật thể đã xoá khỏi bản đầy đủ. */
  readonly retouch: RetouchStatus;
}

/** Chưa ai cần bản đồ da. */
export const SKIN_IDLE: SkinStatus = { state: "idle" };

/** Chưa ai cần mask người. */
export const PERSON_IDLE: PersonStatus = { state: "idle" };

/** Chưa xoá vật nào. */
export const RETOUCH_IDLE: RetouchStatus = {
  shown: [],
  busy: false,
  error: null,
  unclear: [],
};

/** Chưa có gì. */
export const NO_IMAGE: PhotoImage = {
  draft: null,
  full: null,
  error: null,
  skin: SKIN_IDLE,
  person: PERSON_IDLE,
  retouch: RETOUCH_IDLE,
};

/** Bộ nhớ đồ hoạ dành cho hình: khoảng 6 ảnh 24 MP, hoặc 2 ảnh 61 MP. */
const MAX_BYTES = 384 * 1024 * 1024;
/** Byte mỗi điểm ảnh `RGBA16F`, kể cả các mức thu nhỏ. */
const BYTES_PER_PIXEL = (8 * 4) / 3;
/** Hai lần chuyển ảnh gần nhau hơn mức này là đang lướt nhanh (ms). */
const QUICK_STEP_MS = 350;
/** Đang lướt nhanh thì dừng ở một ảnh chừng này mới giải mã RAW (ms). */
const SETTLE_MS = 140;
/** Ảnh đang mở đã đủ nét chừng này thì mới tải sẵn RAW của ảnh kề (ms). */
const PREFETCH_DELAY_MS = 300;

/** Một ảnh trong kho. */
interface Entry {
  source: PhotoSource;
  image: PhotoImage;
  /** Lượt tải đang chạy của từng bản. */
  draftJob: Promise<void> | null;
  fullJob: Promise<void> | null;
  /** Đã thử tải bản nháp; có thể không dùng được. */
  draftTried: boolean;
  /** Các vật cần xoá theo recipe mới nhất. */
  ops: readonly RetouchOp[];
  /** Số thứ tự của lượt xoá vật thể gửi đi sau cùng, và của lượt đang hiện: kết quả về trễ thì bỏ. */
  retouchSent: number;
  retouchShown: number;
  /** Các phép sửa của lượt gửi sau cùng, và việc mức bóp eo đã đổi tiếp từ lúc đó. */
  opsSent: readonly RetouchOp[];
  amountsMoved: boolean;
  /** Số thứ tự của lượt tìm vùng da sau cùng. */
  skinSent: number;
  /** Số thứ tự của lượt tìm người sau cùng. */
  personSent: number;
  /** Huỷ các lượt tải của ảnh này. */
  abort: AbortController;
}

const sleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

const messageOf = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** Hai phép sửa giống nhau, không kể mức bóp eo. */
const samePlace = (a: RetouchOp, b: RetouchOp | undefined) =>
  deepEqual(a, a.kind === "waist" && b?.kind === "waist" ? { ...b, amount: a.amount } : b);

/** `ops` bắt đầu bằng đúng những phép sửa trong `head`, không kể mức bóp eo. */
const startsWith = (ops: readonly RetouchOp[], head: readonly RetouchOp[]) =>
  head.length <= ops.length && head.every((op, i) => samePlace(op, ops[i]));

/** Định danh của những phép sửa ở các vị trí `at`. */
const idsAt = (ops: readonly RetouchOp[], at: readonly number[]) =>
  at.flatMap((i) => ops[i]?.id ?? []);

/** Bộ nhớ đồ hoạ của một ảnh trên GPU (byte). */
const bytesOf = (image: GpuImage | null) =>
  image ? image.width * image.height * BYTES_PER_PIXEL : 0;

/** Kho hình trên GPU của một canvas. */
export class PhotoImages {
  private readonly pipeline: GlColorPipeline;
  /** Theo thứ tự dùng gần đây: ảnh lâu không xem nhất đứng đầu. */
  private readonly entries = new Map<string, Entry>();
  private readonly listeners = new Set<() => void>();
  /** Khoá của ảnh đang mở, rồi các ảnh kề. */
  private wanted: readonly string[] = [];
  /** Huỷ lịch tải của lần chuyển ảnh trước. */
  private plan = new AbortController();
  private steppedAt = Number.NEGATIVE_INFINITY;

  /** @param pipeline pipeline của canvas sẽ vẽ các hình này */
  constructor(pipeline: GlColorPipeline) {
    this.pipeline = pipeline;
  }

  /** Đăng ký nhận báo mỗi khi hình của một ảnh nào đó đổi. Trả hàm huỷ đăng ký. */
  readonly subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  /** Hình hiện có của một ảnh. */
  get(key: string): PhotoImage {
    return this.entries.get(key)?.image ?? NO_IMAGE;
  }

  /**
   * Chuyển sang các ảnh này và bắt đầu tải phần còn thiếu.
   * @param sources ảnh đang mở, rồi các ảnh kề theo thứ tự nên tải trước; rỗng thì giữ nguyên như cũ
   */
  focus(sources: readonly PhotoSource[]): void {
    const [current] = sources;
    if (!current) return;
    let settle = 0;
    if (current.key !== this.wanted[0]) {
      const now = performance.now();
      if (now - this.steppedAt < QUICK_STEP_MS) settle = SETTLE_MS;
      this.steppedAt = now;
    }
    this.wanted = sources.map((s) => s.key);
    this.plan.abort();
    this.plan = new AbortController();
    for (const [key, entry] of this.entries) {
      if (!this.wanted.includes(key)) this.cancel(entry);
      if (key !== current.key) this.dropDraft(key);
    }
    // Đánh dấu vừa dùng, ảnh đang mở sau cùng.
    const entries = [...sources]
      .reverse()
      .map((s) => this.touch(s))
      .reverse();
    void this.load(entries, settle, this.plan.signal);
  }

  /** Thử lại bản đầy đủ của một ảnh vừa tải lỗi. */
  retry(key: string): void {
    const entry = this.entries.get(key);
    if (!entry) return;
    this.update(entry, { error: null });
    void this.fillFull(entry);
  }

  /**
   * Tải bản đồ làm mịn da cho bản đầy đủ của một ảnh, kết quả báo qua {@link PhotoImage.skin}. Không làm gì khi
   * chưa có bản đầy đủ, đang tải, hoặc đã xong; lần trước lỗi thì thử lại.
   */
  loadSkin(key: string): void {
    const entry = this.entries.get(key);
    const full = entry?.image.full;
    if (!entry || !full) return;
    if (entry.image.skin.state !== "idle" && entry.image.skin.state !== "error") return;
    this.update(entry, { skin: { state: "loading" } });
    void this.fillSkin(entry, full);
  }

  /** Tìm vùng da trên ảnh đang hiện rồi đặt lên `full`. Bản đồ đang có vẫn dùng cho tới khi bản mới về. */
  private async fillSkin(entry: Entry, full: GpuImage): Promise<void> {
    const { signal } = entry.abort;
    const turn = ++entry.skinSent;
    let skin: SkinStatus;
    try {
      const map = await entry.source.loadSkin(signal, entry.image.retouch.shown);
      if (signal.aborted || turn !== entry.skinSent) return;
      this.pipeline.setImageSkin(full, map);
      if (map) {
        // Không giữ mảng điểm trong RAM: nó đã nằm trên GPU.
        const { width, height, faces } = map;
        skin = { state: "ready", place: { width, height, faces } };
      } else skin = { state: "no-face" };
    } catch (e) {
      if (signal.aborted || turn !== entry.skinSent) return;
      skin = { state: "error", message: messageOf(e) };
    }
    this.update(entry, { skin });
  }

  /**
   * Tải mask người cho bản đầy đủ của một ảnh, kết quả báo qua {@link PhotoImage.person}. Không làm gì khi chưa có bản
   * đầy đủ, đang tải, hoặc đã xong; lần trước lỗi thì thử lại.
   */
  loadPerson(key: string): void {
    const entry = this.entries.get(key);
    const full = entry?.image.full;
    if (!entry || !full) return;
    if (entry.image.person.state !== "idle" && entry.image.person.state !== "error") return;
    this.update(entry, { person: { state: "loading" } });
    void this.fillPerson(entry, full);
  }

  /** Tìm người trên ảnh đang hiện rồi đặt mask lên `full`. Mask đang có vẫn dùng cho tới khi bản mới về. */
  private async fillPerson(entry: Entry, full: GpuImage): Promise<void> {
    const { signal } = entry.abort;
    const turn = ++entry.personSent;
    let person: PersonStatus;
    try {
      const pixels = await entry.source.loadPerson(signal, entry.image.retouch.shown);
      if (!pixels || signal.aborted || turn !== entry.personSent) return;
      this.pipeline.setImagePerson(full, pixels.mask);
      person = { state: pixels.found ? "ready" : "no-one" };
    } catch (e) {
      if (signal.aborted || turn !== entry.personSent) return;
      person = { state: "error", message: messageOf(e) };
    }
    this.update(entry, { person });
  }

  /**
   * Đặt các vật cần xoá khỏi một ảnh; phần chưa có thì dựng, kết quả báo qua {@link PhotoImage.retouch}. Gọi lại với
   * danh sách như cũ thì không làm gì. Chưa có bản đầy đủ thì ghi nhớ, dựng ngay khi có.
   * @param key khoá hình
   * @param ops các lần xoá theo recipe đang hiện
   * @param again thử lại lần vừa lỗi
   */
  retouch(key: string, ops: readonly RetouchOp[], again = false): void {
    const entry = this.entries.get(key);
    if (!entry) return;
    const { busy, error, shown } = entry.image.retouch;
    const same = deepEqual(ops, entry.ops);
    entry.ops = ops;
    if (!entry.image.full) return;
    if (!again && same && (busy || error || shown.length === ops.length)) return;
    // Đang kéo thanh mức bóp eo: chờ lượt đang chạy xong rồi gửi mức mới nhất, thay vì xếp hàng mọi mức đã đi qua.
    if (busy && ops.length === entry.opsSent.length && startsWith(ops, entry.opsSent)) {
      entry.amountsMoved = true;
      return;
    }
    void this.fillRetouch(entry, entry.image.full);
  }

  /** Dựng các vùng xoá của `entry.ops` rồi dán lên `full`. */
  private async fillRetouch(entry: Entry, full: GpuImage): Promise<void> {
    const { ops } = entry;
    const { signal } = entry.abort;
    const turn = ++entry.retouchSent;
    entry.opsSent = ops;
    entry.amountsMoved = false;
    if (ops.length === 0) {
      this.showRetouch(entry, full, turn, ops, { tiles: null, failed: null, unclear: [] });
      return;
    }
    this.update(entry, { retouch: { ...entry.image.retouch, busy: true, error: null } });
    try {
      const pixels = await entry.source.loadRetouch(signal, ops, false);
      if (!signal.aborted) this.showRetouch(entry, full, turn, ops, pixels);
    } catch (e) {
      if (signal.aborted || turn !== entry.retouchSent) return;
      if (entry.amountsMoved) {
        void this.fillRetouch(entry, full);
        return;
      }
      const error = { opId: null, message: messageOf(e) };
      this.update(entry, { retouch: { ...entry.image.retouch, busy: false, error } });
    }
  }

  /**
   * Dán kết quả của lượt `turn`. Người dùng xoá tiếp vật khác trong lúc chờ thì vẫn dán phần đã xong; đã hoàn tác
   * hoặc đã có kết quả mới hơn thì bỏ.
   */
  private showRetouch(
    entry: Entry,
    full: GpuImage,
    turn: number,
    ops: readonly RetouchOp[],
    { tiles, failed, unclear }: RetouchPixels,
  ): void {
    const moved = turn === entry.retouchSent && entry.amountsMoved;
    const latest = turn === entry.retouchSent && !moved;
    const shown = failed ? ops.slice(0, failed.op) : ops;
    if (turn < entry.retouchShown || !startsWith(entry.ops, shown)) return;
    entry.retouchShown = turn;
    const before = entry.image.retouch.shown;
    this.pipeline.setImageRetouch(full, tiles);
    this.update(entry, {
      retouch: {
        shown,
        busy: !latest,
        error:
          latest && failed ? { opId: ops[failed.op]?.id ?? null, message: failed.message } : null,
        unclear: idsAt(ops, unclear),
      },
    });
    // Còn mức mới hơn đang chờ: dựng tiếp, vùng da để tới lượt cuối.
    if (moved) {
      void this.fillRetouch(entry, full);
      return;
    }
    // Da được làm mịn trên ảnh đã xoá vật, nên bản đồ da phải tính lại.
    if (deepEqual(before, shown)) return;
    if (entry.image.skin.state !== "idle") void this.fillSkin(entry, full);
    // Dáng người đổi theo (bóp eo), nên mask người cũng vậy.
    if (entry.image.person.state !== "idle") void this.fillPerson(entry, full);
  }

  /** Bỏ bản nháp của một ảnh đã có bản đầy đủ. */
  dropDraft(key: string): void {
    const entry = this.entries.get(key);
    if (!entry?.image.full || !entry.image.draft) return;
    this.pipeline.deleteImage(entry.image.draft);
    this.update(entry, { draft: null });
  }

  /** Giải phóng mọi thứ và dừng các lượt tải. Không dùng lại sau khi gọi. */
  dispose(): void {
    this.listeners.clear();
    this.plan.abort();
    for (const entry of this.entries.values()) this.free(entry);
    this.entries.clear();
  }

  /** Tải theo thứ tự ghi ở đầu file; dừng lại khi người dùng chuyển ảnh. */
  private async load(entries: Entry[], settle: number, plan: AbortSignal): Promise<void> {
    const [current, ...neighbours] = entries;
    if (!current) return;
    const drafts = (async () => {
      for (const entry of entries) {
        if (!plan.aborted) await this.fillDraft(entry);
      }
    })();
    if (settle > 0) await sleep(settle);
    if (plan.aborted) return;
    await this.fillFull(current);
    await Promise.all([drafts, sleep(PREFETCH_DELAY_MS)]);
    for (const entry of neighbours) {
      if (plan.aborted) return;
      await this.fillFull(entry);
    }
  }

  /** Bản nháp của `entry`, dùng chung lượt tải đang chạy nếu có. */
  private fillDraft(entry: Entry): Promise<void> {
    if (entry.draftTried || entry.image.full) return entry.draftJob ?? Promise.resolve();
    entry.draftTried = true;
    const { signal } = entry.abort;
    const job = (async () => {
      const pixels = await entry.source.loadDraft(signal).catch(() => null);
      if (!pixels) return;
      if (!signal.aborted && !entry.image.full) {
        const draft = this.pipeline.createImageFromDisplay(pixels.image, pixels.baselineEv);
        this.update(entry, { draft });
        this.evict();
      }
      pixels.image.close();
    })();
    entry.draftJob = job;
    return job;
  }

  /** Bản đầy đủ của `entry`, dùng chung lượt tải đang chạy nếu có. */
  private fillFull(entry: Entry): Promise<void> {
    if (entry.image.full) return Promise.resolve();
    if (entry.fullJob) return entry.fullJob;
    const { signal } = entry.abort;
    const job = (async () => {
      try {
        const pixels = await entry.source.loadFull(signal, (bytes) => this.fits(entry, bytes));
        if (!pixels) return;
        const { ops } = entry;
        // Miếng vá có sẵn thì dán trước khi ảnh lên màn hình; không lấy được thì dựng sau.
        const ready =
          ops.length > 0
            ? entry.source.loadRetouch(signal, ops, true).catch(() => null)
            : Promise.resolve(null);
        const full = await this.pipeline.createImageSmoothly(pixels.image, pixels.mask, signal);
        if (!full) return;
        const patched = await ready;
        if (signal.aborted) {
          this.pipeline.deleteImage(full);
          return;
        }
        let shown: readonly RetouchOp[] = [];
        if (patched?.tiles) {
          this.pipeline.setImageRetouch(full, patched.tiles);
          shown = patched.failed ? ops.slice(0, patched.failed.op) : ops;
        }
        const unclear = idsAt(shown, patched?.unclear ?? []);
        this.update(entry, {
          full,
          error: null,
          retouch: { shown, busy: false, error: null, unclear },
        });
        // Ảnh kề chưa cần: khi nó được mở mới dựng phần còn thiếu.
        if (entry.source.key === this.wanted[0] && !deepEqual(shown, entry.ops)) {
          void this.fillRetouch(entry, full);
        }
        // Ảnh chưa hiện thì không cần chuyển cảnh từ bản nháp.
        if (entry.source.key !== this.wanted[0]) this.dropDraft(entry.source.key);
        this.evict();
      } catch (e) {
        if (signal.aborted) return;
        this.update(entry, { error: messageOf(e) });
      } finally {
        // Đã huỷ thì `fullJob` có thể là lượt tải mới hơn.
        if (!signal.aborted) entry.fullJob = null;
      }
    })();
    entry.fullJob = job;
    return job;
  }

  /** Còn chỗ cho bản đầy đủ của `entry`: ảnh đang mở thì luôn có, ảnh kề chỉ lấy phần những ảnh cần hơn nó để lại. */
  private fits(entry: Entry, bytes: number): boolean {
    const rank = this.wanted.indexOf(entry.source.key);
    if (rank === 0) return true;
    let used = (bytes * BYTES_PER_PIXEL) / 8;
    for (const key of this.wanted.slice(0, rank)) used += bytesOf(this.get(key).full);
    return used <= MAX_BYTES;
  }

  /** Ảnh trong kho, đánh dấu là vừa dùng; chưa có thì thêm vào. */
  private touch(source: PhotoSource): Entry {
    const entry = this.entries.get(source.key) ?? {
      source,
      image: NO_IMAGE,
      draftJob: null,
      fullJob: null,
      draftTried: false,
      ops: source.retouchOps,
      retouchSent: 0,
      retouchShown: 0,
      opsSent: [],
      amountsMoved: false,
      skinSent: 0,
      personSent: 0,
      abort: new AbortController(),
    };
    entry.source = source;
    this.entries.delete(source.key);
    this.entries.set(source.key, entry);
    return entry;
  }

  /** Dừng các lượt tải của một ảnh; lần sau cần tới thì tải lại từ đầu phần còn thiếu. */
  private cancel(entry: Entry): void {
    entry.abort.abort();
    entry.abort = new AbortController();
    entry.draftJob = null;
    entry.fullJob = null;
    entry.draftTried = entry.image.draft !== null;
    if (entry.image.skin.state === "loading") entry.image = { ...entry.image, skin: SKIN_IDLE };
    if (entry.image.person.state === "loading") {
      entry.image = { ...entry.image, person: PERSON_IDLE };
    }
    entry.amountsMoved = false;
    const { retouch } = entry.image;
    if (retouch.busy) {
      entry.image = { ...entry.image, retouch: { ...retouch, busy: false, error: null } };
    }
  }

  /**
   * Bỏ bớt khi vượt {@link MAX_BYTES}: ảnh lâu không xem trước, rồi tới ảnh kề ít cần nhất. Không bao giờ bỏ ảnh
   * đang mở.
   */
  private evict(): void {
    const size = ({ image }: Entry) => bytesOf(image.draft) + bytesOf(image.full);
    const idle = [...this.entries.keys()].filter((key) => !this.wanted.includes(key));
    let used = [...this.entries.values()].reduce((sum, entry) => sum + size(entry), 0);
    for (const key of [...idle, ...this.wanted.slice(1).reverse()]) {
      if (used <= MAX_BYTES) return;
      const entry = this.entries.get(key);
      if (!entry) continue;
      used -= size(entry);
      this.free(entry);
      if (idle.includes(key)) this.entries.delete(key);
    }
  }

  /** Giải phóng hình của một ảnh. */
  private free(entry: Entry): void {
    const { draft, full } = entry.image;
    if (draft) this.pipeline.deleteImage(draft);
    if (full) this.pipeline.deleteImage(full);
    entry.image = NO_IMAGE;
    this.cancel(entry);
  }

  /** Đổi hình của một ảnh rồi báo cho người nghe. */
  private update(entry: Entry, change: Partial<PhotoImage>): void {
    entry.image = { ...entry.image, ...change };
    for (const listener of this.listeners) listener();
  }
}
