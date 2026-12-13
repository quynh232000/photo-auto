/**
 * @module gl-pipeline/gl-pipeline
 * Lớp `GlColorPipeline`: bao bọc WebGL2 để render ảnh làm việc `RGBA16F` (Rec.2020 tuyến tính)
 * lên canvas với LUT hiển thị 65³ nướng trên GPU (ADR-03).
 */
import {
  BAKED_LUT_SIZE,
  CURVE_SAMPLES,
  computeWbExposureMat3ColMajor,
  sampleToneCurve1024,
} from "./math";
import { BAKE_LUT_FRAG, DISPLAY_FRAG, FULLSCREEN_VERT } from "./shaders";
import type { EditRecipe, Lut3DData } from "./types";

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

/** Pipeline render màu WebGL2 gắn với một phần tử `<canvas>`. */
export class GlColorPipeline {
  private readonly gl: WebGL2RenderingContext;
  private readonly bakeProg: WebGLProgram;
  private readonly displayProg: WebGLProgram;
  private readonly vao: WebGLVertexArrayObject;

  private readonly imageTex: WebGLTexture;
  private readonly curveTex: WebGLTexture;
  private readonly creativeLutTex: WebGLTexture;
  private readonly bakedLutTex: WebGLTexture;
  private readonly bakeFbo: WebGLFramebuffer;

  private creativeLutSize = 0;
  private lastBakeKey = "";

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

    this.imageTex = this.createNearestTex(gl.LINEAR);
    this.curveTex = this.createNearestTex(gl.NEAREST);
    this.creativeLutTex = this.createNearestTex(gl.NEAREST);
    this.bakedLutTex = this.createNearestTex(gl.NEAREST);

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
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  }

  private createNearestTex(filter: number): WebGLTexture {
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
   */
  uploadWorkingImageF16(width: number, height: number, rgbaHalf: Uint16Array): void {
    const { gl } = this;
    gl.bindTexture(gl.TEXTURE_2D, this.imageTex);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA16F, width, height, 0, gl.RGBA, gl.HALF_FLOAT, rgbaHalf);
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
   * Vẽ khung hình hiện tại lên canvas theo `recipe`.
   * Tự động nướng lại LUT 65³ chỉ khi bước 7–10 thay đổi.
   * @param recipe công thức chỉnh sửa
   */
  render(recipe: EditRecipe): void {
    this.ensureBakedLut(recipe);

    const { gl } = this;
    const wbExp = computeWbExposureMat3ColMajor(recipe);
    const contrastK = 1 + recipe.basic.contrast / 200;

    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, gl.canvas.width, gl.canvas.height);
    gl.useProgram(this.displayProg);
    gl.bindVertexArray(this.vao);

    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.imageTex);
    gl.uniform1i(gl.getUniformLocation(this.displayProg, "uImageTex"), 0);

    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, this.bakedLutTex);
    gl.uniform1i(gl.getUniformLocation(this.displayProg, "uBakedLut"), 1);

    gl.uniformMatrix3fv(gl.getUniformLocation(this.displayProg, "uWbExpMat"), false, wbExp);
    gl.uniform1f(gl.getUniformLocation(this.displayProg, "uContrastK"), contrastK);

    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  /** Giải phóng toàn bộ tài nguyên GPU (gọi khi unmount canvas). */
  dispose(): void {
    const { gl } = this;
    gl.deleteFramebuffer(this.bakeFbo);
    gl.deleteTexture(this.imageTex);
    gl.deleteTexture(this.curveTex);
    gl.deleteTexture(this.creativeLutTex);
    gl.deleteTexture(this.bakedLutTex);
    gl.deleteVertexArray(this.vao);
    gl.deleteProgram(this.bakeProg);
    gl.deleteProgram(this.displayProg);
  }
}
