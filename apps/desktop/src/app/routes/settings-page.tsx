/**
 * @module app/routes/settings-page
 * Route `/settings`: ghép các khối của module `settings`.
 */
import { Page } from "@/core/ui";
import { AppInfoPanel } from "@/modules/settings";

/** Trang cài đặt. */
export function SettingsPage() {
  return (
    <Page title="Cài đặt">
      <AppInfoPanel />
    </Page>
  );
}
