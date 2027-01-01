/**
 * @module gl-pipeline
 * Public API của `@photo-auto/gl-pipeline`: pipeline màu WebGL2 khớp 1-1 với `pa-color`.
 */
export { type AutoTone, autoTone, averageAt, type ScenePixels } from "./auto";
export { cropOutputSize, cropUvMatrix, FULL_CROP, isIdentityCrop } from "./crop";
export { GlColorPipeline, type GpuImage, type HistogramData } from "./gl-pipeline";
export {
  BAKED_LUT_SIZE,
  CURVE_SAMPLES,
  computeWbExposureMat3ColMajor,
  type Engine,
  engineOf,
  NOMINAL_BASELINE_EV,
  neutralOffsets,
  normalizedTemp,
  sampleToneCurve1024,
} from "./math";
export { BAKE_LUT_FRAG, DISPLAY_FRAG, FULLSCREEN_VERT } from "./shaders";
export { type SkinPlace, skinPersonOf } from "./skin";
export {
  type BasicAdjust,
  type BrushStroke,
  type CropRect,
  defaultRecipe,
  type EditRecipe,
  ENGINE_VERSION,
  type HslAdjust,
  type HslBand,
  hasSkinRetouch,
  type InpaintOp,
  type Lut3DData,
  type LutRef,
  type NormalizeAdjust,
  type ParametricCurve,
  type RetouchOp,
  type RetouchTiles,
  retouchOf,
  type SkinFace,
  type SkinLevel,
  type SkinMapData,
  type SkinPerson,
  type SkinRetouch,
  type SourceImage,
  skinOf,
  type TileRegion,
  type ToneCurve,
  type ToneMaskData,
  type WaistOp,
} from "./types";
