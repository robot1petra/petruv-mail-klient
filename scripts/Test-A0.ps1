param(
    [Parameter(Mandatory)][string]$Exe,
    [Parameter(Mandatory)][string]$Archives,
    [Parameter(Mandatory)][string]$Models,
    [ValidateSet('cs','en')][string]$Lang='cs'
)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName WindowsBase, UIAutomationTypes, UIAutomationClient
function Find-PreviewControl([string]$Id,[string]$Name='') {
    $end=[DateTime]::UtcNow.AddSeconds(120)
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

function Invoke-A0Control([string]$Id) {
    (Find-PreviewControl $Id).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
}
function Open-MessageInspector {
    [void](Find-PreviewControl PilotLocal)
    Invoke-A0Control MessageActions
    $title=if($Lang -eq 'cs'){"Inspektor zpr$([char]225)vy"}else{'Message inspector'}
    $filter=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,$title)
    $end=[DateTime]::UtcNow.AddSeconds(12)
    do{
        $window=[Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
        $entry=$window.FindFirst([Windows.Automation.TreeScope]::Descendants,$filter)
        if($entry -and $entry.Current.ProcessId -eq $app.Id -and $entry.Current.ControlType -eq [Windows.Automation.ControlType]::MenuItem){
            $entry.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
            [void](Find-PreviewControl InspectorHeading $title)
            return
        }
        Start-Sleep -Milliseconds 100
    }while([DateTime]::UtcNow -lt $end)
    throw 'Inspector menu unavailable'
}

function Close-MessageInspector {
    Invoke-A0Control InspectorClose
    [void](Find-PreviewControl MessageActions)
    $end=[DateTime]::UtcNow.AddSeconds(6)
    do{
        $f=[Windows.Automation.AutomationElement]::FocusedElement
        if($f -and $f.Current.ProcessId -eq $app.Id -and $f.Current.AutomationId -eq 'MessageActions'){return}
        Start-Sleep -Milliseconds 100
    }while([DateTime]::UtcNow -lt $end)
    throw 'Focus not restored'
}

function Test-InspectorScores {
    Open-MessageInspector
    $state=(Find-PreviewControl InspectorStatus).Current.Name
    if(!$state){throw 'Missing inspector result'}
    [void](Find-PreviewControl InspectorDecision)
    [void](Find-PreviewControl InspectorInput)
    [void](Find-PreviewControl InspectorOmitted)
    $prefix=if($Lang -eq 'cs'){'Segmenty'}else{'Segments'}
    $summary=(Find-PreviewControl InspectorTokens).Current.Name
    if($summary -notmatch "^$prefix ([1-9][0-9]*) . .* ([1-9][0-9]*)$"){throw 'Missing segment summary'}
    $count=[int]$Matches[1]
    $total=[int]$Matches[2]
    $sizes=@([regex]::Matches((Find-PreviewControl InspectorLengths).Current.Name,'[0-9]+') | ForEach-Object {[int]$_.Value})
    if($count -gt 64 -or $sizes.Count -ne $count -or ($sizes | Measure-Object -Sum).Sum -ne $total -or
       ($sizes | Where-Object {$_ -lt 1 -or $_ -gt 126})){throw 'Invalid segment lengths on short fixture'}
    Write-Output "PASS $Lang - fresh input and measured segment lengths agree with token total"
    [void](Find-PreviewControl InspectorLink)
    (Find-PreviewControl InspectorScores).GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
    [void](Find-PreviewControl InspectorScore)
    $window=[Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
    $filter=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::AutomationIdProperty,'InspectorScore')
    if($window.FindAll([Windows.Automation.TreeScope]::Descendants,$filter).Count -ne 15){throw 'Expected all 15 scores'}
    Close-MessageInspector
    Open-MessageInspector
    [void](Find-PreviewControl InspectorStatus $state)
    Close-MessageInspector
    Write-Output "PASS $Lang - inspector link, 15 scores, stable status and focus return"
}
$path=(Resolve-Path -LiteralPath $Exe).Path
$launcher=(Resolve-Path "$PSScriptRoot/../experiments/reader_a0.py").Path
$archivesPath=(Resolve-Path -LiteralPath $Archives).Path
$modelsPath=(Resolve-Path -LiteralPath $Models).Path
$argsList="-I -B `"$launcher`" `"$archivesPath`" `"$modelsPath`" --exe `"$path`" --lang $Lang --self-test"
$start=[Diagnostics.ProcessStartInfo]::new((Get-Command python.exe).Source)
$start.UseShellExecute=$false
$start.CreateNoWindow=$true
$start.Arguments=$argsList
$hostProcess=[Diagnostics.Process]::Start($start)
$app=$null
try {
    $end=[DateTime]::UtcNow.AddSeconds(120)
    do {
        if ($hostProcess.HasExited) {throw 'Local supervisor stopped'}
        $children=Get-CimInstance Win32_Process -Filter "ParentProcessId=$($hostProcess.Id)" -Property ProcessId,ExecutablePath |
            Where-Object { $_.ExecutablePath -eq $path }
        foreach ($child in $children) {
            $candidate=Get-Process -Id $child.ProcessId -ErrorAction SilentlyContinue
            if ($candidate -and $candidate.Path -eq $path) {$app=$candidate;break}
        }
        if (!$app) { Start-Sleep -Milliseconds 500 }
    } while (!$app -and [DateTime]::UtcNow -lt $end)
    if (!$app) { throw 'No synthetic client' }
    Invoke-A0Control PilotSignIn
    [void](Find-PreviewControl PilotLocal)
    Invoke-A0Control PilotMessage0
    $before=(Find-PreviewControl ReaderLinkMismatch).Current.Name
    if ($before -notmatch 'label\.example\s+[^\r\n]+target\.example$' -or $before -match '/check|hidden\.example') {
        throw 'Missing or unsafe technical warning'
    }
    $blocked=(Find-PreviewControl ReaderSensitiveFields).Current.Name
    if(!$blocked){throw 'Missing sensitive field warning'}
    [void](Find-PreviewControl A0Check)
    Open-MessageInspector
    [void](Find-PreviewControl InspectorSensitiveFields $blocked)
    [void](Find-PreviewControl InspectorStatus)
    Close-MessageInspector
    Write-Output "PASS $Lang - message inspector before opt-in"
    Invoke-A0Control A0AutoOn
    [void](Find-PreviewControl A0AutoOff)
    [void](Find-PreviewControl MiniDecision)
    Write-Output "PASS MiniLM $Lang - automatic checks are opt-in"
    if ((Find-PreviewControl ReaderLinkMismatch).Current.Name -cne $before) {throw 'A0 changed the technical warning'}
    Write-Output "PASS MiniLM $Lang - independent link warning before and after A0"
    [void](Find-PreviewControl ReaderSensitiveFields $blocked)
    Write-Output "PASS MiniLM $Lang - sensitive field warning in reader and inspector independent of A0"
    if (!(Find-PreviewControl MiniAdvice).Current.Name) {throw 'Missing guidance'}
    $details=(Find-PreviewControl A0Details).GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern)
    if ($details.Current.ExpandCollapseState -ne [Windows.Automation.ExpandCollapseState]::Collapsed) {throw 'Metrics initially expanded'}
    $details.Expand()
    $v=(Find-PreviewControl MiniMargin).Current.Name
    if (!$v.Replace(',','.').EndsWith('0.180238')) { throw 'Unexpected cutoff' }
    Write-Output "PASS MiniLM $Lang - isolated reader decision and fixed A0 cutoff"
    Test-InspectorScores
    Invoke-A0Control PilotFolderDrafts
    [void](Find-PreviewControl PilotListDrafts)
    Invoke-A0Control PilotMessage0
    [void](Find-PreviewControl A0AutoOff)
    [void](Find-PreviewControl MiniDecision)
    Invoke-A0Control A0AutoOff
    [void](Find-PreviewControl A0AutoOn)
    Write-Output "PASS MiniLM $Lang - automatic check on a second synthetic message and opt-out"
    Invoke-A0Control PilotFolderInbox
    [void](Find-PreviewControl PilotListInbox)
    Invoke-A0Control PilotMessage1
    [void](Find-PreviewControl PilotBody)
    $root=[Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
    foreach($id in 'MiniMargin','MiniDecision','A0Check','A0AutoOn','A0AutoOff','MiniAdvice','A0Details','ReaderLinkMismatch','ReaderSensitiveFields') {
        $filter=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::AutomationIdProperty,$id)
        if ($root.FindFirst([Windows.Automation.TreeScope]::Descendants,$filter)) {throw 'Stale analysis on fallback'}
    }
    Write-Output "PASS MiniLM $Lang - no stale result on unverified plain fallback"
    Invoke-A0Control PilotMessage0
    [void](Find-PreviewControl A0AutoOn)
    [void](Find-PreviewControl MiniDecision)
    $details=(Find-PreviewControl A0Details).GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern)
    if ($details.Current.ExpandCollapseState -eq [Windows.Automation.ExpandCollapseState]::Collapsed) { $details.Expand() }
    if ((Find-PreviewControl MiniMargin).Current.Name -ne $v) {throw 'Inconsistent score after reopening'}
    Write-Output "PASS MiniLM $Lang - prior result restored after folder change with automation off"
    Invoke-A0Control PilotMessage1
    [void](Find-PreviewControl PilotBody)
    Invoke-A0Control PilotMessage0
    [void](Find-PreviewControl MiniDecision)
    Write-Output "PASS MiniLM $Lang - cached HTML restored its result without another click"
    Open-MessageInspector
    if((Find-PreviewControl InspectorStatus).Current.Name -notlike '*cache*'){throw 'Missing cache origin'}
    [void](Find-PreviewControl InspectorNoInput)
    $window=[Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
    foreach($id in 'InspectorInput','InspectorTokens','InspectorLengths','InspectorOmitted'){
        $filter=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::AutomationIdProperty,$id)
        if($window.FindFirst([Windows.Automation.TreeScope]::Descendants,$filter)){throw 'Cache showed reconstructed diagnostics'}
    }
    Write-Output "PASS $Lang - cached verdict does not claim to know the original input"
    Invoke-A0Control PilotMessage1
    [void](Find-PreviewControl PilotBody)
    $window=[Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
    $filter=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::AutomationIdProperty,'InspectorHeading')
    if ($window.FindFirst([Windows.Automation.TreeScope]::Descendants,$filter)) {throw 'Inspector crossed messages'}
    Open-MessageInspector
    $filter=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::AutomationIdProperty,'InspectorDecision')
    if ($window.FindFirst([Windows.Automation.TreeScope]::Descendants,$filter)) {throw 'Stale inspector decision'}
    Close-MessageInspector
    Write-Output "PASS $Lang - cache origin, reset on selection and no inherited decision"
} finally {
    if ($app -and !$app.HasExited) {
        [void]$app.CloseMainWindow()
        if (!$app.WaitForExit(7000)) {$app.Kill()}
    }
    if (!$hostProcess.WaitForExit(30000)) {throw 'Supervisor did not clean up'}
    if ($hostProcess.ExitCode -ne 0) {throw 'A0 supervisor failed during shutdown'}
    if ($app -and $app.HasExited -and $app.ExitCode -eq 0) {
        Write-Output "PASS MiniLM $Lang - client and isolated supervisor closed cleanly"
    }
}
