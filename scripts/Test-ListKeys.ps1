#Requires -Version 5.1
<#
.SYNOPSIS
  Test list keyboard actions in a new synthetic fixture only.
  Run on an unlocked, idle desktop. Do not change focus while testing.
#>
param(
    [Parameter(Mandatory)][string]$Exe,
    [ValidateSet('cs','en')][string]$Lang='cs'
)
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
Add-Type -AssemblyName WindowsBase,UIAutomationTypes,UIAutomationClient,System.Windows.Forms
if (!('PetrListWindow' -as [type])) {
    Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class PetrListWindow { [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow(); [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd); }'
}
function Find-ListNode([string]$Id) {
    $match=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::AutomationIdProperty,$Id)
    $node=$root.FindFirst([Windows.Automation.TreeScope]::Descendants,$match)
    if ($node -and $node.Current.ProcessId -eq $app.Id) {return $node}
}
function Get-ListFocus {
    $current=[Windows.Automation.AutomationElement]::FocusedElement
    if (!$current -or $app.HasExited -or $current.Current.ProcessId -ne $app.Id) {throw 'Wrong focus owner. Stopping.'}
    if ([PetrListWindow]::GetForegroundWindow() -ne $app.MainWindowHandle) {throw 'Fixture is not in foreground. Stopping.'}
    return $current.Current.AutomationId
}
function Test-ListFocus([string]$Id) {
    $actual=Get-ListFocus
    if ($actual -cne $Id) {throw "Expected focus on $Id, found $actual."}
    for($attempt=0;$attempt -lt 12;$attempt++){
        $node=Find-ListNode $Id
        if ($node -and !$node.Current.IsOffscreen) {return}
        Start-Sleep -Milliseconds 100
    }
    throw "Not visible: $Id"
}
function Set-ListFocus([string]$Id) {
    (Find-ListNode $Id).SetFocus()
    Start-Sleep -Milliseconds 180
    Test-ListFocus $Id
}
function Invoke-ListKey([string]$Id,[ValidateSet('UP','DOWN','DELETE','BACKSPACE','TAB','HOME','END')][string]$Key) {
    if ($Key -in 'DELETE','BACKSPACE' -and $Id -notmatch '^(PilotMessage[0-9]+|Search)$') {throw 'Unsafe target.'}
    if ((Get-ListFocus) -cne $Id) {throw "Focus changed before $Key."}
    [Windows.Forms.SendKeys]::SendWait("{$Key}")
    Start-Sleep -Milliseconds 320
}
function Invoke-ListButton([string]$Id) {
    (Find-ListNode $Id).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 420
}
function Test-ListStep([int]$From,[string]$Key,[int]$To) {
    Invoke-ListKey "PilotMessage$From" $Key
    Test-ListFocus "PilotMessage$To"
    if (Find-ListNode HtmlReady) {throw 'Keyboard movement opened a message.'}
}
function Test-ListContents([int[]]$Expected) {
    $nodes=(Find-ListNode Messages).FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)
    $ids=@(foreach($node in $nodes) {
        if ($node.Current.AutomationId -match '^PilotMessage([0-9]+)$') { [int]$Matches[1] }
    })
    if (($ids -join ',') -ne ($Expected -join ',')) {throw "Unexpected fixture IDs: $ids"}
}
function Enter-ListByTab {
    $sortName=if ($Lang -eq 'cs') {"Od nejstar$([char]353)$([char]237)ch"}else{'Oldest first'}
    $match=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,$sortName)
    $sort=$root.FindFirst([Windows.Automation.TreeScope]::Descendants,$match)
    if (!$sort -or $sort.Current.ProcessId -ne $app.Id) {throw 'Missing list sort button.'}
    $sort.SetFocus()
    Start-Sleep -Milliseconds 180
    foreach($n in 1..4){
        Invoke-ListKey (Get-ListFocus) TAB
        if ((Get-ListFocus) -eq 'PilotMessage0'){Test-ListFocus PilotMessage0;return}
    }
    throw 'Tab did not enter list at first message.'
}
$app=Start-Process -FilePath (Resolve-Path -LiteralPath $Exe) -ArgumentList "--fixture 1 --width 1280 --lang $Lang" -PassThru
try {
    $timer=[Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 250
        $app.Refresh()
        if ($app.HasExited -or $timer.Elapsed.TotalSeconds -gt 90) {throw 'Startup failed.'}
    } while ($app.MainWindowHandle -eq [IntPtr]::Zero)
    Start-Sleep -Milliseconds 1600
    $root=[Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
    if (!(Find-ListNode HtmlReady).Current.Name.StartsWith('HTML 1 ')) {throw 'Wrong fixture.'}
    if(Get-Process LogonUI -ErrorAction SilentlyContinue|Where-Object SessionId -eq $app.SessionId){throw 'Locked desktop'}
    $back=Find-ListNode ReaderBack
    if(!$back -or $back.Current.ProcessId -ne $app.Id){throw 'Wrong test window'}
    $back.SetFocus()
    [void][PetrListWindow]::SetForegroundWindow($app.MainWindowHandle)
    Write-Host 'Waiting up to 60 seconds for the synthetic window to become active.'
    $timer.Restart()
    while([PetrListWindow]::GetForegroundWindow() -ne $app.MainWindowHandle) {
        if ($app.HasExited -or $timer.Elapsed.TotalSeconds -gt 60) {throw 'Fixture not activated.'}
        Start-Sleep -Milliseconds 200
    }
    Invoke-ListButton ReaderBack
    Enter-ListByTab
    Test-ListStep 0 UP 0
    foreach($n in 0..11) {Test-ListStep $n DOWN ($n+1)}
    foreach($n in 12..1) {Test-ListStep $n UP ($n-1)}
    Write-Host 'PASS  Inbox up/down beyond viewport and first row without opening.'
    Set-ListFocus Search
    $search=(Find-ListNode Search).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern)
    $search.SetValue('XHTMLY')
    Start-Sleep -Milliseconds 360
    Invoke-ListKey Search HOME
    Invoke-ListKey Search DELETE
    if ($search.Current.Value -cne 'HTMLY'){throw 'Delete did not edit query.'}
    Invoke-ListKey Search END
    Invoke-ListKey Search BACKSPACE
    if ($search.Current.Value -cne 'HTML'){throw 'Backspace did not edit query.'}
    Set-ListFocus PilotMessage3
    Test-ListStep 3 UP 3
    Test-ListStep 3 DOWN 4
    Test-ListStep 4 UP 3
    $search.SetValue('')
    Start-Sleep -Milliseconds 500
    Set-ListFocus PilotMessage0
    Write-Host 'PASS  Search Delete and Backspace edit text. Filtered navigation skips hidden rows.'
    Test-ListStep 0 BACKSPACE 1
    Test-ListStep 1 BACKSPACE 2
    Test-ListStep 2 DELETE 3
    if ((Find-ListNode PilotMessage0) -or (Find-ListNode PilotMessage1) -or (Find-ListNode PilotMessage2)) {throw 'Moved items still in inbox.'}
    Write-Host 'PASS  Inbox archive and delete, focus advances.'
    Invoke-ListButton PilotFolderArchive
    Test-ListContents @(0,1)
    Enter-ListByTab
    Test-ListStep 0 DOWN 1
    Test-ListStep 1 DOWN 1
    Test-ListStep 1 UP 0
    Test-ListStep 0 BACKSPACE 0
    Test-ListStep 0 DOWN 1
    Test-ListStep 1 DELETE 0
    Test-ListContents @(0)
    Write-Host 'PASS  Archive up/down, last row, backspace ignored, delete returns to predecessor.'
    Invoke-ListKey PilotMessage0 DELETE
    if (!(Find-ListNode PilotEmpty) -or (Find-ListNode PilotMessage0)) {throw 'Archive did not become empty.'}
    Write-Host 'PASS  Last archived item leaves empty folder.'
    Invoke-ListButton PilotFolderDeleted
    Test-ListContents @(0,1,2)
    Enter-ListByTab
    Test-ListStep 0 DOWN 1
    Test-ListStep 1 DOWN 2
    Test-ListStep 2 UP 1
    Test-ListStep 1 DELETE 1
    Test-ListStep 1 BACKSPACE 1
    Test-ListContents @(0,1,2)
    Write-Host 'PASS  Deleted up/down, Delete and Backspace preserve items.'
} finally {
    if (!$app.HasExited) { [void]$app.CloseMainWindow(); [void]$app.WaitForExit(8000) }
    $app.Dispose()
}
