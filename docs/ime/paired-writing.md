# Continuous writing and confirmation learning

**Nihime put the published spelling first more often on these excerpts. Apple did better on the first repeat after a shared correction.** Across four novel openings, Nihime with document confirmations got 750 of 1,250 first choices right (60.00%). The active Apple pass got 647 (51.76%). The 103-hit gap includes differences in the starting rankings. The two measured changes were much closer.

## Findings

- **Repeated words.** In Nihime, document confirmations added 38 hits without displacing a correct first choice. All 38 came from 414 positions with a previous occurrence of the same reading and spelling in the book. That slice rose from 270 to 308 first choices (65.22% to 74.40%). On Apple the same slice rose from 240 to 266 (57.97% to 64.25%).
- **Starting conditions.** Before confirmations Nihime led by 97 hits. Nihime then gained 38 (3.04 percentage points). Apple gained 37 and lost five for a net change of 32 (2.56 points). Even on 689 readings appearing for the first time across the four books Apple gained six net hits. The 0.48-point difference in changes cannot isolate how much Apple learned.
- **After an earlier confirmation.** Both engines had already confirmed the same pair in the same book at 329 positions. Nihime rose from 263 to 290 hits, Apple from 239 to 263. Both added correct first choices on this common subset.
- **First repeat after a correction.** Both engines first corrected the same pair at the same position in 31 cases with a subsequent occurrence. On that next occurrence, Apple rose from 2 to 13 first choices and Nihime from 4 to 8. Five were first for both, eight for Apple alone and three for Nihime alone. This small, selected comparison is a reason to examine how quickly a single explicit choice affects Nihime.
- **Search depth.** Among the first five positions Nihime reached 940 targets and Apple 886. At ten positions Apple reached 983 and Nihime 978. Apple alone reached 73 and Nihime alone 68. Neither reached 199. Expanding coverage and promoting a known choice solve different problems.
- **Other Nihime features.** Adding the personal profile to document confirmations brought first choices from 750 to 752. Adding earlier ruby to the document dictionary reached seven additional targets within ten. With all three enabled, 752 were first, 951 were within five and 985 were within ten.

## Why the next occurrence differs

In the [document dictionary](../../crates/nihime-ime/src/dictionary.rs), a single observation inside a phrase normally places a learned spelling just behind the context candidate. The dictionary can promote it after two observations if there is only one spelling for the reading and the reading has at least two kana. Isolated input has a separate rule. When the dictionary has a match, [the ranking code](../../crates/nihime-ime/src/lib.rs) uses it ahead of the personal profile.

All eight cases where only Apple was correct on the first shared retest had the same pattern in Nihime. The target was second. The reading had at least two kana, a single earlier confirmation and no competing spelling in the document dictionary. All eight occurred inside prose. Four came from こころ, two from 銀河鉄道の夜 and one each from the other two books.

A broader check using only earlier information identified 29 positions with one prior explicit correction in running text. The next spelling was the same in 26 cases. It was already first in four and second in 22. Three positions required a different spelling, and the current first choice was correct for two of them. Automatically promoting the previous spelling could displace those two hits. This is a diagnostic on the existing rankings. No new ranking policy was run.

Only 14 of the 31 shared retests had a second repeat. Within those same 14 cases, Nihime was first on six initial repeats and 11 second repeats. Apple was first on four and six respectively. The mix changes when requiring another occurrence, so the full set of 31 and the smaller set of 14 cannot show a time trend by themselves.

The 38 gains in Nihime came from 14 distinct combinations of book, reading and spelling. Two combinations accounted for 21 of them. The gain describes saved choices in this replay. Its size may vary substantially in a document with fewer repetitions.

## Checks on the comparison

- The 423 readings taken directly from ruby gave 146 first choices for Nihime and 115 for Apple. The 827 inferred readings contributed 72 of the overall 103-hit difference. The ruby-only result is a useful separate check because the conversion engine shares the SKK resource used for inference.
- The first active Apple selection had an uncertain outcome. All 39 occurrences of that book, reading and spelling were already first in both engines and both conditions. Excluding the entire pair leaves the net gains unchanged at 38 and 32. It does not appear in the 31 shared retests.
- Every first-choice change is paired by position. In the cross-engine table, “gained” means first for Nihime alone and “lost” means first for Apple alone. A target reached within the search budget need not have a verified commit. Apple reached 983 targets and verified 982 commits.
- “Personal profile” and “earlier ruby” in the tables also include document frequency. All Nihime conditions use the same local context. The measurements cover four 4,000-character openings and cannot establish overall IME quality, speed or the behavior of a fresh Apple profile.

## Method

[Commands and resumption](../../tools/ime-bench/README.md#apple-and-nihime-on-continuous-manuscript-input) · [Corpus and reading rules](writing.md) · [Pinned editions](manuscript.md)

The four Aozora Bunko openings supplied 1,250 ordered events in 16,000 characters. Each event converts one eligible kanji span. All earlier text, including any correction, is present in both editors. Non-target text enters verbatim. The adapters compare the spelling with the answer only after conversion. No later text enters the request. Of the readings, 423 came from ruby and 827 were estimated by reversing the same SKK dictionary used by Akaza. Estimated readings select a particular subset of words and can favor Nihime. The results describe this span-level task.

A first-choice hit requires an exact match with the published spelling at the first conversion action. Apple uses the entire marked replacement 120 ms after the first Space. Live conversion can already show another spelling before Space. Nihime uses the final composition list after both Akaza and Zenz replies. The search budget is ten Space positions on Apple and ten list positions on Nihime. A position on Apple can repeat an earlier candidate. Neither elapsed writing time nor human correction cost was measured.

### Apple

The first pass pressed Escape without Return and checked that the prefix survived unchanged. The probe paused after 639 positions and the active pass after 1,147 when the benchmark window lost focus. Both resumed at the next unrecorded event and checked the saved input digest. The second pass scored each first choice before walking further through the candidates. Only an exact match could receive Return. A verified commit required both the end of marked text and the exact original prefix plus target. A search miss was cancelled. The host sent events only to its own AppKit window using `com.apple.inputmethod.Kotoeri.RomajiTyping.Japanese`.

Apple used the existing Mac profile. Neither the personal dictionary nor the learning state was reset. The logs record preedit categories, ranks and confirmation outcomes without the candidate strings. It cannot identify which selections the system retained. Order, live conversion, existing preferences and learning across books can all affect the second pass. Compare changes on previously confirmed targets with changes on readings seen for the first time. [Apple explains how Space and Return work](https://support.apple.com/guide/japanese-input-method/jpim10265/mac) and [how Private Mode affects learning](https://support.apple.com/guide/japanese-input-method/jpime16330d9/mac).

#### Session record

The local run `mac27` used the development checkout at `f94ec8c` plus the paired runner changes on 29–30 December 2026 KST. The first active target matched at the first Space. The original host sent one Return but failed its final composition check. The pre-Return receipt preserves its rank. The record has `commit: null` and an unknown preedit. It counts for ranking, contributes no verified feedback, and was never retried.

The revised host added an input-key check and logged the preedit category, the number of distinct spellings seen and the Return count. It rechecks the exact marked target before a second Return if that target remains marked. The code that types the reading, waits and scores Space was identical across the two builds. The probe used the first build and the active pass used the revised build from the second target onward. The two hashes are listed below.

The three local logs under `target/ime-bench/continuous-mac27-*.jsonl` contain no manuscript strings. The original first-target receipt is kept separately in `continuous-mac27-first-receipt.json`. Running `python3 -B tools/ime-bench/paired_writing_report.py --label mac27` on this checkout recomputes the tables without sending keys. These selections may affect future personal candidates on this Mac. ATOK was not used.

### Nihime

The Rust adapter uses the same worker replies for all eight policies. Each policy sees the same original prefix and its own earlier feedback. Document frequency is the comparison point for both learning modes. Personal profiles start empty, learn only from explicit non-first selections and carry across books. The document dictionary records every successful exact confirmation including first choices. It starts afresh for each book and is saved, decoded and verified around character 2,000. The optional ruby conditions add only annotations from earlier eligible positions. The main cross-engine comparison omits this extra markup and uses document confirmations with personal learning off.

The five policies shared with the earlier [continuous writing replay](writing.md) reproduced every earlier candidate rank at all 1,250 positions. The input digest covers the order, prefixes, targets, readings and roman keys. Repeated events share the same book, reading and spelling. Earlier correction means the engine previously confirmed a lower candidate for that pair. The next occurrence after the first correction counts each book, reading and spelling at most once per engine, even if the target is missed on that next attempt. The joint slice requires both engines to have their first correction at the same earlier occurrence. A new reading is counted once across the four openings. Slices overlap and repeated observations in four books do not represent independent samples of all Japanese writing.

## Paired replay

Input digest `9892f79d39767a00f0bb1a0b342eaab032c47d3d2ad7a4f9c8c582ef42fb2b54`

macOS 27.2.1 · Apple probe `1eda4fbd86f8` · Apple active `2ec5b48976bb` · Nihime adapter `60f28eb893a6`

| Condition | First / 1250 | Rate | Repeated first / 414 | Within 5 | Within 10 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Apple · cancelled | 615 | 49.20% | 240 | — | — |
| Apple · selective confirmation | 647 | 51.76% | 266 | 886 | 983 |
| Nihime · local context | 712 | 56.96% | 270 | 917 | 978 |
| Nihime · document frequency | 712 | 56.96% | 270 | 920 | 978 |
| Nihime · document confirmations | 750 | 60.00% | 308 | 940 | 978 |
| Nihime · personal profile | 716 | 57.28% | 272 | 939 | 978 |
| Nihime · profile and confirmations | 752 | 60.16% | 308 | 945 | 978 |
| Nihime · earlier ruby | 717 | 57.36% | 275 | 930 | 985 |
| Nihime · confirmations and ruby | 750 | 60.00% | 308 | 946 | 985 |
| Nihime · profile, confirmations and ruby | 752 | 60.16% | 308 | 951 | 985 |

### Target reached by each search budget

The selective Apple pass and Nihime document confirmations use the same targets. A Space press on Apple can revisit a spelling. Nihime counts list entries.

| Budget | Both | Apple only | Nihime only | Neither |
| --- | ---: | ---: | ---: | ---: |
| 1 | 611 | 36 | 139 | 464 |
| 5 | 832 | 54 | 108 | 256 |
| 10 | 910 | 73 | 68 | 199 |

### Apple · no Return to selective Return

| Slice | N | Before / left | After / right | Gained | Lost | Δ pp |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| All events | 1250 | 615 | 647 | 37 | 5 | +2.56 |
| First occurrence of reading across books | 689 | 334 | 340 | 7 | 1 | +0.87 |
| Earlier same pair in book | 414 | 240 | 266 | 27 | 1 | +6.28 |
| Earlier confirmation by both | 329 | 239 | 263 | 25 | 1 | +7.29 |
| Earlier correction by both | 85 | 9 | 26 | 17 | 0 | +20.00 |
| Next occurrence after first correction by both | 31 | 2 | 13 | 11 | 0 | +35.48 |
| Earlier confirmation by this engine | 349 | 239 | 265 | 27 | 1 | +7.45 |
| Earlier correction by this engine | 116 | 13 | 34 | 22 | 1 | +18.10 |
| Next occurrence after first correction by this engine | 54 | 5 | 20 | 16 | 1 | +27.78 |
| Ruby reading | 423 | 106 | 115 | 11 | 2 | +2.13 |
| SKK reading | 827 | 509 | 532 | 26 | 3 | +2.78 |
| こころ | 398 | 202 | 212 | 10 | 0 | +2.51 |
| 坊っちゃん | 379 | 135 | 146 | 13 | 2 | +2.90 |
| 銀河鉄道の夜 | 196 | 89 | 92 | 5 | 2 | +1.53 |
| 人間失格 | 277 | 189 | 197 | 9 | 1 | +2.89 |

### Nihime · frequency to document confirmations

| Slice | N | Before / left | After / right | Gained | Lost | Δ pp |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| All events | 1250 | 712 | 750 | 38 | 0 | +3.04 |
| First occurrence of reading across books | 689 | 394 | 394 | 0 | 0 | +0.00 |
| Earlier same pair in book | 414 | 270 | 308 | 38 | 0 | +9.18 |
| Earlier confirmation by both | 329 | 263 | 290 | 27 | 0 | +8.21 |
| Earlier correction by both | 85 | 27 | 51 | 24 | 0 | +28.24 |
| Next occurrence after first correction by both | 31 | 4 | 8 | 4 | 0 | +12.90 |
| Earlier confirmation by this engine | 359 | 270 | 308 | 38 | 0 | +10.58 |
| Earlier correction by this engine | 116 | 36 | 72 | 36 | 0 | +31.03 |
| Next occurrence after first correction by this engine | 45 | 8 | 15 | 7 | 0 | +15.56 |
| Ruby reading | 423 | 141 | 146 | 5 | 0 | +1.18 |
| SKK reading | 827 | 571 | 604 | 33 | 0 | +3.99 |
| こころ | 398 | 229 | 234 | 5 | 0 | +1.26 |
| 坊っちゃん | 379 | 183 | 200 | 17 | 0 | +4.49 |
| 銀河鉄道の夜 | 196 | 98 | 111 | 13 | 0 | +6.63 |
| 人間失格 | 277 | 202 | 205 | 3 | 0 | +1.08 |

### Apple to Nihime · with confirmations

| Slice | N | Before / left | After / right | Gained | Lost | Δ pp |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| All events | 1250 | 647 | 750 | 139 | 36 | +8.24 |
| First occurrence of reading across books | 689 | 340 | 394 | 73 | 19 | +7.84 |
| Earlier same pair in book | 414 | 266 | 308 | 55 | 13 | +10.14 |
| Earlier confirmation by both | 329 | 263 | 290 | 38 | 11 | +8.21 |
| Earlier correction by both | 85 | 26 | 51 | 33 | 8 | +29.41 |
| Next occurrence after first correction by both | 31 | 13 | 8 | 3 | 8 | -16.13 |
| Ruby reading | 423 | 115 | 146 | 49 | 18 | +7.33 |
| SKK reading | 827 | 532 | 604 | 90 | 18 | +8.71 |
| こころ | 398 | 212 | 234 | 35 | 13 | +5.53 |
| 坊っちゃん | 379 | 146 | 200 | 63 | 9 | +14.25 |
| 銀河鉄道の夜 | 196 | 92 | 111 | 25 | 6 | +9.69 |
| 人間失格 | 277 | 197 | 205 | 16 | 8 | +2.89 |

### First matches by position in each opening

| Portion | N | Apple probe | Apple active | Nihime frequency | Nihime confirmations |
| --- | ---: | ---: | ---: | ---: | ---: |
| 0–10% | 139 | 67 | 72 | 78 | 79 |
| 10–30% | 258 | 135 | 135 | 147 | 151 |
| 30–60% | 361 | 171 | 181 | 203 | 215 |
| 60–100% | 492 | 242 | 259 | 284 | 305 |

### How concentrated were the gains?

38 new first choices came from 14 distinct book, reading and spelling combinations. The two most frequent accounted for 21.

### Nihime after one explicit correction

This slice uses readings of at least two kana, immediately after a letter, number or ー. Exactly one earlier confirmation of the reading in this book had to exist, and it had to come from below first place. The columns show observed ranks under the existing policy.

| Target | N | First | Second | Lower or absent |
| --- | ---: | ---: | ---: | ---: |
| Same spelling | 26 | 4 | 22 | 0 |
| Different spelling | 3 | 2 | 0 | 1 |

### Apple checks

- apple-probe had 448 matching kana preedits, 0 different kana, 802 other preedits and 0 unavailable.
- apple-confirm had 437 matching kana preedits, 0 different kana, 812 other preedits and 1 unavailable.
- The host verified 982 commits, including 336 non-first choices. It cancelled 267 searches and left 1 selection unverified.
- 982 verified commits required a second Return on the same marked target.
- 81 searches showed at least one duplicate. Space positions count actions and may revisit a candidate.

## Scope of document learning

The desktop preview keeps the regular document confirmation and ruby dictionary. Inside prose, one observation normally offers the spelling behind the contextual leader. Two matching observations can promote an unambiguous spelling for a reading of at least two kana. At a boundary, a single spelling can already lead.

A separate local experiment promoted an available spelling after one lower-ranked selection when the preceding phrase repeated or a kanji spelling could replace a suggestion containing hiragana that was absent from the document. On the original kanji sample it improved first choices from 750 to 761. We excluded that rule from the preview after testing competing spellings.

In a separate replay of up to 48,000 characters per book across 12 books, the experimental rule displaced 19 of 1,111 previously correct first choices in 1,163 interior hiragana conversions. All 19 fell to second. On 83 other-kanji targets it retained all 36 previous first choices. In 77 matched prompts with a repeated answer label it displaced all 61 previously correct homophone choices. These selected conflicts measure conversion requests, not directly entered kana or an overall typing error rate.

The boundary behavior also warrants caution. Of 220 boundary kana targets, the frequency-only condition led with the correct form 111 times. Both confirmation policies missed all 220 at first place. The single-correction rule and the additional conflict harness remain experimental and are excluded from this branch.
