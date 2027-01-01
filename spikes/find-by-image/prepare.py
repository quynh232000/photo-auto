"""Chuẩn bị dữ liệu đo: đọc dự án (chỉ đọc), dựng lại ảnh từ RAW bằng bộ màu khác, ghi vào thư mục làm việc ngoài repo.

Chạy: python prepare.py <thư mục dự án> <thư mục làm việc ngoài repo>
"""
import os
import sqlite3
import sys
from multiprocessing import Pool

import cv2
import numpy as np
import rawpy

EMBED = "mobilenetv3-large@ra-in1k-gap"
LIB_EDGE = 720  # cạnh dài ảnh thư viện khi căn khớp (px)
ALT_EDGE = 1600  # cạnh dài ảnh dựng lại từ RAW (px)


def fit(img, edge):
    """Thu ảnh cho cạnh dài bằng `edge` (px); không phóng to."""
    s = edge / max(img.shape[:2])
    return img if s >= 1 else cv2.resize(img, None, fx=s, fy=s, interpolation=cv2.INTER_AREA)


def render(job):
    """Dựng một ảnh từ RAW: WB, phơi sáng, đường cong và độ rực ngẫu nhiên theo từng ảnh (studio chỉnh màu)."""
    i, path, out = job
    cv2.setNumThreads(1)
    if os.path.exists(out):
        return
    rng = np.random.default_rng(1000 + i)
    with rawpy.imread(path) as raw:
        wb = np.array(raw.camera_whitebalance)
        wb = wb * [rng.uniform(0.9, 1.15), 1, rng.uniform(0.88, 1.12), 1]
        rgb = raw.postprocess(half_size=True, user_wb=list(wb), no_auto_bright=True, gamma=(1, 1), output_bps=16)
    x = fit(rgb, ALT_EDGE).astype(np.float32) / 65535
    # Đưa độ sáng trung vị về mức nhìn được, rồi lệch ngẫu nhiên ±0,5 EV.
    x *= np.clip(0.16 / max(np.median(x), 1e-4), 0.5, 12) * 2 ** rng.uniform(-0.5, 0.5)
    x = 1 - np.exp(-1.6 * x)
    x = np.clip(x, 0, 1) ** (1 / 2.2)
    k = rng.uniform(2, 6)  # tương phản chữ S
    x = (1 / (1 + np.exp(-k * (x - 0.5))) - 1 / (1 + np.exp(k / 2))) / (1 - 2 / (1 + np.exp(k / 2)))
    x = x * (1 - (f := rng.uniform(0, 0.08))) + f  # nhấc vùng đen kiểu film
    gray = x.mean(2, keepdims=True)
    x = np.clip(gray + (x - gray) * rng.uniform(0.7, 1.35), 0, 1)
    cv2.imwrite(out, (x[:, :, ::-1] * 255).astype(np.uint8), [cv2.IMWRITE_JPEG_QUALITY, 96])


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    project, work = sys.argv[1:3]
    os.makedirs(f"{work}/alt", exist_ok=True)
    db = sqlite3.connect(f"file:{project}/catalog.db?mode=ro", uri=True)
    rows = db.execute(
        "SELECT p.source_path, p.file_hash, a.data FROM photo p JOIN analysis a ON a.photo_id = p.id"
        " WHERE a.kind = 'embedding' AND a.model_ref = ? ORDER BY p.capture_time, p.id",
        (EMBED,),
    ).fetchall()
    emb = np.stack([np.frombuffer(r[2], "<f2").astype(np.float32) for r in rows])
    gray = np.zeros((len(rows), LIB_EDGE, LIB_EDGE), np.uint8)
    size = np.zeros((len(rows), 2), int)
    for i, (_, digest, _) in enumerate(rows):
        g = fit(cv2.imread(f"{project}/cache/previews/{digest}.jpg", cv2.IMREAD_GRAYSCALE), LIB_EDGE)
        gray[i, : g.shape[0], : g.shape[1]] = g
        size[i] = g.shape
    np.save(f"{work}/gray.npy", gray)
    previews = [f"{project}/cache/previews/{r[1]}.jpg" for r in rows]
    np.savez(f"{work}/lib.npz", emb=emb, size=size, previews=previews)
    with Pool(4) as pool:
        pool.map(render, [(i, r[0], f"{work}/alt/{i}.jpg") for i, r in enumerate(rows)], chunksize=4)
    print(len(rows), "ảnh")


if __name__ == "__main__":
    main()
