# Nihime Japanese input feasibility · 2026-12-29

[Run the Apple Silicon desktop preview](prototype.md)

[Paired Nihime and Apple results](paired-2026-12-29.md) · [Continuous writing and correction learning](paired-writing.md) · [Benchmark runner](../../tools/ime-bench/README.md)

**Recommendation** — Keep a Rust conversion crate in the Nihime workspace. Show Akaza immediately. For an ambiguous word, asynchronously score same-reading alternatives with nearby document text. For longer phrases, offer a separately generated zenz candidate. Keep the original result accessible. The length-dependent policy is a proposal. The measurements below test its components separately.

[Source inspection and license inventory](sources.md) · [Reproduction script](bench/reproduce.sh) · [Public task indicators](bench/public-stats.json) · [Local contrast cases](bench/cases.txt) · [Local measurements](bench/results.csv)

## Public evaluation

[AJIMEE-Bench JWTD_v2/v1](https://github.com/azooKey/AJIMEE-Bench/tree/401666cd56d1a570c2021798b64b6da4396bfd45/JWTD_v2/v1), all 200 inputs, single run. Exact match against any accepted output, without normalization. No user history. Akaza receives the current reading alone. Zenz gets up to 40 preceding characters when available. The split without context provides the closest input-matched comparison. Akaza's own evaluator can tokenize prior text with Vibrato, which was not run here.

| Method | No context /100 | Left context available /100 | Total /200 | Accuracy | Median / p95 ms |
|---|---:|---:|---:|---:|---:|
| Akaza first candidate | 77 | 59 | 136 | 68.0% | 3.52 / 13.21 |
| Accept greedy output only inside pool, else Akaza | 78 | 65 | 143 | 71.5% | generation + Akaza |
| Score Akaza pool with zenz | 79 | 70 | 149 | 74.5% | 307.03 / 910.93 extra |
| Unconstrained zenz greedy | 89 | 81 | 170 | 85.0% | 83.79 / 247.06 |

- The first output from each distinct segmentation covered 145 answers. The experimental pool covered 151. Scoring corrected 14 misses and lost one correct Akaza answer. This prototype spends substantial time scoring near-duplicate long phrases sequentially.
- Greedy corrected 41 Akaza errors but introduced 7. It produced 29 accepted answers outside the pool. Pool plus greedy contained a correct result on 180/200 inputs. This 90% is an oracle ceiling for this candidate set. It is not achieved top-1 accuracy. One invalid or capped generation counted as wrong.
- Keep both routes visible until a held-out test establishes a safe selection rule. Validate generated readings and fixed user edits before committing or learning. Reject invalid UTF-8, repeated output and overlong generation. Use composition IDs, discard stale replies, and freeze ordering after manual selection.

## Controlled document editing test

Sixteen readings with two intended spellings each, plus eight easy sentences. [Inputs](bench/cases.txt) are reading, left context, right context and target separated by vertical bars. No user files were used. With context hidden, each identical reading has conflicting labels, so a deterministic top-1 system can get at most 16/32. These figures measure disambiguation on selected pairs, not everyday writing accuracy.

| Visible text | Akaza | Greedy | Pool scoring | Accept only inside pool | Greedy median / p95 ms | Scoring median / p95 ms |
|---|---:|---:|---:|---:|---:|---:|
| Reading only | 14/32 | 12/32 | 13/32 | 13/32 | 17.52 / 341.87 | 62.10 / 71.32 |
| Left | 14/32 | 31/32 | 31/32 | 31/32 | 27.00 / 31.37 | 71.85 / 82.30 |
| Left and right | 14/32 | 31/32 | 32/32 | 31/32 | 37.92 / 46.25 | 83.31 / 95.41 |
| Easy sentences | 8/8 | 8/8 | 8/8 | 8/8 | 41.16 / 62.69 | 168.11 / 232.94 |

Akaza median / p95 was 0.38 / 1.24 ms for the pairs and 1.34 / 2.69 ms for easy sentences. All three neural passes agreed in each condition. Both uncontextualized あめ items failed greedy decoding. For ご飯を食べるために［はし］を持つ。, unconstrained output was は子 while scoring selected 箸. Alternative expansion raised target coverage from 14 to 32 on the pairs. A single extra correct answer does not establish a broad right-context gain.

## Method and scope

- Apple Silicon arm64, 48 GiB, macOS, Cargo 1.94.1 stable release, Python 3.12, CPU only, 2 requested inference threads. Akaza v2026.1229.0, matching default model, EUC-JP SKK-JISYO.L, default weights, in-memory dictionary build, no cache. Public run initialization took 1.044 s. Backend v4 reported b4846. The 73,871,936-byte zenz-v3.2-small Q5_K_M GGUF was verified against its repository hash.
- [Rust probe](bench/probe.rs) requests 10 paths. Use up to three unique path heads, then change one segment of the top path at a time, inspecting up to 12 same-position alternatives per segment and limiting the pool to ten unique strings. This left-to-right heuristic can miss later corrections. It is not exhaustive top-k string search.
- [Scorer](bench/score.cpp) uses the upstream C backend with our own prompt and decoding loop. Greedy stops at EOS or 160 tokens. Pool scoring sums conditional log probabilities including EOS, reusing prompt tokens except the final token, without length normalization or Akaza cost interpolation. No Swift converter, stock azooKey UI, ATOK, GPU, WASM or editor latency was measured.
- Timers exclude model loading, interprocess transfer and UI. Akaza includes candidate expansion. Public times use the first retained Akaza call after one warmup per input and a single neural run in batches of 25. Local times use five retained Akaza calls and three shuffled neural passes after two warmups. Median and nearest-rank p95 are per stage. No latency guarantee is implied.
- Run `bash bench/reproduce.sh` from this folder with Apple Silicon macOS, Xcode, Git, Cargo stable and Python 3.12. Inspect downloaded executable artifacts before use. The script pins both source revisions and verifies five artifact hashes. It patches only the nine stale workspace version fields in the temporary Akaza lock. The scratch directory remains for inspection. Allow about 1 GiB plus Cargo caches. No model training is involved.
- [Public rows](bench/public-stats.json) follow input order. Columns are left-context present, Akaza correct, path hit, pool hit, greedy correct, scoring correct, gated correct, invalid/capped, greedy in pool, greedy µs, scoring µs, Akaza µs, gate corrected, gate regressed. Local [Akaza TSV](bench/ak.tsv) contains reading, µs, unique count, pipe-joined path heads and each pool entry. The last two columns in the local CSV are neural times in µs.
