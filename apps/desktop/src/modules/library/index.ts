/**
 * @module modules/library
 * Public API của module Thư viện (W1): cửa duy nhất ra ngoài.
 */
export { LibraryWorkspace } from "./components/library-workspace";
export { LIBRARY_COMMANDS, LIBRARY_SHORTCUTS } from "./lib/shortcuts";
export type {
  ColorLabel,
  DecodeSupport,
  Flag,
  FlagSource,
  ImportQueued,
  JobCounts,
  JobEvent,
  OpenProjectInfo,
  Photo,
  PhotoFilter,
  PhotoPage,
  Source,
} from "./types";
