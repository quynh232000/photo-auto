"""Đúng cách dùng thật: gom người từ mặt rõ, rồi gán các mặt khó (quay ngang, nhỏ) cho người gần nhất.

Mỗi ảnh một người chỉ nhận tối đa một mặt. In số mặt theo từng người và ghi tờ xem để đếm lỗi bằng mắt: mặt rõ trước,
sau vạch trắng là mặt khó, giống nhất đứng trước. Tờ xem có mặt người thật: để ngoài repo, xoá sau khi xem.

Chạy: python assign.py <vector.npz> <model> <ngưỡng gom> <ngưỡng gán> <tờ.png> [số người]
"""
import sys

import cv2
import numpy as np

from cluster import cluster

EASY_TURN, EASY_WIDTH, HARD_WIDTH = 0.35, 80, 50


def main():
    d = np.load(sys.argv[1])
    v, photo = d[f"v_{sys.argv[2]}"], d["photo"]
    join, near, people = float(sys.argv[3]), float(sys.argv[4]), int(sys.argv[6]) if len(sys.argv) > 6 else 4
    easy = (d["turn"] <= EASY_TURN) & (d["box"][:, 2] >= EASY_WIDTH)
    known = np.flatnonzero(easy)
    label = cluster(v[known], photo[known], join)
    count = np.bincount(label)
    groups = np.flatnonzero(count >= 3)
    center = np.stack([v[known[label == g]].mean(0) for g in groups])
    center /= np.linalg.norm(center, axis=1, keepdims=True)
    hard = np.flatnonzero(~easy & (d["box"][:, 2] >= HARD_WIDTH))
    score = v[hard] @ center.T
    taken = {(photo[i], g) for i, g in zip(known, label)}
    given = {g: [] for g in groups}
    left = set(range(len(hard)))
    for flat in np.argsort(-score, axis=None):
        h, k = np.unravel_index(flat, score.shape)
        if score[h, k] < near:
            break
        if h in left and (photo[hard[h]], groups[k]) not in taken:
            left.discard(h), taken.add((photo[hard[h]], groups[k])), given[groups[k]].append(hard[h])
    print(f"{len(known)} mặt rõ → {len(groups)} người có từ 3 ảnh; {len(hard)} mặt khó, gán được {len(hard) - len(left)}")
    tiles = []
    for g in groups[:people]:
        print(f"người {g}: {count[g]} mặt rõ + {len(given[g])} mặt khó")
        line = np.full((44, 44, 3), 255, np.uint8)
        cells = [cv2.resize(d["chips"][i], (44, 44), interpolation=cv2.INTER_AREA) for i in known[label == g]]
        cells += [line] + [cv2.resize(d["chips"][i], (44, 44), interpolation=cv2.INTER_AREA) for i in given[g]]
        cells += [np.zeros((44, 44, 3), np.uint8)] * (-len(cells) % 32 + 32)
        tiles += [np.hstack(cells[k : k + 32]) for k in range(0, len(cells), 32)]
    cv2.imwrite(sys.argv[5], cv2.cvtColor(np.vstack(tiles), cv2.COLOR_RGB2BGR))


main()
