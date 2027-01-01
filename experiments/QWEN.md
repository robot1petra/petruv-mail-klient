# CPU probe B (#103, #108)

## Client round trip on synthetic messages

Build this branch on Windows with `cargo build --locked --no-default-features --features phishing-qwen --bin petr-mail`. After provisioning the dependencies described below, run from the repository root with a trusted build and compiler

```powershell
python -B experiments/qwen_client.py target/debug/petr-mail.exe .build/ph-models .build/qwen-sdk $cc
```

The Python harness starts the EXE with only `--probe-qwen` and two anonymous pipes. This dedicated mode bypasses UI and account initialization. The EXE prepares three fixed messages through AnalysisInput, submits them through OneTimeSession and its background worker, and checks each decision again. The parent starts one AppContainer per inference. Only the subject and visible body of these synthetic controls cross the pipe. An extra malformed response must produce Unknown. Every second open must reuse the same result, including Unknown. No live mailbox, disk cache, intervention or external input to the client is needed. The test stops on unexpected responses or deadlines.

In a local Windows debug run the Czech and English meeting controls returned Low. The longer Czech control was truncated and returned Low. Four reopens generated zero extra requests. The sums of reported model load, prefix, input and generation times were 51.80, 59.14 and 72.30 seconds respectively. These are three cold probes, unsuitable for estimating warm latency or accuracy. The interactive reader still uses technical rules only.

## Native batch worker

Use Windows x64, Python 3.11+, a trusted LLVM-MinGW x64 clang installation and the exact model and runtime listed below. The adapter links against the verified Windows DLLs using the C ABI for llama.cpp b13880. It checks the SHA-256 of each header at commit 2836c22f36f803f83b7bf6804f52f3d8ace96562. Only provisioning needs network access. From the repository root run

```powershell
.\experiments\Get-QwenHeaders.ps1
$cc = (Get-Command clang.exe -CommandType Application).Source
python -B experiments/synthetic.py .build/ph-rehearsal-v1
python -B experiments/qwen_batch.py .build/ph-models .build/qwen-sdk $cc
python -B experiments/qwen_batch.py .build/ph-models .build/qwen-sdk $cc --idle
python -B experiments/qwen_batch.py .build/ph-models .build/qwen-sdk $cc --dev .build/ph-rehearsal-v1 --output .build/qwen-pilot-v1
```

Choose fresh destinations. The default control sequence repeats the first item after the other inputs. Compare risk, categories and action to detect context carry-over. The idle probe keeps the input pipe open after one result and checks process termination after five minutes. Normal batch runs send an explicit end frame and release the process immediately.

The native worker accepts length-prefixed UTF-8 JSON on stdin. The command line contains no message data. The parent verifies the AppContainer and job before it starts transferring frames. The child checks confinement again before loading. A fixed tokenized system prefix is the only context shared between messages. Each request uses a fresh grammar and greedy sampler. Special-token parsing is disabled for message data. After inference remove all user and response positions from the attention cache and verify the last position. This is logical separation within a process. It does not guarantee erasure of all prior bytes from process memory.

The parent validates each output independently. It refuses to overwrite a run, records failures as Unknown and does not retry failed batches. Inputs are restricted to controls and the checksum-pinned dev split, without labels. Do not use the probe for private data. It does not connect to the mailbox.

The pilot runs five batches of 42 messages, CPU only, two threads, 4096 tokens including a maximum of 256 output tokens. Input and generation timings exclude process startup, model load, fixed prompt preparation and IPC. The telemetry uses Windows tick counters with coarse resolution. Model loading is measured separately from preparing the shared prefix.

## Observed isolation checks

The idle probe on this Windows machine measured 300.219 seconds from receiving the first answer to worker exit with stdin still open. Immediately after the answer, working set was 1,217,806,336 bytes and private bytes were 1,747,591,168. After exit the process handle reported 36,864 and 81,920 bytes respectively. Exit was voluntary with code zero. This single probe measures one isolated process. It does not imply a guarantee for combined client memory or operating system file caches.

The six control requests completed in one worker. The initial appointment and its repetition returned the same Low, empty categories and no action. The long control reported truncation. The fraud control returned High with pressure and secrecy, missing the payment action. See the [development comparison](https://github.com/robot1petra/petruv-mail-klient/blob/ad0b230809aa712444f806da4ee940a2905f81c8/experiments/DEV-PILOT.md) for the earlier five-batch run and its limitations.

## Earlier command-line smoke controls

Use Windows x64, Python 3.11+ and the pinned Rust compiler. Provision qwen3-1.7b-q4_k_m.gguf and llama-b13880-bin-win-cpu-x64.zip from models.json. From the repository root run

```powershell
python -B -m unittest discover -s experiments -p 'test_*.py'
rustc --edition 2024 experiments/box_probe.rs -o .build/box-probe.exe
python -B experiments/check_box.py .build/box-probe.exe
python -B experiments/qwen_box.py .build/ph-models
```

Only fixed synthetic strings are allowed. The command line is observable. Never pass mail or private data. No mailbox connection or fallback to a normal process is supported. A production adapter still needs a private bounded input channel.

The harness verifies the pinned archive and model and stages fresh copies of the required runtime, model and schema in a temporary directory. Allow read and execute there only for the specific AppContainer in addition to the parent ACLs. The profile persists between runs. The job allows one process, limits process memory to 2.5 GB and kills it on close. Start suspended and verify the profile SID, zero capabilities and membership in the job before resuming. Only three anonymous pipe handles and an allowlist of Windows environment paths are inherited. Output and diagnostics have separate byte limits. Each example gets a fresh process. Errors return Unknown and fail the run.

The companion probe uses the same launcher and profile. It requires read access to a control file, denied write access, denied access to a sibling private file, absence of an environment marker and termination of a sleeping process. A local IPv4 listener must accept control connections before and after the test and receive no connection from the worker. A worker timeout and an explicit denial are reported separately. This does not test external destinations, Graph credentials or all Windows policies. No actual credentials are used.

The probe reserves 256 output tokens and two special tokens from 4096 and bounds the rest conservatively by UTF-8 bytes. Long inputs retain the beginning and end. The middle may be lost. Constrained JSON must also pass an independent parser.

One isolated CPU run with two threads returned five valid responses. The two appointments and instruction directed at the classifier returned Low. The fraud description returned High with pressure and secrecy but missed payment as the requested action. The long appointment returned Low with truncation. Wall times were 8627, 8516, 7713, 6673 and 14542 ms including process startup and excluding verification and staging. Runtime timings may overlap. Warm latency and classification quality remain unverified.
