/**
 * @module modules/develop/lib/photo-source
 * Hai nguồn hình của một ảnh cho vùng xem:
 * - **bản nháp**: JPEG xem trước 2048 px có sẵn trong cache của dự án, lên màn hình sau vài chục ms;
 * - **bản đầy đủ**: ảnh làm việc Rust giải mã từ file gốc rồi gửi qua `FrameServer` (ADR-09), mất vài trăm ms ở
 *   lần mở đầu.
 *
 * Bản nháp cũng đi qua pipeline màu nên chỉnh được ngay, và lúc thay bằng bản đầy đủ gần như không thấy khác.
 */
import {
  type EditRecipe,
  engineOf,
  NOMINAL_BASELINE_EV,
  type PersonMaskData,
  type RetouchOp,
  type RetouchTiles,
  retouchOf,
  type SkinMapData,
  type SourceImage,
  type ToneMaskData,
} from "@photo-auto/gl-pipeline";
import { paAssetUrl } from "@/core/ipc";
import { prepareFrame, preparePersonMask, prepareSkinMap, retouch } from "../api/develop.api";
import type { ArrayLink, DevelopPhoto } from "../types";
import type { Size } from "./crop-geometry";

/** Điểm ảnh của bản nháp. Người nhận phải gọi `image.close()` khi dùng xong. */
export interface DraftPixels {
  /** JPEG đã giải mã, giữ nguyên mã sRGB trong file. */
  image: ImageBitmap;
  /** Nền phơi sáng dùng để đưa JPEG về dữ liệu tuyến tính (EV). */
  baselineEv: number;
}

/** Điểm ảnh của bản đầy đủ. */
export interface FullPixels {
  /** Ảnh làm việc `RGBA16F`. */
  image: SourceImage;
  /** Mask Highlights / Shadows của ảnh. */
  mask: ToneMaskData;
}

/** Kết quả xoá vật thể trên bản đầy đủ. */
export interface RetouchPixels {
  /** Các vùng phải dán lên ảnh; `null` khi không có gì thay đổi. */
  tiles: RetouchTiles | null;
  /** Vị trí của lần xoá không dựng được và lý do hiện được cho người dùng; `null` khi xong hết. */
  failed: { op: number; message: string } | null;
  /** Vị trí những lần bóp eo có mép người không rõ, nên xem kỹ. */
  unclear: readonly number[];
}

/** Mask người của bản đầy đủ. */
export interface PersonPixels {
  /** Mask; gần như trống khi không có ai. */
  mask: PersonMaskData;
  /** Trong ảnh có người. */
  found: boolean;
}

/** Nơi lấy hình của một ảnh. */
export interface PhotoSource {
  /** Khoá của hình: hai nguồn cùng khoá thì cho cùng điểm ảnh. */
  readonly key: string;
  /** Id ảnh trong catalog. */
  readonly photoId: number;
  /** Kích thước ảnh làm việc sẽ có (px), để dựng khung trước khi tải xong; `null` khi không đoán được. */
  readonly expectedSize: Size | null;
  /** Các vật đã xoá theo recipe đã lưu, để lúc ảnh vừa lên đã đúng. */
  readonly retouchOps: readonly RetouchOp[];
  /**
   * Tải bản nháp.
   * @param signal huỷ tải
   * @returns `null` khi ảnh này không dùng được bản nháp
   */
  readonly loadDraft: (signal: AbortSignal) => Promise<DraftPixels | null>;
  /**
   * Tải bản đầy đủ.
   * @param signal huỷ tải
   * @param fits hỏi còn chỗ cho ngần này byte hay không, trước khi tải điểm ảnh
   * @returns `null` khi hết chỗ
   * @throws khi Rust không đọc được file gốc; thông điệp hiện được cho người dùng
   */
  readonly loadFull: (
    signal: AbortSignal,
    fits: (bytes: number) => boolean,
  ) => Promise<FullPixels | null>;
  /**
   * Tải bản đồ làm mịn da; lần đầu Rust phải tìm vùng da, mất khoảng một giây.
   * @param signal huỷ tải
   * @param ops các vật đã xoá, đang có trên ảnh
   * @returns `null` khi ảnh không có khuôn mặt nào
   * @throws khi không tìm được vùng da; thông điệp hiện được cho người dùng
   */
  readonly loadSkin: (
    signal: AbortSignal,
    ops: readonly RetouchOp[],
  ) => Promise<SkinMapData | null>;
  /**
   * Tải mask người; lần đầu Rust phải tìm người trong ảnh, mất khoảng một giây.
   * @param signal huỷ tải
   * @param ops các phép sửa điểm ảnh đang có trên ảnh
   * @returns `null` khi đã huỷ
   * @throws khi không tìm được; thông điệp hiện được cho người dùng
   */
  readonly loadPerson: (
    signal: AbortSignal,
    ops: readonly RetouchOp[],
  ) => Promise<PersonPixels | null>;
  /**
   * Xoá các vật thể khỏi bản đầy đủ.
   * @param signal bỏ kết quả; Rust vẫn dựng xong và giữ trong cache
   * @param ops các lần xoá theo thứ tự
   * @param cachedOnly chỉ lấy những gì đã dựng sẵn
   * @throws khi không đọc được file gốc; thông điệp hiện được cho người dùng
   */
  readonly loadRetouch: (
    signal: AbortSignal,
    ops: readonly RetouchOp[],
    cachedOnly: boolean,
  ) => Promise<RetouchPixels>;
}

/** Số byte mỗi điểm ảnh `RGBA16F`. */
const BYTES_PER_PIXEL = 8;
/**
 * JPEG lệch tỉ lệ khung quá mức này so với RAW thì không làm bản nháp: máy đã tự cắt nó (vd. chụp khung 16:9),
 * hiện lên rồi đổi khung sẽ giật.
 */
const MAX_ASPECT_DIFF = 0.02;

/**
 * Ảnh làm việc bằng mấy phần ảnh gốc, theo máy ảnh đã gặp: 1/2 với cảm biến Bayer, 1/3 với X-Trans. Chỉ dùng để
 * đoán kích thước, nên đoán sai cũng chỉ làm khung nhảy một lần ở ảnh đầu tiên của máy đó.
 */
const knownScales = new Map<string, number>();

const scaleKey = (photo: DevelopPhoto) => `${photo.decodeSupport}|${photo.cameraModel}`;

/** Kích thước file gốc theo chiều hiển thị (px); 0 khi không đọc được metadata. */
export function uprightSize({ width, height, orientation }: DevelopPhoto): Size {
  // EXIF orientation 5–8 xoay 90°.
  return orientation >= 5 && orientation <= 8
    ? { width: height, height: width }
    : { width, height };
}

/**
 * Khoá của hình, khớp `develop::cache_name` ở Rust: ảnh nguồn JPEG được đọc khác nhau theo engine màu, RAW thì
 * không.
 * @param photo ảnh
 * @param recipe recipe sắp vẽ
 */
export function imageKey(photo: DevelopPhoto, recipe: Pick<EditRecipe, "engine_version">): string {
  const film = photo.decodeSupport === "preview_only" && engineOf(recipe) !== 1;
  return film ? `${photo.fileHash}-film` : photo.fileHash;
}

/** Tải một mảng từ `FrameServer`; `null` khi khung ảnh không còn trong RAM của Rust. */
async function fetchArray({ url }: ArrayLink, signal: AbortSignal): Promise<ArrayBuffer | null> {
  const res = await fetch(url, { signal });
  if (res.status === 404) return null;
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  return res.arrayBuffer();
}

/** Đoán kích thước ảnh làm việc từ kích thước file gốc. */
function guessSize(photo: DevelopPhoto): Size | null {
  const { width, height } = uprightSize(photo);
  if (width <= 0 || height <= 0) return null;
  const fallback = photo.decodeSupport === "full" ? 1 / 2 : 1;
  const scale = knownScales.get(scaleKey(photo)) ?? fallback;
  return { width: Math.round(width * scale), height: Math.round(height * scale) };
}

/** Chiều rộng chia chiều cao của ảnh theo chiều hiển thị; `null` khi không đọc được metadata. */
export function aspectOf(photo: DevelopPhoto): number | null {
  const { width, height } = uprightSize(photo);
  return width > 0 && height > 0 ? width / height : null;
}

/** Hai ảnh cùng tỉ lệ khung trong phạm vi {@link MAX_ASPECT_DIFF}. */
function sameAspect(a: Size, b: Size): boolean {
  return Math.abs((a.width * b.height) / (a.height * b.width) - 1) <= MAX_ASPECT_DIFF;
}

/**
 * Vẽ được ảnh theo recipe này từ JPEG của máy. Engine cũ đọc ảnh nguồn JPEG theo cách khác, dựng từ bản thu nhỏ sẽ sai
 * độ sáng.
 */
export const drawsFromJpeg = (
  { decodeSupport }: Pick<DevelopPhoto, "decodeSupport">,
  recipe: Pick<EditRecipe, "engine_version">,
) => decodeSupport === "full" || engineOf(recipe) !== 1;

/**
 * Nguồn hình của một ảnh cho recipe sắp vẽ.
 * @param photo ảnh trong catalog
 * @param recipe recipe sắp vẽ (chỉ cần engine và các vật đã xoá)
 */
export function photoSource(
  photo: DevelopPhoto,
  recipe: Pick<EditRecipe, "engine_version" | "retouch_ops">,
): PhotoSource {
  const expectedSize = guessSize(photo);
  return {
    key: imageKey(photo, recipe),
    photoId: photo.id,
    expectedSize,
    retouchOps: retouchOf(recipe),

    loadDraft: async (signal) => {
      if (!drawsFromJpeg(photo, recipe)) return null;
      // Tham số riêng để không nhận lại bản thẻ `<img>` đã nhớ, vốn không cho WebGL đọc điểm ảnh.
      const res = await fetch(`${paAssetUrl("previews", photo.fileHash)}?gl`, { signal });
      if (!res.ok) return null;
      const image = await createImageBitmap(await res.blob(), {
        colorSpaceConversion: "none",
        premultiplyAlpha: "none",
      });
      if (expectedSize && !sameAspect(image, expectedSize)) {
        image.close();
        return null;
      }
      return { image, baselineEv: NOMINAL_BASELINE_EV };
    },

    loadFull: async (signal, fits) => {
      // Rust chỉ giữ vài khung ảnh gần nhất trong RAM: khung vừa chuẩn bị đã bị bỏ thì chuẩn bị lại một lần.
      for (let attempt = 0; attempt < 2; attempt++) {
        const frame = await prepareFrame(photo.id, recipe.engine_version);
        const { width, height, baselineEv, mask } = frame;
        const upright = uprightSize(photo);
        if (upright.width > 0) knownScales.set(scaleKey(photo), width / upright.width);
        if (signal.aborted || !fits(width * height * BYTES_PER_PIXEL)) return null;
        const [pixels, coeffs] = await Promise.all([
          fetchArray(frame, signal),
          fetchArray(mask, signal),
        ]);
        if (pixels && coeffs) {
          return {
            image: { width, height, baselineEv, data: new Uint16Array(pixels) },
            mask: { width: mask.width, height: mask.height, data: new Float32Array(coeffs) },
          };
        }
      }
      throw new Error("Không lấy được khung ảnh từ bộ giải mã");
    },

    loadSkin: async (signal, ops) => {
      const reply = await prepareSkinMap(photo.id, recipe.engine_version, ops);
      if (!reply || signal.aborted) return null;
      const { map, faces } = reply;
      const bytes = await fetchArray(map, signal);
      if (!bytes) throw new Error("không đọc lại được kết quả đã lưu");
      return { width: map.width, height: map.height, data: new Uint8Array(bytes), faces };
    },

    loadPerson: async (signal, ops) => {
      const { mask, found } = await preparePersonMask(photo.id, recipe.engine_version, ops);
      if (signal.aborted) return null;
      const bytes = await fetchArray(mask, signal);
      if (!bytes) throw new Error("không đọc lại được kết quả đã lưu");
      return {
        mask: { width: mask.width, height: mask.height, data: new Uint8Array(bytes) },
        found,
      };
    },

    loadRetouch: async (signal, ops, cachedOnly) => {
      const reply = await retouch(photo.id, recipe.engine_version, ops, cachedOnly);
      const { regions, pixels, mask, failed, unclear } = reply;
      if (!pixels || !mask || signal.aborted) return { tiles: null, failed, unclear };
      const [texels, coeffs] = await Promise.all([
        fetchArray(pixels, signal),
        fetchArray(mask, signal),
      ]);
      if (!texels || !coeffs) throw new Error("không đọc lại được kết quả");
      // Nửa đầu là ảnh gốc, nửa sau là ảnh đã xoá.
      const half = texels.byteLength / 2;
      return {
        tiles: {
          regions,
          original: new Uint16Array(texels, 0, half / 2),
          patched: new Uint16Array(texels, half, half / 2),
          mask: { width: mask.width, height: mask.height, data: new Float32Array(coeffs) },
        },
        failed,
        unclear,
      };
    },
  };
}
