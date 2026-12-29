/**
 * @module modules/normalize/components/ceremony-picker
 * Ô chọn phần lễ của cảnh đang xem (Vu quy, Rước dâu…). Chọn là ghi ngay cho mọi ảnh trong cảnh.
 */
import { Button } from "@/core/ui";
import { useAssignCeremony, useCeremonies } from "../hooks/use-ceremony";
import { ceremonyGroups, count } from "../lib/labels";

/** Thuộc tính của {@link CeremonyPicker}. */
export interface CeremonyPickerProps {
  /** Cảnh đang xem. */
  sceneId: number;
}

/** Ô chọn phần lễ của một cảnh. */
export function CeremonyPicker({ sceneId }: CeremonyPickerProps) {
  const ceremonies = useCeremonies();
  const assign = useAssignCeremony();
  if (!ceremonies.data) return null;
  const { items, scenes } = ceremonies.data;
  const saved = scenes.find((s) => s.sceneId === sceneId);
  // Hiện ngay lựa chọn vừa bấm trong lúc chờ ghi.
  const pending = assign.isPending && assign.variables.sceneId === sceneId;
  const value = pending ? assign.variables.ceremonyId : (saved?.ceremonyId ?? null);
  const others = !pending && value !== null ? (saved?.others ?? 0) : 0;
  const failed = assign.error && assign.variables.sceneId === sceneId ? assign.error.message : null;
  const set = (ceremonyId: string | null) => assign.mutate({ sceneId, ceremonyId });

  return (
    <div className="flex flex-col gap-1.5">
      <label className="flex items-center gap-2 text-[13px] text-neutral-300">
        <span className="shrink-0">Phần lễ</span>
        <select
          value={value ?? ""}
          onChange={(e) => {
            set(e.target.value || null);
            // Trả phím mũi tên lại cho việc chuyển cảnh.
            e.target.blur();
          }}
          className="bg-well h-8 min-w-0 flex-1 rounded-md border border-neutral-700/70 px-2 text-[13px] text-neutral-200 outline-none focus:border-neutral-500"
        >
          <option value="">Chưa đặt</option>
          {ceremonyGroups(items).map(({ group, items: members }) => {
            const options = members.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ));
            return group ? (
              <optgroup key={group} label={group}>
                {options}
              </optgroup>
            ) : (
              options
            );
          })}
        </select>
      </label>
      {others > 0 ? (
        <p className="flex items-center justify-between gap-2 text-[12px] leading-4 text-amber-200">
          {count(others)} ảnh trong cảnh chưa thuộc phần này.
          <Button variant="ghost" onClick={() => set(value)}>
            Đặt cho cả cảnh
          </Button>
        </p>
      ) : null}
      {failed ? (
        <p role="alert" className="text-[12px] leading-4 text-red-300">
          {failed}
        </p>
      ) : null}
    </div>
  );
}
