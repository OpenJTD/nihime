"""Chronological typing replay from hash-pinned Aozora Bunko ruby."""
import html
import json
import re
import statistics
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory
from bench import OUT, digest, roman, roman_table

BOOKS = {
    "773_14560": "2f993b95343af9ca631d6fc8f050371d0d6df3423a4541669dee89430257b871",
    "752_14964": "b30b6f1cb8c8ab8ec71b4b37488ccc8450402d09090943500d121499b9a1eaa1",
    "456_15050": "3ec8a20a38bc252901857c0d4ee29624ae111a13a7fdc4b040f59bd37e93f469",
    "301_14912": "ffc7978c345db28c001bccb64de7a4eb85bcfcfc41d02cb84e562cb39ac90d6b",
}
# Held out from display-policy development. Keep the original book iteration unchanged.
UNSEEN_BOOKS = {
    "45761_39095": "cda547fd7aaf6c29e93de7ace5931668d60f334a88876135dabfa703910bc864",
    "56648_58207": "754a6926e37964886be4dab8e5d6e489017cd09d8c651d00167abb4d0edc1020",
    "45224_19919": "6d33743858a82a7bd87e46be3584d024e4c70130bcb75b90a3849535455480c7",
    "201_20052": "74194be663b0e5af2aada80e89b9ef3b4242978840d629a66430306df01601a3",
}
# Selected before measuring candidate reordering.
FRESH_BOOKS = {
    "1669_8259": "a36d8a826548a5dab4e0d83942839735d44fa2f66acbdecbded977744bf45d10",
    "1502_24633": "4078fa5c14073658ca02dfa284949434bab5bac1c2e28fe070c72d2b0049cd1e",
    "1465_16805": "6e0a8f6702deb0e737eedbab64cffe3606827160398a894687f43e0724feae7a",
    "58093_62049": "354b636c889d7d94e5327771853e0ab726c0585322fec0b5010186bd95d50167",
}
EDITIONS = {**BOOKS, **UNSEEN_BOOKS, **FRESH_BOOKS}
CONTROLS = ("base", "document", "user", "both")
PREVIOUS = CONTROLS + ("ruby", "combined")
MODES = PREVIOUS + ("confirmed", "personal_confirmed", "full")
RUBY = re.compile(r"<ruby><rb>(.*?)</rb>.*?<rt>(.*?)</rt>.*?</ruby>")


def clean(s):
    return html.unescape(re.sub(r"<[^>]*>", "", s.replace("\r", "").replace("\n", "").replace("<br />","\n")))


def parse(book):
    raw = (OUT / "aozora" / (book + ".html")).read_bytes()
    if digest(raw) != EDITIONS[book]:
        raise ValueError("edition mismatch")
    source = raw.decode("cp932").split('<div class="main_text">')[1].split('<div class="bibliographical_information">')[0]
    table = roman_table()
    text, events, end = "", [], 0
    annotations = []
    matches = list(RUBY.finditer(source))
    assert len(matches) == source.count("<ruby>")
    for m in matches:
        text += clean(source[end:m.start()])
        gold, y = map(clean, m.groups())
        keys = roman(y, table)
        if len(text) >= 5000 and keys and re.fullmatch("[ぁ-ゖー]+", y) and re.fullmatch("[一-鿿々]+", gold):
            events.append((len(text), keys, y, gold))
        if gold:  # Skip two image-only bases with no extractable text.
            annotations.append((len(text), len(text)+len(gold), y))
        text += gold
        end = m.end()
    text += clean(source[end:])
    print(book, "chars", len(text), "ruby", len(matches), "eligible", len(events), flush=True)
    return text, events, annotations


def replay(book, folder, size=120):
    text, events, annotations = parse(book)
    assert len(events) >= size
    selected = [events[(2*i+1)*len(events)//(2*size)] for i in range(size)]
    requests, meta = [], []
    offsets = [0]
    for c in text:
        offsets.append(offsets[-1]+len(c.encode()))
    cursor = 0
    for pos, keys, y, gold in selected:
        prefix = text[:pos]
        assert text[pos:pos+len(gold)] == gold
        additions = []
        while cursor < len(annotations) and annotations[cursor][1] <= pos:
            a,b,reading = annotations[cursor]
            additions.append((offsets[a],offsets[b],reading))
            cursor += 1
        assert annotations[cursor][0] == pos
        requests.append(json.dumps([keys,y,prefix,gold,additions], ensure_ascii=False))
        meta.append(dict(book=book, pos=pos, previous=prefix.count(gold)))
    proc = subprocess.run(["target/debug/examples/manuscript", folder/book],
                          input="\n".join(requests)+"\n", text=True,
                          stdout=subprocess.PIPE, timeout=100, check=True)
    for row, line in zip(meta, proc.stdout.splitlines(), strict=True):
        row.update(json.loads(line))
        assert len({row[m][0] is None for m in CONTROLS}) == 1
        assert (row["ruby"][0] is None) == (row["combined"][0] is None)
        assert row["base"][0] is None or all(row[m][0] for m in ("confirmed","personal_confirmed"))
        assert row["base"][0] is None or row["ruby"][0] is not None
    return meta


def report(rows):
    print("n", len(rows), "mode top1 top2 top5 present fixed lost median_us p95_us")
    for mode in MODES:
        ranks = [r[mode][0] or 999 for r in rows]
        times = sorted(r[mode][1] for r in rows)
        print(mode, *(sum(i <= k for i in ranks) for k in (1,2,5,998)),
              sum(r['base'][0]!=1 and r[mode][0]==1 for r in rows),
              sum(r['base'][0]==1 and r[mode][0]!=1 for r in rows),
              statistics.median(times), times[(len(times)*95-1)//100], flush=True)


def compare(rows):
    old_path = OUT / "manuscript-ruby.jsonl"
    if old_path.exists():
        old = [json.loads(line) for line in old_path.read_text().splitlines()]
        pairs = list(zip(old, rows, strict=True))
        assert all((a["book"], a["pos"], a["previous"]) ==
                   (b["book"], b["pos"], b["previous"]) for a,b in pairs)
        print("changed control ranks vs archive",
              {m:sum(a[m][0]!=b[m][0] for a,b in pairs) for m in PREVIOUS})
    ranks = [(r["both"][0],r["personal_confirmed"][0]) for r in rows]
    print("vs previous policy",
          "added", sum(a is None and b is not None for a,b in ranks),
          "added first", sum(a is None and b==1 for a,b in ranks),
          "promoted first", sum(a is not None and a>1 and b==1 for a,b in ranks),
          "lost first", sum(a==1 and b!=1 for a,b in ranks))


if __name__ == "__main__":
    rows = []
    with TemporaryDirectory(prefix="nihime-manuscript-") as tmp:
        for book in BOOKS:
            batch = replay(book, Path(tmp))
            report(batch)
            rows.extend(batch)
    report(rows)
    compare(rows)
    report([r for r in rows if r['previous'] >= 3])
    (OUT/"manuscript-confirmed.jsonl").write_text("".join(json.dumps(r)+"\n" for r in rows))
