"""Compare matching checkpoint rows without keeping any IME output text."""
import json
import sys
from pathlib import Path


def load(path):
    rows = [json.loads(x) for x in Path(path).read_text().splitlines()]
    if not rows or any(row["i"] != i for i, row in enumerate(rows[1:])):
        raise ValueError(f"invalid checkpoint: {path}")
    return rows[0], rows[1:]


def metrics(rows):
    n = len(rows)
    if not n:
        return "—", "—", "—"
    hits = sum(x["hit"] for x in rows)
    five = "—" if any(x["top5"] is None for x in rows) else str(sum(x["top5"] for x in rows))
    cer = sum(x["edits"] for x in rows)/sum(x["size"] for x in rows)
    return f"{hits}/{n} ({hits/n:.1%})", five, f"{cer:.2%}"


def report(path_a, path_b):
    (a, left), (b, right) = load(path_a), load(path_b)
    if any(a[k] != b[k] for k in ("dataset", "suite", "protocol")):
        raise ValueError("different datasets or protocols")
    if any(x["group"] != y["group"] for x, y in zip(left, right)):
        raise ValueError("group mismatch")
    lines = ["# Paired IME results", "", f"Input digest `{a['dataset']}`", ""]
    for info, rows in [(a, left), (b, right)]:
        lines.append(f"- {info['engine']} on macOS {info['os']}, {len(rows)} rows, "
                     f"{sum('invalid' in x for x in rows)} invalid, "
                     f"adapter `{info['adapter'][:12]}`")
    lines.extend(["", "| Set | Engine | Top 1 | Top 5 hits | CER |",
                  "|---|---|---:|---:|---:|"])
    counts = ["", "| Set | Both correct | Only " + a["engine"] + " | Only " + b["engine"] + " | Both missed |",
              "|---|---:|---:|---:|---:|"]
    for group in dict.fromkeys(x["group"] for x in left + right):
        pairs = [(x,y) for x,y in zip(left,right)
                 if x["group"] == group and "invalid" not in x and "invalid" not in y]
        outcomes = [sum((x["hit"], y["hit"]) == key for x,y in pairs)
                    for key in [(True,True), (True,False), (False,True), (False,False)]]
        counts.append(f"| {group} | " + " | ".join(map(str, outcomes)) + " |")
        for side, info in enumerate((a,b)):
            cells = metrics([pair[side] for pair in pairs])
            lines.append(f"| {group} | {info['engine']} | " + " | ".join(cells) + " |")
    lines += counts
    lines += ["", "Rows with missing or invalid observations on either side are excluded from both scores.",
              "Native hosts expose only the marked text after one Space. A dash means unavailable.",
              "Process times have different boundaries and are excluded from this comparison."]
    return "\n".join(lines)


if __name__ == "__main__":
    print(report(*sys.argv[1:]))
