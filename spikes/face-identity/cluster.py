"""Gom khuôn mặt của cả bộ ảnh thành từng người, và ghi tờ xem nhanh để kiểm bằng mắt.

Gộp dần hai nhóm giống nhau nhất (trung bình mọi cặp) cho tới khi dưới ngưỡng; hai nhóm có mặt trong cùng một ảnh thì
không bao giờ gộp, vì đó là hai người khác nhau. Tờ xem nhanh có mặt người thật: để ngoài repo, xoá sau khi xem.

Chạy: python cluster.py <vector.npz> <model> <ngưỡng> [--min 80] [--sheet <tờ.png>] [--save <nhóm.npy>]
"""
import argparse

import cv2
import numpy as np


def cluster(v, photo, threshold):
    """Số nhóm của từng mặt; nhóm lớn nhất là 0."""
    n = len(v)
    total = v @ v.T  # tổng độ giống giữa hai nhóm
    size = np.ones(n)
    label = np.arange(n)
    banned = photo[:, None] == photo[None]
    alive = np.ones(n, bool)
    mean = np.where(banned, -np.inf, total)
    while True:
        i, j = np.unravel_index(mean.argmax(), mean.shape)
        if mean[i, j] < threshold:
            break
        total[i] += total[j]
        total[:, i] += total[:, j]
        banned[i] |= banned[j]
        banned[:, i] |= banned[:, j]
        size[i] += size[j]
        alive[j] = False
        label[label == j] = i
        mean[j] = mean[:, j] = -np.inf
        row = np.where(banned[i] | ~alive, -np.inf, total[i] / (size[i] * size))
        mean[i] = mean[:, i] = row
    ids, count = np.unique(label, return_counts=True)
    rank = {g: r for r, g in enumerate(ids[np.argsort(-count)])}
    return np.array([rank[g] for g in label])


def main():
    p = argparse.ArgumentParser()
    p.add_argument("vectors"), p.add_argument("model"), p.add_argument("threshold", type=float)
    p.add_argument("--min", type=float, default=80)
    p.add_argument("--turn", type=float, default=9, help="bỏ mặt quay ngang quá mức này")
    p.add_argument("--sheet"), p.add_argument("--save")
    p.add_argument("--rows", type=int, default=14), p.add_argument("--skip", type=int, default=0)
    a = p.parse_args()
    d = np.load(a.vectors)
    keep = np.flatnonzero((d["box"][:, 2] >= a.min) & (d["turn"] <= a.turn))
    label = cluster(d[f"v_{a.model}"][keep], d["photo"][keep], a.threshold)
    count = np.bincount(label)
    print(f"{len(keep)} mặt → {len(count)} nhóm; {(count == 1).sum()} mặt lẻ; lớn nhất {count[:15].tolist()}")
    if a.save:
        np.save(a.save, np.stack([keep, label]))
    if a.sheet:
        rows = []
        for g in range(a.skip, min(a.skip + a.rows, len(count))):
            at = keep[label == g]
            pick = at[np.linspace(0, len(at) - 1, min(18, len(at))).astype(int)]
            row = np.zeros((72, 40 + 18 * 72, 3), np.uint8)
            cv2.putText(row, str(g), (2, 30), 0, 0.6, (255, 255, 255), 1)
            cv2.putText(row, f"x{len(at)}", (2, 55), 0, 0.4, (160, 160, 160), 1)
            for k, i in enumerate(pick):
                row[:, 40 + k * 72 : 112 + k * 72] = cv2.resize(d["chips"][i], (72, 72), interpolation=cv2.INTER_AREA)
            rows.append(row)
        cv2.imwrite(a.sheet, cv2.cvtColor(np.vstack(rows), cv2.COLOR_RGB2BGR))


if __name__ == "__main__":
    main()
