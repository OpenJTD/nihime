"""A controlled stress test of document counts, separate from user history."""
import json
import subprocess
from collections import Counter
from bench import NIHIME, dataset


def prefix(common, rare):
    # Fixed width slots keep the last 40 characters and the caret offset identical.
    mentions = [common] * 12 + [rare] * 2
    return "".join(f"第{i:02}節。「{word:　<2}」についての記録を残した。"
                   + "当日の内容は別冊にまとめ、担当者が確認した。" * 16
                   for i, word in enumerate(mentions, 1))


def promote(words, history):
    # No label or gold set is supplied to the ranking rule.
    counts = [history.count(w) for w in words]
    index = max(range(len(words)), key=counts.__getitem__)
    if counts[index] >= 3 and counts[index] >= counts[0] + 3:
        return words[index]
    return words[0]


def run():
    pairs = [x for x in dataset("local")[0] if x[0] == "pairs"]
    assert len(pairs) == 32
    requests, labels = [], []
    for i, (_, reading, left, right, gold, keys) in enumerate(pairs):
        other = pairs[i ^ 1]
        assert other[1] == reading and len(gold) == 1
        target, rival = gold[0], other[4][0]
        for scenario, l, r, common, rare in [
            ("ambiguous", "次の項目は「", "」です。", target, rival),
            ("aligned", left, right, target, rival),
            ("conflict", left, right, rival, target),
        ]:
            doc = prefix(common, rare)
            assert doc.count(common) == 12 and doc.count(rare) == 2
            assert len(doc) > 4000
            requests.append(f"{keys}\t{doc}{l}\t{r}\n")
            labels.append((scenario, reading, target, doc, l, r))
    proc = subprocess.run([NIHIME, "--no-document"], input="".join(requests), stdout=subprocess.PIPE,
                          text=True, check=True, timeout=90)
    groups = {name: Counter() for name in ("ambiguous", "aligned", "conflict")}
    observed = {}
    for label, line in zip(labels, proc.stdout.splitlines(), strict=True):
        scenario, reading, target, doc, l, r = label
        response = json.loads(line)
        if response["failure"] or not response["neural"] or response["reading"] != reading:
            raise RuntimeError((scenario, reading, response["failure"]))
        words = response["candidates"]
        key = (reading, (doc + l)[-40:], r)
        if observed.setdefault(key, words) != words:
            raise RuntimeError("Candidate order changed with identical local context")
        base = words[0]
        boosted = promote(words, doc)
        row = groups[scenario]
        row.update(n=1, top1=base == target, present=target in words,
                   boosted=boosted == target, fixes=base != target == boosted,
                   losses=base == target != boosted)
    print("prefix characters", len(doc), "distinct local prompts", len(observed))
    for name, counts in groups.items():
        print(name, dict(counts))


if __name__ == "__main__":
    run()
