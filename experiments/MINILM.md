# Isolated MiniLM CPU rehearsal (#103, #107, #111)

Use Windows x64, AVX2 for the INT8 comparison, Python 3.11 x64, and the repository Rust compiler. Provision tokenizer.json, minilm.onnx and minilm-int8.onnx from models.json. The worker uses CPython 3.11.9 embedded (PSF), NumPy (BSD), ONNX Runtime (MIT), tokenizers (Apache-2.0) and packaging (Apache-2.0 or BSD). The embedded archive and four wheels are checked against SHA-256 pins in minilm_box.py before extraction. No dependencies are installed into the host Python. Review and update dependency versions before any distribution.

From the repository root in PowerShell, prepare assets once.

```powershell
New-Item -ItemType Directory -Force .build/minilm-offline | Out-Null
Invoke-WebRequest https://www.python.org/ftp/python/3.11.9/python-3.11.9-embed-amd64.zip -OutFile .build/minilm-offline/python-3.11.9-embed-amd64.zip
Get-Content experiments/requirements-win-py311.txt | Where-Object { $_ -match '^(onnxruntime|numpy|tokenizers|packaging)==' } | Set-Content -Encoding ascii .build/minilm-offline/wheels.txt
python -m pip download --only-binary=:all: --no-deps --require-hashes -r .build/minilm-offline/wheels.txt -d .build/minilm-offline
```

Run the following offline. Use fresh output directories for the generator and timing runs.

```powershell
python -B -m unittest discover -s experiments -p 'test_*.py'
rustc --edition 2024 experiments/box_probe.rs -o .build/mini-probe.exe
python -B experiments/check_box.py .build/mini-probe.exe
python -B experiments/minilm_box.py .build/minilm-offline .build/ph-models --variant int8
python -B experiments/minilm_box.py .build/minilm-offline .build/ph-models --variant fp32
python -B experiments/synthetic.py .build/ph-rehearsal-v1
python -B experiments/minilm_perf.py .build/minilm-offline .build/ph-models .build/ph-rehearsal-v1 .build/mini-perf-01
```

## Boundary

The worker receives only synthetic strings through an anonymous pipe. Only the program, interpreter switches and variant appear in the command line. The parent stages fresh copies of verified assets and trusted project files. It grants the MiniLM AppContainer read and execute access there. No mailbox, tools, user site packages or normal-process fallback. Verify the suspended worker's SID, zero capabilities and membership in the one-process job before sending anything. Enforce a 120-second deadline, 512 KiB input, 64 KiB output, 128 KiB diagnostics and a 1 GiB job process commit limit (2 GiB for the FP32 comparison). Diagnostics are discarded. Validate row count, types, finite values and score range. The containment probe checks a full input pipe, blocked sender on timeout, filesystem permissions, environment filtering and a loopback listener. It does not test external destinations, Graph credentials or every Windows policy.

## Scope of the measurements

Four controls cover Czech, English, Slovak and a long message ending with the positive reference. Each paragraph is split into chunks of up to 126 content tokens plus two special tokens. Mean pooling and L2 normalization precede cosine comparison. For each category, take the largest within-chunk difference of best positive and negative similarities. These controls reuse the single example reference pair. They cannot establish accuracy or a production threshold.

The performance script checks the exact checksum of the blind synthetic rehearsal input. It measures subject plus body with fixture tags stripped, without labels. It starts a fresh worker on each repeat and uses two CPU threads. The per-case timings include tokenization, model execution and comparison after loading and reference preparation. Wall time includes worker startup and IPC, excluding staging. Peak working set and peak commit come from the worker process. These are separate from overall client memory. CSV files contain only row indices, chunk counts and timings. No claim is made about UI latency, classification quality or the final packaged client.

## Local observations

Each INT8 run processed 1,000 synthetic cases in 3,289 chunks. Timing in ms, memory in bytes.

| Repeat | Wall | Median | P95 | P99 | Peak working set | Peak commit |
|---|---:|---:|---:|---:|---:|---:|
| 1 | 26204 | 13.03 | 30.43 | 203.48 | 452571136 | 540135424 |
| 2 | 25445 | 13.82 | 28.58 | 210.86 | 452276224 | 540344320 |
| 3 | 25701 | 13.91 | 34.75 | 221.10 | 452395008 | 540323840 |
| 4 | 24295 | 13.24 | 24.75 | 208.19 | 452386816 | 540315648 |
| 5 | 23678 | 12.87 | 29.97 | 200.99 | 452554752 | 540184576 |

Staged runtime and helpers occupied 112,553,140 bytes. INT8 model and tokenizer added 127,535,388 bytes. FP32 added 479,383,128 bytes and peaked at 913,797,120 bytes working set on the four control cases alone. This rules out that FP32 configuration for the current disk budget. The INT8 working set was below 500 MB here but commit exceeded it. The comparison still needs full application measurements.

## Development pilot with category references

**Decision for this pilot: leave alerts disabled.** Neither method met both targets when whole families were held out. The synthetic training split has 210 rows but just seven families, three languages and repeated subject lines. Its rows are highly correlated. These figures are engineering diagnostics, unsuitable for estimating real-world accuracy or choosing a production threshold.

The separate references-v1.txt contains fifteen groups. Each group has four paired descriptions (two Czech, one English, one Slovak) with five contexts per pair. This yields twenty distinct risky and twenty ordinary texts per category, with substantial wording reuse. They describe situations indirectly. They are separate from the rehearsal corpus and need independent review and more varied wording. The worker precomputes the 600 normalized vectors once per run in memory (921,600 bytes) and sends back only validated category margins. A pair of additional long controls checks that a Czech and an English reference at the end of a message still have positive margins. Neither is used in the fit.

The single threshold maximizes recall with at most 1% false positives on the training rows. Category cutoffs share the same overall false-positive budget. With 120 negatives, at most one negative can trigger any alert. For each permitted exception, choose the largest remaining negative score for each category and require strictly higher scores. Choose the combination with the highest recall, then fewest false positives. Evaluate by refitting after holding out each family, then separately each language. All results below are on development data. No technical signals were combined. No final evaluation set was scored.

| Model | Thresholds | Split | TP | FN | FP | TN |
|---|---|---|---:|---:|---:|---:|
| INT8 | Single | Fit | 42 | 48 | 0 | 120 |
| INT8 | Single | Held-out family | 37 | 53 | 5 | 115 |
| INT8 | Per category | Fit | 90 | 0 | 0 | 120 |
| INT8 | Per category | Held-out family | 90 | 0 | 69 | 51 |
| INT8 | Per category | Held-out language | 90 | 0 | 29 | 91 |
| FP32 | Single | Fit | 26 | 64 | 0 | 120 |
| FP32 | Single | Held-out family | 25 | 65 | 0 | 120 |
| FP32 | Per category | Fit | 90 | 0 | 0 | 120 |
| FP32 | Per category | Held-out family | 90 | 0 | 74 | 46 |
| FP32 | Per category | Held-out language | 90 | 0 | 32 | 88 |

In the INT8 held-out family check, per-category cutoffs flagged all 30 marketing examples and 25 of 30 urgent legitimate messages. Among the 90 true alerts, only 60 included a reference category from the label. With the single cutoff, only two of 37 matched the labeled category. Risk scores are insufficient evidence for explanations to users.

Reproduce with fresh directories after generating the rehearsal corpus above. The replay verifies the development inputs and score hashes and runs both threshold strategies on the same scores.

```powershell
python -B experiments/calibrate.py .build/minilm-offline .build/ph-models .build/ph-rehearsal-v1 .build/dev-int8 --variant int8
python -B experiments/calibrate.py .build/minilm-offline .build/ph-models .build/ph-rehearsal-v1 .build/dev-fp32 --variant fp32
python -B experiments/replay_pilot.py .build/ph-rehearsal-v1 .build/dev-int8 .build/dev-fp32 .build/replay.json
```

Compare the resulting counts with pilot-v1.json. Exact floating-point results can vary across hardware. On this machine two runs per model produced identical hashes for the corresponding category scores.
