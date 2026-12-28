# Deferred JTD editing

The standard branch contains only editing commands backed by observed JTD
structures. Experimental editing code lives on a separate branch. No build
flag enables it here. Some combinations and existing documents still need
a stricter check at save time. See [the editing guide](editing.md#saving-a-formatted-jtd)
for supported operations.

## What needs more evidence

| Area | Standard editor | Deferred operations | Evidence still needed |
| --- | --- | --- | --- |
| Characters | Family, size, color, bold, italic, underline, script and ruby | Strikeout, highlight, emphasis marks, tracking and split annotations | Matched property records, offsets and clear values |
| Vertical writing | One pair of ASCII digits per horizontal group | Other short groups for layout tests | A native control for each group size and character class |
| Paragraphs | Left, center and right alignment | Justify, distribute, bullets and numbered lists | Alignment attributes and verified numbering links |
| Pages | One column, page breaks and a common paper setup | Multiple columns, column breaks and per-section paper controls | Section boundaries tied to page, line and paper records |
| Tables | Downward merges, fixed line pitch, cell line breaks and shared edges | Rightward merges, minimum row height and additional paragraph controls | Samples separating spans from hidden borders and row height from line pitch |
| Objects | One linked note and one verified picture per paragraph | Additional notes and drawing controls | Identity, order and re-anchoring of linked records |

Multiple pictures at a single anchor, mixed pens within a grid, printing-date
creation, refresh of calculated fields and arbitrary nested controls are
recorded gaps. There is no JTD implementation of these operations. For
drawings and sections the importer may display existing data in the normal
build. The original container remains available for inspection.

The engine's research record is `rjtd/docs/research/jtd-write-boundaries.md`
in the OpenJTD repository. It describes the smallest comparisons needed
before introducing a mapping.

## Existing documents

Reading and preserving imported properties is independent of creating
them. A JTD save stops before changing the destination when a change
cannot be represented. ODT export requires an explicit action.

The default build includes the JTD writer. See [local checks](editing.md#optional-local-checks)
for writer and browser tests.

A successful local round trip checks only the reopened projection. Native
Ichitaro opening, repair behavior, pagination and a second native save still
need an independent check.

## Design references

The feature comparison used HOP's public [feature list](https://github.com/golbin/hop/blob/v0.5.6/README.md), [keyboard guide](https://github.com/golbin/hop/blob/v0.5.6/docs/KEYBOARD_SHORTCUTS.md) and public editor screenshot. The implementation uses Iced and rjtd and does not include HOP code or assets.
