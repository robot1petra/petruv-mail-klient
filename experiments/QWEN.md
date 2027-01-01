# CPU probe B (#103, #108)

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
