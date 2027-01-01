param(
    [Parameter(Mandatory)][string]$Exe,
    [ValidateSet('cs','en')][string]$Lang='cs',
    [string]$Scores
)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName WindowsBase, UIAutomationTypes, UIAutomationClient
function Find-PreviewControl([string]$Id,[string]$Name='') {
    $end=[DateTime]::UtcNow.AddSeconds(25)
    $condition=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::AutomationIdProperty,$Id)
    do {
        $app.Refresh()
        if ($app.HasExited) {throw 'Unexpected preview exit'}
        if ($app.MainWindowHandle -ne [IntPtr]::Zero) {
            try {
                $window=[Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
                if ($window.Current.ProcessId -ne $app.Id) {throw 'Wrong preview process'}
                $control=$window.FindFirst([Windows.Automation.TreeScope]::Descendants,$condition)
                if ($control -and (!$Name -or $control.Current.Name -eq $Name)) {return $control}
            } catch [Windows.Automation.ElementNotAvailableException] {}
        }
        Start-Sleep -Milliseconds 150
    } while ([DateTime]::UtcNow -lt $end)
    throw "Preview timeout $Id"
}
$info=[Diagnostics.ProcessStartInfo]::new((Resolve-Path -LiteralPath $Exe).Path)
$info.UseShellExecute=$false
$info.Arguments="--self-test --lang $Lang"
$source='Saved results'
if ($Lang -eq 'cs') {$source='Uložené výsledky'}
if ($Scores) {
    $bytes=[IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $Scores).Path)
    if ($bytes.Length -gt 8192) {throw 'Score frame too large'}
    $info.RedirectStandardInput=$true
    $info.Arguments="--minilm-pipe --lang $Lang"
    $source='New local run'
    if ($Lang -eq 'cs') {$source='Nový místní výpočet'}
}
$mail=$null
$app=[Diagnostics.Process]::Start($info)
try {
    if ($Scores) {
        $app.StandardInput.BaseStream.Write($bytes,0,$bytes.Length)
        $app.StandardInput.Close()
    } else {
        (Find-PreviewControl PilotSignIn).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
        (Find-PreviewControl MiniPreview).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
        $end=[DateTime]::UtcNow.AddSeconds(25)
        do {
            $children=Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id)" -Property ProcessId,ExecutablePath |
                Where-Object { $_.ExecutablePath -eq $info.FileName }
            foreach ($child in $children) {
                $window=Get-Process -Id $child.ProcessId -ErrorAction SilentlyContinue
                if ($window -and $window.Path -eq $info.FileName -and $window.MainWindowTitle -eq 'Petr Mail · MiniLM') {
                    $mail=$app
                    $app=$window
                    break
                }
            }
            if (!$mail) {Start-Sleep -Milliseconds 250}
        } while (!$mail -and [DateTime]::UtcNow -lt $end)
        if (!$mail) {throw 'No preview launched from the synthetic mailbox'}
    }
    if (!(Find-PreviewControl MiniSource).Current.Name.StartsWith($source)) {throw 'Wrong score source'}
    $cases=Get-Content -Raw -Encoding utf8 (Join-Path $PSScriptRoot '../experiments/examples.json') | ConvertFrom-Json
    $wrapped=$false
    foreach ($index in 1,2,3,4,5,6,1,6) {
        [void](Find-PreviewControl MiniIndex "$index / 6")
        [void](Find-PreviewControl MiniCase $cases[$index-1])
        $decision = if ($index -in 2,6) {
            if ($Lang -eq 'cs') {'Pozor na možný phishing'} else {'Possible phishing'}
        } else {
            if ($Lang -eq 'cs') {'Skóre pod prahem'} else {'Below threshold'}
        }
        [void](Find-PreviewControl MiniDecision $decision)
        if (!(Find-PreviewControl MiniMargin).Current.Name.Replace(',','.').EndsWith('0.180238')) {
            throw 'Unexpected A0 threshold'
        }
        if ($index -eq 1 -and $wrapped) {$id='MiniPrev'} else {$id='MiniNext'}
        if ($index -eq 6 -and $wrapped) {break}
        if ($index -eq 6) {$wrapped=$true}
        (Find-PreviewControl $id).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    }
    Write-Output "PASS MiniLM $Lang - source, all examples, forward and reverse wrap"
} finally {
    foreach ($owned in $app,$mail) {
        if (!$owned) {continue}
        if (!$owned.HasExited) {
            [void]$owned.CloseMainWindow()
            if (!$owned.WaitForExit(5000)) {$owned.Kill()}
        }
        $owned.Dispose()
    }
}
