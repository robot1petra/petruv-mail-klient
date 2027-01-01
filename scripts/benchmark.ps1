#Requires -Version 5.1
# Windows PowerShell x64, trusted release binaries only. Offline GUI costs.
param(
    [ValidateSet('Baseline','MiniLM','Qwen','All')][string]$Variant='All',
    [Parameter(Mandatory)][string]$BinDir,
    [Parameter(Mandatory)][string]$OutputDir,
    [switch]$Calibrate,
    [ValidateRange(1,5)][int]$Repeats=5
)
Set-StrictMode -Version Latest
$ErrorActionPreference='Stop'
if ($PSVersionTable.PSEdition -ne 'Desktop' -or ![Environment]::Is64BitProcess) {throw 'Use Windows PowerShell 5.1 x64.'}
Add-Type -AssemblyName WindowsBase,UIAutomationTypes,UIAutomationClient
$labels=@{Baseline='Petr Mail';MiniLM='Petr Mail AI-A (MiniLM)';Qwen='Petr Mail AI-B (Qwen3)'}
$names=if ($Variant -eq 'All') {'Baseline','MiniLM','Qwen'} else {$Variant}
$bins=@{}
foreach($name in $names){$bins[$name]=Get-Item -LiteralPath (Join-Path $BinDir "$name.exe")}
$out=(New-Item -ItemType Directory -Path $OutputDir).FullName
function Wait-BenchNode([string]$Id,[string]$Prefix='') {
    $condition=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::AutomationIdProperty,$Id)
    $clock=[Diagnostics.Stopwatch]::StartNew()
    do {
        $app.Refresh()
        if($app.MainWindowHandle -eq [IntPtr]::Zero){Start-Sleep -Milliseconds 20;continue}
        $root=[Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
        $node=$root.FindFirst([Windows.Automation.TreeScope]::Descendants,$condition)
        if($node -and $node.Current.ProcessId -eq $app.Id -and !$node.Current.IsOffscreen -and $node.Current.Name.StartsWith($Prefix)){return $node}
        Start-Sleep -Milliseconds 20
    } while (!$app.HasExited -and $clock.Elapsed.TotalSeconds -lt 15)
    throw "Timeout waiting for $Id"
}
function Get-BenchProfile {
    $profile=& powercfg.exe /getactivescheme
    if($LASTEXITCODE -or $profile -notmatch '[a-fA-F0-9-]{36}'){throw 'Cannot determine power profile.'}
    return $Matches[0]
}
$plan=Get-BenchProfile
$hashes=@{}
foreach($name in $names){$hashes[$name]=(Get-FileHash -LiteralPath $bins[$name].FullName).Hash}
$environment=[ordered]@{
    os=[Environment]::OSVersion.Version.ToString()
    cpu=@(Get-CimInstance Win32_Processor | ForEach-Object {$_.Name.Trim()})
    ramBytes=(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory
    logicalProcessors=[Environment]::ProcessorCount
    power=$plan
    scope='Offline release GUI only. Process startup to HtmlReady and UIA Invoke to HtmlReady, including automation overhead. No inference or display timing.'
    inference=$null
    repeats=$Repeats
    calibration=[bool]$Calibrate
}
function Get-BenchPoint($kind,$index,[double]$ms) {
    $app.Refresh()
    [pscustomobject]@{
        variant=$name;repeat=$round;phase=$kind;index=$index;elapsedMs=$ms.ToString('R',[cultureinfo]::InvariantCulture)
        workingSet=$app.WorkingSet64;privateBytes=$app.PrivateMemorySize64
        peakWorkingSet=$app.PeakWorkingSet64;cpuTotalMs=$app.TotalProcessorTime.TotalMilliseconds
        exeBytes=$binary.Length;sha256=$hash
    }
}
for($round=1;$round -le $Repeats;$round++){
    foreach($name in $names){
        if((Get-BenchProfile) -ne $plan){throw 'Power profile changed.'}
        $binary=$bins[$name]
        $hash=(Get-FileHash -LiteralPath $binary.FullName).Hash
        if($hash -cne $hashes[$name]){throw 'Binary changed during measurement.'}
        $timer=[Diagnostics.Stopwatch]::StartNew()
        $app=Start-Process -FilePath $binary.FullName -ArgumentList '--fixture 1 --width 1280 --lang cs' -PassThru
        try {
            do {
                Start-Sleep -Milliseconds 20
                $app.Refresh()
                if($app.HasExited -or $timer.Elapsed.TotalSeconds -gt 20){throw 'Fixture startup failed.'}
            } while ($app.MainWindowHandle -eq [IntPtr]::Zero)
            Write-Host "Starting $name $round"
            [void](Wait-BenchNode HtmlReady 'HTML 1 ')
            $points=@(Get-BenchPoint startup 0 $timer.Elapsed.TotalMilliseconds)
            Start-Sleep -Milliseconds 400
            $rows=foreach($id in 'PilotMessage3','PilotMessage4'){
                (Wait-BenchNode $id).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern)
            }
            foreach($i in 1..10){
                $slot=$i%2
                if($Calibrate){
                    $timer.Restart()
                    [void](Wait-BenchNode HtmlReady "HTML $(2-$slot) ")
                    $points+=Get-BenchPoint unchanged $i $timer.Elapsed.TotalMilliseconds
                }
                $timer.Restart()
                $rows[$slot].Invoke()
                $invoked=$timer.Elapsed.TotalMilliseconds
                [void](Wait-BenchNode HtmlReady "HTML $($slot+1) ")
                $points+=Get-BenchPoint switch $i $timer.Elapsed.TotalMilliseconds
                if($Calibrate){$points+=Get-BenchPoint invoke $i $invoked}
            }
            $points | Export-Csv -LiteralPath "$out\samples.csv" -NoTypeInformation -Append -Encoding UTF8
            Write-Host "$name $round OK"
        } finally {
            $app.Refresh()
            if(!$app.HasExited){[void]$app.CloseMainWindow();if(!$app.WaitForExit(8000)){Write-Warning 'Fixture failed to close.'}}
            $closed=$app.HasExited
            $app.Dispose()
        }
        if(!$closed){throw 'Fixture still running.'}
        if($round -eq 1){
            $app=Start-Process -FilePath $binary.FullName -ArgumentList '--self-test --width 1280 --lang cs' -PassThru
            try {
                # --self-test provides the synthetic account only.
                (Wait-BenchNode PilotSignIn).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
                [void](Wait-BenchNode PilotRefresh)
                (Wait-BenchNode AboutApp).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
                if((Wait-BenchNode BuildVariant).Current.Name -cne $labels[$name]){throw 'Wrong build.'}
                (Wait-BenchNode CloseButton).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
                [void](Wait-BenchNode PilotRefresh)
            } finally {
                $app.Refresh()
                if(!$app.HasExited){[void]$app.CloseMainWindow();if(!$app.WaitForExit(8000)){throw 'Build check failed to close.'}}
                $app.Dispose()
            }
        }
    }
}
$samples=Import-Csv -LiteralPath "$out\samples.csv"
$summary=foreach($group in ($samples | Group-Object variant,phase)){
    $values=@($group.Group | ForEach-Object {[double]::Parse($_.elapsedMs,[cultureinfo]::InvariantCulture)} | Sort-Object)
    $n=$values.Count
    [pscustomobject]@{
        variant=$group.Group[0].variant;phase=$group.Group[0].phase;count=$n
        medianMs=($values[[math]::Floor(($n-1)/2)]+$values[[math]::Floor($n/2)])/2
        p95Ms=$values[[math]::Ceiling($n*.95)-1];p99Ms=$values[[math]::Ceiling($n*.99)-1]
    }
}
foreach($entry in $summary){
    $base=$summary|Where-Object {$_.variant -eq 'Baseline' -and $_.phase -eq $entry.phase}
    $difference=if($base){$entry.medianMs-$base.medianMs}else{$null}
    $entry|Add-Member -NotePropertyName deltaMedianMs -NotePropertyValue $difference
}
$summary|Export-Csv "$out\summary.csv" -NoTypeInformation -Encoding UTF8
@{environment=$environment;summary=$summary;samples=$samples}|ConvertTo-Json -Depth 6|Set-Content "$out\results.json" -Encoding UTF8
