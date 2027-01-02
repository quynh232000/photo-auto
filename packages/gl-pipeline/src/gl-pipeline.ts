/**
 * @module gl-pipeline/gl-pipeline
 * Lớp `GlColorPipeline`: bao bọc WebGL2 để render ảnh Rec.2020 tuyến tính lên canvas với LUT hiển
 * thị 65³ nướng trên GPU (ADR-03).
 *
 * Ảnh nằm sẵn trên GPU và vẽ lại bao nhiêu lần cũng được: `createImage` (ảnh làm việc từ RAW) hoặc
 * `createImageFromDisplay` (JPEG xem trước, để có hình ngay khi RAW chưa giải mã xong) một lần mỗi ảnh,
 * rồi `bindImage` + `render` mỗi khi đổi ảnh hoặc đổi recipe. Một pipeline dùng cho mọi ảnh của một canvas,
 * không dựng lại khi chuyển ảnh.
 *
 * Hai việc nặng có bản không chặn luồng chính, để giao diện không khựng khi người dùng đang kéo thanh trượt
 * (đo ở ảnh 6 MP trên Intel UHD, i5-10300H): `createImageSmoothly` nạp ảnh theo dải thay vì đứng ~50 ms, và
 * `computeHistogram` chờ GPU ở nền thay vì chặn ~15 ms mỗi lần vẽ.
 *
 * Ảnh làm việc có sẵn các mức thu nhỏ (mipmap), nên canvas chỉ cần lớn bằng chỗ ảnh chiếm trên màn hình: chi tiết
 * nhỏ như tóc, ren không bị răng cưa, và GPU vẽ ít điểm hơn nhiều lần.
 */

import type { ScenePixels } from "./auto";
import { cropOutputSize, cropUvMatrix } from "./crop";
import {
  clarityGain,
  computeDenoise,
  computeGrain,
  computeVignette,
  DENOISE_OFFSETS,
} from "./effects";
import { computeGrade } from "./grade";
import { computeLocalUniforms, StrokeLayer, strokeGridSize } from "./local";
import {
  BAKED_LUT_SIZE,
  CURVE_SAMPLES,
  computeToneUniforms,
  computeWbExposureMat3ColMajor,
  computeZoneUniforms,
  filmCurve,
  sampleCurveChannels,
} from "./math";
import { BAKE_LUT_FRAG, DISPLAY_FRAG, FULLSCREEN_VERT, SCENE_FROM_DISPLAY_FRAG } from "./shaders";
import { computeSkinUniforms, SKIN_OFF, type SkinPlace } from "./skin";
import {
  type CropRect,
  type EditRecipe,
  type Lut3DData,
  type PersonMaskData,
  type RetouchTiles,
  type SkinMapData,
  type SourceImage,
  skinOf,
  type ToneMaskData,
} from "./types";

/**
 * Phần recipe quyết định LUT hiển thị 65³ (bước 7–10), dạng chuỗi để so: hai recipe cho cùng chuỗi thì dùng chung được
 * một LUT. Dữ liệu của LUT sáng tạo không nằm trong này, chỉ có tham chiếu tới nó.
 */
export const displayLutKey = ({ tone_curve, hsl, basic, grade, lut_ref }: EditRecipe): string =>
  JSON.stringify([tone_curve, hsl, basic.vibrance, basic.saturation, grade, lut_ref]);

function compileShader(gl: WebGL2RenderingContext, type: number, source: string): WebGLShader {
  const shader = gl.createShader(type);
  if (!shader) throw new Error("Không tạo được WebGLShader");
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    const log = gl.getShaderInfoLog(shader) ?? "unknown";
    gl.deleteShader(shader);
    throw new Error(`Lỗi biên dịch GLSL: ${log}`);
  }
  return shader;
}

function linkProgram(gl: WebGL2RenderingContext, vertSrc: string, fragSrc: string): WebGLProgram {
  const vs = compileShader(gl, gl.VERTEX_SHADER, vertSrc);
  const fs = compileShader(gl, gl.FRAGMENT_SHADER, fragSrc);
  const prog = gl.createProgram();
  if (!prog) throw new Error("Không tạo được WebGLProgram");
  gl.attachShader(prog, vs);
  gl.attachShader(prog, fs);
  gl.linkProgram(prog);
  gl.deleteShader(vs);
  gl.deleteShader(fs);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) {
    const log = gl.getProgramInfoLog(prog) ?? "unknown";
    gl.deleteProgram(prog);
    throw new Error(`Lỗi liên kết WebGLProgram: ${log}`);
  }
  return prog;
}

/** Dữ liệu histogram chuẩn hoá `[0, 1]` theo từng kênh RGB và độ sáng (Luma). */
export interface HistogramData {
  /** Số cột (mặc định 64). */
  bins: number;
  /** Kênh đỏ đã chuẩn hoá `[0, 1]`. */
  r: Float32Array;
  /** Kênh lục đã chuẩn hoá `[0, 1]`. */
  g: Float32Array;
  /** Kênh lam đã chuẩn hoá `[0, 1]`. */
  b: Float32Array;
  /** Độ sáng (Rec.709 Luma) đã chuẩn hoá `[0, 1]`. */
  luma: Float32Array;
}

/** Nét cọ của các vùng chỉnh riêng trên GPU: một texture mảng, mỗi tầng một vùng. */
interface StrokeTexture {
  /** Texture mảng `RG8`; số tầng bằng `capacity`. */
  readonly texture: WebGLTexture;
  /** Số tầng đã cấp phát. */
  readonly capacity: number;
  /** Vùng đang nằm ở từng tầng. */
  readonly layers: Array<{ id: string; grid: StrokeLayer }>;
}

/** Ảnh đã nạp lên GPU, chỉ dùng được với pipeline đã tạo ra nó (`GlColorPipeline.createImage`). */
export interface GpuImage {
  /** Số cột (px). */
  readonly width: number;
  /** Số hàng (px). */
  readonly height: number;
  /** Nền phơi sáng của ảnh (EV), xem `SourceImage.baselineEv`. */
  readonly baselineEv: number;
  /** Texture điểm ảnh (dành cho pipeline). */
  readonly texture: WebGLTexture;
  /** Texture mask Highlights / Shadows (dành cho pipeline); `null` = mask trung tính. */
  readonly mask: WebGLTexture | null;
  /** Texture bản đồ da (dành cho pipeline); `null` = chưa có, phần chỉnh da của recipe chưa có tác dụng. */
  readonly skin: WebGLTexture | null;
  /** Kích thước và các khuôn mặt của bản đồ da (dành cho pipeline); `null` = chưa có. */
  readonly skinPlace: SkinPlace | null;
  /** Texture mask người (dành cho pipeline); `null` = chưa có, vùng người và nền chưa có tác dụng. */
  readonly person: WebGLTexture | null;
  /** Ảnh làm việc từ file gốc. Ảnh thu nhỏ và hình tạm từ JPEG đã hết nhiễu sẵn nên không khử nhiễu. */
  readonly raw: boolean;
  /** Nét cọ của các vùng chỉnh riêng (dành cho pipeline), dựng khi vẽ lần đầu. */
  readonly strokes: StrokeTexture | null;
  /** Mask của ảnh khi chưa xoá vật nào, để trả lại (dành cho pipeline). */
  readonly toneMask: ToneMaskData | null;
  /** Các vùng đã xoá vật thể (dành cho pipeline); `null` = không có. */
  readonly retouch: RetouchTiles | null;
  /** Texture đang mang điểm ảnh **đã xoá** của `retouch` hay điểm ảnh gốc (dành cho pipeline). */
  readonly retouchShown: boolean;
}

/** `GpuImage` nhìn từ bên trong pipeline: sửa được. */
type ImageSlot = { -readonly [K in keyof GpuImage]: GpuImage[K] };

/** Ảnh vừa nạp điểm, chưa có mask, bản đồ da hay vùng xoá nào. */
function newSlot(
  width: number,
  height: number,
  baselineEv: number,
  texture: WebGLTexture,
  raw: boolean,
): ImageSlot {
  return {
    width,
    height,
    baselineEv,
    texture,
    raw,
    mask: null,
    skin: null,
    skinPlace: null,
    person: null,
    strokes: null,
    toneMask: null,
    retouch: null,
    retouchShown: false,
  };
}

/** Histogram đếm trên lưới điểm này trải đều cả ảnh. */
const HIST_SAMPLE_SIZE = 256;
/** Lượng điểm ảnh nạp lên GPU mỗi khung hình trong `createImageSmoothly`: một dải mất ~1 ms luồng chính. */
const UPLOAD_STEP_BYTES = 6 * 1024 * 1024;
/** Chu kỳ hỏi GPU đã vẽ xong chưa (ms), khi chờ histogram hoặc ảnh nhỏ. */
const POLL_MS = 4;
/** Cạnh dài lớn nhất của `renderThumbnail` (px). */
const MAX_THUMB_EDGE = 512;
/** Giá trị mặc định của `TEXTURE_MAX_LOD`: được dùng mọi mức thu nhỏ. */
const ANY_LOD = 1000;

/** Mask một điểm `a = 1, b = 0`: nền sáng của mỗi điểm ảnh là chính luminance của nó. */
const NEUTRAL_MASK: ToneMaskData = { width: 1, height: 1, data: new Float32Array([1, 0]) };

/** Bản đồ da một điểm, không đổi gì. */
const NEUTRAL_SKIN: SkinMapData = {
  width: 1,
  height: 1,
  data: new Uint8Array([128, 128, 128, 255]),
  faces: [],
};

/** Pipeline render màu WebGL2 gắn với một phần tử `<canvas>`. */
export class GlColorPipeline {
  private readonly gl: WebGL2RenderingContext;
  private readonly bakeProg: WebGLProgram;
  private readonly displayProg: WebGLProgram;
  /** Shader của `createImageFromDisplay`, biên dịch ở lần dùng đầu. */
  private sceneProg: WebGLProgram | null = null;
  private readonly vao: WebGLVertexArrayObject;

  /** Ảnh mà `render` và `computeHistogram` đang vẽ; `null` = chưa chọn ảnh nào. */
  private image: GpuImage | null = null;
  private readonly neutralMaskTex: WebGLTexture;
  private readonly neutralSkinTex: WebGLTexture;
  /** Texture mảng một điểm, gắn khi ảnh không có nét cọ nào. */
  private readonly noStrokesTex: WebGLTexture;
  private readonly curveTex: WebGLTexture;
  private readonly creativeLutTex: WebGLTexture;
  private readonly bakedLutTex: WebGLTexture;
  private readonly bakeFbo: WebGLFramebuffer;
  private readonly histTex: WebGLTexture;
  private readonly histFbo: WebGLFramebuffer;
  /** Vùng nhớ GPU nhận điểm ảnh của `computeHistogram`, đọc về khi GPU báo đã xong. */
  private readonly histPbo: WebGLBuffer;
  private readonly histBuf = new Uint8Array(HIST_SAMPLE_SIZE * HIST_SAMPLE_SIZE * 4);

  /** Khung vẽ của `renderThumbnail`, tạo ở lần dùng đầu. */
  private thumb: { texture: WebGLTexture; fbo: WebGLFramebuffer } | null = null;

  private disposed = false;
  /** LUT sáng tạo đang nạp, để `renderThumbnail` trả lại sau khi mượn chỗ. */
  private creativeLut: Lut3DData | null = null;
  private creativeLutSize = 0;
  private lastBakeKey = "";
  private shownArea: string | null = null;
  private crop: CropRect | null = null;
  private uvXform = cropUvMatrix(null, 1, 1);
  private outside = new Float32Array([0, 0, 0]);

  /**
   * Khởi tạo ngữ cảnh WebGL2 trên `canvas` và biên dịch sẵn hai shader (bake + display).
   * @param canvas phần tử canvas đích
   * @throws {Error} nếu trình duyệt/WebView không hỗ trợ WebGL2 hoặc `EXT_color_buffer_float`
   */
  constructor(canvas: HTMLCanvasElement) {
    const gl = canvas.getContext("webgl2", {
      alpha: false,
      antialias: false,
      depth: false,
      stencil: false,
      preserveDrawingBuffer: false,
      powerPreference: "high-performance",
    });
    if (!gl) throw new Error("Không khởi tạo được ngữ cảnh WebGL2");
    if (!gl.getExtension("EXT_color_buffer_float")) {
      throw new Error("Thiếu extension WebGL2 EXT_color_buffer_float để nướng LUT 65³");
    }

    this.gl = gl;
    this.bakeProg = linkProgram(gl, FULLSCREEN_VERT, BAKE_LUT_FRAG);
    this.displayProg = linkProgram(gl, FULLSCREEN_VERT, DISPLAY_FRAG);

    const vao = gl.createVertexArray();
    if (!vao) throw new Error("Không tạo được VAO");
    this.vao = vao;

    this.neutralMaskTex = this.createTexture(gl.NEAREST);
    this.uploadMask(this.neutralMaskTex, NEUTRAL_MASK);
    this.neutralSkinTex = this.createTexture(gl.LINEAR);
    this.uploadSkin(this.neutralSkinTex, NEUTRAL_SKIN);
    this.noStrokesTex = this.createStrokeTexture(1, 1, 1);
    this.curveTex = this.createTexture(gl.NEAREST);
    this.creativeLutTex = this.createTexture(gl.NEAREST);
    this.bakedLutTex = this.createTexture(gl.NEAREST);

    // Cấp phát atlas 2D (65*65) × 65 RGBA32F cho LUT nướng bước 7–10.
    gl.bindTexture(gl.TEXTURE_2D, this.bakedLutTex);
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.RGBA32F,
      BAKED_LUT_SIZE * BAKED_LUT_SIZE,
      BAKED_LUT_SIZE,
      0,
      gl.RGBA,
      gl.FLOAT,
      null,
    );

    const fbo = gl.createFramebuffer();
    if (!fbo) throw new Error("Không tạo được Framebuffer");
    this.bakeFbo = fbo;
    gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);
    gl.framebufferTexture2D(
      gl.FRAMEBUFFER,
      gl.COLOR_ATTACHMENT0,
      gl.TEXTURE_2D,
      this.bakedLutTex,
      0,
    );

    // FBO nhỏ RGBA8 để đếm histogram mà không ảnh hưởng canvas chính.
    this.histTex = this.createTexture(gl.NEAREST);
    gl.bindTexture(gl.TEXTURE_2D, this.histTex);
    gl.texImage2D(
      gl.TEXTURE_2D,
      0,
      gl.RGBA8,
      HIST_SAMPLE_SIZE,
      HIST_SAMPLE_SIZE,
      0,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      null,
    );
    const histFbo = gl.createFramebuffer();
    if (!histFbo) throw new Error("Không tạo được Histogram Framebuffer");
    this.histFbo = histFbo;
    gl.bindFramebuffer(gl.FRAMEBUFFER, histFbo);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, this.histTex, 0);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    const histPbo = gl.createBuffer();
    if (!histPbo) throw new Error("Không tạo được bộ đệm histogram");
    this.histPbo = histPbo;
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, histPbo);
    gl.bufferData(gl.PIXEL_PACK_BUFFER, this.histBuf.byteLength, gl.STREAM_READ);
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, null);
  }

  /** Texture 2D rỗng, kẹp mép, lọc `filter` khi thu và phóng. */
  private createTexture(filter: number): WebGLTexture {
    const { gl } = this;
    const tex = gl.createTexture();
    if (!tex) throw new Error("Không tạo được WebGLTexture");
    gl.bindTexture(gl.TEXTURE_2D, tex);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    return tex;
  }

  /** Texture mảng `RG8` lọc tuyến tính, kẹp mép, cho lưới nét cọ. */
  private createStrokeTexture(width: number, height: number, layers: number): WebGLTexture {
    const { gl } = this;
    const tex = gl.createTexture();
    if (!tex) throw new Error("Không tạo được WebGLTexture");
    const target = gl.TEXTURE_2D_ARRAY;
    gl.bindTexture(target, tex);
    gl.texStorage3D(target, 1, gl.RG8, width, height, layers);
    gl.texParameteri(target, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(target, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(target, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(target, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    return tex;
  }

  /**
   * Nạp một ảnh lên GPU và giữ ở đó tới khi `deleteImage`. Không đổi ảnh đang vẽ.
   * @param source điểm ảnh Rec.2020 tuyến tính
   * @param toneMask mask Highlights / Shadows của **chính ảnh này**; `null` = không có mask, hai thanh
   *   trượt đó thành phép toàn ảnh (nền sáng của mỗi điểm là chính nó). Đặt sau được bằng `setImageMask`
   */
  createImage(source: SourceImage, toneMask: ToneMaskData | null = null): GpuImage {
    const { gl } = this;
    const { width, height, data, baselineEv } = source;
    const { internal, format, type } = this.formatOf(data);
    const texture = this.createTexture(gl.LINEAR);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.texImage2D(gl.TEXTURE_2D, 0, internal, width, height, 0, format, type, data);
    if (internal === gl.RGBA16F) this.addMipmaps();
    const slot = newSlot(width, height, baselineEv, texture, internal === gl.RGBA16F);
    slot.toneMask = toneMask;
    this.setMask(slot, toneMask);
    return slot;
  }

  /**
   * Như `createImage`, nhưng nạp từng dải, mỗi khung hình một dải: ảnh đang hiện vẫn chỉnh được mượt trong lúc
   * nạp. Ảnh làm việc 6 MP mất khoảng 8 khung hình.
   * @param source điểm ảnh Rec.2020 tuyến tính
   * @param toneMask mask Highlights / Shadows của chính ảnh này, `null` = không có
   * @param signal huỷ giữa chừng; phần đã nạp được giải phóng
   * @returns ảnh đã nạp đủ, `null` khi bị huỷ
   */
  async createImageSmoothly(
    source: SourceImage,
    toneMask: ToneMaskData | null,
    signal: AbortSignal,
  ): Promise<GpuImage | null> {
    const { gl } = this;
    const { width, height, data, baselineEv } = source;
    const { internal, format, type, valuesPerPixel } = this.formatOf(data);
    const rowValues = width * valuesPerPixel;
    const rowsPerStep = Math.max(
      1,
      Math.floor(UPLOAD_STEP_BYTES / (rowValues * data.BYTES_PER_ELEMENT)),
    );
    if (signal.aborted) return null;
    const texture = this.createTexture(gl.LINEAR);
    gl.texImage2D(gl.TEXTURE_2D, 0, internal, width, height, 0, format, type, null);
    for (let y = 0; y < height; y += rowsPerStep) {
      await new Promise(requestAnimationFrame);
      if (signal.aborted) {
        gl.deleteTexture(texture);
        return null;
      }
      const rows = Math.min(rowsPerStep, height - y);
      gl.bindTexture(gl.TEXTURE_2D, texture);
      gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, y, width, rows, format, type, data, y * rowValues);
    }
    if (internal === gl.RGBA16F) this.addMipmaps();
    const slot = newSlot(width, height, baselineEv, texture, internal === gl.RGBA16F);
    slot.toneMask = toneMask;
    this.setMask(slot, toneMask);
    return slot;
  }

  /**
   * Dựng các mức thu nhỏ cho texture `RGBA16F` đang gắn (WebGL không làm được với `RGB9_E5`): thêm một phần ba
   * bộ nhớ.
   */
  private addMipmaps(): void {
    const { gl } = this;
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
  }

  /** Định dạng texture của một mảng điểm ảnh, và số phần tử mảng cho mỗi điểm. */
  private formatOf(data: SourceImage["data"]) {
    const { gl } = this;
    return data instanceof Uint32Array
      ? {
          internal: gl.RGB9_E5,
          format: gl.RGB,
          type: gl.UNSIGNED_INT_5_9_9_9_REV,
          valuesPerPixel: 1,
        }
      : { internal: gl.RGBA16F, format: gl.RGBA, type: gl.HALF_FLOAT, valuesPerPixel: 4 };
  }

  /**
   * Dựng ảnh từ một ảnh **đã hiển thị** (JPEG của máy) bằng phép ngược của tone map: vẽ với recipe mặc
   * định thì ra đúng ảnh đó, vẽ với recipe khác thì gần như vẽ từ RAW. Dùng làm hình tạm trong lúc RAW
   * đang giải mã. Không có mask Highlights / Shadows.
   * @param source ảnh sRGB, hàng trên cùng trước, đã giải mã xong (`img.decode()`)
   * @param baselineEv nền phơi sáng của ảnh (EV), để khớp với ảnh RAW sẽ thay vào
   */
  createImageFromDisplay(source: HTMLImageElement | ImageBitmap, baselineEv: number): GpuImage {
    const { gl } = this;
    const width = source instanceof HTMLImageElement ? source.naturalWidth : source.width;
    const height = source instanceof HTMLImageElement ? source.naturalHeight : source.height;
    this.sceneProg ??= linkProgram(gl, FULLSCREEN_VERT, SCENE_FROM_DISPLAY_FRAG);
    const prog = this.sceneProg;

    const display = this.createTexture(gl.NEAREST);
    // Giữ nguyên mã sRGB trong file, không để trình duyệt đổi theo profile màn hình.
    gl.pixelStorei(gl.UNPACK_COLORSPACE_CONVERSION_WEBGL, gl.NONE);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, source);
    gl.pixelStorei(gl.UNPACK_COLORSPACE_CONVERSION_WEBGL, gl.BROWSER_DEFAULT_WEBGL);
    const texture = this.createTexture(gl.LINEAR);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, width, height, 0, gl.RGBA, gl.HALF_FLOAT, null);

    const fbo = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, texture, 0);
    gl.viewport(0, 0, width, height);
    gl.useProgram(prog);
    gl.bindVertexArray(this.vao);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, display);
    gl.uniform1i(gl.getUniformLocation(prog, "uImageTex"), 0);
    gl.uniform3f(gl.getUniformLocation(prog, "uTone"), ...filmCurve(baselineEv, 0));
    gl.uniform1f(gl.getUniformLocation(prog, "uScale"), 2 ** -baselineEv);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.deleteFramebuffer(fbo);
    gl.deleteTexture(display);
    gl.bindTexture(gl.TEXTURE_2D, texture);
    this.addMipmaps();
    return newSlot(width, height, baselineEv, texture, false);
  }

  /**
   * Thay mask Highlights / Shadows của một ảnh đã nạp.
   * @param image ảnh do pipeline này tạo
   * @param toneMask mask của chính ảnh đó, `null` = bỏ mask
   */
  setImageMask(image: GpuImage, toneMask: ToneMaskData | null): void {
    const slot: ImageSlot = image;
    slot.toneMask = toneMask;
    if (!slot.retouchShown) this.setMask(slot, toneMask);
  }

  /**
   * Đặt các vùng đã xoá vật thể của một ảnh `RGBA16F` đã nạp và hiện chúng ngay; điểm ảnh của lần đặt trước được
   * trả về như gốc.
   * @param image ảnh do pipeline này tạo từ `Uint16Array`
   * @param retouch các vùng của chính ảnh đó, `null` = bỏ hết
   */
  setImageRetouch(image: GpuImage, retouch: RetouchTiles | null): void {
    const slot: ImageSlot = image;
    const old = slot.retouchShown ? slot.retouch : null;
    slot.retouch = retouch;
    slot.retouchShown = retouch !== null;
    if (!old && !retouch) return;
    // Trả hết các vùng cũ trước rồi mới dán: vùng cũ và vùng mới có thể chồng nhau.
    if (old) this.uploadTiles(slot, old.regions, old.original);
    if (retouch) this.uploadTiles(slot, retouch.regions, retouch.patched);
    this.finishTiles(slot);
  }

  /**
   * Hiện ảnh đã xoá vật thể hay ảnh gốc, để so sánh Trước/Sau. Không làm gì khi đang đúng như vậy, nên gọi được ở
   * mỗi lần vẽ.
   * @param image ảnh do pipeline này tạo
   * @param shown `true` = ảnh đã xoá
   */
  showRetouch(image: GpuImage, shown: boolean): void {
    const slot: ImageSlot = image;
    if (!slot.retouch || slot.retouchShown === shown) return;
    slot.retouchShown = shown;
    const { regions, original, patched } = slot.retouch;
    this.uploadTiles(slot, regions, shown ? patched : original);
    this.finishTiles(slot);
  }

  /** Ghi điểm ảnh `RGBA16F` của các vùng, nối nhau trong `pixels`, lên mức nét nhất của texture. */
  private uploadTiles(
    slot: ImageSlot,
    regions: RetouchTiles["regions"],
    pixels: Uint16Array,
  ): void {
    const { gl } = this;
    gl.bindTexture(gl.TEXTURE_2D, slot.texture);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    let at = 0;
    for (const { x, y, width, height } of regions) {
      gl.texSubImage2D(gl.TEXTURE_2D, 0, x, y, width, height, gl.RGBA, gl.HALF_FLOAT, pixels, at);
      at += width * height * 4;
    }
  }

  /** Dựng lại các mức thu nhỏ và đổi mask cho khớp điểm ảnh vừa ghi. */
  private finishTiles(slot: ImageSlot): void {
    const { gl } = this;
    gl.bindTexture(gl.TEXTURE_2D, slot.texture);
    gl.generateMipmap(gl.TEXTURE_2D);
    this.setMask(slot, slot.retouchShown && slot.retouch ? slot.retouch.mask : slot.toneMask);
  }

  /**
   * Đặt bản đồ làm mịn da của một ảnh đã nạp.
   * @param image ảnh do pipeline này tạo
   * @param skin bản đồ của chính ảnh đó, `null` = bỏ
   */
  setImageSkin(image: GpuImage, skin: SkinMapData | null): void {
    const slot: ImageSlot = image;
    if (skin) {
      slot.skin ??= this.createTexture(this.gl.LINEAR);
      this.uploadSkin(slot.skin, skin);
      slot.skinPlace = { width: skin.width, height: skin.height, faces: skin.faces };
    } else if (slot.skin) {
      this.gl.deleteTexture(slot.skin);
      slot.skin = null;
      slot.skinPlace = null;
    }
  }

  /**
   * Đặt mask người của một ảnh đã nạp, cho các vùng chỉnh Người và Nền.
   * @param image ảnh do pipeline này tạo
   * @param person mask của chính ảnh đó, `null` = bỏ
   */
  setImagePerson(image: GpuImage, person: PersonMaskData | null): void {
    const { gl } = this;
    const slot: ImageSlot = image;
    if (person) {
      slot.person ??= this.createTexture(gl.LINEAR);
      gl.bindTexture(gl.TEXTURE_2D, slot.person);
      gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
      const { width, height, data } = person;
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, width, height, 0, gl.RED, gl.UNSIGNED_BYTE, data);
    } else if (slot.person) {
      gl.deleteTexture(slot.person);
      slot.person = null;
    }
  }

  /**
   * Tô đỏ một vùng chỉnh riêng trong các lần `render` sau đó, để người dùng thấy nó phủ tới đâu. Histogram không bị ảnh
   * hưởng.
   * @param id định danh vùng trong recipe, `null` = không tô
   */
  setShownArea(id: string | null): void {
    this.shownArea = id;
  }

  /** Đưa các tầng nét cọ của ảnh về đúng `wanted`, chỉ vẽ và nạp lại phần đã đổi. Trả texture để gắn. */
  private syncStrokes(
    slot: ImageSlot,
    wanted: ReturnType<typeof computeLocalUniforms>["strokes"],
  ): WebGLTexture {
    if (wanted.length === 0) return slot.strokes?.texture ?? this.noStrokesTex;
    const { gl } = this;
    const [width, height] = strokeGridSize(slot.width, slot.height);
    const before = slot.strokes?.layers ?? [];
    let current = slot.strokes;
    if (!current || current.capacity < wanted.length) {
      if (current) gl.deleteTexture(current.texture);
      const texture = this.createStrokeTexture(width, height, wanted.length);
      current = { texture, capacity: wanted.length, layers: [] };
    }
    const { texture } = current;
    const placed = current.layers;
    const layers = wanted.map(({ id, strokes }, z) => {
      const grid = before.find((l) => l.id === id)?.grid ?? new StrokeLayer(width, height);
      if (grid.sync(strokes) || placed[z]?.grid !== grid) {
        gl.bindTexture(gl.TEXTURE_2D_ARRAY, texture);
        gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
        gl.texSubImage3D(
          gl.TEXTURE_2D_ARRAY,
          0,
          0,
          0,
          z,
          width,
          height,
          1,
          gl.RG,
          gl.UNSIGNED_BYTE,
          grid.data,
        );
      }
      return { id, grid };
    });
    slot.strokes = { texture, capacity: current.capacity, layers };
    return texture;
  }

  /**
   * Chọn ảnh cho các lần `render` và `computeHistogram` sau đó.
   * @param image ảnh do pipeline này tạo
   */
  bindImage(image: GpuImage): void {
    this.image = image;
    this.uvXform = cropUvMatrix(this.crop, image.width, image.height);
  }

  /**
   * Giải phóng một ảnh. Không dùng lại `image` sau khi gọi; nếu nó đang được vẽ thì phải `bindImage` ảnh
   * khác trước lần `render` kế tiếp.
   * @param image ảnh do pipeline này tạo
   */
  deleteImage(image: GpuImage): void {
    this.gl.deleteTexture(image.texture);
    if (image.mask) this.gl.deleteTexture(image.mask);
    if (image.skin) this.gl.deleteTexture(image.skin);
    if (image.person) this.gl.deleteTexture(image.person);
    if (image.strokes) this.gl.deleteTexture(image.strokes.texture);
    if (this.image === image) this.image = null;
  }

  /** Đặt mask cho `slot`; `null` thì dùng mask trung tính chung và bỏ texture riêng. */
  private setMask(slot: ImageSlot, mask: ToneMaskData | null): void {
    if (mask) {
      slot.mask ??= this.createTexture(this.gl.NEAREST);
      this.uploadMask(slot.mask, mask);
    } else if (slot.mask) {
      this.gl.deleteTexture(slot.mask);
      slot.mask = null;
    }
  }

  /** Nạp mask bước 4 vào texture `RG32F`. */
  private uploadMask(texture: WebGLTexture, { width, height, data }: ToneMaskData): void {
    const { gl } = this;
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RG32F, width, height, 0, gl.RG, gl.FLOAT, data);
  }

  /** Nạp bản đồ da vào texture `RGBA8`. */
  private uploadSkin(texture: WebGLTexture, { width, height, data }: SkinMapData): void {
    const { gl } = this;
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, data);
  }

  /**
   * Màu vẽ cho phần khung nằm ngoài ảnh nguồn (khi vùng xem rộng hơn ảnh, vd. xem ảnh xoay
   * trong công cụ cắt). Mặc định đen. Phần này không được tính vào histogram.
   * @param r đỏ, sRGB đã mã hoá `[0, 1]`
   * @param g xanh lá, sRGB đã mã hoá `[0, 1]`
   * @param b xanh dương, sRGB đã mã hoá `[0, 1]`
   */
  setOutsideColor(r: number, g: number, b: number): void {
    this.outside = new Float32Array([r, g, b]);
  }

  /**
   * Đặt vùng cắt/xoay áp cho `render` và `computeHistogram` (xem `./crop`).
   * Người gọi tự đặt kích thước canvas theo `cropOutputSize`.
   * @param crop vùng cắt, `null` = toàn ảnh
   */
  setCrop(crop: CropRect | null): void {
    this.crop = crop ? { ...crop } : null;
    if (this.image) {
      this.uvXform = cropUvMatrix(this.crop, this.image.width, this.image.height);
    }
  }

  /**
   * Nạp hoặc xoá LUT 3D sáng tạo (`.cube`, bước 10) vào atlas 2D `(size*size) × size`.
   * @param lut dữ liệu LUT 3D, hoặc `null` để bỏ LUT
   */
  uploadCreativeLut(lut: Lut3DData | null): void {
    const { gl } = this;
    this.lastBakeKey = "";
    this.creativeLut = lut;
    if (!lut || lut.size < 2) {
      this.creativeLutSize = 0;
      return;
    }

    const sz = lut.size;
    const atlas = new Float32Array(sz * sz * sz * 4);
    for (let b = 0; b < sz; b++) {
      for (let g = 0; g < sz; g++) {
        for (let r = 0; r < sz; r++) {
          const srcIdx = ((b * sz + g) * sz + r) * 3;
          const x = b * sz + r;
          const dstIdx = (g * (sz * sz) + x) * 4;
          atlas[dstIdx] = lut.data[srcIdx] ?? 0;
          atlas[dstIdx + 1] = lut.data[srcIdx + 1] ?? 0;
          atlas[dstIdx + 2] = lut.data[srcIdx + 2] ?? 0;
          atlas[dstIdx + 3] = 1;
        }
      }
    }

    gl.bindTexture(gl.TEXTURE_2D, this.creativeLutTex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, sz * sz, sz, 0, gl.RGBA, gl.FLOAT, atlas);
    this.creativeLutSize = sz;
  }

  /** Nướng lại LUT hiển thị 65³ khi tham số của bước 7–10 thay đổi. */
  private ensureBakedLut(recipe: EditRecipe): void {
    const bakeKey = `${displayLutKey(recipe)} ${this.creativeLutSize}`;
    if (bakeKey === this.lastBakeKey) return;
    this.lastBakeKey = bakeKey;

    const { gl } = this;
    const curve = sampleCurveChannels(recipe.tone_curve);
    gl.bindTexture(gl.TEXTURE_2D, this.curveTex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, CURVE_SAMPLES, 1, 0, gl.RGBA, gl.FLOAT, curve);

    const bands = [
      recipe.hsl.red,
      recipe.hsl.orange,
      recipe.hsl.yellow,
      recipe.hsl.green,
      recipe.hsl.aqua,
      recipe.hsl.blue,
      recipe.hsl.purple,
      recipe.hsl.magenta,
    ];
    const hslVecs = new Float32Array(24);
    let hslActive = 0;
    for (let i = 0; i < bands.length; i++) {
      const b = bands[i];
      if (!b) continue;
      hslVecs[i * 3] = b.h;
      hslVecs[i * 3 + 1] = b.s;
      hslVecs[i * 3 + 2] = b.l;
      if (b.h !== 0 || b.s !== 0 || b.l !== 0) hslActive = 1;
    }

    gl.bindFramebuffer(gl.FRAMEBUFFER, this.bakeFbo);
    gl.viewport(0, 0, BAKED_LUT_SIZE * BAKED_LUT_SIZE, BAKED_LUT_SIZE);
    gl.useProgram(this.bakeProg);
    gl.bindVertexArray(this.vao);

    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.curveTex);
    gl.uniform1i(gl.getUniformLocation(this.bakeProg, "uCurveTex"), 0);

    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, this.creativeLutTex);
    gl.uniform1i(gl.getUniformLocation(this.bakeProg, "uCreativeLut"), 1);

    gl.uniform3fv(gl.getUniformLocation(this.bakeProg, "uHsl"), hslVecs);
    gl.uniform1i(gl.getUniformLocation(this.bakeProg, "uHslActive"), hslActive);
    gl.uniform1f(gl.getUniformLocation(this.bakeProg, "uVibrance"), recipe.basic.vibrance);
    gl.uniform1f(gl.getUniformLocation(this.bakeProg, "uSaturation"), recipe.basic.saturation);
    const grade = computeGrade(recipe);
    gl.uniform4fv(gl.getUniformLocation(this.bakeProg, "uGradeTint"), grade.tints);
    gl.uniform3fv(gl.getUniformLocation(this.bakeProg, "uGradeLight"), grade.light);
    gl.uniform4f(gl.getUniformLocation(this.bakeProg, "uGradeEdges"), ...grade.edges);
    gl.uniform1f(gl.getUniformLocation(this.bakeProg, "uGradeExponent"), grade.exponent);
    gl.uniform1i(gl.getUniformLocation(this.bakeProg, "uCreativeLutSize"), this.creativeLutSize);
    gl.uniform1f(
      gl.getUniformLocation(this.bakeProg, "uCreativeLutStrength"),
      recipe.lut_ref?.strength ?? 0,
    );

    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  }

  /**
   * Vẽ ảnh đang chọn lên canvas theo `recipe`; không làm gì khi chưa chọn ảnh.
   * Tự động nướng lại LUT 65³ chỉ khi bước 7–10 thay đổi.
   * @param recipe công thức chỉnh sửa
   * @param size chỉ vẽ vào góc **dưới bên trái** của canvas với cỡ này (px); mặc định phủ cả canvas.
   *   Để một canvas vẽ lần lượt nhiều ảnh khác tỉ lệ mà không phải đổi cỡ canvas (rất chậm)
   */
  render(recipe: EditRecipe, size?: { width: number; height: number }): void {
    const { width, height } = size ?? this.gl.canvas;
    this.draw(recipe, null, width, height, this.shownArea);
  }

  /**
   * Chạy shader hiển thị ra `target` (nướng lại LUT 65³ nếu cần).
   * @param recipe công thức chỉnh sửa
   * @param target framebuffer đích, `null` = canvas; vẫn được gắn sau khi vẽ
   * @param width chiều rộng vùng vẽ (px)
   * @param height chiều cao vùng vẽ (px)
   * @param shownArea vùng chỉnh riêng cần tô đỏ, `null` = không
   */
  private draw(
    recipe: EditRecipe,
    target: WebGLFramebuffer | null,
    width: number,
    height: number,
    shownArea: string | null,
  ): void {
    const { gl, displayProg: prog, image } = this;
    if (!image) return;
    this.ensureBakedLut(recipe);

    const zones = computeZoneUniforms(recipe, image.baselineEv);
    const tone = computeToneUniforms(recipe, image.baselineEv);
    gl.bindFramebuffer(gl.FRAMEBUFFER, target);
    gl.viewport(0, 0, width, height);
    gl.useProgram(prog);
    gl.bindVertexArray(this.vao);

    const local = computeLocalUniforms(
      recipe,
      { ...image, person: image.person !== null },
      shownArea,
    );
    const strokesTex = this.syncStrokes(image, local.strokes);
    const textures: Array<[string, WebGLTexture]> = [
      ["uImageTex", image.texture],
      ["uBakedLut", this.bakedLutTex],
      ["uToneMask", image.mask ?? this.neutralMaskTex],
      ["uSkinMap", image.skin ?? this.neutralSkinTex],
      ["uPersonMask", image.person ?? this.neutralSkinTex],
    ];
    textures.forEach(([name, tex], unit) => {
      gl.activeTexture(gl.TEXTURE0 + unit);
      gl.bindTexture(gl.TEXTURE_2D, tex);
      gl.uniform1i(gl.getUniformLocation(prog, name), unit);
    });
    gl.activeTexture(gl.TEXTURE0 + textures.length);
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, strokesTex);
    gl.uniform1i(gl.getUniformLocation(prog, "uLocalStrokes"), textures.length);

    gl.uniformMatrix3fv(
      gl.getUniformLocation(prog, "uWbExpMat"),
      false,
      computeWbExposureMat3ColMajor(recipe, image.baselineEv),
    );
    const skin = image.skinPlace ? computeSkinUniforms(skinOf(recipe), image.skinPlace) : SKIN_OFF;
    gl.uniform2f(gl.getUniformLocation(prog, "uSkin"), ...skin.level);
    gl.uniform1i(gl.getUniformLocation(prog, "uSkinFaces"), skin.count);
    if (skin.count > 0) {
      gl.uniform3fv(gl.getUniformLocation(prog, "uSkinFace"), skin.faces);
      gl.uniform2fv(gl.getUniformLocation(prog, "uSkinLevel"), skin.levels);
      gl.uniform2f(gl.getUniformLocation(prog, "uSkinAspect"), ...skin.aspect);
    }
    gl.uniform1i(gl.getUniformLocation(prog, "uLocalCount"), local.count);
    if (local.count > 0) {
      gl.uniform4fv(gl.getUniformLocation(prog, "uLocalKind"), local.kind);
      gl.uniform4fv(gl.getUniformLocation(prog, "uLocalShape"), local.shape);
      gl.uniform4fv(gl.getUniformLocation(prog, "uLocalAmount"), local.amount);
      gl.uniform1i(gl.getUniformLocation(prog, "uLocalShown"), local.shown);
    }
    gl.uniform2f(gl.getUniformLocation(prog, "uLocalAspect"), ...local.aspect);
    gl.uniform1f(gl.getUniformLocation(prog, "uLocalWhite"), local.white);
    const vignette = computeVignette(recipe, local.aspect);
    gl.uniform3f(gl.getUniformLocation(prog, "uVignette"), ...vignette.place);
    gl.uniformMatrix2fv(gl.getUniformLocation(prog, "uVignetteFrame"), false, vignette.frame);
    gl.uniform1f(gl.getUniformLocation(prog, "uClarity"), clarityGain(recipe));
    const denoise = computeDenoise(recipe, image.width, image.height);
    const [inLuma, inColor] = image.raw ? denoise.inverse : [0, 0];
    gl.uniform2f(gl.getUniformLocation(prog, "uDenoise"), inLuma, inColor);
    gl.uniform2f(gl.getUniformLocation(prog, "uDenoiseStep"), ...denoise.step);
    gl.uniform3fv(gl.getUniformLocation(prog, "uDenoiseTap"), DENOISE_OFFSETS);
    const [ux = 1, uy = 0] = this.uvXform;
    const zoom = Math.hypot(ux * image.width, uy * image.height) / width;
    gl.uniform3f(
      gl.getUniformLocation(prog, "uGrain"),
      ...computeGrain(recipe, image.width, image.height, zoom),
    );
    gl.uniform2f(gl.getUniformLocation(prog, "uLocalEv"), zones.highlights, zones.shadows);
    gl.uniform1f(gl.getUniformLocation(prog, "uEv"), zones.ev);
    gl.uniform3f(gl.getUniformLocation(prog, "uEndpoints"), zones.whites, zones.lift, zones.crush);
    gl.uniform1i(gl.getUniformLocation(prog, "uEngine"), tone.engine);
    gl.uniform3f(gl.getUniformLocation(prog, "uTone"), ...tone.params);
    gl.uniformMatrix3fv(gl.getUniformLocation(prog, "uUvXform"), false, this.uvXform);
    gl.uniform3fv(gl.getUniformLocation(prog, "uOutside"), this.outside);

    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  /**
   * Tính histogram RGB + Luma (mặc định 64 cột) của ảnh đang chọn, từ 65.536 điểm rải đều. Lệnh vẽ được gửi
   * ngay trong lời gọi (tái sử dụng LUT 65³ nếu gọi liền sau `render(recipe)`), kết quả về sau khi GPU vẽ xong,
   * thường 1–2 khung hình; luồng chính không phải chờ.
   *
   * Chỉ một lượt mỗi lúc: chờ lượt trước xong rồi mới gọi tiếp.
   * @param recipe công thức chỉnh sửa
   * @param bins số cột histogram (mặc định 64)
   * @returns `null` khi chưa chọn ảnh, hoặc pipeline bị huỷ hay mất ngữ cảnh đồ hoạ trong lúc chờ
   */
  async computeHistogram(recipe: EditRecipe, bins = 64): Promise<HistogramData | null> {
    const { gl, image } = this;
    if (!image) return null;
    // Đếm trên điểm ảnh thật: bản thu nhỏ đã trung bình hoá mất các điểm cháy và bệt.
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, image.texture);
    gl.texParameterf(gl.TEXTURE_2D, gl.TEXTURE_MAX_LOD, 0);
    this.draw(recipe, this.histFbo, HIST_SAMPLE_SIZE, HIST_SAMPLE_SIZE, null);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, image.texture);
    gl.texParameterf(gl.TEXTURE_2D, gl.TEXTURE_MAX_LOD, ANY_LOD);
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, this.histPbo);
    gl.readPixels(0, 0, HIST_SAMPLE_SIZE, HIST_SAMPLE_SIZE, gl.RGBA, gl.UNSIGNED_BYTE, 0);
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, null);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    if (!(await this.finished())) return null;
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, this.histPbo);
    gl.getBufferSubData(gl.PIXEL_PACK_BUFFER, 0, this.histBuf);
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, null);

    const r = new Float32Array(bins);
    const g = new Float32Array(bins);
    const b = new Float32Array(bins);
    const luma = new Float32Array(bins);
    const scale = (bins - 1) / 255;

    for (let i = 0; i < this.histBuf.length; i += 4) {
      // Bỏ phần khung nằm ngoài ảnh nguồn (alpha 0, xem `setOutsideColor`).
      if ((this.histBuf[i + 3] ?? 255) < 128) continue;
      const rv = this.histBuf[i] ?? 0;
      const gv = this.histBuf[i + 1] ?? 0;
      const bv = this.histBuf[i + 2] ?? 0;
      const lv = Math.round(0.2126 * rv + 0.7152 * gv + 0.0722 * bv);

      const rb = Math.round(rv * scale);
      const gb = Math.round(gv * scale);
      const bb = Math.round(bv * scale);
      const lb = Math.round(lv * scale);

      r[rb] = (r[rb] ?? 0) + 1;
      g[gb] = (g[gb] ?? 0) + 1;
      b[bb] = (b[bb] ?? 0) + 1;
      luma[lb] = (luma[lb] ?? 0) + 1;
    }

    // Chuẩn hoá theo đỉnh lớn nhất (bỏ cột 0 và cuối nếu bị cháy/bệt quá mức để giữ hình dạng).
    let peak = 1;
    for (let i = 1; i < bins - 1; i++) {
      peak = Math.max(peak, r[i] ?? 0, g[i] ?? 0, b[i] ?? 0, luma[i] ?? 0);
    }
    for (let i = 0; i < bins; i++) {
      r[i] = Math.min(1, (r[i] ?? 0) / peak);
      g[i] = Math.min(1, (g[i] ?? 0) / peak);
      b[i] = Math.min(1, (b[i] ?? 0) / peak);
      luma[i] = Math.min(1, (luma[i] ?? 0) / peak);
    }

    return { bins, r, g, b, luma };
  }

  /**
   * Đọc về điểm ảnh tuyến tính của một ảnh, đã thu nhỏ và **chưa** qua bước chỉnh màu nào. Luồng chính phải chờ GPU,
   * nên chỉ gọi khi người dùng bấm, không gọi trong lúc kéo thanh trượt.
   * @param image ảnh `RGBA16F` do pipeline này tạo
   * @param maxEdge cạnh dài tối đa của kết quả (px)
   * @returns `null` khi mất ngữ cảnh đồ hoạ hoặc ảnh không đọc được (`RGB9E5`)
   */
  readScene(image: GpuImage, maxEdge: number): ScenePixels | null {
    const { gl } = this;
    const shrink = Math.max(image.width, image.height) / maxEdge;
    const level = Math.max(0, Math.ceil(Math.log2(shrink)));
    const width = Math.max(1, image.width >> level);
    const height = Math.max(1, image.height >> level);
    const fbo = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);
    const { texture, baselineEv } = image;
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, texture, level);
    const ready = gl.checkFramebufferStatus(gl.FRAMEBUFFER) === gl.FRAMEBUFFER_COMPLETE;
    const data = new Float32Array(width * height * 4);
    if (ready) gl.readPixels(0, 0, width, height, gl.RGBA, gl.FLOAT, data);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.deleteFramebuffer(fbo);
    return ready ? { width, height, data, baselineEv } : null;
  }

  /**
   * Vẽ một ảnh nhỏ theo `recipe`, gồm cả vùng cắt của nó, rồi trả điểm ảnh về; canvas, ảnh đang chọn, vùng cắt và LUT
   * đang nạp giữ nguyên. Lệnh vẽ gửi ngay trong lời gọi, kết quả về sau khi GPU vẽ xong, luồng chính không phải chờ.
   * @param image ảnh do pipeline này tạo
   * @param recipe công thức chỉnh sửa
   * @param lut LUT sáng tạo của `recipe`, `null` = không dùng
   * @param edge cạnh dài của kết quả (px), tối đa {@link MAX_THUMB_EDGE}
   * @returns ảnh sRGB, hàng trên cùng trước; `null` khi pipeline bị huỷ hoặc mất ngữ cảnh đồ hoạ trong lúc chờ
   */
  async renderThumbnail(
    image: GpuImage,
    recipe: EditRecipe,
    lut: Lut3DData | null,
    edge: number,
  ): Promise<ImageData | null> {
    const { gl } = this;
    const full = cropOutputSize(recipe.crop, image.width, image.height);
    const scale = Math.min(1, Math.min(edge, MAX_THUMB_EDGE) / Math.max(full.width, full.height));
    const width = Math.max(1, Math.round(full.width * scale));
    const height = Math.max(1, Math.round(full.height * scale));
    const pbo = gl.createBuffer();
    if (!pbo) return null;

    const shown = { image: this.image, crop: this.crop, lut: this.creativeLut };
    // Recipe không dùng LUT thì shader bỏ qua LUT đang nạp, khỏi phải đổi.
    const swap = recipe.lut_ref !== null && lut !== shown.lut;
    if (swap) this.uploadCreativeLut(lut);
    this.bindImage(image);
    this.setCrop(recipe.crop);
    this.draw(recipe, this.openThumb(), width, height, null);
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, pbo);
    gl.bufferData(gl.PIXEL_PACK_BUFFER, width * height * 4, gl.STREAM_READ);
    gl.readPixels(0, 0, width, height, gl.RGBA, gl.UNSIGNED_BYTE, 0);
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, null);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    if (swap) this.uploadCreativeLut(shown.lut);
    this.image = shown.image;
    this.setCrop(shown.crop);

    if (!(await this.finished())) {
      gl.deleteBuffer(pbo);
      return null;
    }
    const rows = new Uint8Array(width * height * 4);
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, pbo);
    gl.getBufferSubData(gl.PIXEL_PACK_BUFFER, 0, rows);
    gl.bindBuffer(gl.PIXEL_PACK_BUFFER, null);
    gl.deleteBuffer(pbo);
    // GPU trả hàng dưới cùng trước.
    const pixels = new ImageData(width, height);
    const stride = width * 4;
    for (let y = 0; y < height; y++) {
      const from = (height - 1 - y) * stride;
      pixels.data.set(rows.subarray(from, from + stride), y * stride);
    }
    return pixels;
  }

  /** Khung vẽ của `renderThumbnail`. */
  private openThumb(): WebGLFramebuffer {
    if (this.thumb) return this.thumb.fbo;
    const { gl } = this;
    const texture = this.createTexture(gl.NEAREST);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA8, MAX_THUMB_EDGE, MAX_THUMB_EDGE);
    const fbo = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, fbo);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, texture, 0);
    this.thumb = { texture, fbo };
    return fbo;
  }

  /** Chờ GPU làm xong các lệnh đã gửi; `false` khi pipeline bị huỷ hoặc mất ngữ cảnh đồ hoạ trong lúc chờ. */
  private async finished(): Promise<boolean> {
    const { gl } = this;
    const done = gl.fenceSync(gl.SYNC_GPU_COMMANDS_COMPLETE, 0);
    if (!done) return false;
    gl.flush();
    do {
      await new Promise((resolve) => setTimeout(resolve, POLL_MS));
      if (this.disposed || gl.isContextLost()) return false;
    } while (gl.clientWaitSync(done, 0, 0) === gl.TIMEOUT_EXPIRED);
    gl.deleteSync(done);
    return true;
  }

  /** Giải phóng tài nguyên GPU của pipeline (gọi khi unmount canvas). Các ảnh đã tạo thì người gọi tự
   * giải phóng trước. */
  dispose(): void {
    const { gl } = this;
    this.disposed = true;
    gl.deleteFramebuffer(this.bakeFbo);
    gl.deleteFramebuffer(this.histFbo);
    gl.deleteBuffer(this.histPbo);
    gl.deleteTexture(this.neutralMaskTex);
    gl.deleteTexture(this.neutralSkinTex);
    gl.deleteTexture(this.noStrokesTex);
    gl.deleteTexture(this.curveTex);
    gl.deleteTexture(this.creativeLutTex);
    gl.deleteTexture(this.bakedLutTex);
    gl.deleteTexture(this.histTex);
    if (this.thumb) {
      gl.deleteTexture(this.thumb.texture);
      gl.deleteFramebuffer(this.thumb.fbo);
    }
    gl.deleteVertexArray(this.vao);
    gl.deleteProgram(this.bakeProg);
    gl.deleteProgram(this.displayProg);
    gl.deleteProgram(this.sceneProg);
  }
}
