#Requires -Version 5.1
<#
.SYNOPSIS
  Exercise the pilot via UI Automation on an interactive Windows desktop.
.EXAMPLE
  .\Test-Mail.ps1
.EXAMPLE
  .\scripts\Test-Mail.ps1 -Exe .\dist\petr-mail.exe -Lang en
.EXAMPLE
  .\Test-Mail.ps1 -Live -ProcessId 1234
.NOTES
  Use 64-bit Windows PowerShell. Default mode starts only the offline self-test.
  For -Live, sign in manually first and leave the visible client on its inbox.
  Controls are located by automation ID. No screenshots, clipboard or keyboard input.
#>
[CmdletBinding(DefaultParameterSetName = 'SelfTest')]
param(
    [string] $Exe,
    [Parameter(ParameterSetName = 'SelfTest')]
    [ValidateSet('cs', 'en')][string] $Lang = 'cs',
    [Parameter(Mandatory = $true, ParameterSetName = 'Live')][switch] $Live,
    [Parameter(Mandatory = $true, ParameterSetName = 'Live')]
    [ValidateRange(1, 2147483647)][int] $ProcessId
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$app = $null
$owned = $false
$stage = 'initialization (64-bit Windows PowerShell 5.1, interactive desktop)'

function Find-PilotControl($Root, [string] $Id) {
    $condition = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::AutomationIdProperty, $Id)
    $item = $Root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
    if ($null -eq $item) { return }
    $info = $item.Current
    if ($info.ProcessId -eq $app.Id -and !$info.IsOffscreen -and
        $info.BoundingRectangle.Width -gt 0 -and $info.BoundingRectangle.Height -gt 0) {
        return $item
    }
}

function Wait-PilotControl([string[]] $Ids, [string] $Absent = '') {
    $script:stage = 'waiting for ' + ($Ids -join ' or ')
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $limit = if ($Live) { 90 } else { 25 }
    while ($timer.Elapsed.TotalSeconds -lt $limit) {
        Start-Sleep -Milliseconds 150
        $app.Refresh()
        if ($app.HasExited) { throw 'Pilot exited.' }
        $handle = $app.MainWindowHandle
        if ($handle -eq [IntPtr]::Zero) { continue }
        try {
            $root = [System.Windows.Automation.AutomationElement]::FromHandle($handle)
            if ($root.Current.ProcessId -ne $app.Id) { throw 'Window mismatch.' }
            if (Find-PilotControl $root 'PilotBusy') { continue }
            if ($Absent -and (Find-PilotControl $root $Absent)) { continue }
            foreach ($id in $Ids) {
                $item = Find-PilotControl $root $id
                if ($null -ne $item -and $item.Current.IsEnabled) { return $item }
            }
        } catch [System.Windows.Automation.ElementNotAvailableException] {
            # The UI rebuilt its controls. Reacquire the tree, never repeat an action.
            continue
        }
    }
    throw 'Timed out.'
}

function Invoke-PilotButton([string] $Id) {
    $button = Wait-PilotControl $Id
    $script:stage = "invoking $Id"
    if ($button.Current.ControlType -ne [System.Windows.Automation.ControlType]::Button) {
        throw 'Unexpected control type.'
    }
    $action = $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
    $action.Invoke()
}

try {
    if ($env:OS -ne 'Windows_NT' -or $PSVersionTable.PSEdition -ne 'Desktop' -or
        ![Environment]::Is64BitProcess -or ![Environment]::UserInteractive) {
        throw 'Unsupported shell.'
    }
    $sessionId = [Diagnostics.Process]::GetCurrentProcess().SessionId
    if ($sessionId -eq 0) { throw 'No desktop.' }
    Add-Type -AssemblyName WindowsBase, UIAutomationTypes, UIAutomationClient

    $stage = 'checking EXE and process identity'
    if (!$PSBoundParameters.ContainsKey('Exe')) {
        $Exe = Join-Path $PSScriptRoot 'petr-mail.exe'
    }
    $file = Get-Item -LiteralPath $Exe
    if ($file -isnot [IO.FileInfo] -or $file.Name -ine 'petr-mail.exe') {
        throw 'Expected the pilot executable.'
    }
    if ($PSCmdlet.ParameterSetName -eq 'Live') {
        if (!$Live) { throw 'Explicit -Live required.' }
        $app = Get-Process -Id $ProcessId
    } else {
        $app = Start-Process -FilePath $file.FullName -WorkingDirectory $file.DirectoryName -PassThru `
            -ArgumentList @('--self-test', '--lang', $Lang.ToLowerInvariant())
        [void]$app.WaitForInputIdle(10000)
        $app.Refresh()
    }
    if ($app.HasExited -or $app.SessionId -ne $sessionId -or $app.MainModule.FileName -ine $file.FullName) {
        throw 'Process mismatch.'
    }
    $owned = !$Live

    $mailIds = @('PilotMessage0')
    if ($Live) {
        [void](Wait-PilotControl 'PilotLive')
        Write-Host 'LIVE  Attached to the specified pilot. No sign-in or disconnect.'
        $mailIds += 'PilotEmpty'
    } else {
        Invoke-PilotButton 'PilotSignIn'
    }
    [void](Wait-PilotControl 'PilotRefresh')
    $mail = Wait-PilotControl $mailIds
    if ($mail.Current.AutomationId -eq 'PilotEmpty') {
        Write-Host 'SKIP  Message body (empty inbox).'
    } else {
        Invoke-PilotButton 'PilotMessage0'
        if ($owned) {
            [void](Wait-PilotControl 'PilotBodyLoading')
            $stage = 'checking mailbox while loading a message'
            $root = [System.Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
            if (!(Find-PilotControl $root 'PilotMail') -or !(Find-PilotControl $root 'PilotMessage0')) {
                throw 'Inbox was replaced.'
            }
            Write-Host 'PASS  Mailbox stays visible while reading.'
        }
        [void](Wait-PilotControl 'PilotBody')
        Write-Host 'PASS  Message body view.'
    }

    Invoke-PilotButton 'PilotCalendar'
    [void](Wait-PilotControl 'PilotWeekDay0')
    Invoke-PilotButton 'PilotAgenda'
    [void](Wait-PilotControl 'PilotAgendaDay0')
    if ($owned) {
        Invoke-PilotButton 'PilotEvent'
        Invoke-PilotButton 'PilotEventBack'
        [void](Wait-PilotControl 'PilotAgendaDay0')
        Write-Host 'PASS  Event detail and return.'
    }
    Invoke-PilotButton 'PilotWeek'
    [void](Wait-PilotControl 'PilotWeekDay0')
    Write-Host 'PASS  Calendar, week and agenda.'

    Invoke-PilotButton 'PilotMail'
    # Require a fresh success marker even if the busy state is too brief to poll.
    [void](Wait-PilotControl $mailIds -Absent 'PilotRefreshed')
    Invoke-PilotButton 'PilotRefresh'
    [void](Wait-PilotControl 'PilotRefreshed')
    [void](Wait-PilotControl $mailIds)
    Write-Host 'PASS  Inbox refresh.'
    if ($owned) {
        Invoke-PilotButton 'PilotDisconnect'
        [void](Wait-PilotControl 'PilotSignIn')
        Write-Host 'PASS  Offline disconnect.'
    }
} catch {
    # Do not log the underlying UIA exception, window title, path or control text.
    throw "Pilot UI check failed at $stage."
} finally {
    if ($null -ne $app) {
        try {
            if ($owned -and !$app.HasExited) {
                [void]$app.CloseMainWindow()
                if (!$app.WaitForExit(5000)) { $app.Kill() }
            }
        } finally {
            $app.Dispose()
        }
    }
}
