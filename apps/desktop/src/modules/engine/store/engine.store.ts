/**
 * @module modules/engine/store/engine.store
 * Nhớ người dùng đã trả lời lời mời chuyển nền màu hay chưa, dùng chung cho mọi màn đặt dải nhắc. Chỉ nhớ trong
 * phiên: mở lại app thì nhắc lại.
 */
import { create } from "zustand";

/** State của module Nền màu. */
export interface EngineState {
  /** Dự án (thư mục gốc) mà người dùng đã trả lời; `null` = chưa. */
  answeredRoot: string | null;
  /** Không nhắc dự án này nữa. */
  dismiss: (root: string) => void;
  /** Hiện lại dải nhắc. */
  reopen: () => void;
}

/** Store Zustand của module Nền màu. */
export const useEngineStore = create<EngineState>((set) => ({
  answeredRoot: null,
  dismiss: (answeredRoot) => set({ answeredRoot }),
  reopen: () => set({ answeredRoot: null }),
}));
