# Chronological manuscript benchmark

[Reproduction commands](../../tools/ime-bench/README.md#chronological-manuscript-replay)

| Aozora Bunko edition | Body characters | Ruby spans | Eligible |
|---|---:|---:|---:|
| [こころ](https://www.aozora.gr.jp/cards/000148/files/773_14560.html) | 162,443 | 4,567 | 4,336 |
| [坊っちゃん](https://www.aozora.gr.jp/cards/000148/files/752_14964.html) | 88,990 | 3,042 | 2,839 |
| [銀河鉄道の夜](https://www.aozora.gr.jp/cards/000081/files/456_15050.html) | 38,929 | 693 | 594 |
| [人間失格](https://www.aozora.gr.jp/cards/000035/files/301_14912.html) | 73,885 | 391 | 354 |

Each book contributes 120 observations at evenly spaced midpoints in the eligible ruby sequence. No candidate inspection or frequency filter is used for sampling. Eligibility requires at least 5,000 preceding characters, a kanji-only base (including 々), and a hiragana reading encodable by the preview. Line breaks count as characters. We strip ruby readings from the body and use only text strictly before the start of the target. Each new prefix includes the original earlier text regardless of earlier predictions. This simulates composing an accurate manuscript with corrections.

One Akaza and Zenz pass provides identical replies to four independent compositions. Local context stays enabled in all four. Only document modes use the full prefix for frequency. Personal modes independently simulate choosing the exact spelling after scoring if it appeared below first place. They start fresh per work and learn only from sampled corrections. The actual user's profile is never opened. Every reading must round-trip through romaji. A missing model reply or an error aborts the run.

## Results

| Policy | First | First two | First five | In pool | Fixed first | Lost first |
|---|---:|---:|---:|---:|---:|---:|
| Base | 149 | 180 | 257 | 278 | — | — |
| Document | 157 | 200 | 263 | 278 | 9 | 1 |
| Personal | 151 | 186 | 256 | 278 | 2 | 0 |
| Both | 158 | 203 | 263 | 278 | 10 | 1 |

| First choice by book | Base | Document | Personal | Both |
|---|---:|---:|---:|---:|
| こころ | 38 | 41 | 38 | 41 |
| 坊っちゃん | 37 | 38 | 37 | 38 |
| 銀河鉄道の夜 | 36 | 37 | 38 | 38 |
| 人間失格 | 38 | 41 | 38 | 41 |

Across 480 positions the two policies together raised first-choice accuracy from 31.04% to 32.92% and top-two coverage from 37.50% to 42.29%. For the 158 positions where the exact target appeared at least three times earlier, first-choice hits went from 38 to 47 and top-two hits from 45 to 66. This subgroup is defined by the target and is descriptive only. On the remaining 322 positions the combined policy gained one first choice and lost one.

In 坊っちゃん at offset 88,660, 清 moved from second to first for きよ after 92 literal occurrences. In 銀河鉄道の夜 at offset 21,361, a separate replay confirmed the sole first-choice regression. For ぼく the prefix contained 木 six times and 僕 twice. The document rule promoted 木 above the correct 僕 without checking earlier readings or word boundaries. Future tests should distinguish evidence for a spelling from evidence for a reading and spelling together.

Median combined reply-ranking time was 0.70 ms and p95 was 2.50 ms in this debug build. Timings cover applying the shared replies only. They exclude conversion, profile writes, UI and rendering. Fixed replay order may affect timings.

All four modes lacked the exact target in 202 pools. Reordering alone cannot recover those cases. Literary ruby often covers rare spellings or only the stem before okurigana, and an exact match penalizes modern equivalents. This sample measures reproduction of these editions, not everyday Japanese accuracy. Four novels with two by the same author cannot represent technical, legal or business manuscripts. No commercial IME was run.

## Ruby dictionary replay

The same 480 positions and previous spelling counts matched the original run. The four control modes reproduced every archived target rank. The new modes use the same worker replies, with a separate dictionary per composition. The runner streams earlier ruby spans as UTF-8 byte ranges and readings. The engine obtains the spelling from the visible prefix. Current and future annotations are excluded. Two empty text bases in こころ are omitted. Neither was an evaluation target.

| Mode | First | First two | First five | In pool |
|---|---:|---:|---:|---:|
| Previous document and personal learning | 158 | 203 | 263 | 278 |
| Document with ruby | 208 | 286 | 353 | 364 |
| Document with ruby and personal learning | 208 | 286 | 353 | 364 |

| Book | Previous first | New first | Newly in pool |
|---|---:|---:|---:|
| こころ | 41 | 54 | 27 |
| 坊っちゃん | 38 | 57 | 28 |
| 銀河鉄道の夜 | 38 | 51 | 19 |
| 人間失格 | 41 | 46 | 12 |

Relative to the previous combined policy, 86 of 202 missing targets entered the pool. All 86 had an exact prior ruby pair. Of those, 37 became first. Another 14 existing candidates rose to first and one first choice fell to second. Personal learning made no additional rank changes in the ruby run. The 158 positions with at least three previous literal matches rose from 47 to 86 first-choice hits. Median and p95 reply processing times were 0.158 and 1.445 ms for the new combined policy, excluding model inference, profile updates and display. Matching annotations skip the full-text frequency scan.

At offset 21,361 in 銀河鉄道の夜, two earlier annotations for 僕 restored first place for ぼく. At offset 72,858 in こころ, one prior 浪 annotation for なみ displaced the correct 並. A reading can have several valid spellings even if the document has annotated only one. The results apply to ruby-rich editions with earlier annotations already available. Generalization to ordinary manuscripts with sparse ruby remains untested. The 116 remaining pool misses still require other evidence.

## Confirmed conversions without ruby

The same 480 sampled positions matched the prior archive, including all six control ranks. The new no-ruby modes pass no annotations to the converter. They use the reading as simulated keyboard input. After scoring, the replay accepts the correct first choice with Enter or explicitly picks the correct lower candidate. A missing spelling contributes no mapping. The rest of the manuscript remains available for literal counts only. The optional personal profile records explicit picks only. Temporary profiles and confirmed spans are independent for each book and policy.

| Mode | First | First two | First five | In pool |
|---|---:|---:|---:|---:|
| Document frequency | 157 | 200 | 263 | 278 |
| Frequency and confirmations | 159 | 203 | 262 | 278 |
| Frequency and personal learning | 158 | 203 | 263 | 278 |
| Frequency, personal learning and confirmations | 159 | 203 | 262 | 278 |
| Ruby, frequency and personal learning | 208 | 286 | 353 | 364 |
| All sources | 208 | 286 | 353 | 364 |

With personal learning on and ruby hidden, 28 positions repeated an earlier confirmed reading and 20 repeated an exact pair. Only two target ranks changed. In 銀河鉄道の夜 at offset 29,365, たれ → 誰 moved from second to first after two confirmations. At 36,459, こと → 殊 moved from fifth to sixth after 琴 had been accepted. No previously absent targets were recovered. In the 158 frequent-spelling cases, first-choice hits rose from 47 to 48.

The ruby-enabled runs have identical ranks because every sampled conversion falls on an annotated span. Ruby overrides overlapping confirmation evidence. The sparse sample simulates only 120 confirmation opportunities per book and does not capture manual assembly of out-of-pool words. It gives limited evidence about continuous typing or mixed annotated and unannotated documents.
