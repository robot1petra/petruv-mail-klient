#Requires -Version 7.2
<#
.SYNOPSIS
  Build and test a trusted local Petr Mail checkout. No account or remote job listener.
.EXAMPLE
  pwsh -NoProfile -File .\scripts\Run-WindowsLocal.ps1 -OutputDir ..\results
.EXAMPLE
  pwsh -NoProfile -File .\scripts\Run-WindowsLocal.ps1 -OutputDir ..\results -PortableTools ..\.build -ContentOnly
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string] $OutputDir,
    [string] $PortableTools,
    [switch] $ContentOnly
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if (!$IsWindows -or ![Environment]::Is64BitProcess) { throw 'Windows x64 required.' }
if ($env:GITHUB_ACTIONS -eq 'true') { throw 'Use the hosted workflow for GitHub Actions.' }
$root = Split-Path -Parent $PSScriptRoot
$out = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDir)
if (Test-Path -LiteralPath $out) { throw 'Choose a new results directory.' }
if ($PortableTools) { $tools = (Resolve-Path -LiteralPath $PortableTools).Path }
$winPS = Join-Path $env:SystemRoot 'System32\WindowsPowerShell\v1.0\powershell.exe'
$dist = Join-Path $out 'dist'
[void](New-Item -ItemType Directory -Path $dist -Force)
$status = [ordered]@{
    result = 'running'; stage = 'preflight'; toolchain = ''; runtime = ''
    contentOnly = [bool]$ContentOnly; screenshots = 0; cases = 0; viewports = 0
    clipboard = 'not tested'; liveAccount = 'not used'; hashes = @{}
}
function Set-LocalStage([string] $Name) {
    $status.stage = $Name
    $status | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $out 'result.json') -Encoding utf8
    Write-Host "$Name ($($status.result))"
}
function Confirm-LocalStep([int] $Code) {
    if ($Code -ne 0) { throw "Local check failed at $($status.stage) (exit $Code)." }
}
$saved = @{}
foreach ($key in 'PATH','CARGO_HOME','CARGO_TARGET_DIR','RUSTFLAGS','CARGO_BUILD_TARGET','CARGO_ENCODED_RUSTFLAGS') {
    $saved[$key] = [Environment]::GetEnvironmentVariable($key)
}
Push-Location -LiteralPath $root
try {
    Set-LocalStage 'preflight'
    $runtime = & $winPS -NoProfile -NonInteractive -Command {
        Get-AppxPackage -Name Microsoft.WindowsAppRuntime.2 |
            Where-Object { $_.Architecture -eq 'X64' -and [version]$_.Version -ge [version]'2.6.4.0' } |
            Sort-Object { [version]$_.Version } -Descending | Select-Object -First 1 -ExpandProperty Version
    }
    Confirm-LocalStep $LASTEXITCODE
    if (!$runtime) { throw 'Windows App Runtime 2.6.4+ x64 required.' }
    $status.runtime = "$runtime"
    $env:CARGO_ENCODED_RUSTFLAGS = $null
    $env:RUSTFLAGS = $null
    $env:CARGO_BUILD_TARGET = $null
    $lock = '--locked'
    $hostTarget = 'x86_64-pc-windows-msvc'
    $env:CARGO_TARGET_DIR = Join-Path $out 'target'
    if ($PortableTools) {
        $hostTarget = 'x86_64-pc-windows-gnu'
        $env:PATH = "$tools\gnu\bin;$tools\bin;$tools\msys\mingw64\bin;$env:PATH"
        $env:CARGO_HOME = Join-Path $tools 'cargo'
        # Do not reuse stale executables between sibling checkouts.
        $checkoutId = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($root))).Substring(0,16)
        $env:CARGO_TARGET_DIR = Join-Path $tools "target-$checkoutId"
        $linker = (Get-Item -LiteralPath "$tools\gnu\lib\rustlib\$hostTarget\bin\rust-lld.exe").FullName
        $dlltool = @(Get-Item -Path "$tools\llvm-mingw-*\bin\llvm-dlltool.exe")
        if ($dlltool.Count -ne 1) { throw 'Expected one LLVM dlltool.' }
        $env:PATH = "$($dlltool[0].DirectoryName);$env:PATH"
        $flags = @('-C',"linker=$linker",'-C','linker-flavor=ld.lld','-C','link-self-contained=yes')
        $env:CARGO_ENCODED_RUSTFLAGS = ($flags + @('-C',"dlltool=$($dlltool[0].FullName)")) -join [char]31
        $lock = '--frozen'
    }
    $version = & rustc.exe -vV
    Confirm-LocalStep $LASTEXITCODE
    $pin = (Select-String -Path rust-toolchain.toml -Pattern '^channel = "([^"]+)"').Matches[0].Groups[1].Value
    if ("host: $hostTarget" -notin $version -or "release: $pin" -notin $version) { throw 'Rust host or version mismatch.' }
    $status.toolchain = "$pin $hostTarget"
    Set-LocalStage 'format'
    & cargo.exe fmt --all -- --check
    Confirm-LocalStep $LASTEXITCODE
    Set-LocalStage 'clippy'
    & cargo.exe clippy $lock --all-features --all-targets -- -D warnings
    Confirm-LocalStep $LASTEXITCODE
    Set-LocalStage 'unit'
    if ($PortableTools) {
        $artifacts = & cargo.exe rustc $lock --all-features --lib --profile test --message-format=json-render-diagnostics -- @flags
        Confirm-LocalStep $LASTEXITCODE
        $tests = @($artifacts | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object {
            $_.reason -eq 'compiler-artifact' -and $_.profile.test -and $_.target.name -eq 'petr_mail' -and $_.executable
        })
        if ($tests.Count -ne 1) { throw 'Expected a single library test executable.' }
        & ($tests[0].executable) | Tee-Object -FilePath "$out\unit.txt"
    } else {
        & cargo.exe test $lock --all-features | Tee-Object -FilePath "$out\unit.txt"
    }
    Confirm-LocalStep $LASTEXITCODE
    Set-LocalStage 'release'
    if ($PortableTools) {
        & cargo.exe rustc $lock --bin petr-mail --release -- @flags
    } else {
        & cargo.exe build $lock --release --bin petr-mail
    }
    Confirm-LocalStep $LASTEXITCODE
    Set-LocalStage 'package'
    $binary = Join-Path $env:CARGO_TARGET_DIR 'release\petr-mail.exe'
    $pe = [IO.File]::ReadAllBytes($binary)
    $offset = [BitConverter]::ToInt32($pe,0x3c)
    if ([BitConverter]::ToUInt32($pe,$offset) -ne 0x4550 -or
        [BitConverter]::ToUInt16($pe,$offset+4) -ne 0x8664 -or
        [BitConverter]::ToUInt16($pe,$offset+92) -ne 2) { throw 'Expected an AMD64 GUI application.' }
    Copy-Item -LiteralPath $binary,'README.md','docs\SIGNIN.md','docs\WINDOWS-TEST.md','scripts\Test-Mail.ps1' -Destination $dist
    $lines = foreach ($name in 'petr-mail.exe','Test-Mail.ps1') {
        $hash = (Get-FileHash -LiteralPath "$dist\$name" -Algorithm SHA256).Hash
        $status.hashes[$name] = $hash
        "$hash  $name"
    }
    $lines | Set-Content -LiteralPath "$dist\SHA256SUMS.txt" -Encoding ascii
    foreach ($lang in 'cs','en') {
        Set-LocalStage "gui-$lang"
        & $winPS -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$dist\Test-Mail.ps1" -Lang $lang |
            Tee-Object -FilePath "$out\gui-$lang.txt"
        Confirm-LocalStep $LASTEXITCODE
    }
    Set-LocalStage 'html'
    & $winPS -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command {
        param($exe,$reportDir,$content)
        $ErrorActionPreference = 'Stop'
        & .\scripts\Capture-Html.ps1 -Exe $exe -OutputDir $reportDir -Width 1024,465 -FullScroll -AllVariants -ContentOnly:([bool]::Parse($content))
    } -Args "$dist\petr-mail.exe","$out\html",([string][bool]$ContentOnly)
    Confirm-LocalStep $LASTEXITCODE
    $report = if ($ContentOnly) { 'content-report.json' } else { 'report.json' }
    $data = Get-Content -LiteralPath "$out\html\$report" -Raw | ConvertFrom-Json
    if (!$data.ok -or $data.cases.Count -ne 96 -or $data.contentOnly -ne [bool]$ContentOnly) {
        throw 'HTML matrix incomplete.'
    }
    foreach ($case in $data.cases) {
        if (!$case.ok -or !$case.viewports.Count -or (!$ContentOnly -and $case.pages.Count -ne $case.viewports.Count)) {
            throw 'Missing HTML evidence.'
        }
        $status.cases++
        $status.viewports += $case.viewports.Count
        $status.screenshots += $case.pages.Count
    }
    $status.result = if ($ContentOnly) { 'passed-content-only' } else { 'passed-local' }
    Set-LocalStage 'finished'
} catch {
    $status.result = 'failed'
    Set-LocalStage $status.stage
    throw
} finally {
    Pop-Location
    foreach ($key in $saved.Keys) { [Environment]::SetEnvironmentVariable($key,$saved[$key]) }
}
