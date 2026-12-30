"""Continuous prefix replay. No future text or future confirmations in requests."""
import argparse
from pathlib import Path
from collections import defaultdict
from tempfile import TemporaryDirectory
import json
import re
import subprocess
from manuscript import BOOKS, UNSEEN_BOOKS, FRESH_BOOKS, OUT, parse, digest, roman_table, roman

LENGTH = 4000
MODES = ("base","document","confirmed","ruby","merged")
KANJI = re.compile("[一-鿿々]+")
KANA = re.compile("[ぁ-ゖー]+")


def reverse_skk():
    data = Path("target/nihime-ime/SKK-JISYO.L").read_bytes()
    if digest(data) != "c791f578d1b4040fce282db29bc22b2cc7ea46f83e269fab2e0fa779e2967e40":
        raise ValueError("SKK edition mismatch")
    known = defaultdict(set)
    for line in data.decode("euc_jp").split(";; okuri-nasi entries.")[1].splitlines():
        y, sep, words = line.partition(" /")
        if sep and KANA.fullmatch(y):
            for field in words.split("/"):
                word = field.split(";")[0]
                if KANJI.fullmatch(word):
                    known[word].add(y)
    return {w:next(iter(ys)) for w,ys in known.items() if len(ys)==1}


def stream(book, known, length=LENGTH):
    text, _, ruby = parse(book)
    return spans(text, ruby, known, length)


def spans(text, ruby, known, length):
    table = roman_table()
    # Use annotation boundaries first. Fill gaps with entire unambiguous
    # kanji runs. Unknown runs and punctuation enter the prefix verbatim.
    start = 0
    for a,b,y in ruby + [(len(text),len(text),"")]:
        for match in KANJI.finditer(text,start,a):
            if match.end()>length:
                return
            word = match.group()
            reading = known.get(word)
            if reading and (keys:=roman(reading,table)):
                yield text[:match.start()], keys, reading, word, False
        if b>length:
            return
        word = text[a:b]
        if KANJI.fullmatch(word) and KANA.fullmatch(y) and (keys:=roman(y,table)):
            yield text[:a], keys, y, word, True
        start=b


def run(book,known,scratch,length=LENGTH):
    return replay(book, scratch, stream(book, known, length))


def replay(book, scratch, events):
    inputs, labels, additions = [], [], []
    last = ""
    for prefix,keys,y,word,annotated in events:
        assert prefix.startswith(last)
        pos = len(prefix)
        inputs.append(json.dumps([keys,y,prefix,word,additions],ensure_ascii=False))
        labels.append(dict(book=book,pos=pos,annotated=annotated))
        last = prefix+word
        additions = [[len(prefix.encode()),len(last.encode()),y]] if annotated else []
    print(book,len(inputs),"ruby",sum(x['annotated'] for x in labels),flush=True)
    output = subprocess.run(["target/debug/examples/manuscript",scratch/book,"--writing"],
                            input="\n".join(inputs)+"\n",text=True,stdout=subprocess.PIPE,
                            check=True,timeout=720 if len(inputs)>1000 else 360)
    for meta,line in zip(labels,output.stdout.splitlines(),strict=True):
        meta.update(json.loads(line))
    return labels


def report(rows):
    print("events",len(rows),"first top5 pool picks forward_steps fixed lost")
    for mode in MODES:
        ranks = [r[mode][0] or 999 for r in rows]
        print(mode, sum(i==1 for i in ranks),sum(i<=5 for i in ranks),sum(i<999 for i in ranks),
              sum(1<i<999 for i in ranks), sum(i-1 for i in ranks if i<999),
              sum(r["document"][0]!=1 and r[mode][0]==1 for r in rows),
              sum(r["document"][0]==1 and r[mode][0]!=1 for r in rows),flush=True)


def paired(rows):
    common = [r for r in rows if r["document"][0] and r["merged"][0]]
    assert all(r["merged"][0] is not None for r in rows if r["document"][0])
    print("shared targets", len(common))
    for mode in ("document", "merged"):
        print(mode, "forward steps", sum(r[mode][0]-1 for r in common))


def writing_log(length, *, unseen=False, fresh=False):
    if fresh:
        return OUT / ("writing-fresh.jsonl" if length == 2 * LENGTH else f"writing-fresh-{length}.jsonl")
    if unseen:
        return OUT / "writing-unseen.jsonl"
    return OUT / ("writing.jsonl" if length == LENGTH else f"writing-{length}.jsonl")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", type=Path,
                        help="new result path, keeping existing reference logs intact")
    size = parser.add_mutually_exclusive_group()
    size.add_argument("--extended", action="store_true",
                      help="replay 8,000 characters per book into writing-8000.jsonl")
    size.add_argument("--validation", action="store_true",
                      help="replay 12,000 characters per book into writing-12000.jsonl")
    size.add_argument("--unseen", action="store_true",
                      help="replay the first 8,000 characters of four different books")
    size.add_argument("--fresh", action="store_true",
                      help="four new books reserved for the ranking study")
    size.add_argument("--fresh-long", action="store_true",
                      help="continue the ranking sample through character 16,000")
    args = parser.parse_args()
    fresh = args.fresh or args.fresh_long
    books = FRESH_BOOKS if fresh else UNSEEN_BOOKS if args.unseen else BOOKS
    extended = args.extended or args.unseen or fresh
    length = LENGTH * (3 if args.validation else 2 if extended else 1)
    if args.fresh_long:
        length = 4 * LENGTH
    destination = args.output or writing_log(length, unseen=args.unseen, fresh=fresh)
    if args.output is not None and (destination.exists() or destination.is_symlink()):
        parser.error("choose a new output path")
    known=reverse_skk()
    rows=[]
    with TemporaryDirectory(prefix="nihime-writing-") as tmp:
        for book in books:
            batch=run(book,known,Path(tmp),length)
            report(batch)
            rows.extend(batch)
            destination.write_text("".join(json.dumps(r)+"\n" for r in rows))
    report(rows)
    paired(rows)
    for start,end in [(0,10),(10,30),(30,60),(60,100)]:
        print(start,end)
        report([r for r in rows if start*length <= r["pos"]*100 < end*length])
