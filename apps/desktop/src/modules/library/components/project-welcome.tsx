/**
 * @module modules/library/components/project-welcome
 * Màn hình khởi đầu khi chưa mở dự án nào: cho phép tạo dự án mới hoặc mở dự án có sẵn.
 */
import { useState } from "react";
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
    <div className="flex h-full items-center justify-center p-6">
      <div className="w-full max-w-md rounded-lg border border-neutral-800 bg-neutral-900/70 p-6">
        <h2 className="text-base font-medium text-neutral-100">Chưa mở dự án nào</h2>
        <p className="mt-1 text-sm text-neutral-400">
          Mỗi dự án lưu catalog SQLite và ảnh cache riêng trong một thư mục. File RAW gốc luôn được
          giữ nguyên, chỉ đọc.
        </p>

        {!creating ? (
          <div className="mt-5 flex flex-col gap-2.5">
            <button
              type="button"
              disabled={busy}
              onClick={() => {
                setError(null);
                setCreating(true);
              }}
              className="rounded bg-neutral-100 px-4 py-2 text-sm font-medium text-neutral-950 hover:bg-white disabled:opacity-50"
            >
              Tạo dự án mới
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={handleOpenExisting}
              className="rounded border border-neutral-700 bg-neutral-800/80 px-4 py-2 text-sm font-medium text-neutral-100 hover:bg-neutral-800 disabled:opacity-50"
            >
              {openMut.isPending ? "Đang mở dự án..." : "Mở dự án có sẵn"}
            </button>
          </div>
        ) : (
          <form onSubmit={handleCreateSubmit} className="mt-5 flex flex-col gap-3">
            <label className="flex flex-col gap-1 text-xs text-neutral-300">
              Tên dự án
              <input
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="Vd. Cưới Minh & Lan"
                className="rounded border border-neutral-700 bg-neutral-950 px-3 py-1.5 text-sm text-neutral-100 outline-none focus:border-neutral-500"
              />
            </label>

            <div className="flex flex-col gap-1 text-xs text-neutral-300">
              <span>Thư mục dự án</span>
              <div className="flex gap-2">
                <input
                  type="text"
                  value={root}
                  onChange={(e) => setRoot(e.target.value)}
                  placeholder="D:\Projects\cuoi-minh-lan"
                  className="flex-1 rounded border border-neutral-700 bg-neutral-950 px-3 py-1.5 text-sm text-neutral-100 outline-none focus:border-neutral-500"
                />
                <button
                  type="button"
                  onClick={handlePickNewFolder}
                  className="rounded border border-neutral-700 bg-neutral-800 px-3 py-1.5 text-xs text-neutral-200 hover:bg-neutral-700"
                >
                  Chọn…
                </button>
              </div>
            </div>

            <div className="mt-1 flex justify-end gap-2">
              <button
                type="button"
                disabled={busy}
                onClick={() => {
                  setCreating(false);
                  setError(null);
                }}
                className="rounded border border-neutral-700 px-3 py-1.5 text-xs text-neutral-300 hover:bg-neutral-800"
              >
                Huỷ
              </button>
              <button
                type="submit"
                disabled={busy}
                className="rounded bg-neutral-100 px-4 py-1.5 text-xs font-medium text-neutral-950 hover:bg-white disabled:opacity-50"
              >
                {createMut.isPending ? "Đang tạo..." : "Tạo & mở"}
              </button>
            </div>
          </form>
        )}

        {error && (
          <p className="mt-4 rounded border border-red-900/70 bg-red-950/50 px-3 py-2 text-xs text-red-300">
            {error}
          </p>
        )}
      </div>
    </div>
  );
}
