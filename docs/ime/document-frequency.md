# Document frequency stress test · 2026-12-29

Run `python3 -B tools/ime-bench/document_frequency.py` after [benchmark setup](../../tools/ime-bench/README.md). The 96 conversions reuse 16 homophone pairs, with 48 distinct local prompts. A 5,222-character synthetic prefix contains 12 mentions of one spelling and two of its rival. Swapping the counts preserves the final 40 characters, cursor offset and following text. No user documents or learning history were used.

| Condition | Current first choice | Experimental frequency promotion | Fixed | Regressed |
|---|---:|---:|---:|---:|
| Neutral local prompt, intended spelling is frequent | 14/32 | 32/32 | 18 | 0 |
| Local evidence and frequency agree | 31/32 | 32/32 | 1 | 0 |
| Local evidence and frequency conflict | 31/32 | 0/32 | 0 | 31 |

The current worker returned identical candidate lists for identical local prompts even when the distant counts flipped. All targets appeared in the pool. The extra Python rule promotes the most frequent candidate if it occurs at least three times and leads the first choice by at least three literal matches. This rule was applied after collecting real candidates and is absent from the editor. No query position or answer was counted. The previous short-context test had different preceding text and cannot substitute for this control.

This deliberately extreme test measures sensitivity. It cannot predict gains on natural documents. The matching and opposing conditions assign frequency using known labels. Prefer evaluating frequency as a secondary suggestion, with independent documents, mixed topics, quotations and document switches. Count only available text, exclude the replacement span, and track changes to correct answers as well as gains. Test user history independently with the same document and reset it between conditions.

The installed neural helper was an offloaded macOS file. This run compiled the same local C++ source into a temporary directory and used the existing models, framework, Akaza executable and Rust benchmark binary.

## Integrated learning

Build with `cargo build --locked -p nihime-ime --example bench`. Run `python3 -B tools/ime-bench/learning.py` at the repository root. The earlier Python promotion experiment above now explicitly disables document ranking in Rust. The new comparison uses the same Rust composition and ranking code as the editor with real Akaza and Zenz replies. Profiles live in a temporary directory.

| First choice | Control | Learning | Fixed | Lost |
|---|---:|---:|---:|---:|
| Neutral prompt, frequent target | 14/32 | 32/32 | 18 | 0 |
| Context agrees with frequency | 31/32 | 31/32 | 0 | 0 |
| Context conflicts with frequency | 31/32 | 31/32 | 0 | 0 |
| Personal choice after process restart | 11/16 | 16/16 | 5 | 0 |
| Context conflicts with personal choice | 16/16 | 16/16 | 0 | 0 |
| Opposing document then blank document | 27/32 | 32/32 | 5 | 0 |

For each pair we explicitly selected the first listed spelling once and tested the same reading in a fresh process. The last two controls use document ranking without personal history. The final test alternates a document favoring the other spelling and an empty history with the same neutral prompt. Median time to first candidates over 96 document cases was 695 µs without and 754 µs with document ranking. These sequential runs include worker scheduling and exclude display and personal profile writes. The small difference is descriptive only.

A separate `bench.py nihime --suite all --label learning --limit 240` run matched the pre-learning first-choice outcomes on every eligible item with no invalid observations. Local pairs scored 32/32, sentences 8/8 and AJIMEE 116/157 (142 top-five hits, 3.52% CER). No personal history was provided. The synthetic tests use known targets and repeated prompts, so they demonstrate behavior and do not estimate accuracy on unseen manuscripts. Literal matches include substrings of longer words. The boundary heuristic cannot detect all meaningful contexts. See [usage and storage](prototype.md#learning).
