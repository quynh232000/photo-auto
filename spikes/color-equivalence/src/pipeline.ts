/**
 * @module pipeline
 * Bản GLSL (WebGL2) của pipeline màu, song sinh với `src-tauri/src/color.rs`.
 *
 * Hai file phải luôn đồng bộ: cùng thứ tự, cùng điều kiện chặn, cùng hằng số. Chỗ nào lệch sẽ
 * hiện ra thành ΔE trong báo cáo.
 *
 * Ba chế độ của shader (uniform `mode`):
 * - 0: tính trực tiếp mọi bước;
 * - 1: nướng bước 7–10 vào atlas LUT 3D;
 * - 2: dùng atlas đã nướng.
 *
 * Lớp `Pipeline` quản lý texture (ảnh vào, curve, creative LUT, atlas nướng) và framebuffer đọc ngược.
 */

/** Tham số render, đúng cấu trúc `Params` bên Rust (nhận qua JSON). */
export interface Params {
  m_in: number[]; // row-major 3×3
  contrast: number;
  use_curve: boolean;
  curve: number[];
  use_hsl: boolean;
  hsl: number[][]; // 8 × [hue deg, chroma scale-1, L shift]
  saturation: number;
  vibrance: number;
  lut_strength: number;
}

const VS = `#version 300 es
void main() {
  vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
  gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}`;

const FS = `#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;
precision highp sampler3D;

uniform sampler2D img;       // RGBA16F, linear Rec.2020
uniform sampler2D curveTex;  // R32F, 1024 × 1
uniform sampler3D lutTex;    // RGB32F, n³ (r fastest)
uniform int lutSize;
uniform mat3 mIn;
uniform float contrast;
uniform bool useCurve;
uniform bool useHsl;
uniform bool useOk;
uniform vec3 hsl[8];
uniform float saturation;
uniform float vibrance;
uniform float lutStrength;
uniform bool flipY;
uniform int imgHeight;
// 0 = tính trực tiếp, 1 = nướng bước 7–10 vào bakedTex, 2 = dùng bakedTex
uniform int mode;
uniform int bakeSize;
uniform sampler2D bakedTex;  // RGBA32F atlas: width n, height n*n (x = r, y = g + b*n)
out vec4 outColor;

const float TONEMAP_WHITE = 16.0;
const float PI = 3.14159265358979;
const float HSL_CENTERS[8] = float[8](20.0, 50.0, 95.0, 140.0, 195.0, 250.0, 290.0, 330.0);
const mat3 M2020_TO_709 = mat3(   // column-major: columns are the rows of color.rs transposed
   1.660491, -0.1245505, -0.0181508,
  -0.5876411, 1.1328999, -0.1005789,
  -0.0728499, -0.0083494, 1.1187297);

float cbrt_s(float x) { return x < 0.0 ? -pow(-x, 1.0 / 3.0) : pow(x, 1.0 / 3.0); }

vec3 lin709ToOklab(vec3 c) {
  float l = 0.41222147 * c.r + 0.53633255 * c.g + 0.051445995 * c.b;
  float m = 0.2119035 * c.r + 0.6806995 * c.g + 0.10739696 * c.b;
  float s = 0.08830246 * c.r + 0.28171884 * c.g + 0.6299787 * c.b;
  l = cbrt_s(l); m = cbrt_s(m); s = cbrt_s(s);
  return vec3(
    0.21045426 * l + 0.7936178 * m - 0.004072047 * s,
    1.9779985 * l - 2.4285922 * m + 0.4505937 * s,
    0.025904037 * l + 0.78277177 * m - 0.80867577 * s);
}

vec3 oklabToLin709(vec3 c) {
  float l = c.x + 0.39633778 * c.y + 0.21580376 * c.z;
  float m = c.x - 0.105561346 * c.y - 0.06385417 * c.z;
  float s = c.x - 0.08948418 * c.y - 1.2914855 * c.z;
  l = l * l * l; m = m * m * m; s = s * s * s;
  return vec3(
    4.0767417 * l - 3.3077116 * m + 0.23096994 * s,
    -1.268438 * l + 2.6097574 * m - 0.34131938 * s,
    -0.0041960863 * l - 0.7034186 * m + 1.7076147 * s);
}

float curveAt(float v) {
  float x = clamp(v, 0.0, 1.0) * 1023.0;
  int i = min(int(floor(x)), 1022);
  float f = x - float(i);
  float a = texelFetch(curveTex, ivec2(i, 0), 0).r;
  float b = texelFetch(curveTex, ivec2(i + 1, 0), 0).r;
  return a + (b - a) * f;
}

vec3 hslVib(vec3 d) {
  vec3 lab = lin709ToOklab(pow(d, vec3(2.4)));
  float L = lab.x;
  float C = sqrt(lab.y * lab.y + lab.z * lab.z);
  float h = degrees(atan(lab.z, lab.y));
  if (h < 0.0) h += 360.0;
  if (useHsl) {
    int j = 7;
    for (int k = 0; k < 8; k++) { if (h >= HSL_CENTERS[k]) j = k; }
    int j1 = (j + 1) % 8;
    float c0 = HSL_CENTERS[j];
    float c1 = HSL_CENTERS[j1];
    float hh = h;
    if (c1 <= c0) c1 += 360.0;
    if (hh < c0) hh += 360.0;
    float t = (hh - c0) / (c1 - c0);
    float w0 = 0.5 + 0.5 * cos(PI * t);
    float w1 = 1.0 - w0;
    vec3 a = hsl[j];
    vec3 b = hsl[j1];
    float colorful = min(C / 0.1, 1.0);
    h += (w0 * a.x + w1 * b.x) * colorful;
    C *= 1.0 + w0 * a.y + w1 * b.y;
    L += (w0 * a.z + w1 * b.z) * colorful;
  }
  C *= 1.0 + saturation;
  if (vibrance != 0.0) {
    float muted = 1.0 - min(C / 0.25, 1.0);
    float skin = 1.0 - 0.5 * (1.0 - abs(clamp((h - 55.0) / 25.0, -1.0, 1.0)));
    C *= 1.0 + vibrance * muted * skin;
  }
  C = max(C, 0.0);
  float hr = radians(h);
  vec3 lin = oklabToLin709(vec3(L, C * cos(hr), C * sin(hr)));
  return pow(clamp(lin, 0.0, 1.0), vec3(1.0 / 2.4));
}

vec3 lutAt(ivec3 i) { return texelFetch(lutTex, i, 0).rgb; }

vec3 lutTetra(vec3 d) {
  float s = float(lutSize - 1);
  vec3 f = clamp(d, 0.0, 1.0) * s;
  ivec3 i0 = min(ivec3(floor(f)), ivec3(lutSize - 2));
  vec3 fr = f - vec3(i0);
  float x = fr.x, y = fr.y, z = fr.z;
  vec3 c000 = lutAt(i0);
  vec3 c111 = lutAt(i0 + ivec3(1, 1, 1));
  vec3 a, b; vec4 w;
  if (x >= y) {
    if (y >= z)      { a = lutAt(i0 + ivec3(1,0,0)); b = lutAt(i0 + ivec3(1,1,0)); w = vec4(1.0 - x, x - y, y - z, z); }
    else if (x >= z) { a = lutAt(i0 + ivec3(1,0,0)); b = lutAt(i0 + ivec3(1,0,1)); w = vec4(1.0 - x, x - z, z - y, y); }
    else             { a = lutAt(i0 + ivec3(0,0,1)); b = lutAt(i0 + ivec3(1,0,1)); w = vec4(1.0 - z, z - x, x - y, y); }
  } else if (z >= y) { a = lutAt(i0 + ivec3(0,0,1)); b = lutAt(i0 + ivec3(0,1,1)); w = vec4(1.0 - z, z - y, y - x, x); }
  else if (z >= x)   { a = lutAt(i0 + ivec3(0,1,0)); b = lutAt(i0 + ivec3(0,1,1)); w = vec4(1.0 - y, y - z, z - x, x); }
  else               { a = lutAt(i0 + ivec3(0,1,0)); b = lutAt(i0 + ivec3(1,1,0)); w = vec4(1.0 - y, y - x, x - z, z); }
  return w.x * c000 + w.y * a + w.z * b + w.w * c111;
}

vec3 bakedAt(ivec3 i) { return texelFetch(bakedTex, ivec2(i.r, i.g + i.b * bakeSize), 0).rgb; }

vec3 bakedTetra(vec3 d) {
  float s = float(bakeSize - 1);
  vec3 f = clamp(d, 0.0, 1.0) * s;
  ivec3 i0 = min(ivec3(floor(f)), ivec3(bakeSize - 2));
  vec3 fr = f - vec3(i0);
  float x = fr.x, y = fr.y, z = fr.z;
  vec3 c000 = bakedAt(i0);
  vec3 c111 = bakedAt(i0 + ivec3(1, 1, 1));
  vec3 a, b; vec4 w;
  if (x >= y) {
    if (y >= z)      { a = bakedAt(i0 + ivec3(1,0,0)); b = bakedAt(i0 + ivec3(1,1,0)); w = vec4(1.0 - x, x - y, y - z, z); }
    else if (x >= z) { a = bakedAt(i0 + ivec3(1,0,0)); b = bakedAt(i0 + ivec3(1,0,1)); w = vec4(1.0 - x, x - z, z - y, y); }
    else             { a = bakedAt(i0 + ivec3(0,0,1)); b = bakedAt(i0 + ivec3(1,0,1)); w = vec4(1.0 - z, z - x, x - y, y); }
  } else if (z >= y) { a = bakedAt(i0 + ivec3(0,0,1)); b = bakedAt(i0 + ivec3(0,1,1)); w = vec4(1.0 - z, z - y, y - x, x); }
  else if (z >= x)   { a = bakedAt(i0 + ivec3(0,1,0)); b = bakedAt(i0 + ivec3(0,1,1)); w = vec4(1.0 - y, y - z, z - x, x); }
  else               { a = bakedAt(i0 + ivec3(0,1,0)); b = bakedAt(i0 + ivec3(1,1,0)); w = vec4(1.0 - y, y - x, x - z, z); }
  return w.x * c000 + w.y * a + w.z * b + w.w * c111;
}

// bước 7–10: hàm thuần của giá trị display, nên nướng được thành LUT 3D
vec3 displayStage(vec3 d) {
  if (useCurve) d = vec3(curveAt(d.r), curveAt(d.g), curveAt(d.b));
  if (useOk) d = hslVib(d);
  if (lutStrength > 0.0) d = d + (lutTetra(d) - d) * lutStrength;
  return d;
}

float srgbOetf(float x) { return x <= 0.0031308 ? 12.92 * x : 1.055 * pow(x, 1.0 / 2.4) - 0.055; }

void main() {
  ivec2 p = ivec2(gl_FragCoord.xy);
  if (mode == 1) {
    ivec3 g = ivec3(p.x, p.y % bakeSize, p.y / bakeSize);
    outColor = vec4(displayStage(vec3(g) / float(bakeSize - 1)), 1.0);
    return;
  }
  if (flipY) p.y = imgHeight - 1 - p.y;
  vec3 x = mIn * texelFetch(img, p, 0).rgb;
  // 5: contrast
  for (int c = 0; c < 3; c++) {
    float v = max(x[c], 0.0);
    if (contrast != 1.0 && v > 1e-10) v = 0.18 * exp2(log2(v / 0.18) * contrast);
    x[c] = v;
  }
  // 6: tone map
  float w2 = TONEMAP_WHITE * TONEMAP_WHITE;
  x = min(x * (1.0 + x / w2) / (1.0 + x), vec3(1.0));
  // → display Rec.709 gamma 2.4
  vec3 d = pow(clamp(M2020_TO_709 * x, 0.0, 1.0), vec3(1.0 / 2.4));
  // 7–10
  d = mode == 2 ? bakedTetra(d) : displayStage(d);
  // 12
  vec3 l = pow(clamp(d, 0.0, 1.0), vec3(2.4));
  outColor = vec4(srgbOetf(l.r), srgbOetf(l.g), srgbOetf(l.b), 1.0);
}`;

/** Biên dịch một shader; lỗi thì ném Error kèm log của trình biên dịch. */
function compile(gl: WebGL2RenderingContext, type: number, src: string): WebGLShader {
  const s = gl.createShader(type)!;
  gl.shaderSource(s, src);
  gl.compileShader(s);
  if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s) ?? "shader");
  return s;
}

/** Pipeline màu trên WebGL2: một chương trình shader, ba chế độ (xem đầu file). */
export class Pipeline {
  readonly gl: WebGL2RenderingContext;
  private prog: WebGLProgram;
  private u: Record<string, WebGLUniformLocation | null> = {};
  private imgTex: WebGLTexture | null = null;
  private curveTex: WebGLTexture;
  private lutTex: WebGLTexture;
  private fbo: WebGLFramebuffer | null = null;
  private fboTex: WebGLTexture | null = null;
  private lutSize = 2;
  private bakedTex: WebGLTexture;
  private bakedFbo: WebGLFramebuffer;
  readonly bakeSize: number;
  /** true = bước 7–10 lấy từ LUT nướng (chế độ 2). */
  baked = false;
  w = 0;
  h = 0;

  /**
   * @param canvas canvas để vẽ
   * @param powerPreference gợi ý chọn GPU cho WebGL
   * @param bakeSize số điểm lưới mỗi chiều của LUT nướng (mặc định 65)
   */
  constructor(canvas: HTMLCanvasElement, powerPreference: WebGLPowerPreference, bakeSize = 65) {
    const gl = canvas.getContext("webgl2", { antialias: false, powerPreference, preserveDrawingBuffer: false });
    if (!gl) throw new Error("WebGL2 not available");
    if (!gl.getExtension("EXT_color_buffer_float")) throw new Error("EXT_color_buffer_float missing");
    this.gl = gl;
    const p = gl.createProgram()!;
    gl.attachShader(p, compile(gl, gl.VERTEX_SHADER, VS));
    gl.attachShader(p, compile(gl, gl.FRAGMENT_SHADER, FS));
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p) ?? "link");
    this.prog = p;
    gl.useProgram(p);
    for (const n of ["mode", "bakeSize", "bakedTex", "img", "curveTex", "lutTex", "lutSize", "mIn", "contrast", "useCurve", "useHsl", "useOk", "hsl", "saturation", "vibrance", "lutStrength", "flipY", "imgHeight"]) {
      this.u[n] = gl.getUniformLocation(p, n);
    }
    gl.uniform1i(this.u.img, 0);
    gl.uniform1i(this.u.curveTex, 1);
    gl.uniform1i(this.u.lutTex, 2);
    gl.uniform1i(this.u.bakedTex, 3);
    gl.bindVertexArray(gl.createVertexArray());
    this.curveTex = gl.createTexture()!;
    this.lutTex = gl.createTexture()!;
    this.bakeSize = bakeSize;
    gl.uniform1i(this.u.bakeSize, bakeSize);
    this.bakedTex = gl.createTexture()!;
    gl.activeTexture(gl.TEXTURE3);
    gl.bindTexture(gl.TEXTURE_2D, this.bakedTex);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA32F, bakeSize, bakeSize * bakeSize);
    this.nearest(gl.TEXTURE_2D);
    this.bakedFbo = gl.createFramebuffer()!;
  }

  /** Nướng lại bước 7–10 vào atlas. Gọi sau mỗi lần đổi tham số của bước 7–10 (~1,4 ms trên Intel UHD). */
  bake() {
    const gl = this.gl;
    gl.activeTexture(gl.TEXTURE3);
    gl.bindTexture(gl.TEXTURE_2D, null); // not sampled while it is the render target
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.bakedFbo);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, this.bakedTex, 0);
    gl.viewport(0, 0, this.bakeSize, this.bakeSize * this.bakeSize);
    gl.uniform1i(this.u.mode, 1);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, null, 0);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.bindTexture(gl.TEXTURE_2D, this.bakedTex);
    gl.activeTexture(gl.TEXTURE0);
  }

  /** Chọn chế độ 0 hoặc 2 theo `baked`. */
  private setMode() {
    this.gl.uniform1i(this.u.mode, this.baked ? 2 : 0);
  }

  /** Tên GPU thật mà WebGL đang dùng. */
  info(): string {
    const gl = this.gl;
    const ext = gl.getExtension("WEBGL_debug_renderer_info");
    return String(ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER));
  }

  /** Đặt lọc NEAREST cho texture đang bind (mọi phép tra đều tự nội suy bằng code). */
  private nearest(target: number) {
    const gl = this.gl;
    gl.texParameteri(target, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(target, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
  }

  /** Nạp creative LUT n³ (RGB f32) vào texture 3D. */
  setLut(size: number, data: Float32Array) {
    const gl = this.gl;
    this.lutSize = size;
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_3D, this.lutTex);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.texImage3D(gl.TEXTURE_3D, 0, gl.RGB32F, size, size, size, 0, gl.RGB, gl.FLOAT, data);
    this.nearest(gl.TEXTURE_3D);
  }

  /** Nạp ảnh làm việc RGBA f16 và tạo framebuffer RGBA32F cùng kích thước để đọc ngược. */
  setImage(w: number, h: number, f16: Uint16Array) {
    const gl = this.gl;
    if (this.imgTex) gl.deleteTexture(this.imgTex);
    this.imgTex = gl.createTexture()!;
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.imgTex);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA16F, w, h);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, w, h, gl.RGBA, gl.HALF_FLOAT, f16);
    this.nearest(gl.TEXTURE_2D);
    if (this.fbo) gl.deleteFramebuffer(this.fbo);
    if (this.fboTex) gl.deleteTexture(this.fboTex);
    this.fboTex = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, this.fboTex);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA32F, w, h);
    this.fbo = gl.createFramebuffer()!;
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.fbo);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, this.fboTex, 0);
    if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) throw new Error("RGBA32F FBO incomplete");
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    // the FBO texture was bound on unit 0 while being created: put the input back there,
    // otherwise the draw reads the texture it writes (feedback loop → draw dropped, black).
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.imgTex);
    this.w = w;
    this.h = h;
  }

  /** Đặt toàn bộ tham số render; `evOffset` cộng thêm EV. Nếu đang ở chế độ nướng thì nướng lại. */
  setParams(p: Params, evOffset = 0) {
    const gl = this.gl;
    const s = 2 ** evOffset;
    gl.uniformMatrix3fv(this.u.mIn, true, p.m_in.map((v) => v * s));
    gl.uniform1f(this.u.contrast, p.contrast);
    gl.uniform1i(this.u.useCurve, p.use_curve ? 1 : 0);
    gl.uniform1i(this.u.useHsl, p.use_hsl ? 1 : 0);
    gl.uniform1i(this.u.useOk, p.use_hsl || p.saturation !== 0 || p.vibrance !== 0 ? 1 : 0);
    gl.uniform3fv(this.u.hsl, p.hsl.flat());
    gl.uniform1f(this.u.saturation, p.saturation);
    gl.uniform1f(this.u.vibrance, p.vibrance);
    gl.uniform1f(this.u.lutStrength, p.lut_strength);
    gl.uniform1i(this.u.lutSize, this.lutSize);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, this.curveTex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.R32F, p.curve.length, 1, 0, gl.RED, gl.FLOAT, new Float32Array(p.curve));
    this.nearest(gl.TEXTURE_2D);
    gl.activeTexture(gl.TEXTURE0);
    if (this.baked) this.bake();
  }

  /** Chỉ đổi exposure (như khi kéo thanh trượt): cập nhật một uniform, không phải nướng lại. */
  setExposure(p: Params, evOffset: number) {
    const s = 2 ** evOffset;
    this.gl.uniformMatrix3fv(this.u.mIn, true, p.m_in.map((v) => v * s));
  }

  /**
   * Render vào framebuffer RGBA32F rồi đọc toàn bộ về `out` (chỉ dùng cho kiểm thử).
   * Hàng 0 của `out` là hàng 0 (trên cùng) của ảnh, vì shader đọc texel theo đúng toạ độ fragment.
   */
  renderToFloat(out: Float32Array) {
    const gl = this.gl;
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.fbo);
    gl.viewport(0, 0, this.w, this.h);
    this.setMode();
    gl.uniform1i(this.u.flipY, 0);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.readPixels(0, 0, this.w, this.h, gl.RGBA, gl.FLOAT, out);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  }

  /** Render ra canvas (canvas phải có kích thước bằng ảnh); lật dọc để hiển thị đúng chiều. */
  renderToCanvas() {
    const gl = this.gl;
    gl.viewport(0, 0, this.w, this.h);
    this.setMode();
    gl.uniform1i(this.u.flipY, 1);
    gl.uniform1i(this.u.imgHeight, this.h);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  /** Đọc 1 pixel để buộc GPU chạy xong mọi lệnh (dùng khi đo thời gian). */
  sync() {
    const px = new Uint8Array(4);
    this.gl.readPixels(0, 0, 1, 1, this.gl.RGBA, this.gl.UNSIGNED_BYTE, px);
  }
}
