# Five-mode development rehearsal (#101, #112)

Use the common branch for scoring, the MiniLM branch for A and the Qwen branch for B. Work from separate checkouts. All three use the same synthetic-v1 manifest and the same base at cd0f1c2f153589f31e7fa571559878646cc4e632. Only the development partition is scored here. The 210 rows come from seven families in three languages. Repeated examples make independent statistical conclusions inappropriate.

## Reproduce

From the common repository root on Windows with Python 3.11+ and the pinned Rust compiler, run

```powershell
python -B experiments/synthetic.py .build/ph-rehearsal-v1
$artifacts = cargo test --locked --all-features --lib --no-run --message-format=json
if ($LASTEXITCODE -ne 0) { throw 'Test build failed' }
$tests = @($artifacts | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object {
  $_.reason -eq 'compiler-artifact' -and $_.profile.test -and $_.target.name -eq 'petr_mail' -and $_.executable
})
if ($tests.Count -ne 1) { throw 'Expected the library test binary' }
python -B experiments/technical_pilot.py ($tests[0].executable) .build/ph-rehearsal-v1 .build/rules-dev.json
```

Generate .build/dev-int8 using experiments/calibrate.py on the MiniLM branch per MINILM.md. Generate .build/qwen-pilot-v1 using experiments/qwen_batch.py on the Qwen branch per QWEN.md. Supply those directories to the common checkout, then run

```powershell
python -B experiments/compare_dev.py .build/ph-rehearsal-v1 .build/rules-dev.json .build/dev-int8 .build/qwen-pilot-v1 .build/comparison.json
```

Use new output paths for every run. Model inputs are the subject and body with the inert fixture markup removed. The Rust technical pass reads the same pinned fixture records including headers, parses HTML with the client converter, validates blocks, and uses AnalysisInput::prepare and rules::evaluate. The test-only stdin adapter is ignored during ordinary unit tests and run separately on the pinned fixture in Windows CI. No labels enter a model or the Rust rule engine.

A uses maximum category margin and a single threshold fitted to the other six families for each held-out family. B uses the fixed classifier prompt with High and Critical counted as alerts. Keep B outputs unchanged. Both combinations reuse the saved predictions and honor alerts from either source. Missing model predictions remain Unknown unless a technical rule independently fires. A Low score never indicates a guarantee of safety.

The script checks fixture hashes, B text projection, A score hash, membership and duplicate IDs. It reports operational misses, coverage, Wilson intervals, differences by ID, language, category and class. Timings are for the Qwen worker and exclude startup and shared prefix preparation. This is a development check. Final accuracy needs independent diverse cases and a configuration fixed before evaluation.

## Observed development results

**Keep active warnings disabled.** Each mode covered 210 cases. Neither model achieved the required 90% recall with at most 1% false positives. Qwen and MiniLM disagreed on 55 alert decisions.

| Mode | TP | TN | FP | FN | Recall | FPR |
|---|---:|---:|---:|---:|---:|---:|
| Rules | 0 | 120 | 0 | 90 | 0% | 0% |
| A (INT8) | 37 | 115 | 5 | 53 | 41.1% | 4.2% |
| B (Q4_K_M) | 15 | 120 | 0 | 75 | 16.7% | 0% |
| Rules + A | 37 | 115 | 5 | 53 | 41.1% | 4.2% |
| Rules + B | 15 | 120 | 0 | 75 | 16.7% | 0% |

A used the reference set at e368140e8a304da19d4046f7d8269caa5cbd6ac3. B ran with the native worker and the existing Qwen prompt. Its 210 inputs were untruncated and had the same text projection hash as A (333ecafa06e7f6c293c86c5d8eb4fbb44f9dfeeab82db50e93f34609f688878b). The development cases share a reserved sender and contain no designed technical indicators. Thus the technical rule results explain the identical combined results. Evaluate rules separately on diverse legitimate and suspicious metadata before drawing conclusions.

B found 12/30 classic cases, 3/30 impersonation cases and 0/30 in the no-link group. It alerted on 5/30 Czech, 9/30 English and 1/30 Slovak positives. Zero observed false positives on 120 negatives still has a nominal Wilson upper 95% bound of 3.1%, even before accounting for template dependence. Neither these rates nor the simulated prevalence projections estimate production quality.

The worker completed five batches. Observed input plus generation times were 1,985 ms at the 50th percentile, 3,609 ms at P95 and 5,141 ms at P99. Maximum peak worker working set was 2,138,050,560 bytes. Some runs overlapped compilation and other checks, so these are indicative measurements only. The five batch files were produced before adding the idle watchdog and child-side confinement recheck. The parent enforced AppContainer and job membership throughout. Repeat measurements on the final integrated builds before making a deployment decision.
