/**
 * @module app/routes/settings-page
 * Route `/settings`: ghép các khối của module `settings` và lối vào bảng phím tắt.
 */
import { Button, Page, PanelCard } from "@/core/ui";
import { AiPanel, AppInfoPanel, ProjectSettingsPanel } from "@/modules/settings";
import { useShortcutsStore } from "../shortcuts/shortcuts.store";

/** Trang cài đặt. */
export function SettingsPage() {
  const openShortcuts = useShortcutsStore((s) => s.setOpen);
  return (
    <Page title="Cài đặt">
      <ProjectSettingsPanel />
      <AiPanel />
      <PanelCard
        icon="keyboard"
        title="Phím tắt"
        description="Làm nhanh hơn bằng bàn phím khi chọn và chỉnh ảnh."
      >
        <div className="flex flex-wrap items-center justify-between gap-3">
          <span className="text-neutral-300">Bấm ? ở bất kỳ màn nào để mở bảng phím tắt.</span>
          <Button icon="keyboard" onClick={() => openShortcuts(true)}>
            Xem phím tắt
          </Button>
        </div>
      </PanelCard>
      <AppInfoPanel />
    </Page>
  );
}
