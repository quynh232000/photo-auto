/**
 * @module app/routes/settings-page
 * Route `/settings`: ghép các khối của module `settings`.
 */
import { Page } from "@/core/ui";
import { AiPanel, AppInfoPanel, ProjectSettingsPanel } from "@/modules/settings";

/** Trang cài đặt. */
export function SettingsPage() {
  return (
    <Page title="Cài đặt">
      <div className="flex flex-col gap-4">
        <ProjectSettingsPanel />
        <AiPanel />
        <AppInfoPanel />
      </div>
    </Page>
  );
}
