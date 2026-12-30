"""Replay the four pinned openings through the same ordered conversion events."""
import argparse
from collections import Counter
from dataclasses import dataclass
import fcntl
import json
import os
from pathlib import Path
import platform
import re
import select
import subprocess
from tempfile import TemporaryDirectory
from time import monotonic

from bench import APPLE, HOST, OUT, digest, read_log
from writing import BOOKS, LENGTH, reverse_skk, stream

LIMIT = 10
SIZE = 1250
PROTOCOL = "chronological-v1"
MANUSCRIPT = Path("target/debug/examples/manuscript")
POLICIES = ("base", "document", "confirmed", "both", "personal_confirmed", "ruby", "merged", "full")


@dataclass(frozen=True)
class Event:
    book: str
    prefix: str
    keys: str
    reading: str
    gold: str
    annotated: bool
    previous: int


def events():
    known = reverse_skk()
    rows = []
    for book in BOOKS:
        counts = Counter()
        last = ""
        for prefix, keys, y, gold, ruby in stream(book, known, LENGTH):
            if not prefix.startswith(last) or len(prefix) + len(gold) > LENGTH:
                raise ValueError("non-chronological inputs")
            rows.append(Event(book, prefix, keys, y, gold, ruby, counts[y, gold]))
            counts[y, gold] += 1
            last = prefix + gold
    if len(rows) != SIZE:
        raise ValueError("unexpected number of eligible events")
    return rows


def manifest(rows):
    raw = json.dumps([vars(r) for r in rows], ensure_ascii=False, separators=(",", ":"))
    return dict(protocol=PROTOCOL, dataset=digest(raw.encode()), size=len(rows),
                max_choices=LIMIT, os=platform.mac_ver()[0])


def path_for(folder, label, engine):
    if not re.fullmatch(r"[a-zA-Z0-9_-]+", label):
        raise ValueError("invalid label")
    return folder / f"continuous-{label}-{engine}.jsonl"


def index_row(i, r):
    return dict(i=i, book=r.book, pos=len(r.prefix), annotated=r.annotated, previous=r.previous)


def check_position(row, i, event):
    if any(row[k] != v for k, v in index_row(i, event).items()):
        raise ValueError(f"wrong event {i} in checkpoint")


def validate_apple(result, i, confirm):
    rank, seen = result["rank"], result["seen"]
    # A journalled exact match survives a failed Return check. Never infer a
    # commit from the rank or use an uncertain event as training evidence.
    if confirm and result["commit"] is None:
        if (result["i"] != i or result.get("unverified") is not True
                or type(rank) is not int or not 1 <= rank <= LIMIT
                or type(seen) is not int or not 1 <= seen <= rank
                or result["pre"] not in ("reading", "otherKana", "converted", "unknown")):
            raise ValueError(f"invalid unresolved confirmation at {i}")
        return
    if confirm and (type(result.get("returns")) is not int
                    or result["returns"] not in ((1, 2) if rank else (0,))):
        raise ValueError(f"invalid Return count at {i}")
    if (result["i"] != i or type(rank) is not int or not 0 <= rank <= (LIMIT if confirm else 1)
            or result["commit"] is not (confirm and rank > 0)
            or type(seen) is not int or not 1 <= seen <= (rank or (LIMIT if confirm else 1))
            or result["pre"] not in ("reading", "otherKana", "converted")):
        raise ValueError(f"invalid Apple result at {i}")


def receive(proc, i):
    if not select.select([proc.stdout], [], [], 20)[0]:
        raise TimeoutError(f"Apple host timeout at {i}")
    line = proc.stdout.readline(4096)
    if not line:
        raise RuntimeError(f"Apple host stopped at {i}. Check focus and restore status.")
    return json.loads(line)


def flush(f, record):
    print(json.dumps(record, separators=(",", ":")), file=f, flush=True)
    os.fsync(f.fileno())


def apple_step(proc, log, pending, i, event, confirm):
    request = dict(i=i, keys=event.keys, reading=event.reading, prefix=event.prefix, gold=event.gold)
    proc.stdin.write((json.dumps(request, ensure_ascii=False) + "\n").encode())
    proc.stdin.flush()
    reply = receive(proc, i)
    ready = "ready" in reply
    if ready:
        rank = reply["rank"]
        if (not confirm or reply["ready"] != i or type(rank) is not int or not 1 <= rank <= LIMIT
                or type(reply.get("seen")) is not int or not 1 <= reply["seen"] <= rank
                or reply.get("pre") not in ("reading", "otherKana", "converted")):
            raise ValueError("unexpected confirmation request")
        observation = {k: reply[k] for k in ("rank", "seen", "pre")}
        # Never repeat Return across a crash with an uncertain outcome.
        with pending.open("x") as journal:
            flush(journal, dict(i=i, **observation))
        proc.stdin.write(f"return {i}\n".encode())
        proc.stdin.flush()
        reply = receive(proc, i)
        if any(reply[k] != v for k, v in observation.items()):
            raise ValueError("changed candidate during confirmation")
    validate_apple(reply, i, confirm)
    if ready != reply["commit"]:
        raise ValueError("missing confirmation handshake")
    row = index_row(i, event)
    row.update({k: reply[k] for k in ("rank", "commit", "seen", "pre")})
    if confirm:
        row["returns"] = reply["returns"]
    flush(log, row)
    if ready:
        pending.unlink()
    return row


def apple_batch(host, rows, results, stop, log, pending, confirm):
    mode = "--writing-confirm" if confirm else "--writing"
    t = monotonic()
    proc = subprocess.Popen([host, APPLE, mode], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    try:
        for i in range(len(results), stop):
            results.append(apple_step(proc, log, pending, i, rows[i], confirm))
            if (i + 1) % 50 == 0 or i + 1 == stop:
                print(f"{i+1}/{stop} first={sum(r['rank']==1 for r in results)} "
                      f"entered={sum(r['commit'] is True for r in results)} elapsed={monotonic()-t:.0f}s",
                      flush=True)
    finally:
        proc.stdin.close()
        try:
            proc.wait(timeout=8)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait()
            raise
        finally:
            proc.stdout.close()
    if proc.returncode:
        raise RuntimeError(f"Apple host exited {proc.returncode}")


def apple(args, rows):
    confirm = args.engine == "apple-confirm"
    stop = min(len(rows), args.limit)
    path = path_for(args.folder, args.label, args.engine)
    pending = path.with_suffix(".pending")
    meta = dict(manifest(rows), source=APPLE, adapter=digest(args.host.read_bytes()),
                engine=args.engine)
    if confirm:
        if not args.commit_correct:
            raise ValueError("actual personal IME confirmations require --commit-correct")
        base = path_for(args.folder, args.label, "apple-probe")
        probe_hash = digest(args.probe_host.read_bytes()) if args.probe_host else meta["adapter"]
        before = read_log(base, dict(meta, engine="apple-probe", adapter=probe_hash))
        meta["probe_adapter"] = probe_hash
        if len(before) != len(rows):
            raise ValueError("finish the no-Return baseline before confirming anything")
        for i, observation in enumerate(before):
            check_position(observation, i, rows[i])
            validate_apple(observation, i, False)
    with path.open("a+") as log:
        fcntl.flock(log, fcntl.LOCK_EX | fcntl.LOCK_NB)
        if log.tell() == 0:
            flush(log, meta)
        results = read_log(path, meta)
        if len(results) > len(rows):
            raise ValueError("checkpoint longer than input")
        for i, row in enumerate(results):
            check_position(row, i, rows[i])
            validate_apple(row, i, confirm)
        if pending.exists():
            marker = json.loads(pending.read_text())
            if (not results or marker["i"] != len(results) - 1
                    or not results[-1]["commit"] or marker["rank"] != results[-1]["rank"]):
                raise ValueError(f"unresolved Return at {marker['i']}, inspect {pending} before resuming")
            pending.unlink()
        if stop > len(results):
            apple_batch(args.host, rows, results, stop, log, pending, confirm)
        print(path, len(results), "preedit", dict(Counter(r["pre"] for r in results)))


def requests(batch):
    additions = []
    for _, e in batch:
        # Ruby becomes visible only to subsequent events.
        yield json.dumps([e.keys, e.reading, e.prefix, e.gold, additions], ensure_ascii=False)
        start = len(e.prefix.encode())
        additions = [[start, start + len(e.gold.encode()), e.reading]] if e.annotated else []


def nihime(args, rows):
    path = path_for(args.folder, args.label, args.engine)
    if path.exists():
        raise FileExistsError(f"{path} exists, supply a new label")
    helpers = {name: digest((Path("target/nihime-ime") / name).read_bytes())
               for name in ("romaji.json", "akaza-worker", "zenz-worker", "z.gguf")}
    meta = dict(manifest(rows), engine=args.engine, adapter=digest(args.manuscript.read_bytes()),
                resources=helpers)
    results = []
    with TemporaryDirectory(prefix="nihime-paired-") as tmp:
        session = Path(tmp)
        profiles = session / "profiles"
        profiles.mkdir()
        for book in BOOKS:
            batch = [(i, e) for i, e in enumerate(rows) if e.book == book]
            print("Nihime", book, len(batch), flush=True)
            output = subprocess.run(
                [args.manuscript, session / book, "--paired", profiles],
                input="\n".join(requests(batch)) + "\n", text=True, stdout=subprocess.PIPE,
                check=True, timeout=360)
            for (i, event), line in zip(batch, output.stdout.splitlines(), strict=True):
                response = json.loads(line)
                row = index_row(i, event)
                for mode in POLICIES:
                    rank = response[mode][0]
                    if rank is not None and (type(rank) is not int or not 1 <= rank <= LIMIT):
                        raise ValueError(f"out-of-range {mode} rank at {i}")
                    row[mode] = rank or 0
                results.append(row)
            print("first", {m: sum(r[m] == 1 for r in results) for m in POLICIES}, flush=True)
    with path.open("x") as log:
        flush(log, meta)
        for record in results:
            print(json.dumps(record, separators=(",", ":")), file=log)
    print(path, len(results))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("engine", choices=["inventory", "apple-probe", "apple-confirm", "nihime"])
    parser.add_argument("--label", default="baseline")
    parser.add_argument("--limit", type=int, default=5, help="cumulative Apple stopping point")
    parser.add_argument("--folder", type=Path, default=OUT)
    parser.add_argument("--host", type=Path, default=HOST)
    parser.add_argument("--probe-host", type=Path,
                        help="exact archived probe binary if only the Return handler changed")
    parser.add_argument("--manuscript", type=Path, default=MANUSCRIPT)
    parser.add_argument("--commit-correct", action="store_true",
                        help="allow confirmed selections to affect the current Apple profile")
    args = parser.parse_args()
    if not 1 <= args.limit <= SIZE or ((args.commit_correct or args.probe_host) and args.engine != "apple-confirm"):
        parser.error("invalid limit or confirmation mode")
    rows = events()
    print(manifest(rows), "repeated", sum(r.previous > 0 for r in rows), flush=True)
    if args.engine == "inventory":
        return
    args.folder.mkdir(parents=True, exist_ok=True)
    if args.engine == "nihime":
        nihime(args, rows)
    else:
        apple(args, rows)


if __name__ == "__main__":
    main()
