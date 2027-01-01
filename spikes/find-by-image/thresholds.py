"""Bảng đánh đổi của nhóm "chắc chắn" theo ngưỡng cố định, trên toàn bộ truy vấn.

Chạy: python thresholds.py <thư mục làm việc> <rows.json>

"Nhầm gần giống" là phép thử khắt khe nhất: bỏ ảnh đúng và chỉ xét điểm, không xét cách biệt với tấm thứ hai.
"""
import json
import sys

sys.stdout.reconfigure(encoding="utf-8")
D = json.load(open(f"{sys.argv[1]}/{sys.argv[2]}"))
PHONE = len(D["kinds"]) - 1
for m in ("sift", "ecc"):
    for title, rows in (
        ("mọi kiểu trừ chụp lại màn hình", [r for r in D["rows"] if r["kind"] != PHONE]),
        ("chụp lại màn hình bằng máy khác", [r for r in D["rows"] if r["kind"] == PHONE]),
    ):
        print(f"\n### {m}, {title} ({len(rows)} truy vấn)")
        print("| Điểm ≥ | đúng | nhầm | nhầm gần giống, số truy vấn | trên số ảnh gốc khác nhau |\n|---|---|---|---|---|")
        for T in (0.5, 0.7, 0.75, 0.8, 0.84, 0.86, 0.88, 0.9):
            good = bad = 0
            ghosts = []
            for r in rows:
                s = sorted(((a[0], j) for a, j in zip(r[m], r["cand"])), reverse=True)
                if s[0][0] >= T and s[0][0] - s[1][0] >= 0.05:
                    good += s[0][1] == r["photo"]
                    bad += s[0][1] != r["photo"]
                wrong = [x for x in s if x[1] != r["photo"]]
                if wrong[0][0] >= T:
                    ghosts.append(r["photo"])
            print(f"| {T:.2f} | {good / len(rows):.1%} | {bad} | {len(ghosts)} | {len(set(ghosts))} |")
