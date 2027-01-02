/**
 * @module modules/develop/lib/live-edit
 * Các ảnh đi cùng ảnh đang mở ở màn Chỉnh màu (thuần hàm): chúng chung dòng Hoàn tác với ảnh đó, và khi bật Chỉnh cùng
 * lúc thì thao tác trên ảnh đang mở được làm lại trên từng ảnh.
 *
 * Kéo thanh trượt gọi tới đây ở mỗi khung hình, mà nhóm có thể có hàng trăm ảnh. Vì vậy thao tác đang làm chỉ được ghi
 * nhớ ({@link Companions.pending}): ảnh nào cần vẽ thì tính riêng ảnh đó ({@link companionNow}), hết thao tác mới tính
 * cho cả nhóm ({@link settle}).
 */
import { type EditRecipe, normalizedTemp } from "@photo-auto/gl-pipeline";
import { deepEqual } from "@/core/lib/deep-equal";
import type { EditPart } from "@/modules/batch-edit";
import { setParts } from "./parts";
import { mired, shiftMired, temperatureOf } from "./temperature";

/** Recipe của nhiều ảnh, theo id ảnh. */
export type Recipes = ReadonlyMap<number, EditRecipe>;

/** Một phép đổi recipe. */
export type Change = (recipe: EditRecipe) => EditRecipe;

/** Một thao tác trên ảnh đang mở kéo theo các ảnh đang chỉnh cùng thế nào. */
export type FollowMode =
  /** Mọi ảnh về cùng một số, vd. Tương phản 20. */
  | "same"
  /**
   * Phơi sáng, Nhiệt độ và Ngả màu đổi thêm cùng một lượng, vì mỗi ảnh đang có số riêng của nó; các số khác như
   * `same`.
   */
  | "shift"
  /** Không kéo theo: việc của riêng ảnh đang mở. */
  | "none";

/** Các ảnh đi cùng ảnh đang mở. */
export interface Companions {
  /** Recipe từng ảnh, chưa gồm thao tác đang làm. */
  readonly recipes: Recipes;
  /** Những ảnh đang chỉnh cùng ảnh đang mở; rỗng khi đang tắt Chỉnh cùng lúc. */
  readonly live: ReadonlySet<number>;
  /** Thao tác đang làm: ảnh đang mở đổi từ recipe nào, và các ảnh ở `live` đổi theo bằng phép nào. */
  readonly pending: { readonly from: EditRecipe; readonly change: Change } | null;
}

/** Không có ảnh nào đi cùng. */
export const ALONE: Companions = { recipes: new Map(), live: new Set(), pending: null };

/**
 * Những phần đổi theo khi chỉnh cùng lúc. Khung cắt, vùng chỉnh riêng, vật đã xoá, mức da từng người và kết quả cân
 * theo cảnh là của riêng từng ảnh.
 */
const LIVE_PARTS: readonly EditPart[] = [
  "exposure",
  "white_balance",
  "tone",
  "color",
  "effects",
  "skin",
];

/** Giới hạn của thanh Phơi sáng (EV) và thanh Ngả màu. */
const EXPOSURE_LIMIT = 4;
const TINT_LIMIT = 100;

const within = (v: number, limit: number) => Math.min(limit, Math.max(-limit, v));

/** Đổi thêm phơi sáng, nhiệt độ và ngả màu đúng bằng lượng mà ảnh đang mở đã đổi từ `before` sang `after`. */
function shiftLight(before: EditRecipe, after: EditRecipe): Change {
  const exposure = after.basic.exposure - before.basic.exposure;
  const tint = after.basic.tint_offset - before.basic.tint_offset;
  const warmth = mired(temperatureOf(after)) - mired(temperatureOf(before));
  return (own) => {
    const basic = { ...own.basic };
    if (exposure !== 0) {
      const moved = within(basic.exposure + exposure, EXPOSURE_LIMIT);
      basic.exposure = Math.round(moved * 1000) / 1000;
    }
    if (tint !== 0) basic.tint_offset = within(basic.tint_offset + tint, TINT_LIMIT);
    if (warmth !== 0) {
      const warmed = shiftMired(temperatureOf(own), warmth);
      basic.temp_offset = Math.round(warmed - normalizedTemp(own));
    }
    return { ...own, basic };
  };
}

/** Phép đổi cho ảnh đi cùng, ứng với việc ảnh đang mở vừa đổi từ `before` sang `after` bằng `updater`. */
function followerChange(
  updater: Change,
  before: EditRecipe,
  after: EditRecipe,
  mode: FollowMode,
): Change {
  const shift = mode === "shift" ? shiftLight(before, after) : null;
  return (own) => {
    const next = setParts(own, updater(own), LIVE_PARTS);
    if (!shift) return next;
    const { exposure, temp_offset, tint_offset } = shift(own).basic;
    return { ...next, basic: { ...next.basic, exposure, temp_offset, tint_offset } };
  };
}

/** Recipe lúc này của một ảnh đi cùng, gồm cả thao tác đang làm; `undefined` khi ảnh không đi cùng. */
export function companionNow(
  { recipes, live, pending }: Companions,
  photoId: number,
): EditRecipe | undefined {
  const recipe = recipes.get(photoId);
  return recipe && pending && live.has(photoId) ? pending.change(recipe) : recipe;
}

/** Tính xong thao tác đang làm cho mọi ảnh. */
export function settle(companions: Companions): Companions {
  if (!companions.pending) return companions;
  const recipes = new Map(companions.recipes);
  for (const id of companions.live) {
    const now = companionNow(companions, id);
    if (now) recipes.set(id, now);
  }
  return { ...companions, recipes, pending: null };
}

/** Một lần ảnh đang mở vừa đổi. */
export interface OpenEdit {
  /** Recipe trước khi đổi. */
  before: EditRecipe;
  /** Recipe sau khi đổi, tức `updater(before)`. */
  after: EditRecipe;
  /** Phép đổi. */
  updater: Change;
  /** Kéo theo các ảnh khác thế nào. */
  mode: FollowMode;
}

/**
 * Cho các ảnh đang chỉnh cùng đổi theo ảnh đang mở.
 *
 * Kéo một thanh trượt là nhiều lần đổi liền nhau, lần sau đặt lại đúng những số mà lần trước vừa đặt: chỉ cần giữ lần
 * cuối, tính từ lúc bắt đầu kéo. Lần nào đổi thêm chỗ khác thì chốt phần trước rồi tính tiếp từ đó.
 */
export function follow(companions: Companions, edit: OpenEdit): Companions {
  const { before, after, updater, mode } = edit;
  if (mode === "none" || companions.live.size === 0) return companions;
  const { pending } = companions;
  const goesOn = pending !== null && deepEqual(updater(pending.from), after);
  const from = goesOn ? pending.from : before;
  return {
    ...(goesOn ? companions : settle(companions)),
    pending: { from, change: followerChange(updater, from, after, mode) },
  };
}
