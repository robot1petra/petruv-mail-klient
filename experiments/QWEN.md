# CPU probe B (#108)

Provision qwen3-1.7b-q4_k_m.gguf and llama-b13880-bin-win-cpu-x64.zip from models.json. Extract the archive into a new directory. The script checks the hashes of the archive and model and compares runtime binaries to the archive. From the repository root run

```powershell
python -B -m unittest discover -s experiments -p test_qwen.py
python -B experiments/qwen_cpu.py .build/ph-models .build/llama-b13880
```

Only fixed synthetic strings are allowed. The command line is observable. Never pass mail or private data. A fresh process per example prevents context reuse. No tools are provided. The offline flag and restricted environment are insufficient for process isolation. No live integration until #103.

The probe reserves 256 output tokens and two special tokens from 4096 and bounds the rest conservatively by UTF-8 bytes. Long inputs retain the beginning and end. The middle may be lost. A constrained JSON response must also pass the independent parser. Invalid outputs and timeouts surface as Unknown and fail the run.

One CPU run with two threads returned five valid responses. The two appointments and instruction directed at the classifier returned Low. The fraud description returned High with pressure and secrecy but missed payment as the requested action. The long appointment returned Low with truncation. Wall times were 6801, 9696, 8659, 7353 and 16479 ms including process startup and excluding verification. Runtime timings are separate diagnostics and may overlap. These are cold process observations with synthetic controls. Warm latency, isolation and classification quality remain unverified.
