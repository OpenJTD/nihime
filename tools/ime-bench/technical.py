"""Mixed-structure writing replay from a pinned local OpenJTD checkout."""
import argparse
from collections import Counter
import json
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory

from writing import LENGTH, OUT, replay, reverse_skk, spans

REVISION = "ca4bdf38faca902df3632e33518cb07049c57914"
SOURCES = (
    "docs/ARCHITECTURE.ja.md",
    "docs/VALIDATION.ja.md",
    "rjtd/docs/research/0002-ichitaro-openoffice-filter.ja.md",
    "rjtd/docs/research/0009-document-text-paragraph-record.ja.md",
)
VALIDATION_SOURCES = (
    "rjtd/docs/research/0003-document-text.ja.md",
    "rjtd/docs/research/0004-document-model-export.ja.md",
    "rjtd/docs/research/0006-document-text-position-tables.ja.md",
    "rjtd/docs/research/0007-layout-mark-streams.ja.md",
)
UNSEEN_SOURCES = (
    "rjtd/docs/CLI-DIAGNOSTICS.ja.md",
    "rjtd/docs/research/0008-object-stream-candidates.ja.md",
    "rjtd/docs/research/legacy-implementation-overview.ja.md",
    "rjtd/docs/research/legacy-office-reference.ja.md",
)
FRESH_SOURCES = (
    "README.ja.md",
    "rjtd/docs/research/0001-container.ja.md",
    "rjtd/docs/research/0005-jttc-just-compressed-document.ja.md",
    "rjtd/docs/research/legacy-backlog.ja.md",
)
LIMIT = 8000
LOG = OUT / "writing-technical.jsonl"
VALIDATION_LOG = OUT / "writing-technical-validation.jsonl"


def sample(validation, unseen, fresh=False):
    if fresh:
        return FRESH_SOURCES, LIMIT, OUT / "writing-technical-fresh.jsonl"
    if unseen:
        return UNSEEN_SOURCES, LIMIT, OUT / "writing-technical-unseen.jsonl"
    if validation:
        return VALIDATION_SOURCES, LENGTH, VALIDATION_LOG
    return SOURCES, LIMIT, LOG


def documents(checkout, validation=False, *, unseen=False, fresh=False):
    """Map the Markdown conventions of these four files to editor paragraphs."""
    sources, limit, _ = sample(validation, unseen, fresh)
    for name in sources:
        source = subprocess.check_output(
            ["git", "-C", checkout, "show", REVISION + ":" + name],
            text=True, timeout=15)
        lines, roles = [], []
        fence = False
        for line in source.splitlines():
            line = line.strip()
            if line.startswith(("\x60\x60\x60", "~~~")):
                fence = not fence
                continue
            if fence:
                continue
            role = "body"
            if line.startswith("|") and line.endswith("|"):
                cells = re.split(r"(?<!\\)\|", line[1:-1])
                if all(re.fullmatch(r":?-+:?", cell.strip()) for cell in cells):
                    continue
                role = "table"
                line = "\t".join(c.strip().replace(r"\|", "|") for c in cells)
            elif re.match(r"^#{1,6} ", line):
                role = "heading"
                line = line.split(" ", 1)[1]
            elif re.match(r"^[-*+] ", line):
                role = "list"
                line = line[2:]
            elif re.match(r"^\d+[.)] ", line):
                role = "numbered"
                line = line.split(" ", 1)[1]
            line = re.sub(r"\[([^]]+)\]\([^)]+\)", r"\1", line)
            lines.append(line.replace("\x60", "").replace("**", ""))
            roles.append(role)
        assert not fence
        text = "\n".join(lines)[:limit]
        yield Path(name).stem, text, roles[:text.count("\n")+1]


def events(checkout, validation=False, *, unseen=False, fresh=False):
    known = reverse_skk()
    _, _, log = sample(validation, unseen, fresh)
    records = [json.loads(s) for s in log.read_text().splitlines()]
    for book, text, roles in documents(checkout, validation, unseen=unseen, fresh=fresh):
        history = [r for r in records if r["book"] == book]
        for r, (left, _, _, word, _) in zip(history, spans(text, [], known, len(text)), strict=True):
            assert r["pos"] == len(left) and not r["annotated"]
            if r["merged"][0] is None:
                continue
            prefix = left + word
            pos = len(prefix)
            row = prefix.count("\n")
            assert text[:pos] == prefix
            # Send paragraph types only through the current row.
            yield book, pos, (roles[row], prefix, roles[:row+1]), text[pos:pos+16]


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("checkout", type=Path)
    parser.add_argument("--inventory", action="store_true")
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--validation", action="store_true", help="the earlier validation sample")
    group.add_argument("--unseen", action="store_true", help="four documents outside both earlier samples")
    group.add_argument("--fresh", action="store_true", help="four documents reserved for ranking")
    args = parser.parse_args()
    _, _, log = sample(args.validation, args.unseen, args.fresh)
    known = reverse_skk()
    rows = []
    with TemporaryDirectory(prefix="nihime-technical-") as tmp:
        for book, text, roles in documents(args.checkout, args.validation, unseen=args.unseen, fresh=args.fresh):
            batch = list(spans(text, [], known, len(text)))
            print(book, len(text), Counter(roles[p.count("\n")] for p,*_ in batch), flush=True)
            assert len(roles) == text.count("\n")+1 and len(batch[-1][0]) >= 2000
            if not args.inventory:
                rows.extend(replay(book, Path(tmp), batch))
    if not args.inventory:
        log.write_text("".join(json.dumps(r)+"\n" for r in rows))
        print(log, len(rows), "attempts", sum(r["merged"][0] is not None for r in rows), "commits")
