"""Ghi ảnh khách gửi giả lập ra file, và chép phần dự án cần để thử bản Rust (test `simulated_client_photos`).

Chạy sau prepare.py: python dump.py <dự án> <thư mục làm việc> [--step 4]

Ra `<thư mục làm việc>/sent/<mã băm ảnh gốc>_<kiểu>.jpg` và `<thư mục làm việc>/project/` (catalog, ảnh nhỏ, ảnh xem
trước). Dự án gốc chỉ được đọc.
"""
import argparse
import os
import shutil
import sqlite3
from pathlib import Path

import cv2
import numpy as np

from measure import KINDS


def main():
    p = argparse.ArgumentParser()
    p.add_argument("project")
    p.add_argument("work")
    p.add_argument("--step", type=int, default=4)
    a = p.parse_args()
    copy = f"{a.work}/project"
    os.makedirs(f"{a.work}/sent", exist_ok=True)
    os.makedirs(copy, exist_ok=True)
    src = sqlite3.connect(f"file:{a.project}/catalog.db?mode=ro", uri=True)
    dst = sqlite3.connect(f"{copy}/catalog.db")
    src.backup(dst)
    dst.close()
    for bucket in ("thumbs", "previews"):
        shutil.copytree(f"{a.project}/cache/{bucket}", f"{copy}/cache/{bucket}", dirs_exist_ok=True)
    previews = np.load(f"{a.work}/lib.npz")["previews"]
    for i in range(0, len(previews), a.step):
        for kind, (_, alt, make) in enumerate(KINDS):
            rng = np.random.default_rng(i * 100 + kind)
            img = cv2.imread(f"{a.work}/alt/{i}.jpg" if alt else str(previews[i]))[:, :, ::-1].copy()
            out = f"{a.work}/sent/{Path(str(previews[i])).stem}_{kind:02}.jpg"
            cv2.imwrite(out, make(img, rng)[:, :, ::-1], [cv2.IMWRITE_JPEG_QUALITY, 97])


if __name__ == "__main__":
    main()
