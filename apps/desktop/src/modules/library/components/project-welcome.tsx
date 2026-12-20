/**
 * @module modules/library/components/project-welcome
 * Màn hình khởi đầu khi chưa mở dự án nào: cho phép tạo dự án mới hoặc mở dự án có sẵn.
 */
import { useState } from "react";
import { Button, Icon } from "@/core/ui";
import { pickFolder } from "../api/library.api";
import { useCreateProject, useOpenProject } from "../hooks/use-library";

/** Màn hình tạo hoặc mở dự án (catalog). */
export function ProjectWelcome() {
  const [creating, setCreating] = useState(false);
  const [name, setName] = useState("");
  const [root, setRoot] = useState("");
  const [error, setError] = useState<string | null>(null);

  const createMut = useCreateProject();
  const openMut = useOpenProject();

  const handleOpenExisting = async () => {
    setError(null);
    try {
      const folder = await pickFolder("Chọn thư mục dự án (chứa catalog.db)");
      if (!folder) return;
      await openMut.mutateAsync(folder);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  const handlePickNewFolder = async () => {
    setError(null);
    try {
      const folder = await pickFolder("Chọn thư mục lưu dự án mới");
      if (!folder) return;
      setRoot(folder);
      if (!name.trim()) {
        const parts = folder.split(/[\\/]/).filter(Boolean);
        const last = parts[parts.length - 1];
        if (last) setName(last);
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  const handleCreateSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);
    if (!root.trim() || !name.trim()) {
      setError("Vui lòng nhập tên dự án và chọn thư mục lưu.");
      return;
    }
    try {
      await createMut.mutateAsync({ root: root.trim(), name: name.trim() });
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const busy = createMut.isPending || openMut.isPending;

  return (
    <div className="flex h-full items-center justify-center overflow-auto p-6">
      <div className="w-full max-w-[560px]">
        <h1 className="text-[28px] leading-tight font-semibold text-neutral-50">
          Bắt đầu một buổi chụp
        </h1>
        <p className="mt-2 max-w-md text-[15px] leading-6 text-neutral-400">
          Mỗi dự án là một thư mục riêng. Ảnh gốc chỉ được đọc, không bị di chuyển hay sửa.
        </p>

        {creating ? (
          <form
            onSubmit={handleCreateSubmit}
            className="bg-panel mt-7 flex flex-col gap-4 rounded-xl p-5"
          >
            <label className="flex flex-col gap-1.5 text-[13px] text-neutral-300">
              Tên dự án
              <input
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="Cưới Minh & Lan"
                className={FIELD}
              />
            </label>
            <div className="flex flex-col gap-1.5 text-[13px] text-neutral-300">
              <label htmlFor="project-root">Thư mục lưu dự án</label>
              <div className="flex gap-2">
                <input
                  id="project-root"
                  type="text"
                  value={root}
                  onChange={(e) => setRoot(e.target.value)}
                  placeholder="D:\Projects\cuoi-minh-lan"
                  className={`${FIELD} min-w-0 flex-1`}
                />
                <Button icon="folder" className="h-9" onClick={handlePickNewFolder}>
                  Chọn
                </Button>
              </div>
            </div>
            <div className="mt-1 flex justify-end gap-2">
              <Button
                variant="ghost"
                disabled={busy}
                onClick={() => {
                  setCreating(false);
                  setError(null);
                }}
              >
                Huỷ
              </Button>
              <Button type="submit" variant="primary" disabled={busy}>
                {createMut.isPending ? "Đang tạo…" : "Tạo dự án"}
              </Button>
            </div>
          </form>
        ) : (
          <div className="mt-7 grid gap-3 sm:grid-cols-2">
            <button
              type="button"
              disabled={busy}
              onClick={() => {
                setError(null);
                setCreating(true);
              }}
              className="bg-lamp-400 hover:bg-lamp-300 flex flex-col items-start gap-8 rounded-xl p-5 text-left text-neutral-950 transition-colors disabled:opacity-50"
            >
              <Icon name="folderPlus" className="h-7 w-7" />
              <span>
                <span className="block text-base font-semibold">Tạo dự án mới</span>
                <span className="mt-0.5 block text-[13px]">Đặt tên và chọn nơi lưu</span>
              </span>
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={handleOpenExisting}
              className="bg-raised flex flex-col items-start gap-8 rounded-xl p-5 text-left text-neutral-100 transition-colors hover:bg-neutral-700 disabled:opacity-50"
            >
              <Icon name="folder" className="text-lamp-400 h-7 w-7" />
              <span>
                <span className="block text-base font-semibold">
                  {openMut.isPending ? "Đang mở…" : "Mở dự án có sẵn"}
                </span>
                <span className="mt-0.5 block text-[13px] text-neutral-400">
                  Chọn thư mục dự án đã tạo
                </span>
              </span>
            </button>
          </div>
        )}

        {error ? (
          <p
            role="alert"
            className="mt-4 rounded-md bg-red-950/60 px-3 py-2 text-[13px] text-red-300"
          >
            {error}
          </p>
        ) : null}
      </div>
    </div>
  );
}

const FIELD =
  "h-9 rounded-md border border-neutral-700 bg-well px-3 text-sm text-neutral-100 outline-none placeholder:text-neutral-600 focus:border-lamp-500";
