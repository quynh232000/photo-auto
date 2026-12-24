/**
 * @module modules/normalize/components/normalize-workspace
 * Component gốc của route `/normalize`: chọn giữa chưa mở dự án, chưa cân lần nào, và duyệt cảnh; giữ
 * bộ vẽ ảnh nhỏ dùng chung cho cả màn.
 */
import { useEffect, useState } from "react";
import { useNavigate } from "react-router";
import { Button, EmptyState } from "@/core/ui";
import { EngineBanner } from "@/modules/engine";
import { loadCreativeLut } from "../api/normalize.api";
import { useBalance } from "../hooks/use-balance";
import { useOpenProject, useOverview, useSceneActions } from "../hooks/use-normalize";
import { TileRenderer } from "../lib/tile-renderer";
import { useNormalizeStore } from "../store/normalize.store";
import type { SceneView } from "../types";
import { NormalizeToolbar } from "./normalize-toolbar";
import { NormalizeWelcome } from "./normalize-welcome";
import { TileRendererContext } from "./photo-tile";
import { SceneReview } from "./scene-review";

/** Màn Cảnh: cân sáng và màu theo cảnh cho cả buổi chụp. */
export function NormalizeWorkspace() {
  const navigate = useNavigate();
  const project = useOpenProject();
  if (project.isPending) return null;
  if (project.isError) {
    return <EmptyState title="Không kết nối được Rust core">{project.error.message}</EmptyState>;
  }
  if (!project.data) {
    return (
      <EmptyState
        icon="scene"
        title="Chưa mở dự án nào"
        action={
          <Button variant="primary" onClick={() => void navigate("/library")}>
            Mở Thư viện
          </Button>
        }
      />
    );
  }
  return <ProjectScenes key={project.data.root} root={project.data.root} />;
}

/**
 * Cảnh đang xem. Id cảnh là id nhỏ nhất trong các ảnh của nó, nên khi cảnh vừa bị chia lại thì cảnh
 * đứng ngay trước theo id chính là nơi chứa các ảnh cũ.
 */
function findCurrent(scenes: readonly SceneView[], sceneId: number | null): SceneView | undefined {
  if (sceneId === null) return scenes[0];
  const before = scenes.filter((s) => s.id <= sceneId);
  return before.length > 0 ? before.reduce((a, b) => (b.id > a.id ? b : a)) : scenes[0];
}

/** Màn Cảnh của một dự án. */
function ProjectScenes({ root }: { root: string }) {
  const [renderer] = useState(() => new TileRenderer(loadCreativeLut));
  useEffect(() => () => renderer.dispose(), [renderer]);
  const enterProject = useNormalizeStore((s) => s.enterProject);
  useEffect(() => enterProject(root), [enterProject, root]);

  const sceneId = useNormalizeStore((s) => s.sceneId);
  const overview = useOverview();
  const actions = useSceneActions();
  const balance = useBalance(root, actions.run);
  // Lần cân vừa xong có thể đã dựng lại những ảnh đo bị mất: ô đang báo thiếu cần thử tải lại.
  useEffect(() => {
    if (!actions.running) renderer.retry();
  }, [renderer, actions.running]);

  if (overview.isPending) return null;
  if (overview.isError) {
    return (
      <EmptyState
        icon="warning"
        title="Không đọc được kết quả cân"
        action={<Button onClick={() => void overview.refetch()}>Thử lại</Button>}
      >
        {overview.error.message}
      </EmptyState>
    );
  }
  const current = findCurrent(overview.data.scenes, sceneId);
  if (!current) return <NormalizeWelcome balance={balance} actions={actions} />;
  return (
    <TileRendererContext value={renderer}>
      <div className="flex h-full flex-col overflow-hidden">
        <NormalizeToolbar overview={overview.data} balance={balance} actions={actions} />
        <EngineBanner>
          Cân lại cũng đưa các cảnh chưa khoá sang nền mới, nên hãy chuyển cả dự án trước khi cân
          lại.
        </EngineBanner>
        <SceneReview overview={overview.data} current={current} actions={actions} />
      </div>
    </TileRendererContext>
  );
}
