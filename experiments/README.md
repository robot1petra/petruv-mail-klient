# Offline phishing experiments (#98)

Development only. No detector should receive live mail or trigger an action. The AI-A and AI-B Windows artifacts currently identify the selected feature. Neither ships a working model. The two CPU probes run separately on fixed synthetic controls. Do not substitute user data, including on the command line. Offline options do not provide OS isolation.

## Rehearse the evaluation

From the repository root with Python 3.11 or newer, run

```powershell
python -B -m unittest discover -s experiments -p 'test_*.py'
python -B experiments/synthetic.py .build/rehearsal-v1
python -B experiments/report.py .build/rehearsal-v1 .build/predictions .build/report.json
```

The last command requires five existing prediction files, rules.jsonl, A.jsonl, B.jsonl, rules+A.jsonl and rules+B.jsonl. Each line contains exactly id, risk, status and truncated. Risk is Unknown, Low, Medium, High or Critical. Only status complete may give a known risk. Other statuses are unknown, timeout, invalid, crash or error. Truncated is a boolean. Reuse the same inference for the combined decision. The reader rejects missing, duplicate or additional IDs and verifies both test files against the pinned rehearsal hashes. It refuses to overwrite an existing report.

Use only the blind JSONL as input. Keep labels separate. The generator produces 210 development cases, two example references and 1,000 rehearsal cases split 70/20/10 by language within each group. Repeated templates, explicit descriptions of fraud and artificial metadata make this unsuitable for estimating accuracy. The frozen manifest tests reproducibility only. A separately reviewed, diverse corpus, blinded labels and frozen development thresholds are required before #112.

High and Critical count as alerts. Failures count as non-alerts including in the positive denominator. Report coverage alongside recall, FPR and simulations. A unit test simulates 1,000 timeouts and expects 300 misses. Never use these simulations to approve deployment.

The split validator also compares body text after decoding HTML, removing formatting controls and ignoring punctuation and numbers. This catches simple relabeling across splits. It cannot rule out paraphrases, shared quoted threads or translated campaigns. Review family assignments independently.

## One-time Rust sessions (#102)

The Rust development pilot now uses OneTimeSession with the technical rules on the worker thread. Every synthetic immutable ID is opened twice. The test requires 420 opens, 210 detector calls and identical shared results for both opens. Run the existing technical_pilot.py command in DEV-PILOT.md. The test covers the reader projection and the rules, without running a language model.

Allocate one instance per account session and detector variant. Disconnect revokes queued jobs and drops pending replies without waiting for the worker. An existing detector call may finish after disconnect. No new job can use the revoked session. Failures and timeouts are terminal for each ID. After 50,000 IDs, new IDs return Busy instead of evicting old results. A fresh transient session starts empty. No live mailbox is connected to this experimental API. Remembered sessions still require client-side SQLite integration.

## SQLite rehearsal (#102, #111)

Run `python -B experiments/cache_probe.py .build/cache-probe-1` with a fresh output directory. It records individual operations in cache.csv and summaries in cache.json. Each run uses a temporary database with synthetic IDs, a stub verdict and no model. Five clean runs cover 1,000 unique IDs and one covers 10,000. Each restarts and reopens every ID while checking the stub count.

Use only synthetic IDs. This prototype serializes work on one worker. Persistent rows keep digests of the account, immutable ID and model revision, variant, risk, status and truncation. An interrupted reservation stays Unknown. A random generation per account prevents late results from overwriting new decisions after disconnect. Tests cover two connections and a disconnect from a separate process. The client must still stop queued tasks before their first reservation, use a Windows user-only directory and integrate the cache into its own worker.

## Model files

Provision the required files separately under the names in models.json. The checks use byte size and SHA-256 before loading. No model is downloaded by the probes. The project still needs OS isolation, a persistent per-account cache, controlled warm measurements and independent evaluation before enabling any user-facing warnings.
