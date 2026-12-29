# Comparing Nihime and installed Japanese input methods

Run from the Nihime repository root. Requirements are the [desktop prototype](../../docs/ime/prototype.md), macOS with Xcode, Python 3.12 and Cargo. The benchmark has no additional package dependencies. It never installs or activates a trial.

## Prepare once

```sh
# Only if the desktop preview has not been prepared
bash scripts/prepare-ime.sh

bash tools/ime-bench/build.sh
bash tools/ime-bench/fetch-aj.sh
python3 -B tools/ime-bench/test_bench.py
target/ime-bench/IMEBench.app/Contents/MacOS/host
```

The last command lists available keyboard input source IDs. Keep a record of the OS, product build, exact input source, live conversion, cloud settings, dictionaries and learning state for each session. Do not change those settings between resumed batches. Use a fresh label after updating any model, helper, input method or preference. The build and downloads stay under target.

## Pilot and resume

```sh
python3 tools/ime-bench/bench.py nihime --suite all --limit 3
python3 tools/ime-bench/bench.py nihime --suite all --limit 240
python3 tools/ime-bench/bench.py macos --suite all --label clean --limit 240
python3 tools/ime-bench/report.py target/ime-bench/all-nihime-baseline.jsonl target/ime-bench/all-macos-clean.jsonl
```

Limit is the cumulative stopping point. Each line after the manifest records a completed item. Ctrl-C stops the parent. The native child normally restores the previous input source on EOF or focus loss. Keep the benchmark window active and avoid typing until it finishes. Check the menu bar after abnormal termination. Do not run two copies against the same label. An interrupted final JSON line should be inspected before removing just that partial line. The runner rejects broken row order or changed metadata. A rebuilt binary may require a new label.

## Inputs and scoring

- `local` uses 16 pairs of controlled homophones and eight short sentences. `aj` reads [AJIMEE-Bench JWTD v2/v1](https://github.com/azooKey/AJIMEE-Bench/tree/401666cd56d1a570c2021798b64b6da4396bfd45) under CC BY-SA 3.0. `all` concatenates those sets. Public questions are fetched by hash and stay outside Git. Results omit literal answers, candidates and context.
- `anthy` reads the [Anthy corpus in Akaza](https://github.com/akaza-im/akaza/tree/a468d632981f3e973da296e5ecd1040640421c45/default-model/anthy-corpus) locally. It joins segments and deduplicates reading/answer pairs. Check coverage with `python3 tools/ime-bench/bench.py inventory --suite anthy`. Start at 40 and increase to at most 10000. This is a scale and regression test. Akaza has been tuned on related data, so avoid claims of independent generalization. These samples do not provide balanced coverage of specialized vocabulary, typos or business Japanese.
- Both adapters use the same deterministic roman keys. Unsupported characters and inputs over 96 keys are excluded before either run. Nihime also verifies the actual reading. The native host cannot independently inspect all readings during live conversion.
- Nihime calls the desktop Composition and Worker, waits for the final reply and retains first and final timing. A neural failure leaves the statistical result and a failure flag. Native input uses local window events only. It reads the entire marked replacement after one Space and a 120 ms settling interval, without confirming into user documents. The native timer includes the 8 ms key pump and excludes settling and preceding live input. Do not compare these timers directly. Neither adapter measures human correction effort or peak memory.
- Exact match accepts any reference. CER sums code point edit distances to the closest reference and divides by the sum of those reference lengths. Only paired valid observations enter the report. Top five applies to Nihime only. The desktop candidate ordering deliberately keeps a newly generated long answer behind Akaza's first choice.

## ATOK trial plan

The [official Mac instructions](https://www.atok.com/try/howto.html) describe a 30-day trial after selecting the trial button, without cloud services, the station-name conversion dictionary or Mac Smart Link. This page does not establish permission to run a bulk automated benchmark or publish results. Review the applicable trial terms before activation and keep publication separate. Do not use private documents. Keep the trial unstarted through preparation.

1. **Before activation** freeze input hashes, pilot Nihime and Apple, check disk space, and record dictionary and learning settings. Confirm that comparing the intended versions and options is meaningful.
2. **Days 1–2** after approval and terms review, select the installed ATOK Japanese input mode from the host listing. Run three cases. Verify the displayed reading, first Space, and candidate behavior manually. Stop on auto-commit, stale context, focus loss or differences in key bindings.
3. **Days 3–5** finish the common suite. Check paired coverage and failures. Measure a short slice of Anthy to estimate wall time. If allowed and useful, increase the cumulative limit in batches. Use a dedicated session, since macOS requires focus.
4. **Days 6–21** keep a fixed baseline and test Nihime changes with new labels. Record any dictionary or OS changes. Test learning or correction cost separately with consent. The host discards composition and cannot measure deliberate learning.
5. **Days 22–30** validate against a reserved set, repeat a control slice if settings drifted, then archive permitted numerical summaries and version information before expiry.

For an installed and authorized product, substitute the exact input mode ID reported by the host. The source name must include the product name. These adapters share a native host and have not been verified with ATOK or Google.

```sh
python3 tools/ime-bench/bench.py atok --source "$ATOK_SOURCE" --suite all --limit 3
python3 tools/ime-bench/bench.py atok --source "$ATOK_SOURCE" --suite all --limit 240
python3 tools/ime-bench/report.py target/ime-bench/all-nihime-baseline.jsonl target/ime-bench/all-atok-baseline.jsonl
```

## Chronological manuscript replay

From the repository root, use the prepared Nihime models and the pinned Aozora Bunko editions. No system input source is used. Skip the download loop if the four files are already present.

```sh
mkdir -p target/ime-bench/aozora
for book in 000148/files/773_14560 000148/files/752_14964 000081/files/456_15050 000035/files/301_14912; do
  curl -fsSL --max-time 30 --max-filesize 3000000 "https://www.aozora.gr.jp/cards/$book.html" -o "target/ime-bench/aozora/${book##*/}.html" || exit 1
done
cargo build --offline --locked -p nihime-ime --example manuscript
python3 -B tools/ime-bench/manuscript.py
```

The runner verifies each edition's SHA-256, resets temporary profiles between books, and writes positions, prior counts, ranks and ranking times to `target/ime-bench/manuscript-confirmed.jsonl`. It compares the six control conditions with `target/ime-bench/manuscript-ruby.jsonl` when available. See [method and results](../../docs/ime/manuscript.md).


## Continuous writing

Use the same pinned HTML and prepared models as the manuscript replay. Run `cargo build --offline --locked -p nihime-ime --example manuscript` and `python3 -B tools/ime-bench/writing.py`. This reads the existing SKK dictionary and four texts locally. The output at `target/ime-bench/writing.jsonl` contains only positions, source flags, target ranks and ranking times. [Evaluation protocol](../../docs/ime/writing.md).
