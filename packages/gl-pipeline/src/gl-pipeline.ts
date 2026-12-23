/**
 * @module gl-pipeline/gl-pipeline
 * Lớp `GlColorPipeline`: bao bọc WebGL2 để render ảnh Rec.2020 tuyến tính lên canvas với LUT hiển
 * thị 65³ nướng trên GPU (ADR-03).
 *
 * Hai cách dùng:
 * - một ảnh lớn thay nhau (Develop): `uploadWorkingImageF16` rồi `render`;
 * - nhiều ảnh nhỏ giữ sẵn trên GPU (lưới cảnh): `createImage` một lần mỗi ảnh, rồi mỗi khi recipe đổi
 *   thì `bindImage` + `render` cho từng ảnh.
 */

import { cropUvMatrix } from "./crop";
import {
  BAKED_LUT_SIZE,
  CURVE_SAMPLES,
  computeWbExposureMat3ColMajor,
  computeZoneUniforms,
  sampleToneCurve1024,
} from "./math";
import { BAKE_LUT_FRAG, DISPLAY_FRAG, FULLSCREEN_VERT } from "./shaders";
import type { CropRect, EditRecipe, Lut3DData, SourceImage, ToneMaskData } from "./types";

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

/** Ảnh đã nạp lên GPU, chỉ dùng được với pipeline đã tạo ra nó (`GlColorPipeline.createImage`). */
export interface GpuImage {
  /** Số cột (px). */
  readonly width: number;
  /** Số hàng (px). */
  readonly height: number;
  /** Texture điểm ảnh (dành cho pipeline). */
  readonly texture: WebGLTexture;
  /** Texture mask Highlights / Shadows (dành cho pipeline); `null` = mask trung tính. */
  readonly mask: WebGLTexture | null;
}

/** `GpuImage` nhìn từ bên trong pipeline: sửa được. */
type ImageSlot = { -readonly [K in keyof GpuImage]: GpuImage[K] };

const HIST_SAMPLE_SIZE = 64;

/** Mask một điểm `a = 1, b = 0`: nền sáng của mỗi điểm ảnh là chính luminance của nó. */
const NEUTRAL_MASK: ToneMaskData = { width: 1, height: 1, data: new Float32Array([1, 0]) };

/** Pipeline render màu WebGL2 gắn với một phần tử `<canvas>`. */
export class GlColorPipeline {
  private readonly gl: WebGL2RenderingContext;
  private readonly bakeProg: WebGLProgram;
  private readonly displayProg: WebGLProgram;
  private readonly vao: WebGLVertexArrayObject;

  /** Ảnh của `uploadWorkingImageF16`, dùng lại texture khi đổi ảnh. */
  private readonly frame: ImageSlot;
  /** Ảnh mà `render` và `computeHistogram` đang vẽ. */
  private image: GpuImage;
  private readonly neutralMaskTex: WebGLTexture;
  private readonly curveTex: WebGLTexture;
  private readonly creativeLutTex: WebGLTexture;
  private readonly bakedLutTex: WebGLTexture;
  private readonly bakeFbo: WebGLFramebuffer;
  private readonly histTex: WebGLTexture;
  private readonly histFbo: WebGLFramebuffer;
  private readonly histBuf = new Uint8Array(HIST_SAMPLE_SIZE * HIST_SAMPLE_SIZE * 4);

  private creativeLutSize = 0;
  private lastBakeKey = "";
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

    this.frame = { texture: this.createTexture(gl.LINEAR), mask: null, width: 0, height: 0 };
    this.image = this.frame;
    this.neutralMaskTex = this.createTexture(gl.NEAREST);
    this.uploadMask(this.neutralMaskTex, NEUTRAL_MASK);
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

    // FBO nhỏ 64×64 RGBA8 để đọc nhanh histogram (< 0,2 ms) mà không ảnh hưởng canvas chính.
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

  /**
   * Nạp ảnh làm việc (`WorkingImage`) dạng `RGBA16F` tuyến tính Rec.2020 lên GPU.
   * @param width chiều rộng ảnh (px)
   * @param height chiều cao ảnh (px)
   * @param rgbaHalf mảng `Uint16Array` (IEEE 754 float16, 4 kênh/điểm ảnh)
   * @param toneMask mask của Highlights / Shadows cho **chính ảnh này**; `null` = không có mask, hai
   *   thanh trượt đó thành phép toàn ảnh (nền sáng của mỗi điểm là chính nó)
   */
  uploadWorkingImageF16(
    width: number,
    height: number,
    rgbaHalf: Uint16Array,
    toneMask: ToneMaskData | null,
  ): void {
    this.fill(this.frame, { width, height, data: rgbaHalf });
    this.setMask(this.frame, toneMask);
    this.bindImage(this.frame);
  }

  /**
   * Nạp một ảnh lên GPU và giữ ở đó tới khi `deleteImage`. Không đổi ảnh đang vẽ.
   * @param source điểm ảnh Rec.2020 tuyến tính
   * @param toneMask mask của Highlights / Shadows, như ở `uploadWorkingImageF16`; đặt sau được bằng
   *   `setImageMask`
   */
  createImage(source: SourceImage, toneMask: ToneMaskData | null = null): GpuImage {
    const slot: ImageSlot = {
      texture: this.createTexture(this.gl.LINEAR),
      mask: null,
      width: 0,
      height: 0,
    };
    this.fill(slot, source);
    this.setMask(slot, toneMask);
    return slot;
  }

  /**
   * Thay mask Highlights / Shadows của một ảnh đã nạp.
   * @param image ảnh do `createImage` trả về
   * @param toneMask mask của chính ảnh đó, `null` = bỏ mask
   */
  setImageMask(image: GpuImage, toneMask: ToneMaskData | null): void {
    this.setMask(image, toneMask);
  }

  /**
   * Chọn ảnh cho các lần `render` và `computeHistogram` sau đó.
   * @param image ảnh do `createImage` trả về
   */
  bindImage(image: GpuImage): void {
    this.image = image;
    this.uvXform = cropUvMatrix(this.crop, image.width, image.height);
  }

  /**
   * Giải phóng một ảnh. Không dùng lại `image` sau khi gọi.
   * @param image ảnh do `createImage` trả về
   */
  deleteImage(image: GpuImage): void {
    this.gl.deleteTexture(image.texture);
    if (image.mask) this.gl.deleteTexture(image.mask);
    if (this.image === image) this.bindImage(this.frame);
  }

  /** Nạp điểm ảnh vào texture của `slot`. */
  private fill(slot: ImageSlot, { width, height, data }: SourceImage): void {
    const { gl } = this;
    const [internal, format, type] =
      data instanceof Uint32Array
        ? [gl.RGB9_E5, gl.RGB, gl.UNSIGNED_INT_5_9_9_9_REV]
        : [gl.RGBA16F, gl.RGBA, gl.HALF_FLOAT];
    gl.bindTexture(gl.TEXTURE_2D, slot.texture);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.texImage2D(gl.TEXTURE_2D, 0, internal, width, height, 0, format, type, data);
    slot.width = width;
    slot.height = height;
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
    this.uvXform = cropUvMatrix(this.crop, this.image.width, this.image.height);
  }

  /**
   * Nạp hoặc xoá LUT 3D sáng tạo (`.cube`, bước 10) vào atlas 2D `(size*size) × size`.
   * @param lut dữ liệu LUT 3D, hoặc `null` để bỏ LUT
   */
  uploadCreativeLut(lut: Lut3DData | null): void {
    const { gl } = this;
    this.lastBakeKey = "";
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
    const bakeKey = JSON.stringify({
      tc: recipe.tone_curve,
      hsl: recipe.hsl,
      vib: recipe.basic.vibrance,
      sat: recipe.basic.saturation,
      lut: recipe.lut_ref,
      lutSz: this.creativeLutSize,
    });
    if (bakeKey === this.lastBakeKey) return;
    this.lastBakeKey = bakeKey;

    const { gl } = this;
    const curve = sampleToneCurve1024(recipe.tone_curve);
    gl.bindTexture(gl.TEXTURE_2D, this.curveTex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.R32F, CURVE_SAMPLES, 1, 0, gl.RED, gl.FLOAT, curve);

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
    gl.uniform1i(gl.getUniformLocation(this.bakeProg, "uCreativeLutSize"), this.creativeLutSize);
    gl.uniform1f(
      gl.getUniformLocation(this.bakeProg, "uCreativeLutStrength"),
      recipe.lut_ref?.strength ?? 0,
    );

    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  }

  /**
   * Vẽ ảnh hiện tại lên canvas theo `recipe`.
   * Tự động nướng lại LUT 65³ chỉ khi bước 7–10 thay đổi.
   * @param recipe công thức chỉnh sửa
   * @param size chỉ vẽ vào góc **dưới bên trái** của canvas với cỡ này (px); mặc định phủ cả canvas.
   *   Để một canvas vẽ lần lượt nhiều ảnh khác tỉ lệ mà không phải đổi cỡ canvas (rất chậm)
   */
  render(recipe: EditRecipe, size?: { width: number; height: number }): void {
    const { width, height } = size ?? this.gl.canvas;
    this.draw(recipe, null, width, height);
  }

  /**
   * Chạy shader hiển thị ra `target` (nướng lại LUT 65³ nếu cần).
   * @param recipe công thức chỉnh sửa
   * @param target framebuffer đích, `null` = canvas; vẫn được gắn sau khi vẽ
   * @param width chiều rộng vùng vẽ (px)
   * @param height chiều cao vùng vẽ (px)
   */
  private draw(
    recipe: EditRecipe,
    target: WebGLFramebuffer | null,
    width: number,
    height: number,
  ): void {
    this.ensureBakedLut(recipe);

    const { gl, displayProg: prog } = this;
    const zones = computeZoneUniforms(recipe);
    gl.bindFramebuffer(gl.FRAMEBUFFER, target);
    gl.viewport(0, 0, width, height);
    gl.useProgram(prog);
    gl.bindVertexArray(this.vao);

    const textures: Array<[string, WebGLTexture]> = [
      ["uImageTex", this.image.texture],
      ["uBakedLut", this.bakedLutTex],
      ["uToneMask", this.image.mask ?? this.neutralMaskTex],
    ];
    textures.forEach(([name, tex], unit) => {
      gl.activeTexture(gl.TEXTURE0 + unit);
      gl.bindTexture(gl.TEXTURE_2D, tex);
      gl.uniform1i(gl.getUniformLocation(prog, name), unit);
    });

    gl.uniformMatrix3fv(
      gl.getUniformLocation(prog, "uWbExpMat"),
      false,
      computeWbExposureMat3ColMajor(recipe),
    );
    gl.uniform2f(gl.getUniformLocation(prog, "uLocalEv"), zones.highlights, zones.shadows);
    gl.uniform1f(gl.getUniformLocation(prog, "uEv"), zones.ev);
    gl.uniform3f(gl.getUniformLocation(prog, "uEndpoints"), zones.whites, zones.lift, zones.crush);
    gl.uniform1f(gl.getUniformLocation(prog, "uContrastK"), 1 + recipe.basic.contrast / 200);
    gl.uniformMatrix3fv(gl.getUniformLocation(prog, "uUvXform"), false, this.uvXform);
    gl.uniform3fv(gl.getUniformLocation(prog, "uOutside"), this.outside);

    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  /**
   * Tính histogram RGB + Luma (mặc định 64 cột) bằng cách vẽ nhanh ra FBO 64×64 và đọc về CPU.
   * Gọi ngay sau `render(recipe)` (tái sử dụng LUT 65³ đã nướng).
   * @param recipe công thức chỉnh sửa
   * @param bins số cột histogram (mặc định 64)
   */
  computeHistogram(recipe: EditRecipe, bins = 64): HistogramData {
    const { gl } = this;
    this.draw(recipe, this.histFbo, HIST_SAMPLE_SIZE, HIST_SAMPLE_SIZE);
    gl.readPixels(
      0,
      0,
      HIST_SAMPLE_SIZE,
      HIST_SAMPLE_SIZE,
      gl.RGBA,
      gl.UNSIGNED_BYTE,
      this.histBuf,
    );
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);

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

  /** Giải phóng tài nguyên GPU của pipeline (gọi khi unmount canvas). Ảnh do `createImage` tạo thì
   * người gọi tự giải phóng trước. */
  dispose(): void {
    const { gl } = this;
    gl.deleteFramebuffer(this.bakeFbo);
    gl.deleteFramebuffer(this.histFbo);
    gl.deleteTexture(this.frame.texture);
    gl.deleteTexture(this.frame.mask);
    gl.deleteTexture(this.neutralMaskTex);
    gl.deleteTexture(this.curveTex);
    gl.deleteTexture(this.creativeLutTex);
    gl.deleteTexture(this.bakedLutTex);
    gl.deleteTexture(this.histTex);
    gl.deleteVertexArray(this.vao);
    gl.deleteProgram(this.bakeProg);
    gl.deleteProgram(this.displayProg);
  }
}
