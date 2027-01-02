# Requires an already remembered Microsoft test account. No messages are sent to any external server.
# -SimulatedDelivery submits only to the loopback mock with its temporary pinned certificate.
param(
    [Parameter(Mandatory)][string]$Exe,
    [ValidateSet("cs","en")][string]$Lang="cs",
    [switch]$Live,
    [switch]$CheckA0,
    [ValidateSet('Accept','Drop')][string]$SimulatedDelivery,
    [string]$Archives,
    [string]$Models
)
if(!$Live){throw "Specify -Live to test switching with an existing Microsoft test session."}
if($SimulatedDelivery -and $CheckA0){throw 'Use a separate run for the local SMTP simulation'}
$ErrorActionPreference='Stop'
Add-Type -AssemblyName WindowsBase, UIAutomationTypes, UIAutomationClient
function Find-PreviewControl([string]$Id,[string]$Name='') {
    $end=[DateTime]::UtcNow.AddSeconds(50)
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
function Wait-BridgeSignal([string]$Expected) {
    $line=$mock.StandardOutput.ReadLineAsync()
    if(!$line.Wait(15000) -or $line.Result -cne $Expected){throw "Missing simulator signal $Expected"}
}
function Get-DraftValue([string]$Id) {
    (Find-PreviewControl $Id).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current.Value
}
$path=(Resolve-Path -LiteralPath $Exe).Path
$app=$null
$hostProcess=$null
$completed=$false
try {
    if($CheckA0) {
        if(!$Archives -or !$Models){throw 'Specify -Archives and -Models for the isolated A0 test'}
        $launcher=(Resolve-Path "$PSScriptRoot/../experiments/reader_a0.py").Path
        $archivesPath=(Resolve-Path -LiteralPath $Archives).Path
        $modelsPath=(Resolve-Path -LiteralPath $Models).Path
        $argsList="-I -B `"$launcher`" `"$archivesPath`" `"$modelsPath`" --exe `"$path`" --lang $Lang --check-bridge"
        $start=[Diagnostics.ProcessStartInfo]::new((Get-Command python.exe).Source)
        $start.UseShellExecute=$false
        $start.CreateNoWindow=$true
        $start.Arguments=$argsList
        $hostProcess=[Diagnostics.Process]::Start($start)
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
        if (!$app) { throw 'No Bridge test client' }
    }else{
        $app=Start-Process -FilePath $path -ArgumentList @('--lang',$Lang) -WindowStyle Hidden -PassThru
    }
    [void](Find-PreviewControl PilotLive)
    Write-Output "PASS $Lang - automatic Microsoft restore"
    Invoke-A0Control SwitchProvider
    foreach($id in 'BackMicrosoft','BridgeUser','BridgeCert','IMAP','SMTP','BridgeRemember','BridgeOnce'){
        [void](Find-PreviewControl $id)
    }
    if(!(Find-PreviewControl BridgePassword).Current.IsPassword){throw "Unprotected password field"}
    Write-Output "PASS $Lang - Bridge setup and protected password control"
    function Set-TestField([string]$id,[string]$value){
        $field=Find-PreviewControl $id
        if($field.Current.ProcessId -ne $app.Id){throw 'Wrong target'}
        $field.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($value)
    }
    # UI Automation can return from SetValue before the next WinUI render.
    # Check only these two synthetic, non-secret inputs. Never read the password.
    $expectedSetup=[ordered]@{IMAP='31143';BridgeUser='test@example.org'}
    foreach($entry in $expectedSetup.GetEnumerator()){
        Set-TestField $entry.Key $entry.Value
        $deadline=[DateTime]::UtcNow.AddSeconds(5)
        $confirmed=0
        do {
            Start-Sleep -Milliseconds 100
            if ((Get-DraftValue $entry.Key) -ceq $entry.Value) { $confirmed++ }
            else { $confirmed=0 }
        } while ($confirmed -lt 2 -and [DateTime]::UtcNow -lt $deadline)
        if ($confirmed -lt 2) { throw "Bridge input not applied before submit: $($entry.Key)" }
    }
    Invoke-A0Control BridgeOnce
    [void](Find-PreviewControl BridgeError)
    Write-Output "PASS $Lang - incomplete setup rejected"
    foreach($entry in $expectedSetup.GetEnumerator()) {
        $pattern=(Find-PreviewControl $entry.Key).GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern)
        if($pattern.Current.Value -cne $entry.Value){throw "Bridge setup lost field after rejection: $($entry.Key)"}
    }
    Write-Output "PASS $Lang - setup retained username and custom port after failure"
    Invoke-A0Control BackMicrosoft
    [void](Find-PreviewControl PilotLive)
    [void](Find-PreviewControl SwitchProvider)
    Write-Output "PASS $Lang - original account available after failed setup"
    Invoke-A0Control SwitchProvider
    [void](Find-PreviewControl BridgeUser)

    $work=if($Lang -eq 'cs'){'Pracovní'}else{'Work'}
    if ((Find-PreviewControl BridgeKind).Current.Name -notlike "*$work") { throw 'Default profile is not work' }
    Set-TestField BridgeName 'wrong@example.org'
    [void](Find-PreviewControl BridgeNameError)
    if ((Find-PreviewControl BridgeOnce).Current.IsEnabled) { throw 'Invalid account label accepted' }
    Set-TestField BridgeName 'Studio'
    Invoke-A0Control BridgeKind
    Invoke-A0Control BridgeColor
    $badge=if($Lang -eq 'cs'){'Studio · Osobní · Modrá · test@example.org'}else{'Studio · Personal · Blue · test@example.org'}
    $selected=if($Lang -eq 'cs'){'Barva · Modrá'}else{'Color · Blue'}
    [void](Find-PreviewControl BridgeColor $selected)
    $info=[Diagnostics.ProcessStartInfo]::new((Get-Command pwsh.exe).Source)
    $info.UseShellExecute=$false
    $info.CreateNoWindow=$true
    $info.RedirectStandardOutput=$true
    $info.RedirectStandardError=$true
    $info.RedirectStandardInput=$true
    $info.Arguments='-NoProfile -NonInteractive -File "' + (Join-Path $PSScriptRoot 'Mock-Bridge.ps1') + '" -Recovery'
    if($SimulatedDelivery){$info.Arguments+=' -Submission '+$SimulatedDelivery}
    else{$info.Arguments+=' -ReaderOnly'}
    if($CheckA0){$info.Arguments+=' -CheckA0'}
    $mock=[Diagnostics.Process]::Start($info)
    $line=$mock.StandardOutput.ReadLine()
    if($line -notmatch '^\d+ \d+ [a-zA-Z0-9+/=]+$'){throw 'Invalid simulator response'}
    $imap,$smtp,$public=$line.Split(' ')
    $certPath=Join-Path ([IO.Path]::GetTempPath()) ("bridge-test-"+[guid]::NewGuid().ToString('N')+'.der')
    $file=[IO.FileStream]::new($certPath,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::ReadWrite,4096,[IO.FileOptions]::DeleteOnClose)
    $bytes=[Convert]::FromBase64String($public)
    $file.Write($bytes,0,$bytes.Length)
    $file.Flush()
    if($imap -eq $smtp -or [int]$imap -le 0 -or [int]$smtp -le 0){throw 'Unexpected simulation ports'}
    Set-TestField BridgeUser 'test@example.org'
    Set-TestField BridgeAliases 'alias@work.example; office@work.example'
    if ($mock.HasExited) {throw 'Simulator stopped before port setup'}
    Set-TestField BridgeCert $certPath
    Set-TestField IMAP $imap
    Set-TestField SMTP $smtp
    $root=[Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
    $cond=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,('SMTP '+[char]183+' STARTTLS'))
    $toggle=$root.FindFirst([Windows.Automation.TreeScope]::Descendants,$cond)
    if(!$toggle){throw 'Expected SMTP toggle'}
    $toggle.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Set-TestField BridgePassword 'synthetic'
    if ($mock.HasExited) {throw 'Simulator stopped before connection'}
    if (!(Find-PreviewControl BridgeOnce).Current.IsEnabled) { throw 'Profile still invalid' }
    Invoke-A0Control BridgeOnce
    [void](Find-PreviewControl PilotLive)
    [void](Find-PreviewControl SwitchProvider)
    if((Find-PreviewControl PilotLive).Current.Name -notlike 'Proton Mail*test@example.org*'){throw 'Wrong active account'}
    Write-Output "PASS $Lang - one-time connection to simulated Bridge"
    if($mock.HasExited){throw "Simulator stopped"}
    if((Find-PreviewControl PilotMessage0).Current.Name -notlike '*Bridge test*'){throw 'Missing original message'}
    Invoke-A0Control PilotMessage0
    $until=[DateTime]::UtcNow.AddSeconds(35)
    do{
        Start-Sleep -Milliseconds 150
        $row=Find-PreviewControl PilotMessage0
        if($row.Current.Name -like '*Replacement message*' -and $row.Current.IsEnabled){break}
    }while([DateTime]::UtcNow -lt $until)
    if($row.Current.Name -notlike '*Replacement message*'){throw 'Stale IMAP page'}
    $root=[Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
    foreach($id in 'PilotBody','PilotBodyLoading','ReaderBack','MiniDecision'){
        $filter=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::AutomationIdProperty,$id)
        if($root.FindFirst([Windows.Automation.TreeScope]::Descendants,$filter)){throw 'Reused UID was selected automatically'}
    }
    Write-Output "PASS $Lang - changed UIDVALIDITY refreshed the list without opening the reused UID"
    Wait-BridgeSignal down-reloaded
    Invoke-A0Control PilotMessage0
    $retryLabel=if($Lang -eq 'cs'){'Načíst zprávu znovu'}else{'Retry message'}
    [void](Find-PreviewControl BridgeRetryBody $retryLabel)
    foreach($id in 'PilotBody','MiniDecision','A0Check','LocalReply'){
        $filter=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::AutomationIdProperty,$id)
        $element=$root.FindFirst([Windows.Automation.TreeScope]::Descendants,$filter)
        if($element -and ($id -ne 'LocalReply' -or $element.Current.IsEnabled)){throw "Unavailable body exposed $id"}
    }
    $mock.StandardInput.WriteLine('resume')
    Wait-BridgeSignal ready-reloaded
    Invoke-A0Control BridgeRetryBody
    [void](Find-PreviewControl PilotBody)
    Wait-BridgeSignal down-body
    Write-Output "PASS $Lang - retry recovered the selected message after a Bridge outage"
    [void](Find-PreviewControl ReaderBridgeProfile $badge)
    Write-Output "PASS $Lang - simulated Bridge HTML in isolated reader"
    if((Find-PreviewControl AttachmentName).Current.Name -notlike '*Agenda.pdf'){throw 'Missing Bridge filename'}
    if((Find-PreviewControl AttachmentDetails).Current.Name -notlike '*.pdf*24000000 B'){throw 'Missing Bridge MIME transfer length'}
    if ((Find-PreviewControl AttachmentType).Current.Name -cne 'PDF') { throw 'Missing Bridge PDF marker' }
    Write-Output "PASS $Lang - Bridge attachment metadata without downloading file bytes"
    if($CheckA0){
        if((Find-PreviewControl PilotLive).Current.Name -notlike 'Proton Mail*test@example.org*'){throw 'Not a simulation'}
        $reason=if($Lang -eq 'cs'){'zaměnitelné znaky'}else{'look-alike characters'}
        if((Find-PreviewControl MessageReplyTo).Current.Name -notlike "*$reason*example.org*examp1e.org*"){throw 'Missing technical warning before A0'}
        Write-Output "PASS $Lang - reader explains look-alike reply domain before A0"
        $blocked=(Find-PreviewControl ReaderSensitiveFields).Current.Name
        $kind=if($Lang -eq 'cs'){'údaje platební karty'}else{'payment card details'}
        if(!$blocked.Contains($kind) -or $blocked.Contains('SYNTHETIC-ONLY')){throw 'Wrong sensitive field notice'}
        [void](Find-PreviewControl A0AutoOn)
        Invoke-A0Control A0Check
        [void](Find-PreviewControl MiniDecision)
        [void](Find-PreviewControl MiniAdvice)
        [void](Find-PreviewControl ReaderSensitiveFields $blocked)
        Write-Output "PASS $Lang - independent payment field warning survived A0 without revealing input value"
        Invoke-A0Control A0AutoOn
        [void](Find-PreviewControl A0AutoOff)
        Write-Output "PASS $Lang - isolated A0 received only the synthetic subject and visible body"
    }
    Invoke-A0Control LocalReply
    [void](Find-PreviewControl BridgeSend)
    [void](Find-PreviewControl DraftBridgeProfile $badge)
    if($CheckA0){
        if((Find-PreviewControl BridgeSend).Current.IsEnabled -or (Find-PreviewControl DraftFrom).Current.Name.Contains('@')){throw 'Ambiguous reply sender was selected'}
        Write-Output "PASS $Lang - multiple matching identities require a choice before sending"
    }else{
        if((Find-PreviewControl DraftFrom).Current.Name -notlike '*alias@work.example'){throw 'Wrong reply sender'}
        Write-Output "PASS $Lang - reply chose the only matching configured alias"
    }
    $chooser=(Find-PreviewControl BridgeSenderList).GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern)
    if($chooser.Current.ExpandCollapseState -eq [Windows.Automation.ExpandCollapseState]::Collapsed){$chooser.Expand()}
    Invoke-A0Control BridgeSender2
    $chosen=if($Lang -eq 'cs'){'Od'}else{'From'}
    [void](Find-PreviewControl DraftFrom ($chosen+' '+[char]183+' office@work.example'))
    if($CheckA0){
        if((Find-PreviewControl BridgeSend).Current.IsEnabled){throw 'Cross-domain reply bypassed recipient review'}
        [void](Find-PreviewControl ApproveRecipients)
        Write-Output "PASS $Lang - sender choice cannot bypass recipient review"
    }elseif(!(Find-PreviewControl BridgeSend).Current.IsEnabled){throw 'Send unavailable after selecting a sender'}
    Write-Output "PASS $Lang - explicit sender selection changed the visible From field"
    $to=Get-DraftValue DraftTo
    if($CheckA0){
        if($to -notlike '*sample@examp1e.org*'){throw 'Unexpected Reply-To recipient'}
        if((Find-PreviewControl OriginalReplyTo).Current.Name -notlike "*$reason*example.org*examp1e.org*"){throw 'Missing warning in reply'}
        Write-Output "PASS $Lang - reply retains the technical reason and actual destination"
    }elseif($to -notlike '*sample@example.org*'){throw 'Unexpected reply recipient'}
    Set-TestField DraftBody 'Local recovery test'
    if((Get-DraftValue DraftBody) -cne 'Local recovery test'){throw 'Draft edit failed'}
    Invoke-A0Control KeepLocalDraft
    [void](Find-PreviewControl ResumeLocalDraft)
    Invoke-A0Control PilotRefresh
    [void](Find-PreviewControl BridgeOffline)
    [void](Find-PreviewControl PilotBody)
    [void](Find-PreviewControl ResumeLocalDraft)
    Write-Output "PASS $Lang - failed refresh preserved the reader and local draft"
    $mock.StandardInput.WriteLine('resume')
    Wait-BridgeSignal ready-body
    Invoke-A0Control PilotRefresh
    [void](Find-PreviewControl PilotRefreshed)
    [void](Find-PreviewControl PilotBody)
    if(!$SimulatedDelivery -and (!$mock.WaitForExit(15000) -or $mock.ExitCode -ne 0)){throw 'Bridge recovery protocol failed'}
    Write-Output "PASS $Lang - refresh reloaded the page and same message after reconnect"
    if($CheckA0){
        [void](Find-PreviewControl A0AutoOff)
        [void](Find-PreviewControl MiniDecision)
        Write-Output "PASS $Lang - Bridge refresh restored the A0 result without re-running inference"
    }
    Invoke-A0Control SwitchProvider
    [void](Find-PreviewControl PilotLive)
    if((Find-PreviewControl PilotLive).Current.Name -like 'Proton Mail*'){throw 'Switch to Microsoft failed'}
    if($CheckA0){
        foreach($id in 'A0AutoOff','MiniDecision','MiniAdvice'){
            $filter=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::AutomationIdProperty,$id)
            if($root.FindFirst([Windows.Automation.TreeScope]::Descendants,$filter)){throw 'Bridge analysis carried over to Microsoft'}
        }
    }
    Invoke-A0Control SwitchProvider
    [void](Find-PreviewControl ResumeLocalDraft)
    if($CheckA0){
        [void](Find-PreviewControl A0AutoOff)
        [void](Find-PreviewControl MiniDecision)
        Invoke-A0Control A0AutoOff
        [void](Find-PreviewControl A0AutoOn)
        Write-Output "PASS $Lang - A0 mode and result restored only on returning to Bridge"
    }
    Invoke-A0Control ResumeLocalDraft
    [void](Find-PreviewControl BridgeSend)
    [void](Find-PreviewControl DraftBridgeProfile $badge)
    Write-Output "PASS $Lang - custom account label, type and color persist across draft switches"
    if((Find-PreviewControl DraftFrom).Current.Name -notlike '*office@work.example'){throw 'Draft lost its sender'}
    if((Get-DraftValue DraftTo) -cne $to -or (Get-DraftValue DraftBody) -cne 'Local recovery test'){throw 'Draft content changed'}
    Write-Output "PASS $Lang - reply text and recipient survived reconnect and account switches"
    Write-Output "PASS $Lang - draft retained the selected Bridge identity across account switches"
    if($SimulatedDelivery){
        foreach($step in 'temporary','rejected',$SimulatedDelivery){
            if($mock.HasExited -or !$file -or $app.Path -ne $path){throw 'Simulation is no longer active'}
            [void](Find-PreviewControl DraftBridgeProfile $badge)
            [void](Find-PreviewControl DraftFrom ($chosen+' '+[char]183+' office@work.example'))
            if((Get-DraftValue DraftTo) -cne $to -or $to -notlike '*sample@example.org*' -or
               (Get-DraftValue DraftBody) -cne 'Local recovery test'){throw 'Not the synthetic draft'}
            $send=Find-PreviewControl BridgeSend
            if($send.Current.ProcessId -ne $app.Id -or !$send.Current.IsEnabled){throw 'Cannot submit synthetic draft'}
            $mock.StandardInput.WriteLine('attempt')
            Wait-BridgeSignal ready-attempt
            $send.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
            Wait-BridgeSignal "submitted-$step"
            if($step -eq 'Accept'){
                $accepted=if($Lang -eq 'cs'){'Bridge přijal zprávu k odeslání.'}else{'Bridge accepted the message.'}
                if((Find-PreviewControl BridgeAccepted).Current.Name -notlike "$accepted*"){throw 'Missing acceptance'}
                Write-Output "PASS $Lang - simulated SMTP acceptance closed the draft"
            }else{
                $status=switch($step){
                    'temporary' {if($Lang -eq 'cs'){'Bridge zprávu dočasně odmítl.*'}else{'Bridge temporarily rejected*'}}
                    'rejected' {if($Lang -eq 'cs'){'Bridge zprávu odmítl.*'}else{'Bridge rejected*'}}
                    'Drop' {if($Lang -eq 'cs'){'Odeslání nepotvrzeno.*'}else{'Delivery not confirmed.*'}}
                }
                $end=[DateTime]::UtcNow.AddSeconds(12)
                do{
                    Start-Sleep -Milliseconds 150
                    $message=(Find-PreviewControl BridgeSendStatus).Current.Name
                }while($message -notlike $status -and [DateTime]::UtcNow -lt $end)
                if($message -notlike $status){throw "Missing SMTP status $step"}
                if((Find-PreviewControl BridgeSend).Current.IsEnabled -ne ($step -ne 'Drop')){
                    throw "Wrong retry state $step"
                }
                if((Get-DraftValue DraftBody) -cne 'Local recovery test'){throw 'Lost text after submission'}
                Write-Output "PASS $Lang - simulated SMTP $step preserved draft and applied retry policy"
            }
        }
        if($SimulatedDelivery -eq 'Drop'){
            Set-TestField DraftBody 'Local edit after lost confirmation'
            Invoke-A0Control KeepLocalDraft
            Invoke-A0Control ResumeLocalDraft
            if((Find-PreviewControl BridgeSend).Current.IsEnabled -or
               (Find-PreviewControl BridgeSendStatus).Current.Name -notlike $status -or
               (Get-DraftValue DraftBody) -cne 'Local edit after lost confirmation'){
                throw 'Editing or reopening cleared uncertain send'
            }
            Write-Output "PASS $Lang - lost confirmation still blocks resend after edit and reopen"
        }
        Start-Sleep -Milliseconds 500
        $mock.StandardInput.WriteLine('finish')
        Wait-BridgeSignal done-once
        if(!$mock.WaitForExit(15000) -or $mock.ExitCode -ne 0){throw 'Submission protocol failed'}
        Write-Output "PASS $Lang - one submission per explicit click and no extra IMAP connection"
    }
    if($SimulatedDelivery -ne 'Accept'){
        Invoke-A0Control DiscardLocalDraft
        Invoke-A0Control PrimaryButton
        [void](Find-PreviewControl PilotLive)
    }
    $completed=$true
} finally {
    if ($file){$file.Dispose()}
    if ($mock -and !$mock.HasExited) { $mock.StandardInput.Close(); [void]$mock.WaitForExit(22000) }
    if($app -and !$app.HasExited){[void]$app.CloseMainWindow();if(!$app.WaitForExit(9000) -and $completed){throw "Close timeout"}}
    if($hostProcess){
        $stopped=$hostProcess.WaitForExit(30000)
        if ($completed) {
            if(!$stopped -or $hostProcess.ExitCode -ne 0){throw 'Bridge A0 supervisor failed'}
            Write-Output "PASS $Lang - supervisor exited after exactly one validated request"
        }
    }
}
