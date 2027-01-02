/**
 * @module gl-pipeline/shaders
 * Nguồn shader GLSL 300 es (WebGL2) khớp 1-1 với `crates/pa-color` (ADR-03):
 * - `FULLSCREEN_VERT`: tam giác phủ kín khung nhìn, không cần vertex buffer.
 * - `BAKE_LUT_FRAG`: nướng các bước 7–10 (Tone Curve, HSL OkLCh 8 dải, Vibrance/Sat,
 *   Creative 3D LUT) vào atlas 2D kích thước `(65*65) × 65` (RGBA32F).
 * - `DISPLAY_FRAG`: làm mịn da (nhân bản đồ da tính sẵn) rồi chạy bước 2–6 trên texture `RGBA16F` Rec.2020 tuyến tính, tra LUT nướng
 *   65³ bằng nội suy tứ diện tự viết (`texelFetch`), và xuất sRGB OETF (bước 12).
 * - `SCENE_FROM_DISPLAY_FRAG`: chiều ngược, đưa ảnh sRGB đã hiển thị (JPEG của máy) về Rec.2020
 *   tuyến tính như ảnh làm việc.
 */

/** Vertex shader toàn màn hình cho WebGL2 (3 đỉnh không cần VBO). */
export const FULLSCREEN_VERT = `#version 300 es
precision highp float;
out vec2 vUv;
void main() {
  vec2 pos = vec2((gl_VertexID == 1) ? 3.0 : -1.0, (gl_VertexID == 2) ? 3.0 : -1.0);
  vUv = pos * 0.5 + 0.5;
  gl_Position = vec4(pos, 0.0, 1.0);
}
`;

/** Đoạn hàm nội suy tứ diện dùng chung cho cả Creative LUT và Baked 65³ LUT. */
const TETRAHEDRAL_GLSL = `
vec3 fetchAtlas(sampler2D atlas, int r, int g, int b, int sz) {
  return texelFetch(atlas, ivec2(b * sz + r, g), 0).rgb;
}

vec3 sampleLutTetrahedral(sampler2D atlas, vec3 rgb, int sz) {
  float n = float(sz - 1);
  vec3 scaled = clamp(rgb, 0.0, 1.0) * n;
  ivec3 i0 = min(ivec3(floor(scaled)), ivec3(sz - 1));
  ivec3 i1 = min(i0 + 1, ivec3(sz - 1));
  vec3 f = scaled - vec3(i0);

  vec3 c000 = fetchAtlas(atlas, i0.r, i0.g, i0.b, sz);
  vec3 c111 = fetchAtlas(atlas, i1.r, i1.g, i1.b, sz);

  vec3 c1;
  vec3 c2;
  float w0;
  float w1;
  float w2;
  float w3;

  if (f.r >= f.g) {
    if (f.g >= f.b) {
      c1 = fetchAtlas(atlas, i1.r, i0.g, i0.b, sz);
      c2 = fetchAtlas(atlas, i1.r, i1.g, i0.b, sz);
      w0 = 1.0 - f.r; w1 = f.r - f.g; w2 = f.g - f.b; w3 = f.b;
    } else if (f.r >= f.b) {
      c1 = fetchAtlas(atlas, i1.r, i0.g, i0.b, sz);
      c2 = fetchAtlas(atlas, i1.r, i0.g, i1.b, sz);
      w0 = 1.0 - f.r; w1 = f.r - f.b; w2 = f.b - f.g; w3 = f.g;
    } else {
      c1 = fetchAtlas(atlas, i0.r, i0.g, i1.b, sz);
      c2 = fetchAtlas(atlas, i1.r, i0.g, i1.b, sz);
      w0 = 1.0 - f.b; w1 = f.b - f.r; w2 = f.r - f.g; w3 = f.g;
    }
  } else if (f.b > f.g) {
    c1 = fetchAtlas(atlas, i0.r, i0.g, i1.b, sz);
    c2 = fetchAtlas(atlas, i0.r, i1.g, i1.b, sz);
    w0 = 1.0 - f.b; w1 = f.b - f.g; w2 = f.g - f.r; w3 = f.r;
  } else if (f.b > f.r) {
    c1 = fetchAtlas(atlas, i0.r, i1.g, i0.b, sz);
    c2 = fetchAtlas(atlas, i0.r, i1.g, i1.b, sz);
    w0 = 1.0 - f.g; w1 = f.g - f.b; w2 = f.b - f.r; w3 = f.r;
  } else {
    c1 = fetchAtlas(atlas, i0.r, i1.g, i0.b, sz);
    c2 = fetchAtlas(atlas, i1.r, i1.g, i0.b, sz);
    w0 = 1.0 - f.g; w1 = f.g - f.r; w2 = f.r - f.b; w3 = f.b;
  }
  return w0 * c000 + w1 * c1 + w2 * c2 + w3 * c111;
}
`;

/** Fragment shader nướng các bước 7–10 vào atlas 2D `(65*65) × 65` (RGBA32F). */
export const BAKE_LUT_FRAG = `#version 300 es
precision highp float;

const float PI = 3.14159265358979323846;
const int BAKED_SIZE = 65;
const int CURVE_LEN = 1024;

// Đường cong của kênh đỏ, lục, lam.
uniform sampler2D uCurveTex;
uniform vec3 uHsl[8];
uniform int uHslActive;
uniform float uVibrance;
uniform float uSaturation;
// Màu kéo về của vùng tối, giữa, sáng, đã nhân độ mạnh; độ mạnh ở .a.
uniform vec4 uGradeTint[3];
// Độ sáng -1..1 của vùng tối, giữa, sáng: của từng vùng, rồi của cả ảnh.
uniform vec3 uGradeLight[2];
// Khoảng mức xám mà vùng tối tắt dần, rồi khoảng mà vùng sáng hiện dần.
uniform vec4 uGradeEdges;
// Số mũ của mức xám, theo Cân bằng; 0 = không chỉnh màu theo vùng.
uniform float uGradeExponent;
uniform sampler2D uCreativeLut;
uniform int uCreativeLutSize;
uniform float uCreativeLutStrength;

out vec4 fragColor;

${TETRAHEDRAL_GLSL}

float evalCurve(float x, int channel) {
  float t = clamp(x, 0.0, 1.0) * float(CURVE_LEN - 1);
  int i = min(int(floor(t)), CURVE_LEN - 2);
  float frac = t - float(i);
  float a = texelFetch(uCurveTex, ivec2(i, 0), 0)[channel];
  float b = texelFetch(uCurveTex, ivec2(i + 1, 0), 0)[channel];
  return mix(a, b, frac);
}

vec3 linearRec709ToOklab(vec3 c) {
  float l = 0.41222147 * c.r + 0.53633254 * c.g + 0.05144599 * c.b;
  float m = 0.21190350 * c.r + 0.68069955 * c.g + 0.10739696 * c.b;
  float s = 0.08830246 * c.r + 0.28171884 * c.g + 0.62997870 * c.b;
  float l_ = pow(max(l, 0.0), 1.0 / 3.0);
  float m_ = pow(max(m, 0.0), 1.0 / 3.0);
  float s_ = pow(max(s, 0.0), 1.0 / 3.0);
  return vec3(
    0.21045426 * l_ + 0.79361779 * m_ - 0.00407205 * s_,
    1.97799850 * l_ - 2.42859220 * m_ + 0.45059371 * s_,
    0.02590404 * l_ + 0.78277177 * m_ - 0.80867577 * s_
  );
}

vec3 oklabToLinearRec709(vec3 lab) {
  float l_ = lab.x + 0.39633778 * lab.y + 0.21580376 * lab.z;
  float m_ = lab.x - 0.10556135 * lab.y - 0.06385417 * lab.z;
  float s_ = lab.x - 0.08948418 * lab.y - 1.29148555 * lab.z;
  float l = l_ * l_ * l_;
  float m = m_ * m_ * m_;
  float s = s_ * s_ * s_;
  return vec3(
     4.07674166 * l - 3.30771159 * m + 0.23096993 * s,
    -1.26843800 * l + 2.60975740 * m - 0.34131940 * s,
    -0.00419609 * l - 0.70341861 * m + 1.70761470 * s
  );
}

float angleDiffDeg(float a, float b) {
  float d = mod(a - b + 540.0, 360.0) - 180.0;
  return d;
}

float srgbEncode(float v) {
  float x = clamp(v, 0.0, 1.0);
  return x <= 0.0031308 ? x * 12.92 : 1.055 * pow(x, 1.0 / 2.4) - 0.055;
}

// Rec.709 tuyến tính <-> ba màu gốc của ProPhoto, trắng D65 (viết theo cột).
const mat3 REC709_TO_WIDE = mat3(
  0.52928957, 0.09835972, 0.01687612,
  0.33011767, 0.87347668, 0.11765874,
  0.14059277, 0.02816360, 0.86546514
);
const mat3 WIDE_TO_REC709 = mat3(
   2.03430247, -0.22880092, -0.00856268,
  -0.72750914,  1.23171469, -0.15326379,
  -0.30679333, -0.00291377,  1.16182647
);

// Trọng số của vùng tối, giữa, sáng tại một mức xám; tổng bằng 1.
vec3 gradeWeights(float tone) {
  float t = pow(tone, uGradeExponent);
  float shadows = 1.0 - smoothstep(uGradeEdges.x, uGradeEdges.y, t);
  float highlights = smoothstep(uGradeEdges.z, uGradeEdges.w, t);
  return vec3(shadows, 1.0 - shadows - highlights, highlights);
}

// Màu và độ sáng theo vùng, trên Rec.709 tuyến tính (khớp crates/pa-color/src/grade.rs, cùng hằng số).
vec3 applyGrade(vec3 lin) {
  float lightness = clamp(linearRec709ToOklab(lin).x, 0.0, 1.0);
  float gray = lightness * lightness * lightness;

  // Độ sáng: lần lượt từng vùng, rồi cả ảnh.
  float gain = 1.0;
  float lift = 0.0;
  for (int i = 0; i < 6; i++) {
    int zone = i % 3;
    float tone = srgbEncode(gray * gain + lift);
    float amount = uGradeLight[i / 3][zone] * gradeWeights(tone)[zone];
    float up = max(amount, 0.0);
    vec2 change = vec2(1.0, 0.0);
    if (zone == 0) change = vec2(1.0 + 0.95 * amount, 0.006 * up);
    else if (zone == 1) change = vec2(1.0 + 0.75 * (1.0 - tone) * amount, 0.0);
    else if (amount > 0.0) change = vec2(1.0 - 0.9 * amount, 0.9 * amount);
    else change = vec2(1.0 + 0.25 * amount, 0.0);
    gain *= change.x;
    lift = lift * change.x + change.y;
  }

  // Màu: kéo về phía màu đã chọn, theo vùng của mức xám lúc đầu.
  float tone = srgbEncode(gray * gain + lift);
  vec3 w = gradeWeights(srgbEncode(gray));
  vec4 tint = w.x * uGradeTint[0] + w.y * uGradeTint[1] + w.z * uGradeTint[2];
  vec3 pull = 1.0 + (1.0 - tone) * (tint.rgb - tint.a * tone);
  vec3 wide = REC709_TO_WIDE * (lin * gain + lift) * max(pull, 0.0);
  return clamp(WIDE_TO_REC709 * wide, 0.0, 1.0);
}

void main() {
  ivec2 px = ivec2(gl_FragCoord.xy);
  int bIdx = px.x / BAKED_SIZE;
  int rIdx = px.x - bIdx * BAKED_SIZE;
  int gIdx = px.y;
  float denom = float(BAKED_SIZE - 1);
  vec3 c = vec3(float(rIdx), float(gIdx), float(bIdx)) / denom;

  // Bước 7: Tone Curve trên Rec.709 gamma 2.4.
  c = vec3(evalCurve(c.r, 0), evalCurve(c.g, 1), evalCurve(c.b, 2));

  // Bước 8 & 9: HSL 8 dải + Vibrance/Saturation trong OkLCh.
  if (uHslActive != 0 || uVibrance != 0.0 || uSaturation != 0.0) {
    vec3 lin = pow(clamp(c, 0.0, 1.0), vec3(2.4));
    vec3 lab = linearRec709ToOklab(lin);
    float L = lab.x;
    float C = length(lab.yz);
    float hRad = atan(lab.z, lab.y);
    float hDeg = degrees(hRad);
    if (hDeg < 0.0) hDeg += 360.0;

    if (uHslActive != 0 && C > 1e-5) {
      float centers[8] = float[8](20.0, 50.0, 95.0, 140.0, 195.0, 250.0, 290.0, 330.0);
      float dh = 0.0;
      float ds = 0.0;
      float dl = 0.0;
      for (int i = 0; i < 8; i++) {
        float center = centers[i];
        float prev = centers[(i + 7) % 8];
        float next = centers[(i + 1) % 8];
        float d = angleDiffDeg(hDeg, center);
        float span = max(1.0, abs(d >= 0.0 ? angleDiffDeg(next, center) : angleDiffDeg(center, prev)));
        float t = abs(d) / span;
        if (t < 1.0) {
          float w = 0.5 * (1.0 + cos(PI * t));
          dh += w * uHsl[i].x;
          ds += w * uHsl[i].y;
          dl += w * uHsl[i].z;
        }
      }
      float chromaMask = min(C / 0.04, 1.0);
      hDeg = mod(hDeg + dh * 0.30 + 360.0, 360.0);
      hRad = radians(hDeg);
      C = max(0.0, C * (1.0 + ds / 100.0));
      L = clamp(L + (dl / 100.0) * 0.25 * chromaMask, 0.0, 1.0);
    }

    if (uVibrance != 0.0 || uSaturation != 0.0) {
      float skinD = abs(angleDiffDeg(hDeg, 55.0));
      float skinW = (skinD < 25.0) ? (0.5 * (1.0 + cos(PI * skinD / 25.0))) : 0.0;
      float skinProtect = 1.0 - 0.5 * skinW;
      float lowSatBoost = max(0.0, 1.0 - min(C / 0.25, 1.0));
      float vibMul = 1.0 + (uVibrance / 100.0) * lowSatBoost * skinProtect;
      float satMul = 1.0 + (uSaturation / 100.0);
      C = max(0.0, C * vibMul * satMul);
    }

    vec3 outLin = clamp(oklabToLinearRec709(vec3(L, C * cos(hRad), C * sin(hRad))), 0.0, 1.0);
    c = pow(outLin, vec3(1.0 / 2.4));
  }

  // Bước 9a: màu riêng cho từng vùng sáng tối.
  if (uGradeExponent > 0.0) {
    c = pow(applyGrade(pow(clamp(c, 0.0, 1.0), vec3(2.4))), vec3(1.0 / 2.4));
  }

  // Bước 10: Creative 3D LUT (nội suy tứ diện).
  if (uCreativeLutSize >= 2 && uCreativeLutStrength > 0.0) {
    vec3 mapped = sampleLutTetrahedral(uCreativeLut, c, uCreativeLutSize);
    c = mix(c, mapped, clamp(uCreativeLutStrength, 0.0, 1.0));
  }

  fragColor = vec4(clamp(c, 0.0, 1.0), 1.0);
}
`;

/**
 * Bước 4 (khớp `crates/pa-color/src/zones.rs`, cùng hằng số):
 * - `localGain`: hệ số sáng cục bộ của Highlights / Shadows và Độ trong từ mask guided filter và luminance của
 *   chính điểm ảnh **trước** WB; nội suy song tuyến tự viết để trùng với bản CPU.
 * - `endpoints`: Whites / Blacks theo từng kênh.
 */
const ZONES_GLSL = `
const vec3 REC2020_LUMA = vec3(0.2627002, 0.6779981, 0.0593017);
const float LOG2_MID_GRAY = -2.4739312;
const float MIN_LUMINANCE = 1.0 / 16384.0;

uniform sampler2D uToneMask;
// (Highlights, Shadows): mức đổi sáng ở trọng số 1 (EV, có dấu).
uniform vec2 uLocalEv;
// Độ trong: phần chi tiết cộng thêm (dương) hoặc bớt đi (âm).
uniform float uClarity;
// Tổng phơi sáng (EV), gồm nền của ảnh.
uniform float uEv;
// (Whites EV, nâng điểm đen, hạ điểm đen).
uniform vec3 uEndpoints;

float localGain(vec3 rgbIn, vec2 uv) {
  ivec2 last = textureSize(uToneMask, 0) - 1;
  vec2 g = clamp(uv * vec2(last + 1) - 0.5, vec2(0.0), vec2(last));
  ivec2 i0 = ivec2(g);
  ivec2 i1 = min(i0 + 1, last);
  vec2 f = g - vec2(i0);
  vec2 c00 = texelFetch(uToneMask, i0, 0).rg;
  vec2 c10 = texelFetch(uToneMask, ivec2(i1.x, i0.y), 0).rg;
  vec2 c01 = texelFetch(uToneMask, ivec2(i0.x, i1.y), 0).rg;
  vec2 c11 = texelFetch(uToneMask, i1, 0).rg;
  vec2 ab = mix(mix(c00, c10, f.x), mix(c01, c11, f.x), f.y);
  float y = max(dot(REC2020_LUMA, rgbIn), MIN_LUMINANCE);
  float base = ab.x * log2(y) + ab.y;
  float x = base + uEv - LOG2_MID_GRAY;
  float detail = log2(y) - base;
  float clarity = uClarity * detail * (2.0 / (2.0 + abs(detail))) * smoothstep(-7.0, -3.0, x);
  return exp2(uLocalEv.x * smoothstep(-0.5, 3.0, x) + uLocalEv.y * (1.0 - smoothstep(-4.5, 0.5, x)) + clarity);
}

float endpoints(float x) {
  float v = max(x, 0.0);
  if (uEndpoints.x != 0.0 && v > 0.0) {
    v *= exp2(uEndpoints.x * smoothstep(0.5, 3.5, log2(v) - LOG2_MID_GRAY));
  }
  if (uEndpoints.y > 0.0) {
    v += uEndpoints.y * (1.0 - smoothstep(0.0, 0.09, v));
  }
  if (uEndpoints.z > 0.0) {
    v -= uEndpoints.z * (1.0 - exp(-v / uEndpoints.z)) * (1.0 - smoothstep(0.0, 0.09, v));
  }
  return v;
}
`;

/** Số khuôn mặt tối đa shader nhận. Khớp `SkinMap::MAX_FACES` ở `crates/pa-color/src/skin.rs`. */
export const MAX_SKIN_FACES = 64;

/** Làm mịn da: nhân bản đồ da tính sẵn (khớp `crates/pa-color/src/skin.rs`, cùng hằng số). */
const SKIN_GLSL = `
const float SKIN_RANGE = 0.75;

uniform sampler2D uSkinMap;
// (Làm mịn, Đều màu) 0..1 khi mọi người như nhau.
uniform vec2 uSkin;
// Số khuôn mặt có mức riêng từng người; 0 = mọi người dùng uSkin.
uniform int uSkinFaces;
// (x, y, 1 / cỡ mặt), đơn vị cạnh dài của ảnh, và mức của người đó.
uniform vec3 uSkinFace[${MAX_SKIN_FACES}];
uniform vec2 uSkinLevel[${MAX_SKIN_FACES}];
// Đổi UV sang đơn vị cạnh dài.
uniform vec2 uSkinAspect;

// Khoảng cách từ một người tới điểm p, tính bằng lần cỡ mặt; thân người nằm dưới mặt.
float skinDistance(vec3 face, vec2 p) {
  vec2 d = (p - face.xy) * face.z;
  float near = length(d);
  return d.y > 0.0 ? min(near, 0.6 + abs(d.x) + 0.3 * d.y) : near;
}

// Mức của người gần nhất, trộn mềm ở ranh giới giữa hai người.
vec2 skinLevel(vec2 uv) {
  if (uSkinFaces == 0) return uSkin;
  vec2 p = uv * uSkinAspect;
  float nearest = 1e9;
  for (int i = 0; i < uSkinFaces; i++) nearest = min(nearest, skinDistance(uSkinFace[i], p));
  vec3 sum = vec3(0.0);
  for (int i = 0; i < uSkinFaces; i++) {
    float w = max(1.0 - (skinDistance(uSkinFace[i], p) - nearest) / 0.3, 0.0);
    sum += w * w * vec3(uSkinLevel[i], 1.0);
  }
  return sum.xy / sum.z;
}

vec3 skinGain(vec2 uv) {
  vec3 d = textureLod(uSkinMap, uv, 0.0).rgb * 255.0 - 128.0;
  // Phần lớn ảnh không phải da.
  if (all(lessThan(abs(d), vec3(1e-3)))) return vec3(1.0);
  d *= SKIN_RANGE / 127.0;
  vec2 level = skinLevel(uv);
  float light = level.x * d.x;
  return exp2(vec3(light + level.y * d.y, light, light + level.y * d.z));
}
`;

/** Số vùng chỉnh riêng tối đa shader nhận. Khớp `MAX_LOCAL_AREAS` ở `crates/pa-color/src/local.rs`. */
export const MAX_LOCAL_AREAS = 8;

/** Chỉnh từng vùng (khớp `crates/pa-color/src/local.rs`, cùng hằng số). Cần `REC2020_LUMA` của `ZONES_GLSL`. */
const LOCAL_GLSL = `
uniform int uLocalCount;
// (loại: 0 cọ, 1 người, 2 dải chuyển, 3 tròn; đảo; tầng nét cọ hoặc -1; chỗ bắt đầu tan của hình tròn).
uniform vec4 uLocalKind[${MAX_LOCAL_AREAS}];
// Dải chuyển: (điểm đậm, hướng / độ dài²). Tròn: (tâm, 1 / hai bán kính). Đơn vị cạnh dài của ảnh.
uniform vec4 uLocalShape[${MAX_LOCAL_AREAS}];
// (phơi sáng EV, tương phản, ấm/lạnh, độ màu), ba số sau ở -1..1.
uniform vec4 uLocalAmount[${MAX_LOCAL_AREAS}];
uniform vec2 uLocalAspect;
// Mức sáng mà phép làm sáng không đẩy quá.
uniform float uLocalWhite;
// Viền ảnh: (mức đổi sáng ở góc khung EV, tâm khung), và phép đổi sang toạ độ khung.
uniform vec3 uVignette;
uniform mat2 uVignetteFrame;
// Vùng tô đỏ cho người dùng thấy, -1 = không.
uniform int uLocalShown;
uniform sampler2D uPersonMask;
// Mỗi tầng là nét cọ của một vùng: (giữ, thêm).
uniform sampler2DArray uLocalStrokes;

float localWeight(int i, vec2 uv) {
  vec4 kind = uLocalKind[i];
  vec4 shape = uLocalShape[i];
  vec2 p = uv * uLocalAspect;
  float w = 0.0;
  if (kind.x == 1.0) {
    w = textureLod(uPersonMask, uv, 0.0).r;
  } else if (kind.x == 2.0) {
    w = 1.0 - smoothstep(0.0, 1.0, dot(p - shape.xy, shape.zw));
  } else if (kind.x == 3.0) {
    w = 1.0 - smoothstep(kind.w, 1.0, length((p - shape.xy) * shape.zw));
  }
  if (kind.y > 0.0) w = 1.0 - w;
  if (kind.z >= 0.0) {
    vec2 s = textureLod(uLocalStrokes, vec3(uv, kind.z), 0.0).rg;
    w = max(w * s.x, s.y);
  }
  return w;
}

float vignetteEv(vec2 p) {
  return uVignette.x * smoothstep(0.3, 1.0, length(uVignetteFrame * (p - uVignette.yz)));
}

// Màu tô vùng đang chọn.
const vec3 LOCAL_TINT = vec3(1.0, 0.16, 0.2);
const float LOCAL_TINT_MAX = 0.55;

vec3 localAdjust(vec3 c, vec4 amount) {
  float k = exp2(amount.x);
  if (k > 1.0) {
    vec3 up = max(c, c * k / (1.0 + (k - 1.0) * max(c, vec3(0.0)) / uLocalWhite));
    c = mix(c * k, up, step(vec3(0.0), c));
  } else {
    c *= k;
  }
  if (amount.y != 0.0) {
    float stops = log2(max(dot(REC2020_LUMA, c), MIN_LUMINANCE) / 0.18);
    c *= exp2(amount.y * 0.5 * 3.0 * tanh(stops / 3.0));
  }
  if (amount.z != 0.0) {
    vec3 tint = vec3(exp2(amount.z * 0.35), 1.0, exp2(-amount.z * 0.35));
    c *= tint / dot(REC2020_LUMA, tint);
  }
  if (amount.w != 0.0) {
    float y = dot(REC2020_LUMA, c);
    c = y + (c - y) * (1.0 + amount.w);
  }
  return c;
}
`;

/** Số điểm lấy mẫu của phép khử nhiễu, không gồm điểm giữa. Khớp `taps` ở `crates/pa-color/src/effects.rs`. */
export const DENOISE_TAPS = 40;

/** Khử nhiễu và hạt phim (khớp `crates/pa-color/src/effects.rs`, cùng hằng số). */
const EFFECTS_GLSL = `
// Nghịch đảo bình phương ngưỡng (sáng, màu); 0 = tắt.
uniform vec2 uDenoise;
uniform vec2 uDenoiseStep;
// (x, y, trọng số); 24 điểm đầu dùng cho cả sáng và màu.
uniform vec3 uDenoiseTap[${DENOISE_TAPS}];
// (biên độ, đổi UV sang ô hạt).
uniform vec3 uGrain;

// (sáng, đỏ − lục, lam − lục) trong miền căn bậc hai có dấu.
vec3 splitRoot(vec3 c) {
  vec3 e = sign(c) * sqrt(abs(c));
  return vec3(dot(e, vec3(0.25, 0.5, 0.25)), e.r - e.g, e.b - e.g);
}

vec3 joinRoot(vec3 s) {
  float g = s.x - 0.25 * (s.y + s.z);
  vec3 e = vec3(g + s.y, g, g + s.z);
  return e * abs(e);
}

vec3 denoise(vec3 rgb, sampler2D image, vec2 uv, float bias) {
  vec3 here = splitRoot(rgb);
  vec3 sum = here;
  float near = 1.0;
  float all = 1.0;
  for (int i = 0; i < ${DENOISE_TAPS}; i++) {
    vec3 tap = uDenoiseTap[i];
    vec3 there = splitRoot(texture(image, uv + tap.xy * uDenoiseStep, bias).rgb);
    vec3 d = there - here;
    float dl = d.x * d.x * uDenoise.x;
    float dc = dot(d.yz, d.yz) * uDenoise.y;
    if (i < 24) {
      float w = max(1.0 - dl - dc, 0.0);
      w *= w * tap.z;
      near += w;
      sum.x += w * there.x;
    }
    float w = max(1.0 - 0.25 * dl - dc, 0.0);
    w *= w * tap.z;
    all += w;
    sum.yz += w * there.yz;
  }
  return joinRoot(sum / vec3(near, all, all));
}

float grainHash(uvec2 p) {
  uint h = p.x * 374761393u + p.y * 668265263u;
  h = (h ^ (h >> 13)) * 1274126177u;
  return float((h ^ (h >> 16)) & 0xffffu) / 65535.0;
}

float valueNoise(vec2 p) {
  vec2 i = floor(p);
  vec2 f = p - i;
  f = f * f * (3.0 - 2.0 * f);
  uvec2 n = uvec2(i);
  return mix(
    mix(grainHash(n), grainHash(n + uvec2(1u, 0u)), f.x),
    mix(grainHash(n + uvec2(0u, 1u)), grainHash(n + uvec2(1u, 1u)), f.x),
    f.y
  );
}

vec3 addGrain(vec3 color, vec2 uv) {
  // Ngoài ảnh không vẽ gì, nên chỉ cần tránh toạ độ âm ở sát mép.
  vec2 p = max(uv, vec2(0.0)) * uGrain.yz;
  vec2 q = vec2(1.04 * p.x + 0.78 * p.y, 1.04 * p.y - 0.78 * p.x + 4000.0);
  float noise = valueNoise(p) + valueNoise(q) - 1.0;
  float t = 2.0 * clamp(dot(color, vec3(0.2126, 0.7152, 0.0722)), 0.0, 1.0) - 1.0;
  return color + uGrain.x * (1.0 - t * t * t * t) * noise;
}
`;

/** Bước 5–6: Tương phản + tone map từng kênh (khớp `crates/pa-color/src/tone.rs`). */
const TONE_GLSL = `
// 1 = Reinhard mở rộng, 2 = đường cong có nền phơi sáng.
uniform int uEngine;
// Engine 1: (hệ số tương phản, -, -). Engine 2: (power, gain, knee).
uniform vec3 uTone;

vec3 toneMap(vec3 c) {
  c = max(c, vec3(0.0));
  if (uEngine == 1) {
    // Contrast log2 quanh mức xám trung tính 0.18, rồi Reinhard chạm 1.0 tại x = 16.
    if (abs(uTone.x - 1.0) > 1e-6) {
      c = vec3(
        (c.r > 0.0) ? (0.18 * exp2(uTone.x * log2(c.r / 0.18))) : 0.0,
        (c.g > 0.0) ? (0.18 * exp2(uTone.x * log2(c.g / 0.18))) : 0.0,
        (c.b > 0.0) ? (0.18 * exp2(uTone.x * log2(c.b / 0.18))) : 0.0
      );
    }
    return (c * (1.0 + c / 256.0)) / (1.0 + c);
  }
  vec3 q = pow(c, vec3(uTone.x));
  return uTone.y * q / (q + uTone.z);
}
`;

/** Fragment shader hiển thị chính (khử nhiễu, bước 2–6 + tra LUT 65³ tứ diện + bước 12 sRGB, hạt phim). */
export const DISPLAY_FRAG = `#version 300 es
precision highp float;
precision highp sampler2DArray;

const int BAKED_SIZE = 65;
// Lệch về mức thu nhỏ nét hơn khi vẽ ảnh nhỏ lại. Đo trên ảnh cưới 6 MP vẽ còn 1000 px: ở mức này độ nét bằng
// bản thu nhỏ chuẩn (trung bình theo diện tích), 0 thì mờ, -1 thì răng cưa. Vẽ đúng cỡ 1:1 không bị ảnh hưởng.
const float SHARP_LOD_BIAS = -0.5;

// Ma trận Rec.2020 tuyến tính → Rec.709 / sRGB tuyến tính (column-major).
const mat3 REC2020_TO_SRGB = mat3(
   1.6604910, -0.1245505, -0.0181508,
  -0.5876411,  1.1328999, -0.1005789,
  -0.0728499, -0.0083494,  1.1187297
);

in vec2 vUv;

uniform sampler2D uImageTex;
uniform sampler2D uBakedLut;
uniform mat3 uWbExpMat;
// UV ảnh xuất (gốc trên-trái) → UV ảnh nguồn: vùng cắt/xoay (đơn vị nếu không cắt).
uniform mat3 uUvXform;
// Màu (sRGB đã mã hoá) cho vùng ngoài ảnh nguồn, lộ ra khi xem ảnh xoay trong công cụ cắt.
// Alpha 0 đánh dấu vùng này để histogram bỏ qua.
uniform vec3 uOutside;

out vec4 fragColor;

${TETRAHEDRAL_GLSL}
${ZONES_GLSL}
${SKIN_GLSL}
${LOCAL_GLSL}
${EFFECTS_GLSL}
${TONE_GLSL}

float linearToSrgb(float v) {
  float x = clamp(v, 0.0, 1.0);
  return (x <= 0.0031308) ? (x * 12.92) : (1.055 * pow(x, 1.0 / 2.4) - 0.055);
}

void main() {
  // Lật trục Y để khớp thứ tự hàng ảnh từ trên xuống dưới, rồi áp vùng cắt/xoay.
  vec2 uv = (uUvXform * vec3(vUv.x, 1.0 - vUv.y, 1.0)).xy;
  // Đọc trước khi rẽ nhánh: GPU chọn mức thu nhỏ theo chênh lệch uv giữa các điểm đích kề nhau.
  vec3 c = texture(uImageTex, uv, SHARP_LOD_BIAS).rgb;
  // Khử nhiễu chạy đầu tiên, trước mọi phép chỉnh.
  if (uDenoise.x > 0.0) c = denoise(c, uImageTex, uv, SHARP_LOD_BIAS);
  if (any(lessThan(uv, vec2(-1e-3))) || any(greaterThan(uv, vec2(1.001)))) {
    fragColor = vec4(uOutside, 0.0);
    return;
  }
  // Làm mịn da, trước mọi bước chỉnh màu.
  if (uSkinFaces > 0 || any(greaterThan(uSkin, vec2(0.0)))) c *= skinGain(uv);
  // Hệ số cục bộ của bước 4 tính trên điểm ảnh trước WB, như bản CPU.
  float gain = any(notEqual(vec3(uLocalEv, uClarity), vec3(0.0))) ? localGain(c, uv) : 1.0;

  // Bước 2 + 3: WB + Exposure trên Rec.2020 tuyến tính.
  c = uWbExpMat * c;

  // Bước 4: Highlights / Shadows (nhân đều ba kênh), chỉnh từng vùng, rồi Whites / Blacks theo từng kênh.
  c *= gain;
  float shown = 0.0;
  vec4 amount = vec4(0.0);
  if (uVignette.x != 0.0) amount.x = vignetteEv(uv * uLocalAspect);
  for (int i = 0; i < uLocalCount; i++) {
    float w = localWeight(i, uv);
    amount += w * uLocalAmount[i];
    if (i == uLocalShown) shown = w;
  }
  if (any(notEqual(amount, vec4(0.0)))) c = localAdjust(c, amount);
  c = vec3(endpoints(c.r), endpoints(c.g), endpoints(c.b));

  // Bước 5 + 6: Contrast và tone map từng kênh.
  c = toneMap(c);

  // Chuyển Rec.2020 → Rec.709 tuyến tính, cắt [0, 1], mã hoá gamma 1/2.4.
  vec3 rec709 = clamp(REC2020_TO_SRGB * c, 0.0, 1.0);
  vec3 displayG24 = pow(rec709, vec3(1.0 / 2.4));

  // Bước 7–10: tra LUT nướng 65³ bằng nội suy tứ diện.
  vec3 graded = sampleLutTetrahedral(uBakedLut, displayG24, BAKED_SIZE);

  // Bước 12: gamma 2.4 → sRGB OETF từng đoạn.
  vec3 outLin = pow(clamp(graded, 0.0, 1.0), vec3(2.4));
  vec3 color = vec3(linearToSrgb(outLin.r), linearToSrgb(outLin.g), linearToSrgb(outLin.b));
  if (uGrain.x > 0.0) color = addGrain(color, uv);
  fragColor = vec4(mix(color, LOCAL_TINT, LOCAL_TINT_MAX * shown), 1.0);
}
`;

/**
 * Đưa ảnh sRGB đã hiển thị về Rec.2020 tuyến tính bằng phép ngược của tone map engine 2, một điểm đích
 * lấy đúng một điểm nguồn. Vẽ kết quả với recipe mặc định thì được lại chính ảnh nguồn; vẽ với recipe
 * khác thì gần giống vẽ từ RAW, trừ vùng JPEG đã cháy hoặc bệt.
 */
export const SCENE_FROM_DISPLAY_FRAG = `#version 300 es
precision highp float;

// Ma trận Rec.709 / sRGB tuyến tính → Rec.2020 tuyến tính (column-major).
const mat3 SRGB_TO_REC2020 = mat3(
  0.6274039, 0.0690973, 0.0163914,
  0.3292830, 0.9195404, 0.0880133,
  0.0433131, 0.0113623, 0.8955953
);

uniform sampler2D uImageTex;
// (power, gain, knee) của tone map ở recipe mặc định.
uniform vec3 uTone;
// 2^(-nền phơi sáng).
uniform float uScale;

out vec4 fragColor;

vec3 srgbToLinear(vec3 v) {
  return mix(v / 12.92, pow((v + 0.055) / 1.055, vec3(2.4)), step(0.04045, v));
}

void main() {
  vec3 y = SRGB_TO_REC2020 * srgbToLinear(texelFetch(uImageTex, ivec2(gl_FragCoord.xy), 0).rgb);
  vec3 q = y * uTone.z / (uTone.y - y);
  fragColor = vec4(pow(q, vec3(1.0 / uTone.x)) * uScale, 1.0);
}
`;
