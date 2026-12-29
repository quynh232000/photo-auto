/**
 * @module modules/normalize/components/ceremony-summary
 * Bảng đếm ảnh theo phần lễ của cả buổi chụp: phần nào còn ít ảnh thì báo. Bấm một phần để mở cảnh đầu tiên của nó.
 */
import { useState } from "react";
import { Button, Icon } from "@/core/ui";
import { useCeremonies } from "../hooks/use-ceremony";
import { ceremonyGroups, count } from "../lib/labels";
import { useNormalizeStore } from "../store/normalize.store";
import type { CeremonyCount } from "../types";
import { CeremonyEditor } from "./ceremony-editor";

/** Bảng đếm ảnh theo phần lễ. */
export function CeremonySummary() {
  const ceremonies = useCeremonies();
  const openScene = useNormalizeStore((s) => s.openScene);
  const [editing, setEditing] = useState(false);
  if (ceremonies.isError) {
    return (
      <p role="alert" className="border-b border-neutral-800 px-4 py-4 text-[13px] text-red-300">
        Không đọc được các phần lễ: {ceremonies.error.message}
      </p>
    );
  }
  if (!ceremonies.data) return null;
  const { items, scenes, byPicks } = ceremonies.data;
  const unnamed = scenes.filter((s) => s.ceremonyId === null);
  const started = unnamed.length < scenes.length;
  const firstScene = (id: string) => scenes.find((s) => s.ceremonyId === id)?.sceneId;

  return (
    <section className="flex flex-col gap-3 border-b border-neutral-800 px-4 py-4">
      <div>
        <h2 className="flex items-center justify-between gap-2 text-[15px] font-semibold text-neutral-50">
          Các phần lễ
          <Button variant="ghost" onClick={() => setEditing(true)}>
            Sửa danh sách
          </Button>
        </h2>
        <p className="text-[13px] leading-5 text-neutral-400">
          {started
            ? `Số ảnh ${byPicks ? "Giữ" : "không bị loại"} của từng phần.`
            : "Đặt phần lễ cho từng cảnh ở trên để biết phần nào còn ít ảnh."}
        </p>
      </div>
      {started ? (
        <div className="flex flex-col gap-2.5 text-[13px]">
          {ceremonyGroups(items).map(({ group, items: members }) => (
            <div key={group}>
              {group ? <h3 className="mb-0.5 text-[12px] text-neutral-500">{group}</h3> : null}
              <ul className="-mx-2">
                {members.map((c) => (
                  <CeremonyRow
                    key={c.id}
                    ceremony={c}
                    byPicks={byPicks}
                    sceneId={firstScene(c.id)}
                    onOpen={openScene}
                  />
                ))}
              </ul>
            </div>
          ))}
        </div>
      ) : null}
      {started && unnamed[0] ? (
        <Button onClick={() => openScene(unnamed[0]?.sceneId ?? 0)}>
          Còn {count(unnamed.length)} cảnh chưa đặt
        </Button>
      ) : null}
      {editing ? <CeremonyEditor items={items} onClose={() => setEditing(false)} /> : null}
    </section>
  );
}

/** Thuộc tính của {@link CeremonyRow}. */
interface CeremonyRowProps {
  /** Phần lễ kèm số ảnh. */
  ceremony: CeremonyCount;
  /** Đếm trên ảnh Giữ hay trên mọi ảnh không bị loại. */
  byPicks: boolean;
  /** Cảnh đầu tiên của phần này. */
  sceneId: number | undefined;
  /** Mở một cảnh. */
  onOpen: (sceneId: number) => void;
}

/** Một dòng: tên phần và số ảnh. */
function CeremonyRow({ ceremony, byPicks, sceneId, onOpen }: CeremonyRowProps) {
  const { name, photos, picks, low, min } = ceremony;
  const tone = low ? "text-amber-300" : photos > 0 ? "text-neutral-200" : "text-neutral-500";
  return (
    <li>
      <button
        type="button"
        disabled={sceneId === undefined}
        title={
          low
            ? `Ít hơn ${count(min)} ảnh. Bấm để mở cảnh đầu tiên của phần này.`
            : photos > 0
              ? "Mở cảnh đầu tiên của phần này"
              : "Chưa có cảnh nào"
        }
        onClick={() => sceneId !== undefined && onOpen(sceneId)}
        className={`enabled:hover:bg-bar flex w-full items-center gap-2 rounded-md px-2 py-1 text-left transition-colors ${tone}`}
      >
        <span className="min-w-0 flex-1 truncate">{name}</span>
        {low ? <Icon name="warning" className="h-3.5 w-3.5 shrink-0" /> : null}
        <span className="shrink-0 tabular-nums">
          {photos === 0 ? "Chưa có" : byPicks ? `${count(picks)}/${count(photos)}` : count(photos)}
        </span>
      </button>
    </li>
  );
}
