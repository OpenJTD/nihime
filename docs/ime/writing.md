# Continuous writing replay

[Reproduction commands](../../tools/ime-bench/README.md#continuous-writing) and [pinned Aozora editions](manuscript.md).

The replay follows the first 4,000 characters of each of four books from the beginning. It converts all eligible kanji spans in order. Ruby readings supply 423 inputs. For 827 unannotated inputs, a complete kanji run has exactly one kana reading in the okuri-nasi section of the local SKK dictionary. Those readings are estimates, not human labels. The SKK resource is also used by the conversion engine. Its coverage selects easier examples, so absolute scores should not be compared with the earlier 480 ruby-only positions.

Each request uses only the original text up to the caret. Non-target text and out-of-pool spellings enter later prefixes verbatim without producing a confirmation. The worker answers once per position. Five independent policies consume those replies. All use local context. Document modes add literal frequency. The confirmations-only and merged modes accept the target after scoring by Enter when first or by explicitly choosing it when available lower down. Ruby-enabled modes see the earlier eligible ruby annotations even if a previous spelling was absent from the pool. Where the same span is both confirmed and annotated, explicit ruby wins. Personal profiles are disabled.

At the first target at or beyond character 2,000 in each book the two confirmation histories are written to temporary files and decoded. The run aborts on empty restoration or a byte mismatch after re-encoding. The model remains warm. Separate desktop tests reopen real ODT and JTD files in a new editor. Every book starts with fresh histories.

A pick is a target available below first place. Forward steps sum rank minus one for available targets, assuming forward-only movement. This proxy excludes initial conversion, Enter, reverse cycling, clicks and manual reconstruction. The logs cannot measure actual elapsed writing time or the keystrokes needed for missing words.

## Results

| Policy | First | First five | In pool | Picks | Forward steps |
|---|---:|---:|---:|---:|---:|
| Local context | 712 | 917 | 978 | 266 | 858 |
| Document frequency | 712 | 920 | 978 | 266 | 803 |
| Frequency and confirmations | 750 | 940 | 978 | 228 | 605 |
| Frequency and ruby | 717 | 930 | 985 | 268 | 787 |
| Frequency and merged dictionary | 750 | 946 | 985 | 235 | 617 |

The merged dictionary moved 38 targets into first place and displaced no correct first choices relative to frequency. Of those gains, five were annotated inputs (141 to 146 of 423) and 33 were dictionary-derived inputs (571 to 604 of 827). On the 978 targets available to both policies, forward steps fell from 803 to 609, a 24.2% reduction. Seven extra targets entered the merged pool and required eight more steps. Confirmations alone matched the merged first-choice score. Ruby helped coverage and top-five ranking. The merged policy still missed 265 targets entirely.

| Portion of each opening | Events | Frequency first | Merged first | Net gain |
|---|---:|---:|---:|---:|
| 0–10% | 139 | 78 | 79 | 0.72 pp |
| 10–30% | 258 | 147 | 151 | 1.55 pp |
| 30–60% | 361 | 203 | 215 | 3.32 pp |
| 60–100% | 492 | 284 | 305 | 4.27 pp |

| Opening | Events | Frequency first | Merged first |
|---|---:|---:|---:|
| こころ | 398 | 229 | 234 |
| 坊っちゃん | 379 | 183 | 200 |
| 銀河鉄道の夜 | 196 | 98 | 111 |
| 人間失格 | 277 | 202 | 205 |

Each position was checked against the source stream. The larger gain later in the excerpts is consistent with accumulating evidence. The mix of words and books also changes between intervals, so this does not isolate the effect of time or predict performance over a complete novel.
