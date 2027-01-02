/**
 * @module modules/batch-edit
 * Public API của module Áp hàng loạt: cửa duy nhất ra ngoài.
 */
export { BatchEditDock } from "./components/batch-edit-dock";
export { PartsMenu, type PartsMenuProps } from "./components/parts-menu";
export { type ApplyEditsRequest, useApplyEdits, useApplyPreset } from "./hooks/use-batch-edit";
export { unchangedText } from "./lib/messages";
export { PARTS, type PartInfo, partNames } from "./lib/parts";
export { usePartsStore } from "./store/parts.store";
export type { BatchEditResult, EditPart } from "./types";
