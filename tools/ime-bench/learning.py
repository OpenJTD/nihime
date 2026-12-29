"""Real desktop ranking, synthetic histories. Never opens the editor profile."""
from pathlib import Path
from statistics import median
from tempfile import TemporaryDirectory
import json
import subprocess
from bench import NIHIME, dataset
from document_frequency import prefix


def convert(rows, *args):
    data = "".join("\t".join(row[2:]) + "\n" for row in rows)
    proc = subprocess.run([NIHIME, *args], input=data, text=True,
                          stdout=subprocess.PIPE, timeout=120, check=True)
    out = []
    for row, line in zip(rows, proc.stdout.splitlines(), strict=True):
        reply = json.loads(line)
        if reply["failure"] or not reply["neural"] or reply["reading"] != row[0]:
            raise RuntimeError((row[0], reply))
        out.append(reply)
    return out


def score(label, rows, before, after):
    def hits(results):
        return [row[1] == result["candidates"][0]
                for row, result in zip(rows, results, strict=True)]
    old, new = hits(before), hits(after)
    print(label, len(rows), sum(old), "->", sum(new),
          "fixed", sum(b and not a for a,b in zip(old,new)),
          "lost", sum(a and not b for a,b in zip(old,new)), flush=True)


def run():
    pairs = [x for x in dataset("local")[0] if x[0] == "pairs"]
    assert len(pairs) == 32
    neutral = ("次の項目は「", "」です。")
    docs, personal, switch, conflict = [], [], [], []
    for i, (_, reading, left, right, gold, keys) in enumerate(pairs):
        rival = pairs[i ^ 1][4][0]
        assert reading == pairs[i ^ 1][1] and len(gold) == 1
        target = gold[0]
        a, b = prefix(target, rival), prefix(rival, target)
        assert a.count(target) == b.count(rival) == 12 and len(a) == len(b)
        docs.extend([(reading,target,keys,a + neutral[0],neutral[1]),
                     (reading,target,keys,a + left,right),
                     (reading,target,keys,b + left,right)])
        if i % 2 == 0:
            personal.append((reading,target,keys,*neutral))
        else:
            conflict.append((reading,target,keys,left,right))
            switch.extend([(reading,target,keys,a + neutral[0],neutral[1]),
                           (reading,rival,keys,*neutral)])
    base = convert(docs, "--no-document")
    learned = convert(docs)
    for i, label in enumerate(("neutral","agree","conflict")):
        score(label, docs[i::3], base[i::3], learned[i::3])
    print("median first us", *(median(r["first_us"] for r in x) for x in (base,learned)))
    with TemporaryDirectory(prefix="nihime-profile-") as tmp:
        args = ("--profile", Path(tmp) / "choices.json")
        before = convert([(*row,row[1]) for row in personal], *args)
        score("reopen", personal, before, convert(personal, *args))
        score("personal conflict", conflict, convert(conflict), convert(conflict, *args))
        score("switch + return", switch, convert(switch), convert(switch, *args))


if __name__ == "__main__":
    run()
