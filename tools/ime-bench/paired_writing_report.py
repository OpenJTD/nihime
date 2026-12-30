"""Check and summarize paired continuous replay without publishing any text."""
import argparse
from collections import Counter
import contextlib
from pathlib import Path
import sys

from bench import APPLE, OUT
from paired_writing import (LENGTH, LIMIT, POLICIES, check_position, events, manifest, path_for,
                            validate_apple)
from report import load

TITLES = {"773_14560": "こころ", "752_14964": "坊っちゃん",
          "456_15050": "銀河鉄道の夜", "301_14912": "人間失格"}
LABELS = {
    "probe": "Apple · cancelled",
    "apple": "Apple · selective confirmation",
    "base": "Nihime · local context",
    "document": "Nihime · document frequency",
    "confirmed": "Nihime · document confirmations",
    "both": "Nihime · personal profile",
    "personal_confirmed": "Nihime · profile and confirmations",
    "ruby": "Nihime · earlier ruby",
    "merged": "Nihime · confirmations and ruby",
    "full": "Nihime · profile, confirmations and ruby",
}


def checked(folder, label, rows, compare_nihime=None):
    reference = manifest(rows)
    del reference["os"]  # The analysis computer may differ from the recorded Mac.
    runs = {}
    metadata = {}
    inputs = [(k, k, label) for k in ("apple-probe", "apple-confirm", "nihime")]
    if compare_nihime is not None:
        inputs.append(("revised", "nihime", compare_nihime))
    for key, engine, run_label in inputs:
        path = path_for(folder, run_label, engine)
        if path.with_suffix(".pending").exists():
            raise ValueError(f"unresolved confirmation in {path}")
        meta, data = load(path)
        if (meta["engine"] != engine or any(meta[k] != v for k, v in reference.items())
                or len(data) != len(rows)):
            raise ValueError(f"incomplete or incompatible replay in {path}")
        if engine != "nihime" and meta["source"] != APPLE:
            raise ValueError("unexpected input source")
        for i, (event, point) in enumerate(zip(rows, data, strict=True)):
            check_position(point, i, event)
            if engine == "nihime":
                if any(type(point[m]) is not int or not 0 <= point[m] <= LIMIT for m in POLICIES):
                    raise ValueError(f"bad rank at {i}")
            else:
                validate_apple(point, i, engine == "apple-confirm")
        metadata[key], runs[key] = meta, data
    if (metadata["apple-probe"]["adapter"] != metadata["apple-confirm"]["probe_adapter"]
            or len({m["os"] for m in metadata.values()}) != 1):
        raise ValueError("different host builds or OS versions")
    if compare_nihime is not None:
        if metadata["nihime"]["resources"] != metadata["revised"]["resources"]:
            raise ValueError("different Nihime resources")
        controls = ("base", "document", "both", "ruby")
        for i, (a, b) in enumerate(zip(runs["nihime"], runs["revised"], strict=True)):
            if any(a[key] != b[key] for key in controls):
                raise ValueError(f"changed non-confirmation control at {i}")
    return metadata, runs


def observations(rows, runs):
    # A commit at the current position must never count as prior exposure.
    readings, pairs, learned, corrected = set(), Counter(), set(), set()
    awaiting_repeat = set()
    for e, a, b, n in zip(rows, runs["apple-probe"], runs["apple-confirm"],
                          runs["nihime"], strict=True):
        pair = (e.book, e.reading, e.gold)
        if pairs[pair] != e.previous:
            raise ValueError("inconsistent repeat count")
        ranks = dict(probe=a["rank"], apple=b["rank"], **{m: n[m] for m in POLICIES})
        flags = set()
        if e.reading not in readings:
            flags.add("new")
        if e.previous:
            flags.add("repeat")
        for mode in ("apple", "confirmed"):
            if (mode, pair) in learned:
                flags.add(mode)
            if (mode, pair) in corrected:
                flags.add(mode + "_corrected")
            if (mode, pair) in awaiting_repeat:
                flags.add(mode + "_next")
                awaiting_repeat.remove((mode, pair))
        yield e, ranks, flags
        readings.add(e.reading)
        pairs[pair] += 1
        for mode in ("apple", "confirmed"):
            if ranks[mode] and (mode != "apple" or b["commit"] is True):
                learned.add((mode, pair))
                if ranks[mode] > 1 and (mode, pair) not in corrected:
                    corrected.add((mode, pair))
                    awaiting_repeat.add((mode, pair))


def one_pick_rows(points):
    """Inspect observed ranks after a single non-first choice for this reading."""
    history = {}
    for e, ranks, _ in points:
        previous = history.setdefault((e.book, e.reading), [])
        if (len(previous) == 1 and previous[0][1] > 1 and len(e.reading) >= 2
                and e.prefix and (e.prefix[-1].isalnum() or e.prefix[-1] == "ー")):
            yield previous[0][0] == e.gold, ranks
        if ranks["confirmed"]:
            previous.append((e.gold, ranks["confirmed"]))


def after_one_pick(points):
    for same, ranks in one_pick_rows(points):
        yield same, ranks["confirmed"]


def comparison(group, left, right):
    counts = Counter((p[left] == 1, p[right] == 1) for p in group)
    gain, loss = counts[False, True], counts[True, False]
    common = counts[True, True]
    delta = f"{(gain-loss)/len(group)*100:+.2f}" if group else "—"
    return [len(group), common + loss, common + gain, gain, loss, delta]


def coverage(group, limit):
    outcomes = Counter((0 < r["apple"] <= limit, 0 < r["confirmed"] <= limit) for r in group)
    return [limit, outcomes[True, True], outcomes[True, False],
            outcomes[False, True], outcomes[False, False]]


def table(titles, records):
    return ["| " + " | ".join(map(str, row)) + " |" for row in
            [titles, ["---", *(["---:"] * (len(titles)-1))], *records]]


def compare_replay(meta, runs, rows):
    # Freeze cohorts using the previous run, even if the new ranks change
    # which corrections a writer would make later in the manuscript.
    points = list(observations(rows, runs))
    for (_, r, _), new in zip(points, runs["revised"], strict=True):
        r["revised"] = new["confirmed"]
    all_rows = [r for _, r, _ in points]
    lines = ["## Nihime revision against archived Apple results", "",
             f"Input digest `{meta['nihime']['dataset']}`", "",
             f"Nihime adapters `{meta['nihime']['adapter'][:12]}` and `{meta['revised']['adapter'][:12]}`. "
             f"Archived Apple confirmation host `{meta['apple-confirm']['adapter'][:12]}`.", "",
             "The original run defines all slices. Gained and lost count first-choice changes "
             "between Nihime revisions. Apple counts refer to the archived selective Return pass.", ""]
    picks = list(one_pick_rows(points))
    slices = [("All positions", all_rows),
              ("Repeated in book", [r for _, r, f in points if "repeat" in f]),
              ("First occurrence of reading", [r for _, r, f in points if "new" in f]),
              ("Next after first shared correction", [r for _, r, f in points
                                                       if {"apple_next", "confirmed_next"} <= f]),
              ("One prior correction, same spelling", [r for same, r in picks if same]),
              ("One prior correction, different spelling", [r for same, r in picks if not same]),
              ("Ruby reading", [r for e, r, _ in points if e.annotated]),
              ("SKK reading", [r for e, r, _ in points if not e.annotated])]
    slices.extend((title, [r for e, r, _ in points if e.book == key]) for key, title in TITLES.items())
    lines += table(["Slice", "N", "Old", "New", "Gained", "Lost", "Δ pp", "Apple"],
                   [[name, *comparison(group, "confirmed", "revised"),
                     sum(r["apple"] == 1 for r in group)] for name, group in slices])
    lines.extend(["", "### Effects by Nihime configuration", ""])
    records = []
    for mode in POLICIES:
        group = [dict(old=old[mode], new=new[mode])
                 for old, new in zip(runs["nihime"], runs["revised"], strict=True)]
        records.append([LABELS[mode], *comparison(group, "old", "new")[1:],
                        sum(0 < r["new"] <= 5 for r in group), sum(r["new"] > 0 for r in group)])
    lines += table(["Condition", "Old", "New", "Gained", "Lost", "Δ pp", "Within 5",
                    f"Within {LIMIT}"], records)
    return "\n".join(lines)


def summarize(meta, runs, rows):
    points = list(observations(rows, runs))
    def subset(*flags):
        return [p for _, p, f in points if all(flag in f for flag in flags)]

    all_ranks = subset()
    repeats = subset("repeat")
    info = meta["apple-probe"]
    lines = ["## Paired replay", "",
             f"Input digest `{info['dataset']}`", "",
             f"macOS {info['os']} · Apple probe `{info['adapter'][:12]}`"
             f" · Apple active `{meta['apple-confirm']['adapter'][:12]}`"
             f" · Nihime adapter `{meta['nihime']['adapter'][:12]}`", ""]
    results = []
    for mode, name in LABELS.items():
        hits = sum(r[mode] == 1 for r in all_ranks)
        again = sum(r[mode] == 1 for r in repeats)
        def within(limit):
            return "—" if mode == "probe" else sum(0 < r[mode] <= limit for r in all_ranks)
        results.append([name, hits, f"{hits/len(rows):.2%}", again, within(5), within(LIMIT)])
    lines += table(["Condition", f"First / {len(rows)}", "Rate", f"Repeated first / {len(repeats)}",
                    "Within 5", f"Within {LIMIT}"], results)

    lines.extend(["", "### Target reached by each search budget", "",
                  "The selective Apple pass and Nihime document confirmations use the same targets. "
                  "A Space press on Apple can revisit a spelling. Nihime counts list entries.", ""])
    lines += table(["Budget", "Both", "Apple only", "Nihime only", "Neither"],
                   [coverage(all_ranks, cap) for cap in (1, 5, LIMIT)])

    sections = [
        ("Apple · no Return to selective Return", "probe", "apple"),
        ("Nihime · frequency to document confirmations", "document", "confirmed"),
        ("Apple to Nihime · with confirmations", "apple", "confirmed"),
    ]
    for title, left, right in sections:
        groups = [("All events", all_ranks), ("First occurrence of reading across books", subset("new")),
                  ("Earlier same pair in book", repeats),
                  ("Earlier confirmation by both", subset("apple", "confirmed")),
                  ("Earlier correction by both", subset("apple_corrected", "confirmed_corrected")),
                  ("Next occurrence after first correction by both", subset("apple_next", "confirmed_next"))]
        if left != "apple":
            groups.extend([("Earlier confirmation by this engine", subset(right)),
                           ("Earlier correction by this engine", subset(right + "_corrected")),
                           ("Next occurrence after first correction by this engine", subset(right + "_next"))])
        groups.extend([("Ruby reading", [r for e, r, _ in points if e.annotated]),
                       ("SKK reading", [r for e, r, _ in points if not e.annotated])])
        groups.extend((name, [r for e, r, _ in points if e.book == key])
                      for key, name in TITLES.items())
        lines.extend(["", f"### {title}", ""])
        lines += table(["Slice", "N", "Before / left", "After / right", "Gained", "Lost", "Δ pp"],
                       [[name, *comparison(group, left, right)] for name, group in groups])
    lines.extend(["", "### First matches by position in each opening", ""])
    portions = []
    for a, b in [(0, 10), (10, 30), (30, 60), (60, 100)]:
        part = [r for e, r, _ in points if a * LENGTH <= len(e.prefix) * 100 < b * LENGTH]
        portions.append([f"{a}–{b}%", len(part), *(sum(p[key] == 1 for p in part)
                         for key in ("probe", "apple", "document", "confirmed"))])
    lines += table(["Portion", "N", "Apple probe", "Apple active", "Nihime frequency",
                    "Nihime confirmations"], portions)
    gains = Counter((e.book, e.reading, e.gold) for e, r, _ in points
                    if r["confirmed"] == 1 and r["document"] != 1)
    top_two = sum(n for _, n in gains.most_common(2))
    lines.extend(["", "### How concentrated were the gains?", "",
                  f"{sum(gains.values())} new first choices came from {len(gains)} distinct "
                  f"book, reading and spelling combinations. The two most frequent accounted for {top_two}.",
                  "", "### Nihime after one explicit correction", "",
                  "This slice uses readings of at least two kana, immediately after a letter, "
                  "number or ー. Exactly one earlier confirmation of the reading in this book "
                  "had to exist, and it had to come from below first place. "
                  "The columns show observed ranks under the existing policy.", ""])
    picks = list(after_one_pick(points))
    distribution = []
    for same, name in [(True, "Same spelling"), (False, "Different spelling")]:
        ranks = [rank for match, rank in picks if match == same]
        distribution.append([name, len(ranks), ranks.count(1), ranks.count(2),
                             sum(r not in (1, 2) for r in ranks)])
    lines += table(["Target", "N", "First", "Second", "Lower or absent"], distribution)
    lines.extend(["", "### Apple checks", ""])
    for engine in ("apple-probe", "apple-confirm"):
        data = runs[engine]
        counts = Counter(r["pre"] for r in data)
        lines.append(f"- {engine} had {counts['reading']} matching kana preedits, "
                     f"{counts['otherKana']} different kana, {counts['converted']} other preedits "
                     f"and {counts['unknown']} unavailable.")
    live = runs["apple-confirm"]
    commits = sum(r["commit"] is True for r in live)
    corrections = sum(r["commit"] is True and r["rank"] > 1 for r in live)
    missed = sum(r["commit"] is False for r in live)
    unsure = len(live) - commits - missed
    twice = sum(r["commit"] is True and r["returns"] == 2 for r in live)
    duplicate = sum(r["seen"] < (r["rank"] or LIMIT) for r in live)
    lines.append(f"- The host verified {commits} commits, including {corrections} non-first choices. "
                 f"It cancelled {missed} searches and left {unsure} "
                 f"{'selection' if unsure == 1 else 'selections'} unverified.")
    lines.append(f"- {twice} verified commits required a second Return on the same marked target.")
    lines.append(f"- {duplicate} searches showed at least one duplicate. "
                 "Space positions count actions and may revisit a candidate.")
    return "\n".join(lines)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--folder", type=Path, default=OUT)
    parser.add_argument("--label", default="baseline")
    parser.add_argument("--compare-nihime", metavar="LABEL",
                        help="compare a new Nihime run with the original logs, reusing both Apple passes")
    args = parser.parse_args()
    with contextlib.redirect_stdout(sys.stderr):
        sequence = events()
    metadata, runs = checked(args.folder, args.label, sequence, args.compare_nihime)
    report = compare_replay if args.compare_nihime is not None else summarize
    print(report(metadata, runs, sequence))
