"""Đo xem vector có tách được người không, chỉ dựa vào đáp án suy ra được từ chính bộ ảnh.

- Khác người: hai mặt trong cùng một ảnh.
- Cùng người: hai tấm chụp cách nhau tối đa GAP giây, mặt ở đúng chỗ cũ (IoU >= 0,5 và là cặp tốt nhất của nhau).

Cặp cùng người ở đây dễ hơn thực tế (gần như cùng góc mặt), nên chỉ dùng để loại model kém. Xem thêm `cluster.py`.

Chạy: python evaluate.py <vector.npz> [bề rộng mặt tối thiểu, px] [mức quay ngang tối đa]
"""
import sys

import numpy as np

GAP = 5


def iou(a, b):
    w = np.minimum(a[:, None, 0] + a[:, None, 2], b[None, :, 0] + b[None, :, 2]) - np.maximum(a[:, None, 0], b[None, :, 0])
    h = np.minimum(a[:, None, 1] + a[:, None, 3], b[None, :, 1] + b[None, :, 3]) - np.maximum(a[:, None, 1], b[None, :, 1])
    inter = np.clip(w, 0, None) * np.clip(h, 0, None)
    return inter / ((a[:, 2] * a[:, 3])[:, None] + (b[:, 2] * b[:, 3])[None] - inter)


def pairs(d, keep):
    same, diff = [], []
    ids = list(dict.fromkeys(d["photo"][keep]))
    at = {p: np.flatnonzero((d["photo"] == p) & keep) for p in ids}
    for i, p in enumerate(ids):
        a = at[p]
        o = iou(d["box"][a], d["box"][a])
        diff += [(a[x], a[y]) for x in range(len(a)) for y in range(x + 1, len(a)) if o[x, y] < 0.2]
        if i + 1 < len(ids):
            b = at[ids[i + 1]]
            if abs(int(d["when"][b[0]]) - int(d["when"][a[0]])) <= GAP:
                o = iou(d["box"][a], d["box"][b])
                same += [(a[x], b[y]) for x, y in zip(*np.where(o >= 0.5)) if o[x].argmax() == y and o[:, y].argmax() == x]
    return np.array(same), np.array(diff)


def main():
    d = np.load(sys.argv[1])
    limit = float(sys.argv[2]) if len(sys.argv) > 2 else 0
    turn = float(sys.argv[3]) if len(sys.argv) > 3 else np.inf
    keep = (d["box"][:, 2] >= limit) & (d["turn"] <= turn)
    same, diff = pairs(d, keep)
    print(f"{keep.sum()} mặt, {len(same)} cặp cùng người, {len(diff)} cặp khác người")
    for key in [k for k in d.files if k.startswith("v_")]:
        v = d[key]
        s = (v[same[:, 0]] * v[same[:, 1]]).sum(1)
        n = (v[diff[:, 0]] * v[diff[:, 1]]).sum(1)
        auc = (s[:, None] > n[None]).mean()
        cells = []
        for far in (0.01, 0.001):
            t = np.quantile(n, 1 - far)
            cells.append(f"nhầm {far:.1%}: ngưỡng {t:.2f}, nhận ra {(s > t).mean():.1%}")
        print(f"{key[2:]:10} AUC {auc:.4f} | cùng {np.median(s):.2f} khác {np.median(n):.2f} | " + " | ".join(cells))


if __name__ == "__main__":
    main()
