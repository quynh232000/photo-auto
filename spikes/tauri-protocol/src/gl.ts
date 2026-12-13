// Minimal WebGL2 path: float texture → fullscreen triangle → canvas.
// Mirrors what Develop will do: upload the f16 working image once, then shade it.

export type Format = "f16" | "u8";

const VS = `#version 300 es
out vec2 uv;
void main() {
  vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
  uv = vec2(p.x, 1.0 - p.y);
  gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}`;

// Scene-linear f16 in → simple Reinhard + gamma 2.4 out. u8 is already display-referred.
const FS = `#version 300 es
precision highp float;
uniform sampler2D img;
uniform bool linearInput;
in vec2 uv;
out vec4 color;
void main() {
  vec3 c = texture(img, uv).rgb;
  if (linearInput) { c = c / (1.0 + c); c = pow(c, vec3(1.0 / 2.4)); }
  color = vec4(c, 1.0);
}`;

function compile(gl: WebGL2RenderingContext, type: number, src: string): WebGLShader {
  const s = gl.createShader(type)!;
  gl.shaderSource(s, src);
  gl.compileShader(s);
  if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s) ?? "shader");
  return s;
}

export class Gl {
  readonly gl: WebGL2RenderingContext;
  private prog: WebGLProgram;
  private uLinear: WebGLUniformLocation;
  private textures = new Map<string, WebGLTexture>();
  private probe = new Uint8Array(4);

  constructor(canvas: HTMLCanvasElement, powerPreference: WebGLPowerPreference = "default") {
    const gl = canvas.getContext("webgl2", { antialias: false, preserveDrawingBuffer: false, powerPreference });
    if (!gl) throw new Error("WebGL2 not available");
    this.gl = gl;
    const p = gl.createProgram()!;
    gl.attachShader(p, compile(gl, gl.VERTEX_SHADER, VS));
    gl.attachShader(p, compile(gl, gl.FRAGMENT_SHADER, FS));
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p) ?? "link");
    this.prog = p;
    this.uLinear = gl.getUniformLocation(p, "linearInput")!;
    gl.bindVertexArray(gl.createVertexArray());
  }

  info(): { renderer: string; vendor: string; maxTexture: number } {
    const gl = this.gl;
    const ext = gl.getExtension("WEBGL_debug_renderer_info");
    return {
      renderer: String(ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER)),
      vendor: String(ext ? gl.getParameter(ext.UNMASKED_VENDOR_WEBGL) : gl.getParameter(gl.VENDOR)),
      maxTexture: gl.getParameter(gl.MAX_TEXTURE_SIZE) as number,
    };
  }

  /** Immutable storage allocated once per image slot, like a real texture cache. */
  private texture(key: string, w: number, h: number, format: Format): WebGLTexture {
    let t = this.textures.get(key);
    if (t) return t;
    const gl = this.gl;
    t = gl.createTexture()!;
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texStorage2D(gl.TEXTURE_2D, 1, format === "f16" ? gl.RGBA16F : gl.RGBA8, w, h);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    this.textures.set(key, t);
    return t;
  }

  /** Upload + draw + 1-pixel readback (forces the GPU to finish, so timing is honest). */
  uploadAndDraw(key: string, w: number, h: number, format: Format, buf: ArrayBuffer): void {
    const gl = this.gl;
    gl.bindTexture(gl.TEXTURE_2D, this.texture(key, w, h, format));
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
    if (format === "f16") {
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, w, h, gl.RGBA, gl.HALF_FLOAT, new Uint16Array(buf));
    } else {
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(buf));
    }
    const c = gl.canvas as HTMLCanvasElement;
    gl.viewport(0, 0, c.width, c.height);
    gl.useProgram(this.prog);
    gl.uniform1i(this.uLinear, format === "f16" ? 1 : 0);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, this.probe);
  }
}
