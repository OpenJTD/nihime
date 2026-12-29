"""Local, resumable paired Japanese conversion benchmark. Run at the repo root."""
import argparse
import collections
import hashlib
import json
import math
from pathlib import Path
import platform
import re
import select
import statistics
import subprocess

OUT = Path("target/ime-bench")
HOST = OUT / "IMEBench.app/Contents/MacOS/host"
NIHIME = Path("target/debug/examples/bench")
APPLE = "com.apple.inputmethod.Kotoeri.RomajiTyping.Japanese"
AJ = "e9eb668fd6aa14b1e26436f429b5550108af0a1dfd443b8cea0bcb3ab3028fca"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def roman_table():
    mapping = json.loads(Path("target/nihime-ime/romaji.json").read_text())["mapping"]
    table = {}
    for key, kana in sorted(mapping.items(), key=lambda pair: (len(pair[0]), pair[0])):
        if re.fullmatch("[a-z'.,/\\[\\]-]+", key) and kana:
            table.setdefault(kana, key)
    table.update({"ん": "n'", "し": "shi", "ち": "chi", "つ": "tsu", "じ": "ji",
                  "っ": "xtsu", "しゃ": "sha", "しゅ": "shu", "しょ": "sho"})
    return table


def roman(y, table):
    keys = ""
    while y:
        for k in range(min(2, len(y)), 0, -1):
            if y[:k] in table:
                keys += table[y[:k]]
                y = y[k:]
                break
        else:
            return None
    return keys if 0 < len(keys) <= 96 else None


def items(suite):
    if suite in ("local", "all"):
        for row in Path("docs/ime/bench/cases.txt").read_text().splitlines():
            y, l, r, g = row.split("|")
            yield ("pairs" if l or r else "sentence", y, l, r, [g])
    if suite in ("aj", "all"):
        data = (OUT / "bench.json").read_bytes()
        if digest(data) != AJ:
            raise ValueError("AJIMEE input hash mismatch")
        for x in json.loads(data):
            y = "".join(chr(ord(c)-96) if "ァ" <= c <= "ヶ" else c for c in x["input"])
            yield ("aj", y, x["context_text"], "", x["expected_output"])
    if suite == "anthy":
        files = sorted(Path("target/ime-source/default-model/anthy-corpus").glob("corpus.*.txt"))
        if not files:
            raise ValueError("Prepare Akaza first")
        seen = set()
        for path in files:
            for row in path.read_text().splitlines():
                if not row.startswith("|") or "| |" not in row:
                    continue
                a, b = row.split("| |", 1)
                y, g = a.replace("|", ""), b.replace("|", "")
                if y and g and (y, g) not in seen:
                    seen.add((y, g))
                    yield ("anthy", y, "", "", [g])


def dataset(suite):
    table = roman_table()
    rows, excluded = [], collections.Counter()
    for group, y, left, right, gold in items(suite):
        keys = roman(y, table)
        if not keys or any(c in left+right for c in "\t\r\n"):
            excluded[group] += 1
            continue
        rows.append((group, y, left, right, gold, keys))
    if not rows:
        raise ValueError("empty dataset")
    return rows, excluded


def distance(a, b):
    prev = list(range(len(b)+1))
    for i, x in enumerate(a, 1):
        cur = [i]
        for j, y in enumerate(b, 1):
            cur.append(min(cur[-1]+1, prev[j]+1, prev[j-1]+(x != y)))
        prev = cur
    return prev[-1]


def score(row, response, native):
    group, y, _, _, gold, _ = row
    words = response["candidates"]
    err = response["failure"]
    if not native and response["reading"] != y:
        err = "reading"
    if not words or err in ("Akaza", "reading"):
        return dict(group=group, invalid=err or "empty")
    d, size = min((distance(words[0], g), len(g)) for g in gold)
    return dict(group=group, hit=words[0] in gold, edits=d, size=size,
                top5=None if native else any(w in gold for w in words[:5]),
                us=response["us"], first=response.get("first_us"),
                neural=response.get("neural"), failure=err)


def summary(results):
    valid = [x for x in results if "invalid" not in x]
    if not valid:
        return f"0/{len(results)} valid"
    n = len(valid)
    top = sum(x["hit"] for x in valid)
    five = "n/a" if valid[0]["top5"] is None else str(sum(x["top5"] for x in valid))
    cer = sum(x["edits"] for x in valid)/sum(x["size"] for x in valid)
    us = sorted(x["us"] for x in valid)
    return (f"{n}/{len(results)} valid, top1 {top}/{n} ({top/n:.1%}), top5 {five}, "
            f"CER {cer:.2%}, p50/p95 {statistics.median(us)/1000:.1f}/{us[math.ceil(.95*n)-1]/1000:.1f} ms")


def read_log(path, meta):
    if not path.exists():
        return []
    lines = path.read_text().splitlines()
    if not lines or json.loads(lines[0]) != meta:
        raise ValueError("different run parameters, use a new label")
    results = [json.loads(x) for x in lines[1:]]
    if any(r["i"] != i for i, r in enumerate(results)):
        raise ValueError("broken checkpoint order")
    return results


def run(cmd, rows, start, stop, log, native):
    proc = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    try:
        for i in range(start, stop):
            _, _, left, right, _, keys = rows[i]
            proc.stdin.write(f"{keys}\t{left}\t{right}\n".encode())
            proc.stdin.flush()
            if not select.select([proc.stdout], [], [], 30)[0]:
                raise TimeoutError(f"item {i}")
            data = proc.stdout.readline()
            if not data:
                raise RuntimeError(f"adapter stopped at {i}, resume with the same command")
            result = score(rows[i], json.loads(data), native)
            print(json.dumps(dict(i=i, **result)), file=log, flush=True)
            if (i+1) % 25 == 0:
                print(f"{i+1}/{stop}", flush=True)
    finally:
        proc.stdin.close()
        try:
            proc.wait(timeout=6)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
            raise
    if proc.returncode:
        raise RuntimeError(f"adapter exited {proc.returncode}")


def main():
    p = argparse.ArgumentParser()
    p.add_argument("engine", choices=["nihime", "macos", "atok", "google", "inventory"])
    p.add_argument("--source")
    p.add_argument("--suite", choices=["local", "aj", "all", "anthy"], default="local")
    p.add_argument("--limit", type=int, default=40)
    p.add_argument("--label", default="baseline")
    a = p.parse_args()
    if not re.fullmatch(r"[a-zA-Z0-9_-]+", a.label) or not 1 <= a.limit <= 10000:
        p.error("invalid label or limit")
    rows, excluded = dataset(a.suite)
    print(f"{len(rows)} eligible, excluded {dict(excluded)}", flush=True)
    if a.engine == "inventory":
        return
    native = a.engine != "nihime"
    source = APPLE if a.engine == "macos" else a.source
    if a.engine in ("atok","google") and (not source or a.engine not in source.lower()):
        p.error("select the installed product with --source")
    cmd = [str(HOST), source] if native else [str(NIHIME)]
    meta = dict(engine=a.engine, source=source, os=platform.mac_ver()[0],
                adapter=digest(Path(cmd[0]).read_bytes()), suite=a.suite,
                dataset=digest(json.dumps(rows).encode()), protocol=1)
    path = OUT / f"{a.suite}-{a.engine}-{a.label}.jsonl"
    results = read_log(path, meta)
    stop = min(len(rows), a.limit)
    if len(results) < stop:
        with path.open("a" if path.exists() else "x") as log:
            if log.tell() == 0:
                print(json.dumps(meta), file=log, flush=True)
            run(cmd, rows, len(results), stop, log, native)
        results = read_log(path, meta)
    for group in dict.fromkeys(r["group"] for r in results):
        print(group, summary([r for r in results if r["group"] == group]))
    print(path)


if __name__ == "__main__":
    main()
