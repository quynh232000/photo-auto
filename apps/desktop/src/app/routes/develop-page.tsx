/**
 * @module app/routes/develop-page
 * Route `/develop/:photoId`: mở màn hình Develop cho ảnh có `photoId` tương ứng.
 * Nối nút Xuất của Develop với hộp thoại Xuất (module `export`): hai module không import nhau.
 */
import { Navigate, useParams } from "react-router";
import { DevelopWorkspace } from "@/modules/develop";
import { openExportDialog } from "@/modules/export";

/** Trang chỉnh màu Develop. */
export function DevelopPage() {
  const { photoId } = useParams();
  const id = Number(photoId);
  if (!Number.isInteger(id) || id <= 0) {
    return <Navigate to="/library" replace />;
  }
  return (
    <DevelopWorkspace
      photoId={id}
      onExport={(currentPhotoId, currentFileName) =>
        openExportDialog({ currentPhotoId, currentFileName })
      }
    />
  );
}
