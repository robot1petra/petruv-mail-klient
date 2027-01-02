# Only the disposable self-test window may receive actions from this script.
param(
    [Parameter(Mandatory)][string]$Exe,
    [ValidateSet('cs','en')][string]$Lang='cs',
    [switch]$Dark
)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName WindowsBase, UIAutomationTypes, UIAutomationClient

function Find-ReportControl([string]$Id,[switch]$Optional) {
    $end=[DateTime]::UtcNow.AddSeconds(35)
    $filter=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::AutomationIdProperty,$Id)
    do {
        $app.Refresh()
        if ($app.HasExited) {throw "Self-test exited before $Id"}
        if ($app.MainWindowHandle -ne [IntPtr]::Zero -and $app.Path) {
            if ($app.Path -ne $path) {throw 'Unexpected self-test process'}
            $root=[Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
            if ($root.Current.ProcessId -ne $app.Id) {throw 'Unexpected owner'}
            try {
                $control=$root.FindFirst([Windows.Automation.TreeScope]::Descendants,$filter)
                if ($control -and $control.Current.ProcessId -eq $app.Id -and ($control.Current.IsEnabled -or $Id -eq 'PilotLocal')) {return $control}
            } catch [Windows.Automation.ElementNotAvailableException] {}
        }
        if ($Optional) {return}
        Start-Sleep -Milliseconds 150
    } while ([DateTime]::UtcNow -lt $end)
    throw "Timeout waiting for $Id"
}

function Invoke-ReportButton([string]$Id) {
    if ($Id -ne 'PilotSignIn' -and !(Find-ReportControl PilotLocal)) {throw 'Synthetic account required'}
    $button=Find-ReportControl $Id
    $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
}

$path=(Resolve-Path -LiteralPath $Exe).Path
foreach ($action in 'ReportPhishing','ReportSpam','MoveOnly') {
    $options=@('--self-test','--width','780','--lang',$Lang)
    if ($Dark) {$options+='--dark'}
    $app=Start-Process -FilePath $path -ArgumentList $options -WindowStyle Hidden -PassThru
    try {
        Invoke-ReportButton PilotSignIn
        Invoke-ReportButton PilotMessage0
        [void](Find-ReportControl PilotBody)
        Invoke-ReportButton OpenReport
        foreach ($id in 'ReportAccount','ReportSubject','ReportFrom') {
            if (!(Find-ReportControl $id).Current.Name) {throw "Missing $id"}
        }
        Invoke-ReportButton $action
        $expected=if ($Lang -eq 'cs') {'Simulovat'} else {'Simulate'}
        if ((Find-ReportControl PrimaryButton).Current.Name -cne $expected) {throw 'Expected simulated action'}
        if ($action -ne 'MoveOnly') {[void](Find-ReportControl SecondaryButton)}
        Invoke-ReportButton CloseButton
        Start-Sleep -Milliseconds 700
        if ((Find-ReportControl ReportOutcome -Optional) -or (Find-ReportControl ReportBusy -Optional) -or (Find-ReportControl ReportThanks -Optional)) {throw 'Cancellation had side effects'}
        Write-Output "PASS $Lang - $action cancellation"
        Invoke-ReportButton $action
        if ((Find-ReportControl PrimaryButton).Current.Name -cne $expected) {throw 'Simulation only'}
        Invoke-ReportButton PrimaryButton
        $result=(Find-ReportControl ReportOutcome).Current.Name
        if ($result -notlike 'Simul*' -or (Find-ReportControl $action -Optional)) {throw 'Unexpected success or duplicate action'}
        $thanks = Find-ReportControl ReportThanks -Optional
        if ([bool]$thanks -ne ($action -eq 'ReportPhishing')) {throw 'Unexpected phishing feedback'}
        Start-Sleep -Milliseconds 1500
        if ((Find-ReportControl ReportOutcome).Current.Name -cne $result) {throw 'Status did not survive animation'}
        Invoke-ReportButton CloseReport
        [void](Find-ReportControl PilotBody)
        Invoke-ReportButton PilotMessage1
        [void](Find-ReportControl IncompleteInspection)
        Invoke-ReportButton OpenReport
        [void](Find-ReportControl $action)
        if ((Find-ReportControl ReportOutcome -Optional) -or (Find-ReportControl ReportThanks -Optional)) {throw 'Outcome leaked to another message'}
        Invoke-ReportButton CloseReport
        [void](Find-ReportControl ReaderBack)
        Write-Output "PASS $Lang - $action simulated once and scoped to the selected message"
    } finally {
        for ($attempt=0; $attempt -lt 3 -and !$app.HasExited; $attempt++) {
            $app.Refresh()
            [void]$app.CloseMainWindow()
            if ($app.WaitForExit(5000)) {break}
        }
        if (!$app.HasExited) {throw 'Self-test exit timeout'}
        $app.Dispose()
    }
}
