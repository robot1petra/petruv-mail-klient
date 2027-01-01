# Optional provisioning. The inference process runs offline.
[CmdletBinding()]
param([string]$Destination = '.build/qwen-sdk')
$ErrorActionPreference = 'Stop'
$revision = '2836c22f36f803f83b7bf6804f52f3d8ace96562'
$headers = @('llama.h','ggml.h','ggml-cpu.h','ggml-backend.h','ggml-opt.h','gguf.h','ggml-alloc.h')
New-Item -ItemType Directory -Path $Destination -ErrorAction Stop | Out-Null
foreach ($file in $headers) {
    $subdir = if ($file -eq 'llama.h') { 'include' } else { 'ggml/include' }
    $uri = "https://raw.githubusercontent.com/ggml-org/llama.cpp/$revision/$subdir/$file"
    Invoke-WebRequest -Uri $uri -OutFile (Join-Path $Destination $file)
}
Write-Output 'Headers downloaded. The worker build verifies all seven SHA-256 hashes before compilation.'
