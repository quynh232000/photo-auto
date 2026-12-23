/**
 * @module app/routes/normalize-page
 * Route `/normalize`: cân sáng và màu theo cảnh (module `normalize`, W3).
 */
import { NormalizeWorkspace } from "@/modules/normalize";

/** Trang cân theo cảnh. */
export function NormalizePage() {
  return <NormalizeWorkspace />;
}
