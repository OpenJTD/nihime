# Built-in Japanese input preview

The desktop editor owns the composition and selection. Two local helpers perform conversion. The preview targets Apple Silicon macOS with Xcode and stable Rust. Normal launches still use the system input method.

From the Nihime checkout, prepare once and then launch a blank document.

```sh
bash scripts/prepare-ime.sh
bash scripts/run-ime.sh --blank
```

The first command downloads the pinned [research resources](sources.md) into ignored build folders. It builds a dedicated Akaza example from a shallow checkout without initializing training submodules, and a small C++ client for the pinned Zenz backend. The launcher sets NIHIME_IME_DIR to the absolute local helper directory. Only point it at trusted executables. Deleting target requires running preparation again. The helpers and model data are excluded from release packages.

## Try it

1. Choose the ABC input source and edit document text. The strip above the footer shows **あ Nihime**.
2. Type `nihon`. The strip shows にほん without changing the document.
3. Press Space to convert. Press Space or ↓ to advance and Shift+Space or ↑ to go back. Click a candidate or press Enter to insert. Enter without conversion accepts kana.
4. Backspace returns from conversion to the reading, then removes one roman letter. Escape cancels the composition. Clicking in the document or switching modes accepts the current text.
5. Click **あ Nihime** to switch to system input. Click **A System** to switch back.

For a context check, place the caret in the gap in 川に架かる｜を渡る。or ご飯を食べるために｜を持つ。 (omit the marker). Type `hashi` and press Space. Wait for the neural suggestion before navigating to see 橋 or 箸.

## Learning

Document ranking is active in the preview. It looks for literal matches of existing candidates containing kanji or katakana on both sides of the selection. The leading spelling needs a margin of three occurrences over the runner-up. The editor recalculates this on conversion, so edits, undo and switching documents immediately affect the next conversion. It does not save document counts.

Click **Personal learning off** in the idle strip to enable it for this session. A click on a candidate or navigating to one and accepting it records the reading, spelling and count after insertion. Automatic first choices and cancelled input are skipped. Undo changes the document but leaves personal choices intact. The two strings are limited to 32 characters each. At 4,096 pairs a new pair replaces a least frequent one. Data is local plaintext in `~/Library/Application Support/OpenJTD/ime-learning.json` on macOS. Disable the toggle to stop reading and writing it. To reset, close all windows and delete that file. Enable learning again after restarting to reuse saved preferences. Changes from another window become visible on reopening the profile or recording a choice.

Document preferences take priority over a unique personal winner. When neither adjacent character is alphanumeric or a prolonged sound mark, the preferred candidate may take first place. Inside a phrase it can rise to second while the contextual winner stays first. A generated suggestion can still occupy second place for long readings. Without matching ruby or confirmed conversions these policies only reorder existing candidates. See the [paired evaluation](document-frequency.md#integrated-learning).

## Document confirmations

In the desktop preview, press Enter on a converted candidate or explicitly pick and commit one. Once insertion succeeds, the draft remembers its kana reading against the inserted text range. This works with personal learning off. Passive acceptance of an untouched first candidate, cancelled input and unchanged kana are skipped. Try confirming 清 for きよ, then type the reading again elsewhere in the same draft. The same document dictionary rules described below apply.

The latest 4,096 confirmed spans are held in the open draft. Earlier edits shift the spans. A change inside a span drops it, and undo or redo restores the corresponding snapshot. Multi-site replacements are handled conservatively as a single changed region. Selections being replaced are excluded. Explicit ruby supersedes overlapping confirmations, so the same occurrence is counted once. No hidden ruby is added to saved documents. On successful ODT and JTD document saves, the preview atomically writes confirmed readings and UTF-8 ranges under `~/Library/Application Support/OpenJTD/ime-documents/` on macOS. These local plaintext files also contain the document path and a text checksum. The spelling comes from the document, and ruby stays in the document format. Personal learning is independent. A document dictionary error in the strip indicates a failed cache operation. The document itself can still save.

Reopening the same path with matching text restores the pairs. Save As creates a separate dictionary at the new identity. External moves, copies and changed text do not automatically inherit confirmations. A new unsaved document has no disk cache. Old entries may remain after an external move or deletion. Close the editor and remove the matching JSON to forget saved confirmations. The built-in preview must be available during editing and saving.

## Document ruby dictionary

The built-in desktop IME combines ruby from the current book with confirmed reading and spelling pairs. For example, add the reading ミコト to 御眞 and convert `mikoto` elsewhere. The converter looks up only the requested kana reading on each conversion. It folds full-width katakana to hiragana and ignores ruby overlapping the replacement. Edits, undo and changing books take effect at the next request. The index lives only for the current composition. Selecting an entry can still train the optional personal profile like any other choice.

Up to five distinct exact spellings join the local candidate list in descending occurrence count, with lexical ties. A unique spelling can lead at a boundary. Inside prose it needs two matching occurrences and at least two reading characters. Otherwise the contextual winner stays first. Matching dictionary entries take precedence over literal counts and profile ranking. With no matching entry, previous ranking applies. The local dictionary does not infer readings from plain text or feed extra candidates to the neural worker. See [manuscript replay](manuscript.md#ruby-dictionary-replay).

## Boundaries

- Akaza runs persistently. Composition stays outside the document until accepted. New edits invalidate outstanding requests. Manual navigation locks the candidate order.
- Up to 40 characters on each side of the selection go to the local neural helper. It scores the pool for readings up to six characters. For longer readings it can add a second suggestion. The threshold is experimental. Generated text is not independently reading-verified. Review before choosing.
- The helper starts per neural request. Its three-second timeout, failure, missing executable or saturated queue leaves Akaza usable. A conversion failure is marked in the strip. There is no network inference.
- This preview has a fixed candidate strip, a 96-letter composition limit, and no manual segmentation, dictionary editor or browser integration. The earlier benchmark measured inference stages separately and excludes the preview's process startup cost.

```sh
cargo test --locked --bin nihime ime_
NIHIME_IME_DIR="$PWD/target/nihime-ime" cargo test --locked -p nihime-ime -- --include-ignored
```
