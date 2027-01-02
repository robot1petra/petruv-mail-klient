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
.EXAMPLE
  .\Test-Mail.ps1 -Live -ProcessId 1234 -CheckNewsletterRows
  Requires the reference newsletter in the inbox and a wide window (1280 DIP).
.EXAMPLE
  .\Test-Mail.ps1 -Live -ProcessId 1234 -MeasureOutlines
  Adds in-memory PrintWindow checks of the six reference actions to -MeasureNewsletter.
  Requires the foreground desktop session. No image is saved or copied to the clipboard.
.NOTES
  Use 64-bit Windows PowerShell. Default mode starts only the offline self-test.
  For -Live, leave the signed-in client on its inbox. The test also starts a
  second copy to verify automatic restore and checks address prefill in a
  separate test window. It never submits that form and closes only its own copies.
  Local and Live checks use automation IDs without keyboard or clipboard access.
  The disposable GitHub-hosted CI runner also checks copying from its synthetic field.
#>
[CmdletBinding(DefaultParameterSetName = 'SelfTest')]
param(
    [string] $Exe,
    [Parameter(ParameterSetName = 'SelfTest')]
    [ValidateSet('cs', 'en')][string] $Lang = 'cs',
    [Parameter(Mandatory = $true, ParameterSetName = 'Live')][switch] $Live,
    [Parameter(Mandatory = $true, ParameterSetName = 'Live')]
    [ValidateRange(1, 2147483647)][int] $ProcessId,
    [Parameter(ParameterSetName = 'Live')][ValidatePattern('^[0-9]{8}-[0-9]{6}-[0-9]{3}$')][string] $DeliveryTag,
    [Parameter(ParameterSetName = 'Live')][switch] $CheckAttachmentList,
    [Parameter(ParameterSetName = 'Live')][switch] $CheckDeliveryAttachment,
    [Parameter(ParameterSetName = 'Live')][switch] $CheckNewsletter,
    [Parameter(ParameterSetName = 'Live')][switch] $CheckNewsletterRows,
    [Parameter(ParameterSetName = 'Live')][switch] $MeasureNewsletter,
    [Parameter(ParameterSetName = 'Live')][switch] $MeasureOutlines,
    [Parameter(ParameterSetName = 'Live')][switch] $NewsletterFitOnly,
    [Parameter(ParameterSetName = 'Live')][switch] $CheckWhiteLinks
)

Set-StrictMode -Version Latest
if ($MeasureOutlines) { $MeasureNewsletter = $true }
if ($NewsletterFitOnly -and ($CheckNewsletter -or $CheckNewsletterRows -or $MeasureNewsletter -or $DeliveryTag -or $CheckAttachmentList -or $CheckWhiteLinks)) { throw 'Use -NewsletterFitOnly on its own with -Live and -ProcessId.' }
if ($MeasureNewsletter) { $CheckNewsletterRows = $true }
if ($CheckNewsletterRows) { $CheckNewsletter = $true }
if ($CheckWhiteLinks -and !$DeliveryTag) { throw 'CheckWhiteLinks requires DeliveryTag.' }
if ($CheckDeliveryAttachment -and !$DeliveryTag) { throw 'CheckDeliveryAttachment requires DeliveryTag.' }
$ErrorActionPreference = 'Stop'
$app = $null
$owned = $false
$testKey = $null
$completed = $false
$stage = 'initialization (64-bit Windows PowerShell 5.1, interactive desktop)'

function Get-ReaderProbeFailure([int] $Code) {
    if ($Code -eq 33) { return 'legacy PNG check (33)' }
    if ($Code -in 30,31,32) { return "HTML fixture validation ($Code)" }
    if ($Code -lt 10 -or $Code -gt 427) { return 'unexpected reader exit' }
    $sample = @('HTML','PNG','JPEG','format mismatch','decoded byte limit')[[int][Math]::Floor($Code / 100)]
    $reason = switch ($Code % 100) {
        10 { 'input, pipes or job limits' }
        11 { 'AppContainer profile' }
        12 { 'process attribute list' }
        13 { 'security capabilities' }
        14 { 'inherited handles' }
        15 { 'job assignment' }
        16 { 'communication thread' }
        17 { 'worker failure' }
        18 { 'transfer or output format' }
        19 { 'document validation' }
        20 { 'worker launch' }
        21 { 'two-second worker timeout' }
        22 { 'wait or exit status unavailable' }
        23 { 'decoder rejected sample' }
        24 { 'unexpected worker exit' }
        25 { 'frame validation or encoding' }
        26 { 'unexpected dimensions or byte count' }
        27 { 'invalid sample accepted' }
        default { 'unknown stage' }
    }
    return "$sample check ($Code) - $reason"
}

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
            if ($Ids -contains 'OpenDirectory0') {
                # Only report fixed control IDs. Folder names and error text
                # from a live mailbox must never enter the test log.
                foreach ($outcome in 'PilotListNetworkError','PilotListThrottled','PilotListServiceError','PilotListInvalidData','PilotListError','PilotError','FoldersEmpty') {
                    if (Find-PilotControl $root $outcome) {
                        $script:stage = "folder directory returned $outcome"
                        throw 'Directory not available.'
                    }
                }
            }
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

# Read an existing delivery only. The test never opens a compose or consent action.
function Get-PilotElements([string] $Id) {
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
    if ($root.Current.ProcessId -ne $app.Id) { throw 'Unexpected process.' }
    $filter = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::AutomationIdProperty, $Id)
    $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $filter) |
        Where-Object { $_.Current.ProcessId -eq $app.Id }
}

# Optional reference check. Do not output message data or navigate to any link.
function Assert-AttachmentList {
    $script:stage = 'locating the first message with an attachment'
    $suffix = " $([char]0x00b7) P$([char]0x159)$([char]0xed)loha"
    foreach ($number in 0..49) {
        $row = Get-PilotElements "PilotMessage$number"
        if ($null -eq $row -or !($row.Current.Name.EndsWith($suffix) -or $row.Current.Name.EndsWith(" $([char]0x00b7) Attachment"))) { continue }
        $row.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        [void](Wait-PilotControl 'AttachmentName' -Absent 'AttachmentsLoading')
        $script:stage = 'verifying metadata in the live reader'
        $names = @(Get-PilotElements 'AttachmentName')
        $details = @(Get-PilotElements 'AttachmentDetails')
        if (!$names.Count -or $names.Count -ne $details.Count) { throw 'Incomplete attachment list.' }
        foreach ($name in $names) {
            if ($name.Current.Name -match '[\x00-\x1f\u200b-\u200f\u202a-\u202e\u2060-\u206f\ufeff]') { throw 'Unsafe attachment label.' }
        }
        foreach ($detail in $details) {
            if ($detail.Current.Name -notmatch '\s[0-9]+ B$') { throw 'Missing byte length.' }
        }
        Write-Host 'PASS  Attachment names, separate extensions and byte lengths. No file opened.'
        return
    }
    Write-Host 'SKIP  No attachment marker among loaded inbox rows.'
}

function Assert-NewsletterTypography {
    $script:stage = 'checking relative newsletter text sizes'
    $items = @(Get-PilotElements 'HtmlParagraph')
    $sizes = @{}
    $prices = 0
    foreach ($item in $items) {
        if ($item.Current.Name.Contains('Microsoft 365')) {
            $lines = @($item.Current.Name -split '\n')
            if ($lines.Count -ne 3) { throw 'Expected three plan lines.' }
            $pattern = $item.GetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern)
            $offset = 0
            $weights = foreach ($line in $lines) {
                $range = $pattern.DocumentRange.Clone()
                $ep = [System.Windows.Automation.Text.TextPatternRangeEndpoint]
                $unit = [System.Windows.Automation.Text.TextUnit]::Character
                # UIA may expose an extra CR at a line break. Sample inside the run.
                [void]$range.MoveEndpointByUnit($ep::Start,$unit,($offset + [int][Math]::Floor($line.Length / 2)))
                $range.MoveEndpointByRange($ep::End,$range,$ep::Start)
                [void]$range.MoveEndpointByUnit($ep::End,$unit,1)
                [int]$range.GetAttributeValue([System.Windows.Automation.TextPattern]::FontWeightAttribute)
                $offset += $line.Length + 1
            }
            if ($weights[1] -le $weights[0] -or $weights[1] -le $weights[2]) { throw 'Missing price contrast.' }
            $prices++
        }
        foreach ($label in @('100 GB','1 TB','Get more space','Upgrade now','Or buy at','Privacy Statement','Microsoft Corporation')) {
            if (!$item.Current.Name.Contains($label)) { continue }
            $pattern = $item.GetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern)
            $size = [double]$pattern.DocumentRange.GetAttributeValue([System.Windows.Automation.TextPattern]::FontSizeAttribute)
            if ($size -le 0 -or [double]::IsNaN($size) -or [double]::IsInfinity($size)) { throw 'Invalid text size.' }
            if (!$sizes.ContainsKey($label)) { $sizes[$label] = @() }
            $sizes[$label] += $size
        }
    }
    foreach ($key in @('100 GB','1 TB','Get more space','Upgrade now','Privacy Statement','Microsoft Corporation')) {
        if (!$sizes.ContainsKey($key) -or $sizes[$key].Count -ne 1) { throw 'Missing or duplicate reference section.' }
    }
    if ($prices -ne 2) { throw 'Missing price cards.' }
    Write-Host 'PASS  Both prices are heavier than the plan name and terms.'
    if (!$sizes.ContainsKey('Or buy at') -or $sizes['Or buy at'].Count -ne 2) { throw 'Missing monthly links.' }
    foreach ($i in 0,1) {
        $heading = $sizes[@('100 GB','1 TB')[$i]][0]
        $primary = $sizes[@('Get more space','Upgrade now')[$i]][0]
        $alternate = $sizes['Or buy at'][$i]
        if ($heading -le $primary -or $primary -le $alternate -or
            $alternate -le $sizes['Privacy Statement'][0] -or $alternate -le $sizes['Microsoft Corporation'][0]) {
            throw 'Unexpected plan or footer hierarchy.'
        }
    }
    Write-Host 'PASS  Both plan headings, primary actions, monthly links and footer have distinct sizes.'
}

function Assert-NewsletterRows {
    $script:stage = 'checking visible newsletter row positions'
    $body = Get-PilotElements 'HtmlBody'
    $script:stage = 'getting the newsletter scroll pattern'
    $scroll = $body.GetCurrentPattern([System.Windows.Automation.ScrollPattern]::Pattern)
    $saved = $scroll.Current.VerticalScrollPercent
    $checked = @{}
    try {
        $positions = if ($scroll.Current.VerticallyScrollable) { @(100,90,80,70,60,50,40,30,20,10,0) } else { @(-1) }
        foreach ($position in $positions) {
            $script:stage = "moving to newsletter position $position"
            if ($position -ge 0) {
                $scroll.SetScrollPercent([System.Windows.Automation.ScrollPattern]::NoScroll, $position)
                Start-Sleep -Milliseconds 420
            }
            $script:stage = 'reading visible newsletter positions'
            $rect = $body.Current.BoundingRectangle
            $rows = @{ price=@(); primary=@(); monthly=@() }
            foreach ($item in Get-PilotElements 'HtmlParagraph') {
                $meta = $item.Current
                $box = $meta.BoundingRectangle
                if ($meta.IsOffscreen -or $box.IsEmpty -or $box.Width -le 0 -or $box.Height -le 0 -or
                    $box.Top -le $rect.Top -or $box.Bottom -ge $rect.Bottom -or !$rect.IntersectsWith($box)) { continue }
                if ($meta.Name.Contains('Microsoft 365')) { $rows.price += $box }
                if ($meta.Name.Contains('Get more space') -or $meta.Name.Contains('Upgrade now')) { $rows.primary += $box }
                if ($meta.Name.Contains('Or buy at')) { $rows.monthly += $box }
            }
            foreach ($key in $rows.Keys) {
                $pair = $rows[$key]
                if ($pair.Count -ne 2) { continue }
                $dx = [Math]::Abs($pair[0].Left - $pair[1].Left)
                $dy = [Math]::Abs($pair[0].Top - $pair[1].Top)
                $script:stage = "measuring $key row, dx $dx px, dy $dy px"
                if ($dx -lt 100 -or $dy -gt 3) { throw 'Unexpected newsletter row positions.' }
                $checked[$key] = [Math]::Round($dy,1)
            }
            if ($checked.Count -eq 3) { break }
        }
        $script:stage = "finding complete offer rows, measured $($checked.Count) of 3"
        if ($checked.Count -ne 3) { throw 'Row comparison needs a wide reading pane.' }
        Write-Host "PASS  Visible newsletter offsets in pixels: prices $($checked.price), primary $($checked.primary), monthly $($checked.monthly)."
    } finally {
        if ($saved -ge 0) { $scroll.SetScrollPercent([System.Windows.Automation.ScrollPattern]::NoScroll, $saved) }
    }
}

# The reference is the 15 November newsletter with mobile and storage sections.
# Keep only geometry in the report. Never print labels, URLs or screen contents.
# Reference line tops in the supplied printout, converted from points to DIP.
# Key = second paragraph, numbered from 1. Exclude page and column transitions.
function Measure-NewsletterSpacing {
    $script:stage = 'initializing reference spacing check'
    $expectedGap = @{
        3=77.0; 4=75.9; 5=101.9; 6=62.2; 7=161.8; 8=410.0; 9=62.2
        11=411.9; 12=62.2; 13=51.9; 14=411.9; 16=75.9; 17=111.9; 18=111.8
        19=48.4; 20=164.9; 21=62.1; 23=48.4; 24=164.9; 25=62.1
        26=213.2; 27=57.3; 28=14.0
    }
    if (!('PetrMailReferenceDpi' -as [type])) {
        Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class PetrMailReferenceDpi { [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd); }'
    }
    $dpi = [PetrMailReferenceDpi]::GetDpiForWindow($app.MainWindowHandle)
    $body = Get-PilotElements 'HtmlBody'
    $script:stage = 'checking blocked icons and intervening hidden content'
    $property = [System.Windows.Automation.AutomationElement]::AutomationIdProperty
    $para = [System.Windows.Automation.PropertyCondition]::new($property,'HtmlParagraph')
    $notice = [System.Windows.Automation.PropertyCondition]::new($property,'HtmlNotice')
    $nodes = $body.FindAll([System.Windows.Automation.TreeScope]::Descendants,
        [System.Windows.Automation.OrCondition]::new($para,$notice))
    $count = 0
    $order = foreach ($node in $nodes) {
        $info = $node.Current
        if ($info.AutomationId -eq 'HtmlParagraph') { $count++; continue }
        if ($count -ne 6) { continue }
        if ($info.Name -in @('Hidden content',('Skryt'+[char]253+' obsah'))) { 'hidden' }
        elseif ($info.Name -match '^Extern') { 'image' }
        else { 'unknown' }
    }
    if (($order -join ',') -ne 'image,hidden,image') { throw 'Notice order changed.' }
    Write-Host 'PASS  Hidden content notice retained between two blocked images.'
    $scroll = $body.GetCurrentPattern([System.Windows.Automation.ScrollPattern]::Pattern)
    $saved = $scroll.Current.VerticalScrollPercent
    $width = $body.Current.BoundingRectangle.Width
    if (!$dpi -or [Math]::Abs($width*96/$dpi - 702.4) -gt 3 -or $saved -lt 0) {
        throw 'Reference viewport unavailable.'
    }
    Write-Host "Reference viewport $width px at $dpi DPI."
    # PDF font size, line count and first-line width, in reading order.
    $sizes = @(10,42,16,18,32,16,32,32,16,18,32,16,18,32,16,18,32,21,16,18,16,21,16,18,16,14,10,10)
    $wraps = @(1,1,2,1,1,1,1,1,2,1,1,1,1,1,2,1,2,1,3,1,1,1,3,1,1,2,1,1)
    # Non-space characters on each line of the seven multi-line PDF paragraphs.
    # Compare only lengths. Do not retain or print body text.
    $lineLengths = @{
        3=@(74,49); 9=@(72,20); 15=@(67,11); 17=@(33,6)
        19=@(17,12,29); 23=@(20,12,29); 26=@(84,78)
    }
    $observedLengths = @{}
    $widths = @(67.24,416.27,587.06,168.72,502.28,400.98,459.12,364.66,581.19,104.27,536.29,453.45,133.83,512.53,570.39,175.94,576.43,216.78,131.41,127.08,169.82,191.25,154.61,110.63,172.32,598.88,78.55,273.68)
    # Action rectangles in print include the outline. UI Automation measures
    # the native control inside that one-DIP outline, so compare interior sizes.
    $rectWidths = @{4=208;10=144;13=174;16=216;20=167;24=151}
    $links = @(1,4,10,13,16,20,21,24,25,27)
    $strong = @(2,4,5,7,8,10,11,13,14,16,17,18,20,21,22,24,25)
    $buttons = @(Get-PilotElements 'BodyReview')
    $paragraphs = @(Get-PilotElements 'HtmlParagraph')
    $script:stage = 'matching ten native actions to their paragraphs'
    if ($buttons.Count -ne $links.Count -or $paragraphs.Count -ne 28) { throw 'Reference controls changed.' }
    $byIndex = @{}
    foreach ($n in $links) {
        $label = ($paragraphs[$n-1].Current.Name -replace '\s+',' ').Trim()
        $matched = @($buttons | Where-Object { $_.Current.Name.EndsWith(" $label",[StringComparison]::Ordinal) })
        if (!$label -or $matched.Count -ne 1 -or $matched[0].Current.ControlType -ne [System.Windows.Automation.ControlType]::Button) {
            throw 'Unexpected action.'
        }
        $byIndex[$n] = $matched[0]
    }
    $outlines = @{}
    if ($MeasureOutlines -and !('PetrMailOutline' -as [type])) {
        Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Runtime.InteropServices;
public static class PetrMailOutline {
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd,out uint pid);
    [DllImport("user32.dll")] static extern bool ScreenToClient(IntPtr hwnd,ref Point point);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr hwnd,IntPtr dc,uint flags);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hwnd,out Rectangle rect);
    static int Contrast(Color a,Color b) {
        return Math.Max(Math.Abs(a.R-b.R),Math.Max(Math.Abs(a.G-b.G),Math.Abs(a.B-b.B)));
    }
    // Sample a straight edge against both margins to reject a solid fill.
    // Exclude rounded corners. Allow for fractional DPI and UIA rounding.
    static int Coverage(Bitmap bitmap, bool horizontal, bool far,int pad) {
        int length = (horizontal ? bitmap.Width : bitmap.Height) - 2*pad;
        int edge = far ? (horizontal ? bitmap.Height : bitmap.Width)-pad : pad;
        int step = far ? 1 : -1;
        int hits=0;
        for(int i=pad+6;i<pad+length-6;i++) {
            int outside=edge+step*(pad-2);
            int inside=edge-step*(pad-3);
            Color bg=horizontal ? bitmap.GetPixel(i,outside) : bitmap.GetPixel(outside,i);
            Color fill=horizontal ? bitmap.GetPixel(i,inside) : bitmap.GetPixel(inside,i);
            for(int j=-1;j<=3;j++) {
                int p=edge+step*j;
                Color ink=horizontal ? bitmap.GetPixel(i,p) : bitmap.GetPixel(p,i);
                if(Contrast(ink,bg)>=40 && Contrast(ink,fill)>=40) {hits++;break;}
            }
        }
        return 100*hits/(length-12);
    }
    public static bool SelfTest() {
        using(Bitmap b=new Bitmap(176,56)) {
            using(Graphics g=Graphics.FromImage(b)) {
                g.Clear(Color.White);
                g.DrawRectangle(Pens.Blue,7,7,161,41);
            }
            if(Coverage(b,true,false,8)!=100 || Coverage(b,false,true,8)!=100 ||
               Coverage(b,true,true,8)!=100 || Coverage(b,false,false,8)!=100) return false;
            using(Graphics g=Graphics.FromImage(b)) {
                g.FillRectangle(Brushes.White,60,6,40,4);
            }
            if(Coverage(b,true,false,8)>=95 || Coverage(b,true,true,8)!=100) return false;
            using(Graphics g=Graphics.FromImage(b)) {
                g.FillRectangle(Brushes.Blue,7,7,162,42);
            }
            return Coverage(b,false,false,8)==0 && Coverage(b,true,true,8)==0;
        }
    }
    public static int[] Measure(IntPtr hwnd,uint expected,int x,int y,int w,int h) {
        uint pid;
        Point start=new Point(x,y);
        const int pad=8;
        if(GetWindowThreadProcessId(hwnd,out pid)==0 || pid!=expected ||
           w<32 || h<24 || w>1024 || h>256 || !ScreenToClient(hwnd,ref start))
            throw new InvalidOperationException("Invalid action bounds or owner.");
        Rectangle bounds;
        Rectangle crop=new Rectangle(start.X-pad,start.Y-pad,w+2*pad,h+2*pad);
        if(!GetClientRect(hwnd,out bounds) || !bounds.Contains(crop) || bounds.Width>8192 || bounds.Height>4320)
            throw new InvalidOperationException("Action outside client area.");
        // PW_RENDERFULLCONTENT ignores a translated viewport on some WinUI windows.
        // Render only the selected app's client area. Never use a desktop fallback.
        using(Bitmap frame=new Bitmap(bounds.Width,bounds.Height,System.Drawing.Imaging.PixelFormat.Format32bppRgb)) {
            using(Graphics g=Graphics.FromImage(frame)) {
                IntPtr dc=g.GetHdc();
                try {
                    if(!PrintWindow(hwnd,dc,3)) throw new InvalidOperationException("Button rendering unavailable.");
                } finally { g.ReleaseHdc(dc); }
            }
            using(Bitmap b=frame.Clone(crop,frame.PixelFormat))
            return new int[]{Coverage(b,true,false,pad),Coverage(b,false,true,pad),
                Coverage(b,true,true,pad),Coverage(b,false,false,pad)};
        }
    }
}
'@
    }
    if ($MeasureOutlines) {
        if (![PetrMailOutline]::SelfTest()) { throw 'Outline detector self-test failed.' }
        Write-Host 'PASS  Outline detector accepts continuous strokes and rejects interrupted strokes and solid fills.'
    }
    $buttonMetrics = @{}
    $buttonLabels = @{}
    $styles = @{}
    $tp = [System.Windows.Automation.TextPattern]
    $geometry = @{}
    $measured = @{}
    try {
        # Compare the center of each reserved illustration with its preceding
        # paragraph. Keep the last external notice in each section (the first
        # section also contains a small logo). Never read or activate a URL.
        $slotTargets = @{1=424.79; 7=236.53; 10=238.42; 13=238.42}
        $slots = @{}
        $slotDistances = @{}
        $index = 0
        foreach ($node in $nodes) {
            if ($node.Current.AutomationId -eq 'HtmlParagraph') { $index++; continue }
            if ($slotTargets.ContainsKey($index) -and $node.Current.Name -match '^Extern') {
                $slots[$index] = $node
            }
        }
        $script:stage = 'sampling visible first lines in the reference newsletter'
        foreach ($position in 0..20) {
            $scroll.SetScrollPercent([System.Windows.Automation.ScrollPattern]::NoScroll,5*$position)
            Start-Sleep -Milliseconds 500
            $rect = $body.Current.BoundingRectangle
            $items = @(Get-PilotElements 'HtmlParagraph')
            if ($items.Count -ne 28) { throw 'Reference has changed.' }
            $tops = @{}
            for ($n = 1; $n -le 28; $n++) {
                $item = $items[$n-1]
                $box = $item.Current.BoundingRectangle
                if ($item.Current.IsOffscreen -or $box.IsEmpty -or $box.Top -le $rect.Top -or
                    $box.Bottom -ge $rect.Bottom -or !$rect.IntersectsWith($box)) { continue }
                $pattern = $item.GetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern)
                $lines = @($pattern.DocumentRange.GetBoundingRectangles() | Where-Object Width -gt 0)
                if (!$lines.Count) { continue }
                if ($lineLengths.ContainsKey($n) -and !$observedLengths.ContainsKey($n) -and
                    $lines.Count -eq $lineLengths[$n].Count) {
                    $cursor = $pattern.DocumentRange.Clone()
                    $endpoints = [System.Windows.Automation.Text.TextPatternRangeEndpoint]
                    $lineUnit = [System.Windows.Automation.Text.TextUnit]::Line
                    $observedLengths[$n] = @(foreach ($lineBox in $lines) {
                        $cursor.MoveEndpointByRange($endpoints::End,$cursor,$endpoints::Start)
                        [void]$cursor.MoveEndpointByUnit($endpoints::End,$lineUnit,1)
                        ($cursor.GetText(-1) -replace '\s','').Normalize().Length
                        $cursor.MoveEndpointByRange($endpoints::Start,$cursor,$endpoints::End)
                    })
                }
                $tops[$n] = $lines[0].Top
                if (!$styles.ContainsKey($n)) {
                    $range = $pattern.DocumentRange
                    $styles[$n] = @{
                        family=$range.GetAttributeValue($tp::FontNameAttribute)
                        weight=$range.GetAttributeValue($tp::FontWeightAttribute)
                        color=$range.GetAttributeValue($tp::ForegroundColorAttribute)
                    }
                }
                if ($rectWidths.ContainsKey($n)) {
                    $target = $byIndex[$n].Current.BoundingRectangle
                    if ($MeasureOutlines -and !$target.IsEmpty -and $target.Top -gt $rect.Top+8 -and
                        $target.Bottom -lt $rect.Bottom-8 -and $target.Left -gt $rect.Left+8 -and $target.Right -lt $rect.Right-8) {
                        $script:stage = "checking P$n outline at scroll step $position"
                        $edges = [PetrMailOutline]::Measure($app.MainWindowHandle,$app.Id,$target.Left,$target.Top,$target.Width,$target.Height)
                        Write-Host "P$n outline step $position coverage TRBL (%) $($edges -join ' ')"
                        if (($edges | Measure-Object -Minimum).Minimum -lt 95) { throw 'Incomplete action outline.' }
                        if (!$outlines.ContainsKey($n)) { $outlines[$n] = @() }
                        $outlines[$n] += @($scroll.Current.VerticalScrollPercent)
                    }
                    if (!$target.IsEmpty -and $target.Top -gt $rect.Top -and $target.Bottom -lt $rect.Bottom -and
                        (!$buttonMetrics.ContainsKey($n) -or $target.Height -gt $buttonMetrics[$n].Height)) {
                        $buttonMetrics[$n] = $target
                        $buttonLabels[$n] = $lines[0]
                    }
                }
                $font = [double]$pattern.DocumentRange.GetAttributeValue([System.Windows.Automation.TextPattern]::FontSizeAttribute)
                $geometry[$n] = @{
                    font=$font; count=$lines.Count; width=$lines[0].Width*96/$dpi
                    start=($lines[0].Left-$rect.Left-$rect.Width/2)*96/$dpi
                }
                if ($expectedGap.ContainsKey($n) -and $tops.ContainsKey(($n-1))) {
                    $measured[$n] = [Math]::Round(($tops[$n]-$tops[$n-1])*96/$dpi,1)
                }
            }
            foreach ($key in $slots.Keys) {
                if (!$tops.ContainsKey($key)) { continue }
                $meta = $slots[$key].Current
                $box = $meta.BoundingRectangle
                if ($meta.IsOffscreen -or $box.IsEmpty -or $box.Top -le $rect.Top + 2 -or
                    $box.Bottom -ge $rect.Bottom - 2) { continue }
                $center = $box.Top + $box.Height / 2
                $slotDistances[$key] = [Math]::Round(($center - $tops[$key])*96/$dpi,1)
            }
        }
        if ($slotDistances.Count -ne 4) { throw 'Missing reference illustration.' }
        $totalError = 0.0
        foreach ($key in ($slotTargets.Keys | Sort-Object)) {
            $delta = [Math]::Abs($slotDistances[$key] - $slotTargets[$key])
            if ($delta -gt 18) { throw 'Displaced reference illustration.' }
            $totalError += $delta
            Write-Host "Slot after paragraph $key at $($slotDistances[$key]) DIP, reference $($slotTargets[$key]) DIP."
        }
        if ($totalError / 4 -gt 8) { throw 'Illustration spacing regression.' }
        Write-Host 'PASS  Four blocked illustrations retain their reference positions.'
        $script:stage = "checking $($measured.Count) of 23 direct reference distances"
        if ($measured.Count -ne 23) { throw 'Missing direct observation.' }
        $script:stage = 'comparing reference line breaks, size, width and horizontal alignment'
        if ($geometry.Count -ne 28) { throw 'Reference geometry missing.' }
        $maxDx = 0.0
        $fontMatches = 0
        $widthMatches = 0
        $wrapMatches = 0
        foreach ($n in 1..28) {
            $g = $geometry[$n]
            if ([Math]::Abs($g.font-$sizes[$n-1]) -le 1) { $fontMatches++ }
            if ($g.count -eq $wraps[$n-1]) { $wrapMatches++ }
            if ([Math]::Abs($g.width/$widths[$n-1]-1) -le 0.1) { $widthMatches++ }
            # PDF column starts relative to its center, with 21 DIP button inset.
            if ($n -le 7 -or $n -eq 17) { $dx = $g.start + $g.width/2 }
            elseif ($n -ge 18 -and $n -le 25) {
                $target = if ($n -lt 22) { -280 } else { 30 }
                if ($n -eq 20 -or $n -eq 24) { $target += 21 }
                $dx = $g.start - $target
            } elseif ($n -in 10,13,16) { $dx = $g.start + 279 }
            else { $dx = $g.start + 300 }
            $maxDx = [Math]::Max($maxDx,[Math]::Abs($dx))
            Write-Host ("P{0} font={1} lines={2} width={3:F1} dx={4:F1} DIP" -f $n,$g.font,$g.count,$g.width,$dx)
        }
        $maxDx = [Math]::Round($maxDx,1)
        $script:stage = "checking font $fontMatches/28, width $widthMatches/28, wraps $wrapMatches/28, max horizontal error $maxDx DIP"
        if ($fontMatches -ne 28 -or $widthMatches -ne 28 -or $wrapMatches -ne 28 -or $maxDx -gt 10) { throw 'Geometry regression.' }
        Write-Host "PASS  Reference font $fontMatches/28, width $widthMatches/28, wraps $wrapMatches/28, max horizontal error $maxDx DIP."
        if ($dpi -eq 120) {
            foreach ($n in 1,18,21,22,25,27,28) {
                $script:stage = "checking single-line plan and caption width P$n"
                $limit = if ($n -in 1,27,28) { 0.07 } else { 0.03 }
                if ([Math]::Abs($geometry[$n].width/$widths[$n-1]-1) -gt $limit) {
                    throw 'Label width differs from the reference.'
                }
            }
            Write-Host 'PASS  Four plan labels within 3 percent and three captions within 7 percent of PDF widths.'
        }
        foreach ($n in ($lineLengths.Keys | Sort-Object)) {
            $script:stage = "checking line breaks within paragraph $n"
            if (($observedLengths[$n] -join ',') -ne ($lineLengths[$n] -join ',')) {
                throw 'Unexpected line lengths.'
            }
        }
        Write-Host 'PASS  All 16 line lengths match the seven multi-line reference paragraphs.'
        $script:stage = 'checking native action sizes'
        foreach ($n in ($rectWidths.Keys | Sort-Object)) {
            if (!$buttonMetrics.ContainsKey($n)) { throw 'No full target available.' }
            $button = $buttonMetrics[$n]
            $w = [Math]::Round($button.Width*96/$dpi,1)
            $h = [Math]::Round($button.Height*96/$dpi,1)
            $script:stage = "checking P$n action width $w and height $h DIP"
            if ([Math]::Abs($w - $rectWidths[$n]) -gt 4 -or [Math]::Abs($h - 40) -gt 2) { throw 'Action size mismatch.' }
            # Compare the text and target from the same scroll position.
            $label = $buttonLabels[$n]
            $left = [Math]::Round(($label.Left-$button.Left)*96/$dpi,1)
            $right = [Math]::Round(($button.Right-$label.Right)*96/$dpi,1)
            $dy = [Math]::Round(($label.Top+$label.Bottom-$button.Top-$button.Bottom)*48/$dpi,1)
            $script:stage = "checking P$n insets $left and $right, vertical center offset $dy DIP"
            if ([Math]::Abs($left-20) -gt 3 -or [Math]::Abs($right-20) -gt 3 -or
                [Math]::Abs($dy) -gt 3 -or $label.Top -lt $button.Top -or $label.Bottom -gt $button.Bottom) {
                throw 'Clipped or misplaced action label.'
            }
            Write-Host "P$n native action $w x $h DIP, insets $left and $right, center offset $dy DIP."
        }
        Write-Host 'PASS  All six action labels centered inside their native targets.'
        if ($MeasureOutlines) {
            foreach ($n in $rectWidths.Keys) {
                if (@($outlines[$n] | Sort-Object -Unique).Count -lt 2) { throw 'Need two complete views of each outlined action.' }
            }
            Write-Host 'PASS  All four rendered edges on six actions at multiple scroll positions.'
        }
        $familyMatches = 0
        foreach ($n in 1..28) {
            $script:stage = "checking typeface and text role in paragraph $n"
            $style = $styles[$n]
            if ($style.family -eq 'Segoe UI') { $familyMatches++ }
            if ($n -notin 19,23) {
                $weight = if ($n -in $strong) { 600 } else { 400 }
                if ($style.weight -ne $weight) { throw 'Unexpected font weight.' }
            }
            $role = if ($n -in $links) { 4 } else { 2 }
            if ($style.color -isnot [int] -or $style.color -ne $styles[$role].color) { throw 'Unexpected text role.' }
        }
        $script:stage = "checking native text roles and reference font ($familyMatches of 28)"
        if ($familyMatches -lt 23 -or $styles[2].color -eq $styles[4].color) { throw 'Font or color mismatch.' }
        Write-Host "PASS  Segoe UI $familyMatches/28, text weights, separate link color, six action sizes."
        $sum = 0.0
        $worst = 0.0
        foreach ($n in ($expectedGap.Keys | Sort-Object)) {
            $err = [Math]::Abs($measured[$n]-$expectedGap[$n])
            $sum += $err
            $worst = [Math]::Max($worst,$err)
            Write-Host "Paragraph $n distance $($measured[$n]) DIP, reference $($expectedGap[$n]) DIP."
        }
        $avg = [Math]::Round($sum/23,2)
        $worst = [Math]::Round($worst,1)
        $script:stage = "checking mean absolute error $avg DIP and maximum $worst DIP"
        if ($sum/23 -gt 2.5 -or $worst -gt 8) { throw 'Spacing regression.' }
        if ([Math]::Abs($measured[28]-$expectedGap[28]) -gt 2) { throw 'Fine print leading regression.' }
        # Separate line checks miss accumulated drift after the intervening notice.
        $footerSpan = [Math]::Round($measured[27] + $measured[28],1)
        $footerTarget = $expectedGap[27] + $expectedGap[28]
        if ([Math]::Abs($footerSpan - $footerTarget) -gt 2) { throw 'Footer span regression.' }
        Write-Host "PASS  Legal note to last line $footerSpan DIP, reference $footerTarget DIP."
        Write-Host "PASS  23 reference distances, mean absolute error $avg DIP, maximum $worst DIP."
    } finally {
        $scroll.SetScrollPercent([System.Windows.Automation.ScrollPattern]::NoScroll,$saved)
    }
}

function Assert-ReferenceLayout([string[]] $Labels) {
    $script:stage = 'checking newsletter paragraph order'
    $items = @(Get-PilotElements 'HtmlParagraph')
    if ($items.Count -ne 28) { throw 'Unexpected paragraph count.' }
    $indices = @(2,3,4,5,7,8,11,14,17,18,22,20,24,27)
    for ($i=0; $i -lt $indices.Count; $i++) {
        if (!$items[$indices[$i]-1].Current.Name.Contains($Labels[$i])) { throw 'Unexpected section order.' }
    }
    $body = Get-PilotElements 'HtmlBody'
    $scroll = $body.GetCurrentPattern([System.Windows.Automation.ScrollPattern]::Pattern)
    $saved = $scroll.Current.VerticalScrollPercent
    $seen = @{}
    try {
        $script:stage = 'measuring visible newsletter lines'
        foreach ($position in 0,10,20,30,40,50,60,70,80,90,100) {
            if ($saved -ge 0) {
                $scroll.SetScrollPercent([System.Windows.Automation.ScrollPattern]::NoScroll, $position)
                Start-Sleep -Milliseconds 500
            }
            $rect = $body.Current.BoundingRectangle
            $middle = $rect.Left + $rect.Width / 2
            $index = 0
            foreach ($item in Get-PilotElements 'HtmlParagraph') {
                $index++
                if ($seen.ContainsKey($index)) { continue }
                $meta = $item.Current
                $box = $meta.BoundingRectangle
                if ($meta.IsOffscreen -or $box.IsEmpty -or $box.Width -le 0 -or $box.Height -le 0 -or
                    $box.Top -le $rect.Top -or $box.Bottom -ge $rect.Bottom -or !$rect.IntersectsWith($box)) { continue }
                $pattern = $item.GetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern)
                $size = [double]$pattern.DocumentRange.GetAttributeValue([System.Windows.Automation.TextPattern]::FontSizeAttribute)
                $lines = @($pattern.DocumentRange.GetBoundingRectangles() | Where-Object { $_.Width -gt 0 })
                if (!$lines.Count) { continue }
                $starts = @()
                $centres = @()
                foreach ($line in $lines) {
                    if ($line.Left -lt $rect.Left-1 -or $line.Right -gt $rect.Right+1) { throw 'Line outside reading pane.' }
                    $centres += [Math]::Abs($line.Left + $line.Width/2 - $middle)
                    $starts += $line.Left - $rect.Left
                }
                $seen[$index] = @{ font=$size; starts=$starts; centres=$centres }
            }
            if ($seen.Count -eq 28) { break }
        }
        $script:stage = "checking visible reference paragraphs ($($seen.Count) of 28)"
        if ($seen.Count -ne 28) { throw 'Not every paragraph became visible.' }
        $limit = [Math]::Max(5,$rect.Width * 0.01)
        $maxCentre = 0
        foreach ($n in 2,3,4,5,6,7,17) {
            foreach ($dx in $seen[$n].centres) { $maxCentre = [Math]::Max([double]$maxCentre, [double]$dx) }
        }
        $script:stage = "checking centered text, maximum deviation $maxCentre px"
        if ($maxCentre -gt $limit) { throw 'Off-center heading or introduction.' }
        $origin = $seen[8].starts[0]
        foreach ($n in 8,9,11,12,14,15,26,27,28) {
            foreach ($x in $seen[$n].starts) {
                $delta = [Math]::Round([Math]::Abs($x-$origin),1)
                $script:stage = "checking left alignment of paragraph $n, deviation $delta px"
                if ($delta -gt 3) { throw 'Unexpected indentation.' }
            }
        }
        $script:stage = 'checking visible fine print at the bottom of the newsletter'
        if ($saved -ge 0) {
            $scroll.SetScrollPercent([System.Windows.Automation.ScrollPattern]::NoScroll,100)
            Start-Sleep -Milliseconds 500
        }
        $items = @(Get-PilotElements 'HtmlParagraph')
        $privacy = $items[26].Current.BoundingRectangle
        $address = $items[27].Current.BoundingRectangle
        if ($items[26].Current.IsOffscreen -or $items[27].Current.IsOffscreen -or
            $privacy.IsEmpty -or $address.IsEmpty -or $privacy.Top -lt $rect.Top -or $address.Bottom -gt $rect.Bottom) {
            throw 'Both lines must be fully visible.'
        }
        $property = [System.Windows.Automation.AutomationElement]::AutomationIdProperty
        $para = [System.Windows.Automation.PropertyCondition]::new($property,'HtmlParagraph')
        $notice = [System.Windows.Automation.PropertyCondition]::new($property,'HtmlNotice')
        $nodes = $body.FindAll([System.Windows.Automation.TreeScope]::Descendants,
            [System.Windows.Automation.OrCondition]::new($para,$notice))
        $noticeCount = 0
        $paragraphNumber = 0
        foreach ($node in $nodes) {
            if ($node.Current.AutomationId -eq 'HtmlParagraph') { $paragraphNumber++; continue }
            if ($paragraphNumber -ne 26 -or $node.Current.Name -notin @('Hidden content',('Skryt'+[char]253+' obsah'))) { continue }
            $noticeCount++
            $area = $node.Current.BoundingRectangle
            $prev = $items[25].Current.BoundingRectangle
            if ($node.Current.IsOffscreen -or $area.IsEmpty -or $area.Top -lt $prev.Bottom -or
                $area.Bottom -gt $privacy.Top -or $area.Top -lt $rect.Top -or $area.Bottom -gt $rect.Bottom) {
                throw 'Footer notice overlaps or is outside the visible reader.'
            }
        }
        if ($noticeCount -ne 1) { throw 'Expected the hidden content notice in the footer.' }
        Write-Host 'PASS  Visible hidden content notice between the legal note and footer links.'
        $gap = $address.Top - $privacy.Bottom
        $script:stage = "checking fine print gap of $gap px"
        if ($gap -lt -1 -or $gap -gt [Math]::Max(3,$privacy.Height / 6)) { throw 'Unexpected space between footer lines.' }
        Write-Host "PASS  Fine print gap $gap px, both lines visible."
        $script:stage = 'comparing feature actions'
        $inset = $seen[10].starts[0]-$origin
        foreach ($n in 10,13,16) {
            if ($inset -le 0 -or [Math]::Abs($seen[$n].starts[0]-$origin-$inset) -gt 3) { throw 'Misaligned feature actions.' }
        }
        $script:stage = 'checking relative font sizes in the reference'
        if ($seen[2].font -le $seen[5].font -or $seen[5].font -le $seen[18].font -or
            $seen[4].font -le $seen[3].font -or $seen[3].font -le $seen[26].font -or
            $seen[26].font -le $seen[27].font -or $seen[27].font -ne $seen[28].font) { throw 'Missing type hierarchy.' }
        foreach ($n in 7,8,11,14,17) {
            if ($seen[$n].font -ne $seen[5].font) { throw 'Inconsistent feature heading.' }
        }
        Write-Host "PASS  28 visible paragraphs in reference order, centered lines within $maxCentre px, matching feature and footer margins."
    } finally {
        if ($saved -ge 0) { $scroll.SetScrollPercent([System.Windows.Automation.ScrollPattern]::NoScroll, $saved) }
    }
}

function Assert-SyntheticLinkWarning([bool] $Different) {
    $warning = Get-PilotElements 'ReviewMismatch'
    if (!$Different) {
        if ($warning) { throw 'Unexpected mismatch for an ordinary caption.' }
        return
    }
    $prefix = if ($Lang -eq 'cs') { 'Popisek ' } else { 'The label shows ' }
    if (!$warning -or !$warning.Current.Name.StartsWith($prefix) -or
        !$warning.Current.Name.EndsWith(' label.example')) { throw 'Missing label host mismatch.' }
    Write-Host 'PASS  Review warns about a different label host.'
}

function Assert-BodyReview([string] $Label, [string] $ExpectedAddress = '') {
    $script:stage = 'checking a standalone link in the message body'
    $matchesByLabel = @(Get-PilotElements 'BodyReview' | Where-Object { $_.Current.Name.EndsWith(" $Label",[StringComparison]::Ordinal) })
    if ($matchesByLabel.Count -ne 1) { throw 'Standalone link missing or ambiguous.' }
    $matchesByLabel[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    [void](Wait-PilotControl 'ReviewAddress')
    $script:stage = 'checking body link review and cancellation'
    $address = (Get-PilotElements 'ReviewAddress').Current.Name
    if ((Get-PilotElements 'ReviewLabel').Current.Name -cne $Label -or
        !$address.StartsWith('https://') -or !(Get-PilotElements 'ReviewHost') -or
        ($ExpectedAddress -and ($address -cne $ExpectedAddress -or (Get-PilotElements 'ConfirmLink')))) {
        throw 'Incorrect review for a standalone link.'
    }
    if ($ExpectedAddress) { Assert-SyntheticLinkWarning ($Label -eq 'https://label.example') }
    Invoke-PilotButton 'CancelLink'
    if ($owned -and !$Live -and $ExpectedAddress -in 'https://docs.example/help','https://target.example/check') {
        [void](Wait-PilotControl 'HtmlBody' -Absent 'ReviewAddress')
        Show-ReaderControl 'HtmlParagraph'
    }
    [void](Wait-PilotControl 'HtmlParagraph' -Absent 'ReviewAddress')
}

# The virtual list only creates rows near the viewport. Reacquire them
# after returning because virtualization can recycle a row.
function Find-ReferenceRow([string] $Title, [hashtable] $Visited) {
    $list = Wait-PilotControl 'Messages'
    $view = $list.GetCurrentPattern([System.Windows.Automation.ScrollPattern]::Pattern)
    $filter = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::ControlTypeProperty,[System.Windows.Automation.ControlType]::Button)
    $delta = [Math]::Max(1,[Math]::Floor($view.Current.VerticalViewSize * 0.6))
    for ($offset=0; $offset -lt 100+$delta; $offset+=$delta) {
        if ($view.Current.VerticallyScrollable) {
            $view.SetScrollPercent(-1, [Math]::Min([double]100,[double]$offset))
            Start-Sleep -Milliseconds 350
        }
        foreach ($row in $list.FindAll([System.Windows.Automation.TreeScope]::Descendants,$filter)) {
            $meta = $row.Current
            if ($meta.ProcessId -eq $app.Id -and $meta.AutomationId -match '^PilotMessage[0-9]+$' -and
                !$Visited.ContainsKey($meta.AutomationId) -and $meta.Name.Contains($Title) -and $meta.Name.Contains('15.11.')) {
                $Visited[$meta.AutomationId] = $true
                return $row
            }
        }
        if (!$view.Current.VerticallyScrollable) { break }
    }
}

function Assert-NewsletterFit {
    $script:stage = 'checking responsive newsletter controls'
    $body = Get-PilotElements 'HtmlBody'
    $area = $body.Current.BoundingRectangle
    $scroll = $body.GetCurrentPattern([System.Windows.Automation.ScrollPattern]::Pattern)
    $saved = $scroll.Current.VerticalScrollPercent
    $items = @(Get-PilotElements 'HtmlParagraph')
    $buttons = @(Get-PilotElements 'BodyReview')
    if ($items.Count -ne 28 -or $buttons.Count -ne 10 -or $scroll.Current.HorizontallyScrollable -or
        $area.IsEmpty -or $area.Width -le 0 -or $area.Height -le 0) { throw 'Unexpected viewport.' }
    $controls = $items + $buttons
    $seen = @{}
    $step = [Math]::Max(1,[Math]::Floor($scroll.Current.VerticalViewSize * 0.45))
    try {
        for ($pos=0; $pos -lt 100+$step; $pos+=$step) {
            $scroll.SetScrollPercent(-1, [Math]::Min(100., [double]$pos))
            Start-Sleep -Milliseconds 250
            for ($i=0; $i -lt $controls.Count; $i++) {
                $r = $controls[$i].Current.BoundingRectangle
                if ($r.IsEmpty -or $r.Width -le 0 -or $r.Height -lt 10 -or
                    $r.Top -le $area.Top -or $r.Bottom -ge $area.Bottom) { continue }
                if ($r.Left -lt $area.Left-1 -or $r.Right -gt $area.Right+1) { throw 'Horizontal overflow.' }
                if (!$seen.ContainsKey($i) -or $r.Height -gt $seen[$i].Height) { $seen[$i] = $r }
            }
        }
        $script:stage = "checking $($seen.Count) of 38 newsletter controls in the viewport"
        if ($seen.Count -ne $controls.Count) { throw 'Missing control.' }
        $dx = $seen[21].Left - $seen[17].Left
        if (!('PetrMailReferenceDpi' -as [type])) {
            Add-Type -TypeDefinition 'using System; using System.Runtime.InteropServices; public static class PetrMailReferenceDpi { [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd); }'
        }
        $widthDip = $area.Width * 96 / [PetrMailReferenceDpi]::GetDpiForWindow($app.MainWindowHandle)
        if ([Math]::Abs($dx) -le 3) {
            $mode = 'stacked'
            if ($widthDip -ge 530) { throw 'Wide reader lost its columns.' }
            foreach ($i in 17..20) {
                if ([Math]::Abs($seen[$i+4].Left - $seen[$i].Left) -gt 3) { throw 'Misaligned stacked plans.' }
            }
        } elseif ($dx -gt $area.Width * 0.30) {
            $mode = 'columns'
            if ($widthDip -le 470) { throw 'Narrow reader did not stack plans.' }
            foreach ($i in 17..20) {
                if ($seen[$i].Right -gt $seen[$i+4].Left) { throw 'Overlapping plans.' }
            }
        } else { throw 'Unexpected plan positions.' }
        Write-Host "PASS  Reader $($area.Width) px, 28 paragraphs, 10 review buttons, plans $mode, no horizontal body scroll."
    } finally {
        if ($saved -ge 0) { $scroll.SetScrollPercent(-1,$saved) }
    }
}

function Assert-Newsletter {
    $script:stage = 'checking newsletter in native reader'
    $title = 'Welcome to your Microsoft OneDrive'
    $expected = @('Your OneDrive is ready','Your photos, files','Go to your OneDrive',
        'Download the OneDrive mobile app','Your files, available when you are',
        'Keep photos and files safe','Across your devices','Remember the moments',
        'Upgrade your storage','100 GB','1 TB','Get more space','Upgrade now','Privacy Statement')
    $visited = @{}
    foreach ($n in 0..49) {
        if ($NewsletterFitOnly) {
            $control = Find-ReferenceRow $title $visited
            if (!$control) { break }
        } else {
            $control = Get-PilotElements "PilotMessage$n"
        }
        if ($null -eq $control -or !$control.Current.Name.Contains($title) -or !$control.Current.Name.Contains('15.11.')) { continue }
        $control.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        $parts = @()
        $timer = [Diagnostics.Stopwatch]::StartNew()
        do {
            Start-Sleep -Milliseconds 300
            $ready = Get-PilotElements 'HtmlReady'
            if ($null -eq $ready -or $ready.Current.Name -ne $title) { continue }
            $parts = @(Get-PilotElements 'HtmlParagraph' | ForEach-Object { $_.Current.Name })
            if ($parts.Count -gt 0) { break }
        } while ($timer.Elapsed.TotalSeconds -lt 12)
        $combined = $parts -join ' '
        $missing = @($expected | Where-Object { !$combined.Contains($_) })
        if ($missing.Count -eq 0 -and !$combined.Contains('https://')) {
            Assert-NewsletterTypography
            if ($NewsletterFitOnly) { Assert-NewsletterFit }
            if ($CheckNewsletterRows) {
                Assert-NewsletterRows
                Assert-ReferenceLayout $expected
                if ($MeasureNewsletter) { Measure-NewsletterSpacing }
                if ($MeasureNewsletter) {
                    $items = @(Get-PilotElements 'HtmlParagraph')
                    $labels = foreach ($position in 1,4,10,13,16,20,21,24,25,27) {
                        ($items[$position-1].Current.Name -replace '\s+',' ').Trim()
                    }
                } else {
                    $labels = @('Go to your OneDrive','Get more space','Upgrade now')
                }
                foreach ($label in $labels) { Assert-BodyReview $label }
                Write-Host "PASS  $($labels.Count) native newsletter actions reviewed and cancelled from the body."
            }
            Write-Host "PASS  Native newsletter with $($parts.Count) paragraphs and all reference sections."
            return
        }
        if ($NewsletterFitOnly) {
            # A clipped list may still report its old bounds during navigation.
            # Use the reader's actual Back button whenever it is available.
            Return-ToTestList -AllowSplit
        }
    }
    throw 'Newsletter incomplete or unavailable.'
}

# Only the disposable hosted Windows runner may replace its clipboard.
# Never touch the clipboard in Live mode or on a developer's desktop.
function Invoke-HostedCopyCommand {
    if ($Live -or !$owned -or $env:GITHUB_ACTIONS -ne 'true' -or
        $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:GITHUB_REPOSITORY -ne 'robot1petra/petruv-mail-klient') { throw 'Synthetic runner required.' }
    $uia = [System.Windows.Automation.AutomationElement]
    $pidFilter = [System.Windows.Automation.PropertyCondition]::new($uia::ProcessIdProperty, $app.Id)
    $menuFilter = [System.Windows.Automation.PropertyCondition]::new($uia::ControlTypeProperty, [System.Windows.Automation.ControlType]::MenuItem)
    $buttonFilter = [System.Windows.Automation.PropertyCondition]::new($uia::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button)
    $actions = [System.Windows.Automation.OrCondition]::new($menuFilter,$buttonFilter)
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        $windows = $uia::RootElement.FindAll([System.Windows.Automation.TreeScope]::Children, $pidFilter)
        foreach ($window in $windows) {
            foreach ($entry in $window.FindAll([System.Windows.Automation.TreeScope]::Descendants, $actions)) {
                $info = $entry.Current
                if ($info.ProcessId -eq $app.Id -and $info.IsEnabled -and !$info.IsOffscreen -and
                    ($info.Name -match '^(Copy|Kop\u00edrovat)(\s|$)' -or $info.AutomationId -eq 'Copy')) {
                    $entry.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
                    Start-Sleep -Milliseconds 300
                    return
                }
            }
        }
        Start-Sleep -Milliseconds 150
    } while ($timer.Elapsed.TotalSeconds -lt 4)
    throw 'Copy menu item not available.'
}

function Assert-HostedClipboard($Field, [string] $Expected, [string] $Phase, [switch] $Finding) {
    if ($Live -or !$owned -or $env:GITHUB_ACTIONS -ne 'true' -or
        $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:GITHUB_REPOSITORY -ne 'robot1petra/petruv-mail-klient') { return }
    $script:stage = "checking synthetic plain-text clipboard $Phase"
    Add-Type -AssemblyName System.Windows.Forms
    $fieldId = if ($Finding) { 'InspectionFinding' } else { 'SafeSelection' }
    if ($Field.Current.ProcessId -ne $app.Id -or $Field.Current.AutomationId -ne $fieldId) { throw 'Wrong copy field.' }
    function Send-FieldKey([string] $Keys) {
        $focus = [System.Windows.Automation.AutomationElement]::FocusedElement
        if ($null -eq $focus -or $focus.Current.ProcessId -ne $app.Id -or $focus.Current.AutomationId -ne $fieldId) {
            throw 'Copy field does not own focus.'
        }
        [System.Windows.Forms.SendKeys]::SendWait($Keys)
        Start-Sleep -Milliseconds 180
    }
    function Invoke-FieldCopyMenu {
        Send-FieldKey '+{F10}'
        Invoke-HostedCopyCommand
    }
    function Assert-PlainResult([string] $Expected) {
        $data = [System.Windows.Forms.Clipboard]::GetDataObject()
        if (!$data -or !$data.GetDataPresent('UnicodeText', $false)) { throw 'Missing Unicode text.' }
        $formats = $data.GetFormats($false)
        if ($formats -match 'HTML|RTF|Rich Text|FileDrop|Bitmap|UniformResourceLocator') { throw 'Unexpected rich clipboard format.' }
        $actual = [string]$data.GetData('UnicodeText', $false)
        if (($actual -replace '\r\n?', "`n") -cne ($Expected -replace '\r\n?', "`n")) { throw 'Unexpected clipboard text.' }
        [System.Windows.Forms.Clipboard]::Clear()
    }
    if ($Finding) {
        if ($Expected -cne 'PRIVATE-A[U+202E]X') { throw 'Missing synthetic control marker.' }
    } elseif (!$Expected.StartsWith('Pilot') -or !$Expected.Contains('KONEC-HTML')) { throw 'Synthetic markers missing.' }
    foreach ($method in @('keyboard','menu')) {
        foreach ($extent in @('all','partial')) {
            $script:stage = "checking $method copy of $extent text $Phase"
            $Field.SetFocus()
            Start-Sleep -Milliseconds 200
            if ($extent -eq 'all') {
                Send-FieldKey '^a'
                $reference = $Expected
            } else {
                # Start one character into the first paragraph. The selection crosses
                # every omitted section and includes the end of the last paragraph.
                Send-FieldKey '^{HOME}'
                Send-FieldKey '{RIGHT}'
                Send-FieldKey '^+{END}'
                $reference = $Expected.Substring(1)
            }
            [System.Windows.Forms.Clipboard]::Clear()
            if ($method -eq 'keyboard') { Send-FieldKey '^c' } else { Invoke-FieldCopyMenu }
            Assert-PlainResult $reference
            Write-Host "PASS  Plain text from $method copy of $extent text $Phase."
        }
    }
}

function Get-InlineReaderIdentity {
    if ($Live -or !$owned) { throw 'Synthetic message required.' }
    $snapshot = @{}
    foreach ($id in 'HtmlBody','ReaderBack','HtmlParagraph','CopyPanel','InspectionPanel','PilotMessage0','PilotMessage1','Messages') {
        $nodes = @(Get-PilotElements $id)
        if (!$nodes.Count) { throw "Missing $id." }
        $snapshot[$id] = ($nodes | ForEach-Object { $_.GetRuntimeId() -join '.' }) -join ','
    }
    return $snapshot
}

function Show-ReaderControl([string] $Id) {
    $script:stage = "locating $Id in the reader"
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        $element = Get-PilotElements $Id | Select-Object -First 1
        $body = Get-PilotElements 'HtmlBody'
        if ($element -and $body) { break }
        Start-Sleep -Milliseconds 150
    } while ($timer.Elapsed.TotalSeconds -lt 10)
    if (!$body -or !$element) { throw 'Reader control missing.' }
    $scroll = $body.GetCurrentPattern([System.Windows.Automation.ScrollPattern]::Pattern)
    foreach ($percent in -1,100,90,80,70,60,50,40,30,20,10,0) {
        if ($percent -ge 0 -and $scroll.Current.VerticallyScrollable) {
            $scroll.SetScrollPercent([System.Windows.Automation.ScrollPattern]::NoScroll,$percent)
            Start-Sleep -Milliseconds 350
        }
        $element = Get-PilotElements $Id | Select-Object -First 1
        if (!$element) { continue }
        $r = $element.Current.BoundingRectangle
        $view = $body.Current.BoundingRectangle
        if (!$element.Current.IsOffscreen -and !$r.IsEmpty -and $r.Width -gt 0 -and $r.Height -gt 0 -and
            $r.Top -ge $view.Top -and $r.Bottom -le $view.Bottom) { return }
    }
    throw 'Reader control never became visible.'
}

# Verify one native TextPattern spans both formatted paragraphs. No clipboard
# access on the user's computer. Only the disposable hosted test can copy.
function Assert-FormattedSelection {
    if ($Live -or !$owned) { throw 'Synthetic message required.' }
    $script:stage = 'locating formatted paragraphs in reading order'
    $body = Get-PilotElements 'HtmlBody'
    $scroll = $body.GetCurrentPattern([System.Windows.Automation.ScrollPattern]::Pattern)
    if ($scroll.Current.VerticallyScrollable) {
        $scroll.SetScrollPercent([System.Windows.Automation.ScrollPattern]::NoScroll,0)
        Start-Sleep -Milliseconds 500
    }
    $paragraphs = @(Get-PilotElements 'HtmlParagraph')
    $group = @($paragraphs | Where-Object { $_.Current.Name.Contains('END-PASSAGE') })
    $quote = @($paragraphs | Where-Object { $_.Current.Name.Contains('QUOTE-A') })
    if ($group.Count -ne 1 -or $quote.Count -ne 1 -or !$quote[0].Current.Name.Contains('QUOTE-B')) {
        throw 'Missing formatted group.'
    }
    $element = $group[0]
    # The independent link warning can push the paragraphs below the fold.
    # Scroll the actual reader before requiring a visible native selection.
    $script:stage = 'bringing both synthetic paragraphs into the reader viewport'
    foreach ($percent in 0,10,20,30,40,50,60,70,80,90,100) {
        if ($element.Current.ProcessId -ne $app.Id) { throw 'Wrong process.' }
        $area = $element.Current.BoundingRectangle
        $view = $body.Current.BoundingRectangle
        if (!$element.Current.IsOffscreen -and !$area.IsEmpty -and $area.Height -gt 0 -and
            $area.Top -ge $view.Top -and $area.Bottom -le $view.Bottom) { break }
        if (!$scroll.Current.VerticallyScrollable -or $percent -eq 100) { throw 'Expected visible body.' }
        $scroll.SetScrollPercent([System.Windows.Automation.ScrollPattern]::NoScroll,($percent+10))
        Start-Sleep -Milliseconds 350
    }
    $script:stage = 'reading the native range spanning two paragraphs'
    $tp = [System.Windows.Automation.TextPattern]
    $pattern = $element.GetCurrentPattern($tp::Pattern)
    $script:stage = 'locating formatted markers'
    $start = $pattern.DocumentRange.Clone()
    $ep = [System.Windows.Automation.Text.TextPatternRangeEndpoint]
    $unit = [System.Windows.Automation.Text.TextUnit]::Character
    $raw = $start.GetText(-1)
    $offset = $raw.IndexOf('HTML',[StringComparison]::Ordinal)
    if ($offset -lt 1 -or !$raw.Contains('END-PASSAGE')) {throw 'No markers.'}
    $script:stage = 'selecting the first bold run through the second paragraph'
    [void]$start.MoveEndpointByUnit($ep::Start,$unit,$offset)
    if ($raw.EndsWith("`r`n")) { [void]$start.MoveEndpointByUnit($ep::End,$unit,-1) }
    $expected = $start.GetText(-1)
    $script:stage = 'validating the native line break'

    if ($expected -notmatch '^HTML .+test\.[\r\n\u2029]+SECOND-PARAGRAPH .+ END-PASSAGE$' -or
        $expected -match 'PRIVATE-|https:|QUOTE-A') { throw 'Wrong paragraph boundary.' }
    $script:stage = 'selecting across formatted paragraphs'
    $start.Select()
    $selection = @($pattern.GetSelection())
    if ($selection.Count -ne 1 -or $selection[0].GetText(-1) -cne $expected) { throw 'Selection was truncated.' }
    Write-Host 'PASS  One native selection crosses two formatted paragraphs.'
    $script:stage = 'checking formatted selection while inspecting hidden text'
    $panel = Get-PilotElements 'InspectionPanel'
    $toggle = $panel.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern)
    $toggle.Expand()
    try {
        Start-Sleep -Milliseconds 650
        $findings = @(Get-PilotElements 'InspectionFinding')
        $values = @($findings | ForEach-Object { $_.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value })
        Assert-LocalFindings $values
        $selection = @($pattern.GetSelection())
        if ($selection.Count -ne 1 -or $selection[0].GetText(-1) -cne $expected) { throw 'Selection changed on expand.' }
    } finally { $toggle.Collapse() }
    Start-Sleep -Milliseconds 600
    $script:stage = 'checking formatted selection after collapse'
    $selection = @($pattern.GetSelection())
    if ($selection.Count -ne 1 -or $selection[0].GetText(-1) -cne $expected) { throw 'Selection changed on collapse.' }
    Write-Host 'PASS  Native selection survived opening and closing the inspection panel.'
    if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
        $env:GITHUB_REPOSITORY -ne 'robot1petra/petruv-mail-klient') { return }
    $script:stage = 'clearing the programmatic selection before the mouse gesture'
    $empty = $start.Clone()
    $empty.MoveEndpointByRange($ep::End,$empty,$ep::Start)
    $empty.Select()
    Start-Sleep -Milliseconds 250
    $initial = @($pattern.GetSelection())
    if ($initial.Count -and $initial[0].GetText(-1).Length) { throw 'Existing selection remains.' }
    $script:stage = 'focusing the synthetic formatted selection'
    Add-Type -AssemblyName System.Windows.Forms
    # WinUI RichTextBlock has no keyboard focus provider. Use the actual
    # pointer path only in the disposable synthetic test, never on a user PC.
    if (!('PilotTextPointer' -as [type])) {
        Add-Type -TypeDefinition @'
using System.Runtime.InteropServices;
public static class PilotTextPointer {
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, System.UIntPtr extra);
    [DllImport("user32.dll")] public static extern uint GetClipboardSequenceNumber();
    [DllImport("user32.dll")] public static extern bool IsClipboardFormatAvailable(uint format);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(System.IntPtr hwnd, System.IntPtr after, int x, int y, int width, int height, uint flags);
    [DllImport("user32.dll")] public static extern int GetSystemMetrics(int index);
    public static bool Move(int x, int y) {
        int w=GetSystemMetrics(0), h=GetSystemMetrics(1);
        if (x<0 || y<0 || x>=w || y>=h) return false;
        mouse_event(0x8001, (uint)((x+0.5)*65536/w), (uint)((y+0.5)*65536/h),0,System.UIntPtr.Zero);
        return true;
    }
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint x, uint y, uint data, System.UIntPtr extra);
    [DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();
}
'@
    }
    # Establish the desktop can actually deliver injected pointer events to
    # XAML. Test the existing expander with a reversible click, then close it.
    $script:stage = 'fitting the synthetic pilot inside the primary desktop'
    $sw = [PilotTextPointer]::GetSystemMetrics(0)
    $sh = [PilotTextPointer]::GetSystemMetrics(1)
    Write-Host "Synthetic desktop $sw x $sh."
    if (![PilotTextPointer]::SetWindowPos($app.MainWindowHandle,[IntPtr]::Zero,4,4,[Math]::Min(1240,$sw-8),[Math]::Min(780,$sh-70),4)) { throw 'Resize failed.' }
    Start-Sleep -Milliseconds 900
    $body = Get-PilotElements 'HtmlBody'
    $scroll = $body.GetCurrentPattern([System.Windows.Automation.ScrollPattern]::Pattern)
    $element = @(Get-PilotElements 'HtmlParagraph' | Where-Object { $_.Current.Name.Contains('END-PASSAGE') })[0]
    $pattern = $element.GetCurrentPattern($tp::Pattern)
    $start = $pattern.DocumentRange.Clone()
    [void]$start.MoveEndpointByUnit($ep::Start,$unit,$offset)
    if ($raw.EndsWith("`r`n")) { [void]$start.MoveEndpointByUnit($ep::End,$unit,-1) }
    Show-ReaderControl 'CopyPanel'
    $script:stage = 'checking mouse delivery to the synthetic copy expander'
    $panel = Get-PilotElements 'CopyPanel'
    $expander = $panel.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern)
    $panelRect = $panel.Current.BoundingRectangle
    $mid = [System.Windows.Point]::new([int]($panelRect.Left+$panelRect.Width/2),[int]($panelRect.Top+$panelRect.Height/2))
    $uia = [System.Windows.Automation.AutomationElement]
    $script:stage = "checking expander state $($expander.Current.ExpandCollapseState) at $mid"
    if ($expander.Current.ExpandCollapseState -ne 'Collapsed') {throw 'Unexpected expander.'}
    $script:stage = "checking synthetic expander location $mid"
    if ($uia::FromPoint($mid).Current.ProcessId -ne $app.Id) {throw 'Wrong target.'}
    $script:stage = 'checking foreground before expander click'
    if ([PilotTextPointer]::GetForegroundWindow() -ne $app.MainWindowHandle) {throw 'Wrong window.'}
    $script:stage = "moving to the synthetic expander at $mid"
    if (![PilotTextPointer]::Move($mid.X,$mid.Y)) {throw 'Outside screen.'}
    Start-Sleep -Milliseconds 200
    if ([PilotTextPointer]::GetForegroundWindow() -ne $app.MainWindowHandle -or
        !$panel.Current.BoundingRectangle.Contains($mid)) {throw 'Lost foreground.'}
    [PilotTextPointer]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
    [PilotTextPointer]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 750
    $script:stage = 'confirming WinUI accepted the control click'
    if ($expander.Current.ExpandCollapseState -ne 'Expanded') { throw 'No response to control click.' }
    $expander.Collapse()
    Start-Sleep -Milliseconds 600
    Write-Host 'PASS  Mouse activated the synthetic copy expander.'
    $script:stage = 'checking visible text and foreground pilot before pointer input'
    $point = $null
    foreach ($pos in 0,10,20,30,40,50,60,70,80,90,100) {
        if ($scroll.Current.VerticallyScrollable) {
            $scroll.SetScrollPercent([System.Windows.Automation.ScrollPattern]::NoScroll,$pos)
            Start-Sleep -Milliseconds 400
        }
        $view = $body.Current.BoundingRectangle
        $box = $element.Current.BoundingRectangle
        if ($box.IsEmpty -or $box.Top -lt $view.Top -or $box.Bottom -gt $view.Bottom) { continue }
        $rects = @($start.GetBoundingRectangles() | Where-Object { $_.Width -gt 3 -and $_.Height -gt 3 })
        # A clipped RichTextBlock may still expose the first line through UIA.
        # Require both ends of the native selection before choosing this offset.
        if ($rects.Count -lt 2 -or $rects[-1].Top -le $rects[0].Top) { continue }
        $last = [System.Windows.Point]::new([int]($rects[-1].Right-5),[int]($rects[-1].Top+$rects[-1].Height/2))
        if (!$view.Contains($last) -or !$box.Contains($last) -or
            $uia::FromPoint($last).Current.ProcessId -ne $app.Id) { continue }
        $x = [int]($rects[0].Left+$rects[0].Width/2)
        $y = [int]($rects[0].Top+$rects[0].Height/2)
        $candidate = [System.Windows.Point]::new($x,$y)
        if ($view.Contains($candidate) -and $box.Contains($candidate)) { $point = $candidate; break }
    }
    if ($null -eq $point) { throw 'No visible text.' }
    $script:stage = 'checking formatted text hit in the owned pilot'
    # The hit can be a child run without an automation ID. Check the process,
    # exact selected range rectangle and parent bounds instead of the run ID.
    $uia = [System.Windows.Automation.AutomationElement]
    $hit = $uia::FromPoint($point)
    if ($hit.Current.ProcessId -ne $app.Id -or $element.Current.AutomationId -ne 'HtmlParagraph') { throw 'Wrong control.' }
    $script:stage = 'checking foreground pilot before pointer input'
    if ([PilotTextPointer]::GetForegroundWindow() -ne $app.MainWindowHandle) { throw 'Wrong foreground.' }
    $script:stage = 'targeting text on the disposable desktop'
    if (![PilotTextPointer]::Move($x,$y)) { throw 'Pointer unavailable.' }
    Start-Sleep -Milliseconds 150
    if ([PilotTextPointer]::GetForegroundWindow() -ne $app.MainWindowHandle -or
        $uia::FromPoint($point).Current.ProcessId -ne $app.Id -or
        !$element.Current.BoundingRectangle.Contains($point)) { throw 'Lost foreground.' }
    # A range selected through UIA alone can be read but does not activate
    # WinUI's pointer selection manager. Exercise the same drag a reader uses.
    $script:stage = 'dragging across two lines of the synthetic message'
    if ($rects.Count -lt 2) { throw 'Expected two visible lines.' }
    $destX = [int]($rects[-1].Right-5)
    $destY = [int]($rects[-1].Top+$rects[-1].Height/2)
    $dest = [System.Windows.Point]::new($destX,$destY)
    if (!$box.Contains($dest) -or !$view.Contains($dest) -or
        $uia::FromPoint($dest).Current.ProcessId -ne $app.Id) { throw 'Wrong endpoint.' }
    $script:stage = 'clearing synthetic clipboard before the drag'
    [System.Windows.Forms.Clipboard]::Clear()
    $script:stage = 'dragging inside the visible native range'
    [PilotTextPointer]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
    try {
        Start-Sleep -Milliseconds 150
        foreach ($step in 1..12) {
            if ([PilotTextPointer]::GetForegroundWindow() -ne $app.MainWindowHandle) { throw 'Lost foreground.' }
            if (![PilotTextPointer]::Move([int]($x+($destX-$x)*$step/12),[int]($y+($destY-$y)*$step/12))) { throw 'Drag failed.' }
            Start-Sleep -Milliseconds 45
        }
    } finally { [PilotTextPointer]::mouse_event(4,0,0,0,[UIntPtr]::Zero) }
    Start-Sleep -Milliseconds 350
    $script:stage = 'verifying pointer selection through the second paragraph'
    $selection = @($pattern.GetSelection())
    if ($selection.Count -ne 1 -or [PilotTextPointer]::GetForegroundWindow() -ne $app.MainWindowHandle) { throw 'Wrong selection.' }
    $dragged = $selection[0].GetText(-1)
    Write-Host "Selected characters from actual drag: $($dragged.Length) of $($expected.Length)."
    if ($dragged.Length -ge $expected.Length -or !$expected.Contains($dragged) -or $dragged -notmatch 'test\.[\r\n\u2029]+SECOND-PARAGRAPH .+ END-PASS') { throw 'Drag missed the paragraph boundary.' }
    Write-Host 'PASS  Mouse drag crossed the native paragraph boundary.'
    $script:stage = 'sending Ctrl+C to the selected formatted body'
    $old = [PilotTextPointer]::GetClipboardSequenceNumber()
    $focus = $uia::FocusedElement
    if (!$focus -or $focus.Current.ProcessId -ne $app.Id -or
        [PilotTextPointer]::GetForegroundWindow() -ne $app.MainWindowHandle) { throw 'Lost keyboard target.' }
    Write-Host "Focused native paragraph: $($focus.Current.AutomationId -eq 'HtmlParagraph'), type $($focus.Current.ControlType.ProgrammaticName)."
    # Allow WinUI to process the modifier before delivering the letter.
    [PilotTextPointer]::keybd_event(0x11,0x1d,0,[UIntPtr]::Zero)
    try {
        Start-Sleep -Milliseconds 150
        if ([PilotTextPointer]::GetForegroundWindow() -ne $app.MainWindowHandle) {throw 'Lost foreground.'}
        [PilotTextPointer]::keybd_event(0x43,0x2e,0,[UIntPtr]::Zero)
        [PilotTextPointer]::keybd_event(0x43,0x2e,2,[UIntPtr]::Zero)
        Start-Sleep -Milliseconds 150
    } finally { [PilotTextPointer]::keybd_event(0x11,0x1d,2,[UIntPtr]::Zero) }
    function Assert-BodyClipboard([uint32] $old, [string] $dragged) {
        $script:stage = 'waiting for a clipboard change after copy'
        foreach ($attempt in 1..25) {
            Start-Sleep -Milliseconds 150
            if ([PilotTextPointer]::GetClipboardSequenceNumber() -ne $old -and
                [PilotTextPointer]::IsClipboardFormatAvailable(13)) {break}
        }
        $changed = [PilotTextPointer]::GetClipboardSequenceNumber() -ne $old
        $unicode = [PilotTextPointer]::IsClipboardFormatAvailable(13)
        $script:stage = "checking native clipboard change $changed and Unicode $unicode"
        if (!$changed -or !$unicode) {
            $current = @($pattern.GetSelection())
            Write-Host "Selection after copy: $($current.Count) ranges. Text still focused: $($element.Current.HasKeyboardFocus)."
            throw 'Missing formatted copy.'
        }
        $data = [System.Windows.Forms.Clipboard]::GetDataObject()
        if (!$data -or !$data.GetDataPresent('UnicodeText',$false)) { throw 'Missing Unicode text.' }
        $script:stage = 'checking native clipboard formats'
        if ($data.GetFormats($false) -match 'HTML|RTF|Rich Text|FileDrop|Bitmap|UniformResourceLocator') { throw 'Unexpected rich format.' }
        $script:stage = 'checking native clipboard content'
        $actual = [string]$data.GetData('UnicodeText',$false)
        if (($actual -replace '[\r\n\u2029]+',' ') -cne ($dragged -replace '[\r\n\u2029]+',' ')) { throw 'Selection mismatch.' }
        [System.Windows.Forms.Clipboard]::Clear()
    }
    Assert-BodyClipboard $old $dragged
    Write-Host 'PASS  Plain clipboard from selection in the formatted body.'
    $script:stage = 'opening the native text copy menu'
    $current = @($pattern.GetSelection())
    if ($current.Count -ne 1 -or $current[0].GetText(-1) -cne $dragged -or
        [PilotTextPointer]::GetForegroundWindow() -ne $app.MainWindowHandle -or
        $uia::FocusedElement.Current.ProcessId -ne $app.Id) { throw 'Lost selection or focus.' }
    $old = [PilotTextPointer]::GetClipboardSequenceNumber()
    [System.Windows.Forms.SendKeys]::SendWait('+{F10}')
    Start-Sleep -Milliseconds 400
    $script:stage = 'invoking Copy in the formatted body menu'
    Invoke-HostedCopyCommand
    Assert-BodyClipboard $old $dragged
    Write-Host 'PASS  Plain text from context menu in the formatted body.'
}

function Get-FixtureSelection {
    if ($Live -or !$owned -or (Get-PilotElements 'PilotLive')) { throw 'Synthetic window required.' }
    $panel = (Get-PilotElements 'CopyPanel').GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern)
    $panel.Expand()
    try {
        Start-Sleep -Milliseconds 500
        $field = Get-PilotElements 'SafeSelection'
        $value = $field.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current
        if (!$value.IsReadOnly -or $field.Current.ProcessId -ne $app.Id) { throw 'Wrong selection field.' }
        return ($value.Value -replace '\r\n?',"`n")
    } finally { $panel.Collapse() }
}

function Test-FixtureCitationSource {
    $before = Get-FixtureSelection
    $script:stage = 'checking visible content of fixture 5'
    if ($before -match 'SKRYTO_|javascript:|(?:hidden|jiny-cil|mereni|obrazky|ramecek)\.example|[\u202a-\u202e]') { throw 'Unsafe selection.' }
    foreach ($marker in 'START-CHECK','VISIBLE-INK','VISIBLE-LAYER','END-CHECK','VISIBLE-DARK','https://portal.example','Konec') {
        if (!$before.Contains($marker)) { throw 'Visible content missing.' }
    }
    $panel = (Get-PilotElements 'InspectionPanel').GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern)
    $panel.Expand()
    Start-Sleep -Milliseconds 600
    $script:stage = 'checking white text and hidden link in fixture 5'
    $details = @(Get-PilotElements 'InspectionFinding' | ForEach-Object {
        $_.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current.Value
    }) -join ' '
    if (!$details.Contains('SKRYTO_WHITE') -or !$details.Contains('SKRYTO_LINK')) { throw 'Missing findings.' }
    $panel.Collapse()
    $after = Get-FixtureSelection
    $script:stage = 'comparing fixture 5 selection before and after inspection'
    if (!$before.Equals($after,[StringComparison]::Ordinal)) { throw 'Changed selection.' }
    return (($before.Split("`n") | ForEach-Object { "> $_" }) -join "`n")
}

function Assert-LocalFindings([string[]] $Values) {
    if ($Live -or !$owned) { throw 'Synthetic window required.' }
    $markers = @('PRIVATE-A[U+202E]X','PRIVATE-B','PRIVATE-WHITE','PRIVATE-LINK','PRIVATE-HSL',
        'PRIVATE-NAMED','PRIVATE-CLIP','PRIVATE-CURRENT','PRIVATE-BLEND','PRIVATE-AXIS')
    if ($Values.Count -ne $markers.Count) { throw 'Unexpected local finding count.' }
    foreach ($marker in $markers) {
        if ($marker -cnotin $Values) { throw "Missing local finding $marker." }
    }
}

function Assert-WhiteLinks([switch] $LocalSample) {
    $panel = Wait-PilotControl 'InspectionPanel'
    $script:stage = 'checking separate hidden text findings'
    $disclosure = $panel.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern)
    if ($LocalSample) {
        if ($Live -or !$owned) { throw 'Synthetic window required.' }
        $earlyPanel = (Get-PilotElements 'CopyPanel').GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern)
        $earlyPanel.Expand()
        Start-Sleep -Milliseconds 500
        $early = Get-PilotElements 'SafeSelection'
        $before = $early.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value
        if ($before -match 'PRIVATE-' -or $before -notmatch 'KONEC-HTML') { throw 'Unsafe selection.' }
        Assert-HostedClipboard $early $before 'before inspection'
        $earlyPanel.Collapse()
    }
    $disclosure.Expand()
    Start-Sleep -Milliseconds 600
    $findingFields = @(Get-PilotElements 'InspectionFinding')
    $findings = @($findingFields | ForEach-Object {
        $value = $_.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current
        if (!$value.IsReadOnly -or !$_.Current.Name -or $_.Current.ProcessId -ne $app.Id) { throw 'Unexpected inspection field.' }
        $value.Value
    })
    $details = $findings -join ' '
    if ($details -notmatch 'PRIVATE-WHITE' -or $details -notmatch 'PRIVATE-LINK') { throw 'Missing white text or hidden link.' }
    if ($LocalSample) {
        Assert-LocalFindings $findings
        $idx = [Array]::IndexOf($findings,'PRIVATE-A[U+202E]X')
        if ($idx -lt 0 -or $details -match '[\u202a-\u202e]|hidden\.example') { throw 'Unsafe inspection text.' }
        Assert-HostedClipboard $findingFields[$idx] $findings[$idx] 'from a marked finding' -Finding
        Write-Host 'PASS  Read-only finding uses a visible Unicode marker and excludes the hidden destination.'
        Write-Host 'PASS  Hidden currentColor link and text matching blended paper appear in the inspection panel.'
    }
    $disclosure.Collapse()
    $paragraphs = @(Get-PilotElements 'HtmlParagraph' | ForEach-Object { $_.Current.Name })
    if (($paragraphs -join ' ') -match 'PRIVATE-' -or $paragraphs -notcontains 'KONEC-HTML') { throw 'Unexpected content.' }
    $labels = $paragraphs -join ' '
    $targets = @(Get-PilotElements 'HtmlLinkTarget' | ForEach-Object { $_.Current.Name })
    if ($labels -notmatch 'VISIBLE-DARK' -or $labels -notmatch 'TEST-LINK' -or !$labels.Contains('https://label.example')) { throw 'Visible controls missing.' }
    if ($targets.Count -ne 2 -or !$targets[0].EndsWith(' docs.example') -or !$targets[1].EndsWith(' target.example')) { throw 'Unexpected link targets.' }
    $mismatch = (Get-PilotElements 'ReaderLinkMismatch').Current.Name
    $script:stage = 'checking independent mismatched link warning'
    $caption = if ($Lang -eq 'cs') { 'Popisek' } else { 'Label' }
    $actual = if ($Lang -eq 'cs') { 'C'+[char]237+'l' } else { 'Target' }
    $caption += ' '+[char]183+' label.example'
    $actual += ' '+[char]183+' target.example'
    if (!$mismatch -or !$mismatch.Contains($caption) -or !$mismatch.EndsWith($actual) -or $mismatch -match 'hidden\.example|/check') { throw 'Incorrect technical warning.' }
    Write-Host 'PASS  Reader shows mismatched hosts before link review.'
    if($LocalSample){
        $fields=(Get-PilotElements 'ReaderSensitiveFields').Current.Name
        $expected=if($Lang -eq 'cs'){'heslo, jednor'+[char]225+'zov'+[char]253+' k'+[char]243+'d'}else{'password, one-time code'}
        if(!$fields -or !$fields.Contains($expected)){throw 'Missing independent sensitive field warning.'}
        Write-Host 'PASS  Blocked password and one-time code fields are identified without AI.'
    }
    Write-Host 'PASS  White-on-white text, concealed link, contrasting text and two visible link targets.'
    Write-Host 'PASS  Hidden sections and readable paragraphs remain separate.'
    $script:stage = 'checking copyable multi-paragraph text'
    $copyPanel = Get-PilotElements 'CopyPanel'
    $expandCopy = $copyPanel.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern)
    $expandCopy.Expand()
    Start-Sleep -Milliseconds 500
    $selectionField = Get-PilotElements 'SafeSelection'
    $selection = $selectionField.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current
    if (!$selection.IsReadOnly -or $selection.Value -match 'PRIVATE-' -or $selection.Value -match 'hidden\.example|target\.example|docs\.example' -or $selection.Value -notmatch 'VISIBLE-DARK' -or $selection.Value -notmatch 'TEST-LINK' -or ($LocalSample -and $selection.Value -notmatch 'Pilot') -or $selection.Value -notmatch 'KONEC-HTML') { throw 'Unexpected selection text.' }
    if ($LocalSample -and $selection.Value -notmatch '> QUOTE-A[\r\n]+> QUOTE-B[\r\n]+Plan \| Count[\r\n]+June \| 12') { throw 'Lost quote or table structure.' }
    if ($LocalSample) {
        if (!$before.Equals($selection.Value,[StringComparison]::Ordinal)) { throw 'Inspection changed the selection.' }
        Write-Host 'PASS  Identical full selection before and after inspection.'
        Assert-HostedClipboard $selectionField $selection.Value 'after inspection'
    }
    $expandCopy.Collapse()
    Write-Host 'PASS  Multi-paragraph selection surface contains only visible text.'
}

function Assert-TaggedAttachment([string] $Tag, [switch] $MixedSample) {
    $script:stage = 'checking the tagged text attachment without opening it'
    $names = @(Get-PilotElements 'AttachmentName')
    $details = @(Get-PilotElements 'AttachmentDetails')
    $count = if ($MixedSample) { 6 } else { 1 }
    if ($names.Count -ne $count -or $details.Count -ne $count) { throw 'Unexpected attachment count.' }
    $name = "Petr-Mail-$Tag.txt"
    $suffix = " $([char]183) $name"
    $matchesAt = @(foreach ($i in 0..($count-1)) {
        if ($names[$i].Current.Name.EndsWith($suffix,[StringComparison]::Ordinal)) { $i }
    })
    if ($matchesAt.Count -ne 1) { throw 'Missing or duplicate test attachment.' }
    $index = $matchesAt[0]
    $caption = $names[$index].Current.Name
    if ($caption -cnotin @("P$([char]345)$([char]237)loha$suffix","Attachment$suffix") -or
        !$details[$index].Current.Name.EndsWith(".txt $([char]183) 41 B",[StringComparison]::Ordinal) -or
        (!$MixedSample -and (Get-PilotElements 'AttachmentWarning'))) { throw 'Wrong file declaration.' }
    Write-Host 'PASS  One matching non-inline TXT attachment with the exact delivery name and 41 byte size.'
}

function Assert-DeliveredMail([string] $Kind) {
    $script:stage = "finding delivered $Kind sample"
    $subject = "Petr Mail $([char]183) $DeliveryTag $([char]183) $Kind"
    $ids = @(foreach ($n in 0..49) {
        $control = Get-PilotElements "PilotMessage$n"
        if ($null -ne $control -and $control.Current.Name.Contains($subject)) { "PilotMessage$n"; break }
    })
    if ($ids.Count -ne 1) { throw 'Delivery not found.' }
    Invoke-PilotButton $ids[0]
    $script:stage = "checking delivered $Kind body"
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 250
        $ready = Get-PilotElements 'HtmlReady'
        if ($null -eq $ready -or $ready.Current.Name -ne $subject) { continue }
        $parts = @(Get-PilotElements 'HtmlParagraph' | ForEach-Object { $_.Current.Name })
        $plain = @(Get-PilotElements 'PilotBody' | ForEach-Object { $_.Current.Name })
        $body = ($parts + $plain) -join ' '
        if ($null -ne $ready -and ($parts.Count -gt 0 -or $plain.Count -gt 0)) {
            $toLine = (Get-PilotElements 'MessageTo').Current.Name
            $fromLine = (Get-PilotElements 'MessageFrom').Current.Name
            if (($toLine -split '\s{2,}',2)[-1] -ine $expectedAccount -or ($fromLine -split '\s{2,}',2)[-1] -ine $expectedAccount -or (Get-PilotElements 'MessageCc')) { throw 'Delivery headers mismatch.' }
            Write-Host 'PASS  Actual sender and sole visible recipient match the signed-in test mailbox.'
        }
        if ($Kind -eq 'Text' -and $body.Contains('KONEC-TEXT') -and $body.Contains('1 234,50') -and $body.Contains("P$([char]345)$([char]237)li$([char]353)")) {
            if ($CheckDeliveryAttachment -or $body.Contains('PETR-TXT-41')) {
                if (!$body.Contains('PETR-TXT-41')) { throw 'Missing TXT delivery marker.' }
                if (Get-PilotElements 'AttachmentsLoading') { continue }
                Assert-TaggedAttachment $DeliveryTag
            }
            Write-Host 'PASS  Delivered text, Czech characters, amount and end marker.'
            return
        }
        if ($Kind -eq 'HTML' -and $parts -contains 'KONEC-HTML' -and $body.Contains("$([char]352)$([char]225)lek 2 L$([char]382)i$([char]269)ka 4")) {
            if ($CheckDeliveryAttachment -and ((Get-PilotElements 'AttachmentName') -or (Get-PilotElements 'AttachmentsLoading'))) {
                throw 'Text attachment leaked into the HTML reader.'
            }
            if ($CheckWhiteLinks -or $body.Contains('VISIBLE-DARK')) { Assert-WhiteLinks }
            Write-Host 'PASS  Delivered HTML, both native table rows and end marker.'
            return
        }
    } while ($timer.Elapsed.TotalSeconds -lt 20)
    throw 'Body mismatch.'
}

function Assert-DeliveredEvent([switch] $Detail) {
    $script:stage = 'checking tagged event and local times'
    $hits = @(Get-PilotElements 'PilotEvent' | Where-Object {
        $_.Current.Name.Contains($DeliveryTag) -and $_.Current.Name.Contains('10:15') -and $_.Current.Name.Contains('10:35')
    })
    if ($hits.Count -ne 1) { throw 'Event mismatch.' }
    if ($Detail) {
        $hits[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        [void](Wait-PilotControl 'PilotEventBack')
        $notes = Wait-PilotControl @('EventNotesEmpty','EventNotesReady','EventNotesError','EventCancelled')
        $script:stage = 'checking the delivered event description state'
        if ($notes.Current.AutomationId -notin 'EventNotesEmpty','EventNotesReady') { throw 'Event unavailable.' }
        Write-Host "PASS  Event description request completed ($($notes.Current.AutomationId))."
        $script:stage = 'checking organizer and event account'
        $organizer = if ($Lang -eq 'cs') { 'Organizujete' } else { 'Organizer' }
        if ((Get-PilotElements 'EventAttendance').Current.Name -cne $organizer -or
            ((Get-PilotElements 'EventAccount').Current.Name -split '\s+\u00b7\s+')[-1] -ine $expectedAccount) {
            throw 'Unexpected organizer or event account.'
        }
        Write-Host 'PASS  Event organizer and restored account match.'
        if ([TimeZoneInfo]::Local.Id -ne 'UTC') {
            if ((Get-PilotElements 'EventOriginalZone').Current.Name -notmatch ' UTC$') { throw 'Expected original UTC zone.' }
            Write-Host 'PASS  Original UTC zone for tagged event.'
        }
        Invoke-PilotButton 'PilotEventBack'
        [void](Wait-PilotControl 'PilotAgendaDay0')
        Write-Host 'PASS  Tagged event in agenda, detail open and return.'
    } else {
        Write-Host 'PASS  Tagged event in week with expected start and end.'
    }
}

function Assert-ExternalSample([string]$Theme) {
    if ($Live -or !$owned) { throw 'Synthetic message required.' }
    [void](Wait-PilotControl 'HtmlReady')
    if ((Get-PilotElements 'PilotLive') -or (Get-PilotElements 'ExternalWarning') -or
        (Get-PilotElements 'ExternalLabel0')) { throw 'Unexpected origin.' }
    $tag = if ($Lang -eq 'cs') { "Extern$([char]237)" } else { 'External' }
    foreach ($index in 1,2) {
        $row = Wait-PilotControl "PilotMessage$index"
        $label = Wait-PilotControl "ExternalLabel$index"
        if (!$row.Current.Name.Contains($tag) -or $label.Current.Name -cne $tag -or
            $label.Current.IsOffscreen -or $label.Current.BoundingRectangle.Width -lt 20) {
            throw 'Missing external label.'
        }
        Invoke-PilotButton "PilotMessage$index"
        $hostName = if ($index -eq 1) { 'externi.example' } else { 'host.example' }
        $banner = Wait-PilotControl 'ExternalWarning'
        if ($banner.Current.IsOffscreen -or !$banner.Current.Name.Contains($hostName) -or
            (($banner.Current.Name -match 'koleg|colleague') -ne ($index -eq 2)) -or
            ([bool](Get-PilotElements 'MessageReplyTo') -ne ($index -eq 1))) {
            throw 'Wrong external or reply-to warning.'
        }
        if ($index -eq 1) {
            $notice = Wait-PilotControl 'ReadReceiptNotice'
            $script:stage = 'checking deferred read and manual status in the offline sample'
            $prefix = if ($Lang -eq 'cs') { 'Odes' } else { 'The sender requested a read receipt' }
            $unread = if ($Lang -eq 'cs') { 'Nep' } else { 'Unread' }
            $read = if ($Lang -eq 'cs') { "P$([char]345)e" } else { 'Read' }
            if (!$notice.Current.Name.StartsWith($prefix) -or !(Get-PilotElements 'PilotMessage1').Current.Name.StartsWith($unread)) {
                throw 'Receipt request did not defer read.'
            }
            Invoke-PilotButton 'MarkRead'
            [void](Wait-PilotControl 'MarkUnread' -Absent 'MarkRead')
            if (!(Get-PilotElements 'PilotMessage1').Current.Name.StartsWith($read)) { throw 'Read status missing.' }
            Invoke-PilotButton 'MarkUnread'
            [void](Wait-PilotControl 'MarkRead' -Absent 'MarkUnread')
            if (!(Get-PilotElements 'PilotMessage1').Current.Name.StartsWith($unread)) { throw 'Unread status missing.' }
            Write-Host "PASS  Read receipt notice, deferred read and both manual status changes ($Theme)."
        } elseif (Get-PilotElements 'ReadReceiptNotice') { throw 'Receipt notice crossed messages.' }
        Invoke-PilotButton 'PilotMessage0'
        [void](Wait-PilotControl 'HtmlReady' -Absent 'ExternalWarning')
        if (Get-PilotElements 'ReadReceiptNotice') { throw 'Receipt notice remained on internal mail.' }
        if (!(Get-PilotElements 'MessageFrom').Current.Name.Contains('jana.mala@studio.example')) {
            throw 'Unexpected internal sample.'
        }
        if ($index -eq 1) {
            $script:stage = 'checking mixed attachment declarations in the local reader'
            $files = @(Get-PilotElements 'AttachmentName')
            $alerts = @(Get-PilotElements 'AttachmentWarning')
            $labels = if ($Lang -eq 'cs') {
                @('serverem','Odkaz na cloud','Outlooku','Server neuvedl')
            } else {
                @('does not match','Cloud links','Outlook items','No specific file type')
            }
            if ($files.Count -ne 6 -or $alerts.Count -ne 4) { throw 'Incorrect attachment warning count.' }
            $types = @(Get-PilotElements 'AttachmentType')
            if ($types.Count -ne 6 -or $types[2].Current.Name -cne 'PDF' -or
                $files[2].Current.Name.Length -lt 100 -or !$files[2].Current.Name.EndsWith('.pdf')) {
                throw 'Missing file type or long attachment label.'
            }
            Assert-TaggedAttachment '20260101-100000-123' -MixedSample
            foreach ($k in 0..3) {
                if (!$alerts[$k].Current.Name.Contains($labels[$k])) { throw 'Unexpected attachment warning.' }
            }
            if (!$alerts[3].Current.Name.Contains('25 MiB')) { throw 'Missing size limit warning.' }
            Write-Host "PASS  Distinct file type, cloud link, Outlook item, missing type and size warnings ($Theme)."
        }
    }
    Write-Host "PASS  External label, partner, namesake and separate reply warning ($Theme)."
}

function Assert-ReplyHeaders {
    if ($Live -or !$owned) { throw 'Synthetic message required.' }
    [void](Wait-PilotControl 'HtmlReady')
    if (Get-PilotElements 'PilotLive') { throw 'Unexpected live account.' }
    $script:stage = 'checking visible sender and reply destination in narrow reader'
    $source = 'koordinace-vystav-a-vernisazi@atelier.example'
    $agent = 'asistent@atelier.example'
    $reply = 'rezervace@galerie.example'
    $area = (Get-PilotElements 'HtmlBody').Current.BoundingRectangle
    $prev = $area.Top
    foreach ($entry in @(
        @('MessageFrom',$source), @('MessageSender',$agent), @('MessageReplyTo',$reply)
    )) {
        $node = Get-PilotElements $entry[0]
        $box = $node.Current.BoundingRectangle
        $range = $node.GetCurrentPattern([Windows.Automation.TextPattern]::Pattern).DocumentRange
        $lines = @($range.GetBoundingRectangles() | Where-Object Width -gt 0)
        if ($node.Current.IsOffscreen -or $box.Top -lt $prev -or $box.Bottom -gt $area.Bottom -or
            !$node.Current.Name.EndsWith($entry[1]) -or !$range.GetText(-1).TrimEnd().EndsWith($entry[1]) -or
            !$lines.Count -or ($lines | Where-Object { $_.Left -lt $area.Left-1 -or $_.Right -gt $area.Right+1 })) {
            throw 'Address not fully available in header.'
        }
        $prev = $box.Bottom
    }
    if ((Get-PilotElements 'MessageTo').Current.BoundingRectangle.Top -lt $prev) { throw 'Late warning.' }
    Write-Host 'PASS  Long display name leaves From, Sender and Reply-To readable before recipients.'
    (Get-PilotElements 'ReplyAll').GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    $field = Wait-PilotControl 'DraftTo'
    $script:stage = 'checking reply-all addresses and required confirmation'
    $pattern = [Windows.Automation.ValuePattern]::Pattern
    if ($field.GetCurrentPattern($pattern).Current.Value -cne "$reply; host@atelier.example" -or
        (Get-PilotElements 'DraftCc').GetCurrentPattern($pattern).Current.Value -cne 'tym@atelier.example' -or
        (Get-PilotElements 'DraftBcc').GetCurrentPattern($pattern).Current.Value -ne '' -or
        !(Get-PilotElements 'ApproveRecipients')) { throw 'Unexpected reply-all draft.' }
    foreach ($entry in @(
        @('DraftFrom','alex@studio.example'), @('OriginalFrom',$source), @('OriginalSender',$agent),
        @('OriginalReplyTo',$reply), @('OriginalTo','alex@studio.example; host@atelier.example'),
        @('OriginalCc','tym@atelier.example')
    )) {
        if (!(Get-PilotElements $entry[0]).Current.Name.EndsWith($entry[1])) { throw 'Missing original address.' }
    }
    Write-Host 'PASS  Reply-all shows original addresses, excludes self and Bcc, requires confirmation.'
}

function Assert-DateRange([string] $Mode, [datetime] $First) {
    $list = Wait-PilotControl "${Mode}Dates" -Absent 'PeriodLoading'
    $scroll = $list.GetCurrentPattern([Windows.Automation.ScrollPattern]::Pattern)
    $vertical = $Mode -eq 'Agenda' -and $scroll.Current.VerticallyScrollable
    $horizontal = $Mode -eq 'Week' -and $scroll.Current.HorizontallyScrollable
    if ($vertical) { $scroll.SetScrollPercent(-1,0) }
    if ($horizontal) { $scroll.SetScrollPercent(0,-1) }
    foreach ($n in 0..6) {
        $day = $First.AddDays($n)
        $expected = $day.ToString('yyyy-MM-dd',[Globalization.CultureInfo]::InvariantCulture)
        $id = "Pilot${Mode}Day$n"
        $script:stage = "checking visible date $id"
        for ($step = 0; $step -lt 100; $step++) {
            Start-Sleep -Milliseconds 140
            $item = Find-PilotControl $list $id
            if ($item) { break }
            if ($vertical -and $scroll.Current.VerticalScrollPercent -lt 100) {
                $scroll.Scroll([Windows.Automation.ScrollAmount]::NoAmount,[Windows.Automation.ScrollAmount]::LargeIncrement)
            } elseif ($horizontal -and $scroll.Current.HorizontalScrollPercent -lt 100) {
                $scroll.Scroll([Windows.Automation.ScrollAmount]::LargeIncrement,[Windows.Automation.ScrollAmount]::NoAmount)
            } else { throw 'Date heading unavailable after scrolling.' }
        }
        if (!$item) { throw 'Date heading missing.' }
        if (!$item.Current.Name.StartsWith("$expected ")) { throw 'Wrong calendar day.' }
        if (($item.Current.Name -match '\b(Dnes|Today)\b') -ne ($day.Date -eq [datetime]::Today)) {
            throw 'Wrong current-day label.'
        }
    }
    if ($vertical) { $scroll.SetScrollPercent(-1,0) }
    if ($horizontal) { $scroll.SetScrollPercent(0,-1) }
}

function Select-TestPeriod([string] $Mode, [datetime] $First, [datetime] $Target) {
    $steps = [Math]::Floor(($Target.Date-$First.Date).TotalDays / 7)
    if ([Math]::Abs($steps) -gt 12) { throw 'Test event is more than twelve periods away.' }
    $direction = if ($steps -lt 0) { 'PeriodPrevious' } else { 'PeriodNext' }
    for ($i=0; $i -lt [Math]::Abs($steps); $i++) {
        Invoke-PilotButton $direction
        $First = $First.AddDays(7 * [Math]::Sign($steps))
        Assert-DateRange $Mode $First
    }
}

function Assert-DayBoundary([string]$View) {
    if (!$owned -or $Live) {throw 'Synthetic events required.'}
    $script:stage = "checking midnight boundary in $View"
    $id = if ($View -like 'spiral*') { 'SpiralEvent' } else { 'PilotEvent' }
    $names = @(Get-PilotElements $id | ForEach-Object { $_.Current.Name })
    $left = [char]0x2190
    $right = [char]0x2192
    $dash = [char]0x2013
    $night = @($names -clike '*Demo*Overnight*')
    $midnight = @($names -clike '*Demo*Midnight*')
    $tomorrow = $View -eq 'spiral-next'
    $both = $View -eq 'agenda' -or ($View -eq 'week' -and $calendarToday.DayOfWeek -ne 'Sunday')
    if ($tomorrow) {
        if ($midnight.Count -or (Get-PilotElements 'SpiralNow')) {throw 'Midnight end or clock leaked into tomorrow.'}
    } else {
        if ($midnight.Count -ne 1 -or !$midnight[0].Contains("22:00${dash}24:00") -or $midnight[0].Contains("$right")) {throw 'Midnight is an exclusive end.'}
        if (!($night -clike "*23:30${dash}24:00 $right*")) {throw 'Missing forward continuation.'}
        if ($View -eq 'spiral' -and !(Get-PilotElements 'SpiralNow')) {throw 'Missing clock today.'}
    }
    if (($tomorrow -or $both) -and !($night -clike "*$left 00:00${dash}00:30*")) {throw 'Missing backward continuation.'}
    if ($night.Count -ne (1+[int]$both)) {throw 'Wrong number of overnight segments.'}
    Write-Host "PASS  Exclusive midnight and overnight segments in $View."
}

function Assert-CalendarAttendance([string] $Id, [string] $View) {
    $script:stage = "checking attendance in $View"
    $names = @(Get-PilotElements $Id | ForEach-Object { $_.Current.Name })
    $accepted = if ($Lang -eq 'cs') { "P$([char]0x159)ijato" } else { 'Accepted' }
    $tentative = if ($Lang -eq 'cs') { "P$([char]0x159)edb$([char]0x11b)$([char]0x17e)n$([char]0x11b)" } else { 'Tentative' }
    if (!($names -clike "*$accepted*Demo*09*") -or !($names -clike "*$tentative*Demo*11:30*")) {
        throw 'Missing or swapped event status.'
    }
    Write-Host "PASS  Accepted and tentative events in $View."
}

function Assert-EventNotes {
    if (!$owned -or $Live) { throw 'Synthetic event required.' }
    [void](Wait-PilotControl 'EventNotesReady')
    $script:stage = 'checking event status, account, local offset and travel zones'
    $accepted = if ($Lang -eq 'cs') { "P$([char]0x159)ijato" } else { 'Accepted' }
    if ((Get-PilotElements 'EventAttendance').Current.Name -cne $accepted -or
        (Get-PilotElements 'EventAccount').Current.Name -notlike '* pilot@example.test' -or
        (Get-PilotElements 'EventPeriod').Current.Name -notmatch 'UTC' -or
        (Get-PilotElements 'EventOriginalZone').Current.Name -notmatch '(?s)Pacific Standard Time.*Eastern Standard Time') {
        throw 'Event metadata mismatch.'
    }
    Write-Host 'PASS  Event status, account, local offset and both travel zones.'
    $script:stage = 'checking safe native event description'
    $paragraphs = @(Get-PilotElements 'HtmlParagraph' | ForEach-Object { $_.Current.Name })
    $visibleText = $paragraphs -join ' '
    $target = Get-PilotElements 'EventLinkHost'
    $notices = @(Get-PilotElements 'HtmlNotice' | ForEach-Object { $_.Current.Name })
    if (!$visibleText.Contains('AGENDA-START') -or !$visibleText.Contains('AGENDA-END') -or
        $visibleText.Contains('PRIVATE-EVENT') -or !$target -or !$target.Current.Name.EndsWith(' example.org') -or
        !(($notices -join ' ').Contains('Banner'))) { throw 'Incorrect event content.' }
    foreach ($id in 'BodyReview','ConfirmLink','ShowInline','InlinePicture','EventPlainText') {
        if (Get-PilotElements $id) { throw 'Unexpected event action or fallback.' }
    }
    $panel = Wait-PilotControl 'InspectionPanel'
    $toggle = $panel.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern)
    $toggle.Expand()
    Start-Sleep -Milliseconds 650
    $findings = @(Get-PilotElements 'InspectionFinding')
    if ($findings.Count -ne 1 -or
        $findings[0].GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current.Value -cne 'PRIVATE-EVENT') {
        throw 'Event hidden text not isolated.'
    }
    $toggle.Collapse()
    Write-Host 'PASS  Event HTML, hidden text disclosure, inert host and blocked image.'
}

function Start-CheckedPilot([string[]] $Arguments) {
    $script:stage = 'starting a new pilot process'
    $process = Start-Process -FilePath $file.FullName -WorkingDirectory $file.DirectoryName -PassThru `
        -ArgumentList $Arguments
    try {
        [void]$process.WaitForInputIdle(10000)
        $process.Refresh()
        if ($process.HasExited -or $process.SessionId -ne $sessionId -or
            $process.MainModule.FileName -ine $file.FullName) { throw 'Unexpected process.' }
        return $process
    } catch {
        $process.Dispose()
        throw
    }
}

# Only stable UIA identity and geometry are compared. Message text and
# runtime IDs are never written to the log.
function Get-ListLayout {
    $layout = @{}
    foreach ($id in 'Messages','PilotMessage0','PilotMessage1','PilotMail','Search','PilotRefresh') {
        $script:stage = "measuring stable control $id"
        $element = Get-PilotElements $id
        if (!$element) { throw 'Control missing.' }
        $r = $element.Current.BoundingRectangle
        if ($r.IsEmpty -or $r.Width -le 0 -or $r.Height -le 0) { throw 'Control outside viewport.' }
        $layout[$id] = @{ identity = ($element.GetRuntimeId() -join '.'); bounds = $r }
    }
    return $layout
}

function Assert-ListLayout($Initial, [string] $Phase) {
    $current = Get-ListLayout
    foreach ($id in $Initial.Keys) {
        $script:stage = "checking $id during $Phase"
        if ($current[$id].identity -ne $Initial[$id].identity) { throw 'Control recreated.' }
        if (!$current[$id].bounds.Equals($Initial[$id].bounds)) { throw 'Control moved.' }
    }
}

function Assert-ReadingStability([string] $Width) {
    if ($Live -or !$owned) { throw 'Offline test required.' }
    $script:stage = 'closing the previous offline test'
    if (!$app.CloseMainWindow() -or !$app.WaitForExit(10000)) { throw 'Close failed.' }
    $app.Dispose()
    $script:app = $null
    $script:app = Start-CheckedPilot @('--self-test','--width',$Width,'--lang',$Lang)
    Assert-Startup 'PilotSignIn'
    Invoke-PilotButton 'PilotSignIn'
    [void](Wait-PilotControl 'PilotMessage1')
    Start-Sleep -Milliseconds 500
    $initial = Get-ListLayout
    $backId = $null
    $bodyId = $null
    foreach ($i in 0,1) {
        Invoke-PilotButton "PilotMessage$i"
        [void](Wait-PilotControl 'PilotBodyLoading')
        Assert-ListLayout $initial "loading at width $Width"
        $back = (Wait-PilotControl 'ReaderBack').GetRuntimeId() -join '.'
        $body = (Wait-PilotControl 'HtmlBody').GetRuntimeId() -join '.'
        if ($backId -and $back -ne $backId) { throw 'Reader toolbar was replaced.' }
        if ($bodyId -eq $body) { throw 'Old scroll surface retained.' }
        $backId = $back
        $bodyId = $body
        [void](Wait-PilotControl @('PilotBody','ReaderMode') -Absent 'PilotBodyLoading')
        Assert-ListLayout $initial "reading at width $Width"
    }
    Invoke-PilotButton 'PilotMessage0'
    $returned = Wait-PilotControl @('PilotBodyLoading','PilotBody')
    if ($returned.Current.AutomationId -ne 'PilotBody' -or !(Get-PilotElements 'HtmlParagraph')) {
        throw 'Returning to HTML started a second load or lost the cached document.'
    }
    $files = @(Get-PilotElements 'AttachmentName')
    if ((Get-PilotElements 'AttachmentsLoading') -or $files.Count -ne 1 -or
        !$files[0].Current.Name.EndsWith('Program porady.pdf')) { throw 'Attachment metadata not available on return.' }
    Write-Host "PASS  Complete attachment metadata visible with the returning HTML at width $Width."
    [void](Wait-PilotControl 'PilotBody' -Absent 'PilotBodyLoading')
    Assert-ListLayout $initial "return to HTML at width $Width"
    if (((Wait-PilotControl 'ReaderBack').GetRuntimeId() -join '.') -ne $backId) { throw 'Reader toolbar replaced on return.' }
    if (((Wait-PilotControl 'HtmlBody').GetRuntimeId() -join '.') -eq $bodyId) { throw 'Previous body retained on return.' }
    Show-ReaderControl 'HtmlParagraph'
    [void](Wait-PilotControl 'HtmlParagraph')
    Write-Host "PASS  Same reader close button and fresh message scroll surface at width $Width."
    Write-Host "PASS  Stable list, search and toolbar across three selections, HTML reused at width $Width."
    Invoke-PilotButton 'PilotMessage1'
    [void](Wait-PilotControl 'IncompleteInspection')
    Invoke-PilotButton 'LocalReplyAll'
    [void](Wait-PilotControl 'LocalDraftStatus')
    $pattern = [Windows.Automation.ValuePattern]::Pattern
    if ((Get-PilotElements 'DraftTo').GetCurrentPattern($pattern).Current.Value -cne 'writer@outside.test; guest@outside.test' -or
        (Get-PilotElements 'DraftCc').GetCurrentPattern($pattern).Current.Value -cne 'team@outside.test' -or
        (Get-PilotElements 'DraftBcc').GetCurrentPattern($pattern).Current.Value -cne '' -or
        !(Get-PilotElements 'OriginalTo').Current.Name.Contains('ALIAS@example.test') -or
        !(Get-PilotElements 'OriginalCc').Current.Name.Contains('Login@example.test') -or
        (Get-PilotElements 'DraftCitation') -or !(Get-PilotElements 'LocalNoQuote')) {
        throw 'Reply all did not preserve original addresses or filter recipients correctly.'
    }
    Invoke-PilotButton 'KeepLocalDraft'
    Write-Host "PASS  Reply all excludes aliases and duplicates, preserves original recipients and omits unverified quotes at width $Width."
}

function Return-ToTestList([switch] $AllowSplit) {
    $script:stage = 'returning from the single-pane reader'
    $root = [Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
    $filter = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::ControlTypeProperty,[Windows.Automation.ControlType]::Button)
    $names = @("Zp$([char]0x11b)t na seznam",'Back to list')
    $back = @($root.FindAll([Windows.Automation.TreeScope]::Descendants,$filter) | Where-Object {
        $_.Current.ProcessId -eq $app.Id -and !$_.Current.IsOffscreen -and $_.Current.IsEnabled -and
        $_.Current.Name -cin $names
    })
    if (!$back.Count -and $AllowSplit -and (Find-PilotControl $root 'Messages') -and
        (Find-PilotControl $root 'HtmlReady')) { return }
    if ($back.Count -ne 1) { throw 'Back not found or ambiguous.' }
    $back[0].GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    [void](Wait-PilotControl 'Messages' -Absent 'HtmlReady')
    Start-Sleep -Milliseconds 650
}

function Assert-NarrowReturn {
    if ($Live -or !$owned) { throw 'Offline test required.' }
    $script:stage = 'starting narrow demo'
    if (!$app.CloseMainWindow() -or !$app.WaitForExit(10000)) { throw 'Close failed.' }
    $app.Dispose()
    $script:app = $null
    $script:app = Start-CheckedPilot @('--fixture','4','--width','465','--lang',$Lang)
    [void](Wait-PilotControl 'HtmlReady')
    $script:stage = 'checking meeting, calendar and route review actions'
    $label = "P$([char]345)ipojit se ke sch$([char]367)zce"
    $actions = @(Get-PilotElements 'BodyReview')
    $meeting = @($actions | Where-Object { $_.Current.Name.EndsWith(" $label",[StringComparison]::Ordinal) })
    if ($meeting.Count -ne 1 -or $actions.Count -ne 3 -or (Get-PilotElements 'PilotLive')) {throw 'Wrong offline meeting actions.'}
    if (!$meeting[0].Current.IsKeyboardFocusable -or !$meeting[0].Current.IsEnabled) {
        throw 'Mixed-format meeting action must be keyboard accessible.'
    }
    $reader = Wait-PilotControl 'HtmlBody'
    $area = $reader.Current.BoundingRectangle
    $view = $reader.GetCurrentPattern([Windows.Automation.ScrollPattern]::Pattern)
    if ($view.Current.HorizontallyScrollable) { throw 'Horizontal meeting overflow.' }
    $visible = $false
    foreach ($percent in 0,20,40,60,80,100) {
        if ($view.Current.VerticallyScrollable) {
            $view.SetScrollPercent(-1, [double]$percent)
            Start-Sleep -Milliseconds 250
        }
        $rect = $meeting[0].Current.BoundingRectangle
        if (!$meeting[0].Current.IsOffscreen -and $rect.Top -ge $area.Top -and $rect.Bottom -le $area.Bottom -and
            $rect.Left -ge $area.Left -and $rect.Right -le $area.Right -and $rect.Height -ge 38) {
            $visible = $true
            break
        }
    }
    if (!$visible) {throw 'Meeting action does not fit the narrow reader.'}
    Assert-BodyReview $label 'https://teams.example/l/meetup-join/mapa?lang=cs&region=cz'
    Write-Host 'PASS  Narrow meeting action opens only the exact offline review and cancels.'
    Assert-BodyReview "P$([char]345)idat do kalend$([char]225)$([char]345)e" 'https://trasy.example/pozvanky/mapa.ics'
    Assert-BodyReview "Pl$([char]225)n trasy" 'https://trasy.example/mapa'
    Write-Host 'PASS  Calendar and route links on one host open separate offline reviews and cancel.'
    Return-ToTestList
    $value = [Windows.Automation.ValuePattern]::Pattern
    (Wait-PilotControl 'Search').GetCurrentPattern($value).SetValue('studio')
    Start-Sleep -Milliseconds 850
    $list = Wait-PilotControl 'Messages'
    $identity = $list.GetRuntimeId() -join ','
    $scroll = $list.GetCurrentPattern([Windows.Automation.ScrollPattern]::Pattern)
    $scroll.SetScrollPercent(-1,46)
    Start-Sleep -Milliseconds 1500
    $script:stage = 'selecting a visible result deep in the virtual list'
    $filter = [Windows.Automation.PropertyCondition]::new(
        [Windows.Automation.AutomationElement]::ControlTypeProperty,[Windows.Automation.ControlType]::Button)
    $area = $list.Current.BoundingRectangle
    $visible = @($list.FindAll([Windows.Automation.TreeScope]::Descendants,$filter) | Where-Object {
        $_.Current.AutomationId -like 'PilotMessage*' -and !$_.Current.IsOffscreen -and
        $_.Current.BoundingRectangle.Top -ge $area.Top -and $_.Current.BoundingRectangle.Bottom -le $area.Bottom
    })
    if ($visible.Count -lt 2 -or $scroll.Current.VerticalScrollPercent -lt 30) { throw 'Not scrolled.' }
    $id = $visible[1].Current.AutomationId
    $before = $visible[1].Current.BoundingRectangle.Top
    Invoke-PilotButton $id
    [void](Wait-PilotControl 'HtmlReady' -Absent 'Messages')
    $script:stage = 'checking inactive list behind reader'
    if (@(Get-PilotElements $id | Where-Object { $_.Current.IsEnabled }).Count) { throw 'Row still enabled.' }
    Return-ToTestList
    $script:stage = 'checking result position and query after Back'
    $row = Get-PilotElements $id
    if (!$row -or $row.Current.IsOffscreen -or !$row.Current.IsEnabled -or
        [Math]::Abs($before-$row.Current.BoundingRectangle.Top) -gt 2 -or
        ((Get-PilotElements 'Messages').GetRuntimeId() -join ',') -ne $identity -or
        (Get-PilotElements 'Search').GetCurrentPattern($value).Current.Value -cne 'studio') {
        throw 'Search, list identity or row position changed.'
    }
    Write-Host 'PASS  Back restores filtered list and row within two pixels at width 465.'

    # Cross the single/split boundary with the reader open. Only resize
    # this script's synthetic window. No mouse, keyboard or screen capture.
    $script:stage = 'resizing the filtered demo reader'
    if (!('PilotResize' -as [type])) {
        Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class PilotResize {
    [StructLayout(LayoutKind.Sequential)]
    public struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Rect r);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(
        IntPtr h, IntPtr after, int x, int y, int width, int height, uint flags);
}
'@
    }
    $handle = $app.MainWindowHandle
    $box = New-Object PilotResize+Rect
    if (![PilotResize]::GetWindowRect($handle,[ref]$box)) { throw 'No bounds.' }
    $width = $box.Right - $box.Left
    $height = $box.Bottom - $box.Top
    Invoke-PilotButton $id
    [void](Wait-PilotControl 'HtmlReady' -Absent 'Messages')
    foreach ($w in @([int]($width * 1.65),$width)) {
        $script:stage = "changing demo reader width to $w"
        $app.Refresh()
        if ($app.HasExited -or $app.MainWindowHandle -ne $handle -or
            ![PilotResize]::SetWindowPos($handle,[IntPtr]::Zero,0,0,$w,$height,22)) { throw 'Resize failed.' }
        Start-Sleep -Milliseconds 1100
        if ($w -ne $width) {
            [void](Wait-PilotControl 'Messages')
            [void](Wait-PilotControl 'HtmlReady')
        } else {
            [void](Wait-PilotControl 'HtmlReady' -Absent 'Messages')
        }
    }
    Return-ToTestList
    $script:stage = 'checking filtered list identity after resize'
    if (((Get-PilotElements 'Messages').GetRuntimeId() -join ',') -ne $identity) { throw 'Recreated list.' }
    $script:stage = 'checking filtered row and query after resize'
    $row = Get-PilotElements $id
    if (!$row -or $row.Current.IsOffscreen -or !$row.Current.IsEnabled -or
        [Math]::Abs($before-$row.Current.BoundingRectangle.Top) -gt 2 -or
        (Get-PilotElements 'Search').GetCurrentPattern($value).Current.Value -cne 'studio') {
        throw 'Search or row position changed.'
    }
    Write-Host 'PASS  Filtered row, query and list survive single/split/single reader resize.'
}

function Assert-UnsavedPrompt([string] $Reason, [switch] $Discard) {
    if (!$owned -or $Live) { throw 'Synthetic window required.' }
    $script:stage = "checking unsaved changes before $Reason"
    if ($Reason -eq 'exit') {
        if (!$app.CloseMainWindow()) { throw 'Cannot request close.' }
        $label = if ($Lang -eq 'cs') { "Zahodit a zav$([char]345)$([char]237)t" } else { 'Discard and close' }
    } else {
        Invoke-PilotButton 'PilotDisconnect'
        $label = if ($Lang -eq 'cs') { 'Zahodit a odpojit' } else { 'Discard and disconnect' }
    }
    $accept = Wait-PilotControl 'PrimaryButton'
    if ($accept.Current.Name -cne $label) { throw 'Unexpected confirmation.' }
    if ($Discard) {
        $accept.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
        return
    }
    Invoke-PilotButton 'CloseButton'
    [void](Wait-PilotControl 'LocalDraftStatus' -Absent 'PrimaryButton')
    # WinUI removes the button before the dialog's Closed callback runs.
    # Allow the close transition to finish before the next WM_CLOSE.
    Start-Sleep -Milliseconds 500
    if ((Get-PilotElements 'DraftBody').GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).Current.Value -cne 'LOCAL-ONLY-TEST') {
        throw 'Cancellation lost unsaved text.'
    }
    Write-Host "PASS  Cancelled $Reason preserves unsaved text and returns to the editor."
}

function Restart-OfflinePilot([switch] $WithChanges) {
    if (!$owned -or $Live) { throw 'Not an offline process.' }
    $script:stage = 'closing the offline window normally'
    if ($WithChanges) {
        Assert-UnsavedPrompt 'exit' -Discard
    } elseif ($app.HasExited -or !$app.CloseMainWindow()) { throw 'Close request failed.' }
    if (!$app.WaitForExit(10000) -or $app.ExitCode -ne 0) {
        throw 'Normal close failed.'
    }
    $app.Dispose()
    $script:app = $null
    $script:app = Start-CheckedPilot $offlineArguments
}

function Assert-Startup([string] $Expected) {
    $marker = Wait-PilotControl @('PilotError', 'PilotSignIn', 'PilotLocal', 'PilotLive')
    $script:stage = "checking startup state $Expected"
    if ($marker.Current.AutomationId -ne $Expected) { throw 'Unexpected startup state.' }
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
        $stage = 'probing isolated reader'
        $probe = Start-Process -FilePath $file.FullName -ArgumentList '--probe-reader' -Wait -PassThru -WindowStyle Hidden
        if ($probe.ExitCode -ne 0) { $stage = Get-ReaderProbeFailure $probe.ExitCode; throw 'Reader unavailable.' }
        Write-Host 'PASS  Isolated reader probe.'
        $testKey = [guid]::NewGuid().ToString('N')
        $offlineArguments = @('--self-test', '--session-test', $testKey, '--lang', $Lang.ToLowerInvariant())
        $app = Start-CheckedPilot $offlineArguments
    }
    if ($app.HasExited -or $app.SessionId -ne $sessionId -or $app.MainModule.FileName -ine $file.FullName) {
        throw 'Process mismatch.'
    }
    $owned = !$Live

    $mailIds = @('PilotMessage0')
    if ($Live) {
        $expectedAccount = ((Wait-PilotControl 'PilotLive').Current.Name -split '\s+\u00b7\s+')[-1]
        if (!$expectedAccount.EndsWith('@outlook.com', [StringComparison]::OrdinalIgnoreCase)) { throw 'No account marker.' }
        Write-Host 'LIVE  Attached to the specified pilot. No sign-in or disconnect.'
        $mailIds += 'PilotEmpty'
    } else {
        Assert-Startup 'PilotSignIn'
        Invoke-PilotButton 'PilotSignIn'
    }
    [void](Wait-PilotControl 'PilotRefresh')
    $mail = Wait-PilotControl $mailIds
    if ($NewsletterFitOnly) {
        Assert-Newsletter
        $completed = $true
        return
    }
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
        if ($owned) {
            [void](Wait-PilotControl 'HtmlParagraph')
            Write-Host 'PASS  Native HTML paragraph.'
            $fileLabel = Wait-PilotControl 'AttachmentName'
            $fileSize = Wait-PilotControl 'AttachmentDetails'
            $stage = 'checking synthetic attachment metadata'
            if (!$fileLabel.Current.Name.EndsWith('Program porady.pdf') -or !$fileSize.Current.Name.EndsWith(".pdf $([char]0x00b7) 184000 B") -or (Get-PilotElements 'AttachmentWarning')) { throw 'Bad attachment metadata.' }
            if ((Wait-PilotControl 'AttachmentType').Current.Name -cne 'PDF') { throw 'Missing PDF on file card.' }
            Write-Host 'PASS  Synthetic attachment name, extension and byte length.'
            Assert-WhiteLinks -LocalSample
            Assert-FormattedSelection
            if (@(Get-PilotElements 'BodyReview').Count -ne 2) { throw 'Expected two standalone links.' }
            Assert-BodyReview 'TEST-LINK' 'https://docs.example/help'
            Assert-BodyReview 'https://label.example' 'https://target.example/check'
            Write-Host 'PASS  Both standalone links reviewed and cancelled from the body.'
            foreach ($n in 0,1) {
                Show-ReaderControl "ReviewLink$n"
                Invoke-PilotButton "ReviewLink$n"
                [void](Wait-PilotControl 'ReviewOffline')
                $stage = 'checking isolated address review and cancellation'
                Assert-SyntheticLinkWarning ($n -eq 1)
                $address = (Get-PilotElements 'ReviewAddress').Current.Name
                $caption = (Get-PilotElements 'ReviewLabel').Current.Name
                $domain = (Get-PilotElements 'ReviewHost').Current.Name
                if ($address -cne @('https://docs.example/help','https://target.example/check')[$n] -or
                    $caption -cne @('TEST-LINK','https://label.example')[$n] -or
                    !$domain.EndsWith(@(' docs.example',' target.example')[$n]) -or
                    (Get-PilotElements 'ConfirmLink')) { throw 'Incorrect review or external action available.' }
                Invoke-PilotButton 'CancelLink'
                [void](Wait-PilotControl 'PilotBody' -Absent 'ReviewAddress')
                Write-Host "PASS  Reviewed and cancelled synthetic link $n."
            }
            if (Get-PilotElements 'ReviewLink2') { throw 'Unexpected hidden link.' }
            Write-Host 'PASS  Two exact labels, HTTPS addresses and hosts reviewed and cancelled offline.'
            $stage = 'checking that CID pixels require a user action'
            if ((Get-PilotElements 'InlinePicture') -or (Get-PilotElements 'InlineRendered')) { throw 'Inline image shown without a request.' }
            Show-ReaderControl 'ShowInline'
            $beforeInline = Get-InlineReaderIdentity
            Invoke-PilotButton 'ShowInline'
            Show-ReaderControl 'InlineRendered'
            Show-ReaderControl 'InlinePicture'
            $image = Wait-PilotControl 'InlinePicture'
            $stage = 'checking opened inline picture'
            if ($image.Current.Name -cne 'Pilot CID' -or $image.Current.BoundingRectangle.Width -lt 100 -or
                $image.Current.BoundingRectangle.Height -lt 40 -or (Get-PilotElements 'InlineError')) { throw 'Bad inline image.' }
            Write-Host 'PASS  Inline PNG requested, isolated, opened and displayed.'
            $stage = 'checking reader stability while displaying an inline image'
            $afterInline = Get-InlineReaderIdentity
            foreach ($id in $beforeInline.Keys) {
                if ($beforeInline[$id] -ne $afterInline[$id]) { throw "Recreated $id during inline display." }
            }
            Write-Host 'PASS  Inline image retained paragraphs, copy panel, inspection, reader and list.'
            if (!$owned -or $Live -or !(Get-PilotElements 'PilotLocal')) { throw 'Synthetic mailbox required.' }
            Invoke-PilotButton 'PilotFolderJunk'
            [void](Wait-PilotControl 'PilotListNetworkError')
            $stage = 'checking that a failed folder request preserves the open reader'
            $afterFailure = Get-InlineReaderIdentity
            foreach ($id in $afterInline.Keys) {
                if ($afterInline[$id] -ne $afterFailure[$id]) { throw "Recreated $id after folder failure." }
            }
            foreach ($id in 'PilotListInbox','PilotBody','InlineRendered','InlinePicture','AttachmentName') {
                if (!(Get-PilotElements $id)) { throw "Lost $id after folder failure." }
            }
            Write-Host 'PASS  Failed folder navigation retained inbox, formatted text, attachment and inline image.'
            Invoke-PilotButton 'PilotMessage1'
            [void](Wait-PilotControl 'PilotBodyLoading')
            if (Get-PilotElements 'PilotListNetworkError') { throw 'Stale folder error after new selection.' }
            $notice = Wait-PilotControl 'IncompleteInspection'
            $fallback = Wait-PilotControl 'PilotBody'
            $stage = 'checking fallback text and removal of previous HTML metadata'
            $prefix = if ($Lang -eq 'cs') { 'Kontrola skryt' } else { 'Hidden content inspection is incomplete' }
            if (!$notice.Current.Name.StartsWith($prefix) -or $fallback.Current.Name -cne 'PLAIN-FALLBACK a[U+200B]b END-PLAIN') {
                throw 'Missing visible fallback warning or Unicode marker.'
            }
            foreach ($old in 'InlinePicture','InlineRendered','ShowInline','HtmlParagraph','HtmlLinkTarget','HtmlLinkUnicode','CopyPanel','InspectionPanel','InspectionFinding','AttachmentName','AttachmentDetails') {
                if (Get-PilotElements $old) { throw 'Previous reader data retained.' }
            }
            Write-Host 'PASS  Unverified text has a warning, visible Unicode marker and no previous metadata.'
            $plainPanel = Wait-PilotControl 'PlainInspectionPanel'
            if (!$plainPanel.Current.Name.EndsWith('(1)')) { throw 'Incorrect plain finding count.' }
            $plainToggle = $plainPanel.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern)
            $plainToggle.Expand()
            $plainFinding = Wait-PilotControl 'PlainFinding'
            $value = $plainFinding.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current
            $position = if ($Lang -eq 'cs') { '^\u0158\u00e1dek 1 \u00b7 Znak 17 \u00b7 Neviditeln\u00fd znak$' } else { '^Line 1 \u00b7 Character 17 \u00b7 Invisible character$' }
            if (!$value.IsReadOnly -or $value.Value -cne '[U+200B]' -or $plainFinding.Current.Name -notmatch $position) { throw 'Incorrect plain finding or position.' }
            $plainToggle.Collapse()
            Write-Host 'PASS  Plain Unicode panel has one read-only marker with original line, character and reason.'
            Invoke-PilotButton 'PilotMessage0'
            [void](Wait-PilotControl 'PilotBody')
            Show-ReaderControl 'HtmlParagraph'
            [void](Wait-PilotControl 'HtmlParagraph')
            if (Get-PilotElements 'IncompleteInspection') { throw 'Fallback warning retained.' }
            if ((Get-PilotElements 'PlainInspectionPanel') -or (Get-PilotElements 'PlainFinding')) { throw 'Old plain finding retained.' }
            if ((Get-PilotElements 'InlinePicture') -or (Get-PilotElements 'InlineRendered') -or !(Get-PilotElements 'ShowInline')) { throw 'Previous CID grant retained.' }
            Write-Host 'PASS  CID grant expired when changing messages.'
            Write-Host 'PASS  Inspected HTML restored after plain fallback.'
            $stage = 'checking local writing in the synthetic read-only account'
            if ($Live -or !(Get-PilotElements 'PilotLocal')) { throw 'Synthetic account required.' }
            Invoke-PilotButton 'LocalReply'
            [void](Wait-PilotControl 'LocalDraftStatus')
            $value = [System.Windows.Automation.ValuePattern]::Pattern
            $quote = (Get-PilotElements 'DraftCitation').Current.Name
            if ($quote -notmatch 'KONEC-HTML' -or $quote -match 'PRIVATE-|hidden\.example|sample@local|SKRYTO_' -or
                (Get-PilotElements 'DraftTo').GetCurrentPattern($value).Current.Value -cne 'pilot@example.test' -or
                (Get-PilotElements 'SimulateSend') -or (Get-PilotElements 'InlinePicture') -or (Get-PilotElements 'AttachmentName')) {
                throw 'Unexpected recipient, quotation or action.'
            }
            (Get-PilotElements 'DraftBody').GetCurrentPattern($value).SetValue('LOCAL-ONLY-TEST')
            Invoke-PilotButton 'KeepLocalDraft'
            [void](Wait-PilotControl 'ResumeLocalDraft')
            Invoke-PilotButton 'PilotMessage1'
            [void](Wait-PilotControl 'IncompleteInspection')
            Invoke-PilotButton 'ResumeLocalDraft'
            [void](Wait-PilotControl 'LocalDraftStatus')
            if ((Get-PilotElements 'DraftBody').GetCurrentPattern($value).Current.Value -cne 'LOCAL-ONLY-TEST' -or
                (Get-PilotElements 'DraftCitation').Current.Name -cne $quote) { throw 'Draft changed with selection.' }
            Invoke-PilotButton 'KeepLocalDraft'
            Invoke-PilotButton 'PilotMessage0'
            [void](Wait-PilotControl 'PilotBody' -Absent 'IncompleteInspection')
            Write-Host 'PASS  Local reply preserved verified quote and edits across selections without send or attachments.'
        }
        Write-Host 'PASS  Message body view.'
    }

    if ($DeliveryTag) {
        Assert-DeliveredMail 'HTML'
        Assert-DeliveredMail 'Text'
        Invoke-PilotButton 'PilotFolderSent'
        [void](Wait-PilotControl 'PilotListSent')
        Assert-DeliveredMail 'HTML'
        Assert-DeliveredMail 'Text'
        Write-Host 'PASS  Both samples verified in Sent Items.'
        Invoke-PilotButton 'PilotFolderInbox'
        [void](Wait-PilotControl 'PilotListInbox')
    }
    if ($CheckAttachmentList) { Assert-AttachmentList }
    if ($CheckNewsletter) { Assert-Newsletter }
    if ($DeliveryTag -and (Get-PilotElements 'SearchServer')) {
        $stage = 'searching mailbox for synthetic HTML marker'
        $inputField = Wait-PilotControl 'Search'
        $inputField.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue('KONEC-HTML')
        Start-Sleep -Milliseconds 400
        Invoke-PilotButton 'SearchServer'
        [void](Wait-PilotControl 'PilotResults')
        Assert-DeliveredMail 'HTML'
        Write-Host 'PASS  Server search found delivered HTML by body marker.'
        $stage = 'checking the applied query before editing'
        $applied = (Wait-PilotControl 'SearchApplied').Current.Name
        if (!$applied.EndsWith('KONEC-HTML')) { throw 'Incorrect applied query.' }
        $valuePattern = [System.Windows.Automation.ValuePattern]::Pattern
        (Wait-PilotControl 'Search').GetCurrentPattern($valuePattern).SetValue('bad"query')
        [void](Wait-PilotControl 'SearchEdited')
        Invoke-PilotButton 'SearchServer'
        [void](Wait-PilotControl 'SearchInvalid')
        if ((Get-PilotElements 'SearchApplied').Current.Name -cne $applied -or
            !(Get-PilotElements 'PilotMessage0') -or (Get-PilotElements 'SearchEmpty')) {
            throw 'Invalid search replaced the current results.'
        }
        Write-Host 'PASS  Edited and invalid queries preserve the last applied search and results.'
        $stage = 'checking an empty server search'
        $missingTerm = 'PetrMailNoMatch' + [guid]::NewGuid().ToString('N')
        (Wait-PilotControl 'Search').GetCurrentPattern($valuePattern).SetValue($missingTerm)
        [void](Wait-PilotControl 'SearchEdited' -Absent 'SearchInvalid')
        Invoke-PilotButton 'SearchServer'
        [void](Wait-PilotControl 'SearchEmpty' -Absent 'SearchLoading')
        if (!(Get-PilotElements 'SearchApplied').Current.Name.EndsWith($missingTerm) -or
            (Get-PilotElements 'SearchFailed') -or (Get-PilotElements 'PilotMessage0')) {
            throw 'An empty result was confused with an error or stale results.'
        }
        Invoke-PilotButton 'ClearSearch'
        [void](Wait-PilotControl 'PilotListInbox' -Absent 'SearchApplied')
        [void](Wait-PilotControl 'PilotMessage0')
        if ((Get-PilotElements 'Search').GetCurrentPattern($valuePattern).Current.Value) { throw 'Search not cleared.' }
        Write-Host 'PASS  Successful empty server search and explicit return to the original folder.'
        $needle = "Petr Mail $([char]183) $DeliveryTag $([char]183) HTML"
        foreach ($field in 'subject','from') {
            $stage = "verifying $field server search"
            $term = if ($field -eq 'subject') {'subject:Petr'} else { 'from:' + $expectedAccount }
            (Wait-PilotControl 'Search').GetCurrentPattern($valuePattern).SetValue($term)
            [void](Wait-PilotControl 'SearchEdited')
            Invoke-PilotButton 'SearchServer'
            $applied = Wait-PilotControl @('SearchApplied','SearchFailed') -Absent 'SearchLoading'
            if (!$applied.Current.Name.EndsWith($term)) {throw 'Wrong scope.'}
            $stage = "checking exact synthetic subject for $field"
            $found = $false
            foreach ($n in 0..49) {
                $row = Get-PilotElements "PilotMessage$n"
                if ($row -and $row.Current.Name.Contains($needle)) {$found = $true;break}
            }
            if (!$found) {throw 'Expected test message not present.'}
            Write-Host "PASS  $field search returned the tagged HTML message."
            Invoke-PilotButton 'ClearSearch'
            [void](Wait-PilotControl 'PilotListInbox' -Absent 'SearchApplied')
        }
    }
    Invoke-PilotButton 'PilotCalendar'
    $calendarToday = [datetime]::Today
    $monday = $calendarToday.AddDays(-(([int]$calendarToday.DayOfWeek + 6) % 7))
    Assert-DateRange 'Agenda' $calendarToday
    Write-Host 'PASS  From mail to seven agenda dates starting today.'
    if ($owned) {
        Invoke-PilotButton 'PeriodPrevious'
        Assert-DateRange 'Agenda' $calendarToday.AddDays(-7)
        Invoke-PilotButton 'PeriodNext'
        Assert-DateRange 'Agenda' $calendarToday
    }
    Invoke-PilotButton 'PilotWeek'
    Assert-DateRange 'Week' $monday
    Write-Host 'PASS  Week starts on Monday and ends on Sunday, today marked once.'
    if ($owned) {
        Invoke-PilotButton 'PeriodNext'
        Assert-DateRange 'Week' $monday.AddDays(7)
        Invoke-PilotButton 'PeriodToday'
        Assert-DateRange 'Week' $monday
        Write-Host 'PASS  Previous, next and today across agenda and week.'
    }
    if ($DeliveryTag) {
        $testDate = [datetime]::ParseExact($DeliveryTag.Substring(0,8),'yyyyMMdd',[Globalization.CultureInfo]::InvariantCulture).AddDays(1)
        Select-TestPeriod 'Week' $monday $testDate
        Assert-DeliveredEvent
        Invoke-PilotButton 'PeriodToday'
        Assert-DateRange 'Week' $monday
    }
    if ($owned) { Assert-CalendarAttendance 'PilotEvent' 'week'; Assert-DayBoundary 'week' }
    Invoke-PilotButton 'PilotAgenda'
    Assert-DateRange 'Agenda' $calendarToday
    if ($DeliveryTag) {
        Select-TestPeriod 'Agenda' $calendarToday $testDate
        Assert-DeliveredEvent -Detail
        Invoke-PilotButton 'PeriodToday'
        Assert-DateRange 'Agenda' $calendarToday
    }
    if ($owned) {
        Assert-CalendarAttendance 'PilotEvent' 'agenda'
        Assert-DayBoundary 'agenda'
        Invoke-PilotButton 'PilotEvent'
        Assert-EventNotes
        Invoke-PilotButton 'PilotEventBack'
        [void](Wait-PilotControl 'PilotAgendaDay0')
        foreach ($id in 'InspectionPanel','InspectionFinding','EventNotesReady','EventLinkHost') {
            if (Get-PilotElements $id) { throw 'Event data persisted after return.' }
        }
        Write-Host 'PASS  Event detail and return.'
    }
    if ($owned) {
        Invoke-PilotButton 'PilotSpiral'
        [void](Wait-PilotControl 'DayDate')
        Assert-CalendarAttendance 'SpiralEvent' 'spiral'
        Assert-DayBoundary 'spiral'
        Invoke-PilotButton 'SpiralEvent'
        [void](Wait-PilotControl 'PilotEventBack')
        Assert-EventNotes
        Invoke-PilotButton 'PilotEventBack'
        $today = (Wait-PilotControl 'DayDate').Current.Name
        $stage = 'checking the selected morning event after leaving its detail'
        $selectedPrefix = if ($Lang -eq 'cs') { "Vybr$([char]225)no " } else { 'Selected ' }
        $marked = @(Get-PilotElements 'SpiralEvent' | Where-Object { $_.Current.Name.StartsWith($selectedPrefix) })
        if ($marked.Count -ne 1 -or $marked[0].Current.Name -notlike '*09:00*Demo*09*' -or
            @(Get-PilotElements 'SpiralRowMark').Count -ne 1) {throw 'Expected one marked row.'}
        Write-Host 'PASS  Spiral marks only the opened morning event on return.'
        Invoke-PilotButton 'DayNext'
        if ((Wait-PilotControl 'DayDate').Current.Name -eq $today) { throw 'Date unchanged.' }
        Assert-DayBoundary 'spiral-next'
        if ((Get-PilotElements 'SpiralRowMark') -or
            (Get-PilotElements 'SpiralEvent' | Where-Object { $_.Current.Name.StartsWith($selectedPrefix) })) {throw 'Stale selection on next day.'}
        Write-Host 'PASS  Changing the spiral date clears selection.'
        Invoke-PilotButton 'DayToday'
        if ((Wait-PilotControl 'DayDate').Current.Name -ne $today) { throw 'Date mismatch.' }
        Invoke-PilotButton 'PilotAgenda'
        Invoke-PilotButton 'PilotAgendaDay0'
        [void](Wait-PilotControl 'DayDate')
        Invoke-PilotButton 'PilotWeek'
        Invoke-PilotButton 'PilotWeekDay0'
        if ((Wait-PilotControl 'DayDate').Current.Name -ne $monday.ToString('dd.MM.yyyy')) { throw 'Week header did not select Monday.' }
        Invoke-PilotButton 'DayPrevious'
        if ((Wait-PilotControl 'DayDate').Current.Name -ne $monday.AddDays(-1).ToString('dd.MM.yyyy')) { throw 'Cannot move to previous Sunday.' }
        Invoke-PilotButton 'DayToday'
        if ((Wait-PilotControl 'DayDate').Current.Name -ne $today) { throw 'Today after range change failed.' }
        Write-Host 'PASS  Spiral, detail, tomorrow, today and both date headers.'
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
    if ($owned -or ($DeliveryTag -and (Get-PilotElements 'AllFolders'))) {
        $stage = 'checking the folder directory without opening any message'
        Invoke-PilotButton 'AllFolders'
        [void](Wait-PilotControl 'OpenDirectory0')
        if ($owned) {
            Invoke-PilotButton 'ChildDirectory0'
            [void](Wait-PilotControl 'OpenDirectory0' -Absent 'ChildDirectory0')
            if ((Get-PilotElements 'DirectoryTitle').Current.Name -ne 'Studio') { throw 'Wrong parent.' }
            Invoke-PilotButton 'DirectoryBack'
            [void](Wait-PilotControl 'ChildDirectory0')
            Invoke-PilotButton 'ChildDirectory0'
            [void](Wait-PilotControl 'OpenDirectory0' -Absent 'ChildDirectory0')
            Write-Host 'PASS  Subfolder navigation and return to parent.'
        }
        Invoke-PilotButton 'OpenDirectory0'
        [void](Wait-PilotControl 'PilotListOther' -Absent 'DirectoryList')
        if ($owned -and (Get-PilotElements 'PilotListOther').Current.Name -ne '2026') { throw 'Wrong folder.' }
        [void](Wait-PilotControl @('PilotMessage0','PilotEmpty'))
        if (Get-PilotElements 'PilotBody') { throw 'A message opened automatically.' }
        Invoke-PilotButton 'PilotRefresh'
        [void](Wait-PilotControl 'PilotRefreshed')
        [void](Wait-PilotControl 'PilotListOther')
        Invoke-PilotButton 'PilotFolderInbox'
        [void](Wait-PilotControl 'PilotListInbox')
        [void](Wait-PilotControl $mailIds)
        Write-Host 'PASS  Folder directory, read-only open, refresh and return to inbox.'
        if ($owned) {
            Invoke-PilotButton 'ResumeLocalDraft'
            [void](Wait-PilotControl 'LocalDraftStatus')
            if ((Get-PilotElements 'DraftBody').GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value -cne 'LOCAL-ONLY-TEST') { throw 'Draft lost after refresh.' }
            Invoke-PilotButton 'KeepLocalDraft'
            Write-Host 'PASS  In-memory draft retained across calendar, refresh and folders.'
        }
    }
    if ($owned) {
        Assert-UnsavedPrompt 'exit'
        Invoke-PilotButton 'KeepLocalDraft'
        Assert-UnsavedPrompt 'disconnect'
        Restart-OfflinePilot -WithChanges
        Assert-Startup 'PilotLocal'
        [void](Wait-PilotControl 'PilotMessage0')
        Write-Host 'PASS  Remembered sign-in survived normal close and restart.'
        if (Get-PilotElements 'ResumeLocalDraft') { throw 'Local-only text survived restart.' }
        if ($Live -or !(Get-PilotElements 'PilotLocal')) { throw 'Synthetic mailbox required.' }
        Invoke-PilotButton 'PilotFolderArchive'
        [void](Wait-PilotControl 'PilotEmpty')
        Invoke-PilotButton 'AlertsOff'
        [void](Wait-PilotControl 'AlertsOn')
        $alert = Wait-PilotControl 'NewMailAlert'
        $expected = if ($Lang -eq 'cs') { "Nov$([char]225) zpr$([char]225)va" } else { 'New message' }
        if ($alert.Current.Name -cne $expected -or !(Get-PilotElements 'PilotEmpty') -or (Get-PilotElements 'PilotBody')) {
            throw 'Unexpected alert details or navigation.'
        }
        Invoke-PilotButton 'NewMailAlert'
        [void](Wait-PilotControl 'PilotListInbox' -Absent 'NewMailAlert')
        [void](Wait-PilotControl 'PilotMessage1')
        Start-Sleep -Milliseconds 2400
        if ((Get-PilotElements 'NewMailAlert') -or (Get-PilotElements 'PilotBody') -or (Get-PilotElements 'ReaderBack')) {
            throw 'Repeated alert or automatic selection.'
        }
        Invoke-PilotButton 'AlertsOn'
        [void](Wait-PilotControl 'AlertsOff')
        Write-Host 'PASS  Private inbox alert from Archive opens Inbox without selection or repeat.'
        Invoke-PilotButton 'NewLocalDraft'
        [void](Wait-PilotControl 'LocalDraftStatus')
        $pattern = [Windows.Automation.ValuePattern]::Pattern
        (Get-PilotElements 'DraftBody').GetCurrentPattern($pattern).SetValue('OFFLINE-SAVE-1')
        Invoke-PilotButton 'EnableDraftSave'
        [void](Wait-PilotControl 'DraftSaved')
        (Get-PilotElements 'DraftBody').GetCurrentPattern($pattern).SetValue('OFFLINE-SAVE-2')
        [void](Wait-PilotControl 'DraftPending')
        (Get-PilotElements 'DraftBody').GetCurrentPattern($pattern).SetValue('OFFLINE-SAVE-3')
        [void](Wait-PilotControl 'DraftSaved')
        if ((Get-PilotElements 'DraftBody').GetCurrentPattern($pattern).Current.Value -cne 'OFFLINE-SAVE-3') { throw 'Edit lost after save.' }
        (Get-PilotElements 'DraftTo').GetCurrentPattern($pattern).SetValue('bad-address')
        [void](Wait-PilotControl 'DraftSaveError')
        (Get-PilotElements 'DraftTo').GetCurrentPattern($pattern).SetValue('writer@example.test')
        [void](Wait-PilotControl 'DraftSaved')
        Invoke-PilotButton 'DiscardLocalDraft'
        Invoke-PilotButton 'PrimaryButton'
        [void](Wait-PilotControl 'NewLocalDraft' -Absent 'DraftSaved')
        Write-Host 'PASS  Synthetic draft save, delayed latest edit, invalid address and correction without sending.'
        Invoke-PilotButton 'PilotFolderDrafts'
        [void](Wait-PilotControl 'PilotListDrafts')
        Invoke-PilotButton 'PilotMessage0'
        [void](Wait-PilotControl 'PilotBody')
        Invoke-PilotButton 'ResumeServerDraft'
        [void](Wait-PilotControl 'DraftResumed')
        if ((Get-PilotElements 'DraftSubject').GetCurrentPattern($pattern).Current.Value -cne 'SAMPLE' -or
            (Get-PilotElements 'DraftBody').GetCurrentPattern($pattern).Current.Value -cne 'RESUME-TEXT' -or
            (Get-PilotElements 'DraftBcc').GetCurrentPattern($pattern).Current.Value -cne 'test@example.test') { throw 'Restored draft fields differ.' }
        (Get-PilotElements 'DraftBody').GetCurrentPattern($pattern).SetValue('RESUME-EDIT')
        [void](Wait-PilotControl 'LocalDraftStatus')
        Invoke-PilotButton 'EnableDraftSave'
        [void](Wait-PilotControl 'DraftSaved')
        (Get-PilotElements 'DraftBody').GetCurrentPattern($pattern).SetValue('LOCAL-CONFLICT')
        [void](Wait-PilotControl 'DraftSaveError')
        [void](Wait-PilotControl 'ConflictSummary')
        $expectedValues = @{ConflictBody='REMOTE-TEXT';ConflictSubject='REMOTE-SUBJECT';ConflictCc='remote@example.test';ConflictBcc='test@example.test';ConflictTo=''}
        foreach ($key in $expectedValues.Keys) {
            $field = (Get-PilotElements $key).GetCurrentPattern($pattern).Current
            if (!$field.IsReadOnly -or $field.Value -cne $expectedValues[$key]) {throw 'Unexpected server comparison.'}
        }
        if ((Get-PilotElements 'DraftBody').GetCurrentPattern($pattern).Current.Value -cne 'LOCAL-CONFLICT' -or
            (Get-PilotElements 'DraftSubject').GetCurrentPattern($pattern).Current.Value -cne 'SAMPLE') {throw 'Local draft overwritten.'}
        (Get-PilotElements 'DraftBody').GetCurrentPattern($pattern).SetValue('LOCAL-COPY')
        Start-Sleep -Milliseconds 3500
        if (!(Get-PilotElements 'DraftSaveError') -or !(Get-PilotElements 'ConflictBody')) { throw 'Conflict retried automatically.' }
        Invoke-PilotButton 'EnableDraftSave'
        [void](Wait-PilotControl 'DraftSaved' -Absent 'ConflictSummary')
        if ((Get-PilotElements 'DraftBody').GetCurrentPattern($pattern).Current.Value -cne 'LOCAL-COPY') { throw 'Draft copy changed.' }
        Write-Host 'PASS  Concurrent changes preserve local edits and show read-only remote fields until a separate copy is saved.'
        Invoke-PilotButton 'DiscardLocalDraft'
        Invoke-PilotButton 'PrimaryButton'
        [void](Wait-PilotControl 'NewLocalDraft' -Absent 'DraftSaved')
        Invoke-PilotButton 'PilotFolderInbox'
        [void](Wait-PilotControl 'PilotListInbox')
        Write-Host 'PASS  Resume a synthetic text draft including Bcc, edit locally and opt in to saving.'
        Invoke-PilotButton 'NewLocalDraft'
        [void](Wait-PilotControl 'LocalDraftStatus')
        if ((Get-PilotElements 'DraftCitation') -or (Get-PilotElements 'SimulateSend')) { throw 'Unexpected new draft content.' }
        (Get-PilotElements 'DraftSubject').GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue('SUBJECT-ONLY')
        Invoke-PilotButton 'KeepLocalDraft'
        Assert-UnsavedPrompt 'disconnect' -Discard
        Assert-Startup 'PilotSignIn'
        Write-Host 'PASS  Subject-only edit requires confirmation before disconnect.'
        Restart-OfflinePilot
        Assert-Startup 'PilotSignIn'
        Write-Host 'PASS  Disconnect cleared remembered sign-in across restart.'
        Invoke-PilotButton 'PilotSignInOnce'
        [void](Wait-PilotControl 'PilotMessage0')
        Restart-OfflinePilot
        Assert-Startup 'PilotSignIn'
        Write-Host 'PASS  One-time sign-in did not persist.'
        Assert-ReadingStability '780'
        Assert-ReadingStability '1280'
        Assert-NarrowReturn
        foreach ($theme in 'light','dark') {
            $stage = "checking synthetic sender warnings ($theme)"
            if ($Live -or !$owned -or !$app.CloseMainWindow() -or !$app.WaitForExit(10000)) { throw 'Close failed.' }
            $app.Dispose()
            $app = $null
            $params = @('--fixture','1','--width','1280','--lang',$Lang)
            if ($theme -eq 'dark') { $params += '--dark' }
            $app = Start-CheckedPilot $params
            Assert-ExternalSample $theme
        }
        $stage = 'starting offline adjacent link review'
        if ($Live -or !$owned -or !$app.CloseMainWindow() -or !$app.WaitForExit(10000)) { throw 'Close failed.' }
        $app.Dispose()
        $app = $null
        $app = Start-CheckedPilot @('--fixture','7','--width','465','--lang',$Lang)
        [void](Wait-PilotControl 'HtmlReady')
        $stage = 'checking separate review buttons in the narrow reader'
        $row = @(Get-PilotElements 'BodyReview')
        if ($row.Count -ne 3 -or (Get-PilotElements 'PilotLive')) { throw 'Wrong set of body actions.' }
        $left = $row[0].Current.BoundingRectangle
        $right = $row[1].Current.BoundingRectangle
        $area = (Get-PilotElements 'HtmlBody').Current.BoundingRectangle
        if ($left.Width -le 0 -or $right.Width -le 0 -or $left.Left -lt $area.Left -or
            $right.Right -gt $area.Right -or $left.Right -gt $right.Left -or
            [Math]::Abs($left.Top-$right.Top) -gt 2) { throw 'Overlapping or clipped actions.' }
        Assert-BodyReview "Rezervovat k$([char]345)eslo" 'https://knihovna.example/rezervace#cteni'
        Assert-BodyReview "Ve$([char]269)ern$([char]237) program" 'https://program.knihovna.example:8443/vecer?sal=2&jazyk=cs'
        Write-Host 'PASS  Adjacent links have distinct bounds and exact offline reviews including port, query and fragment.'
        # Only the synthetic --fixture process exposes these in-memory draft actions.
        foreach ($actionId in @('DraftReply','ReplyAll','DraftForward')) {
            $stage = 'closing the previous offline test'
            if ($Live -or !$owned -or !$app.CloseMainWindow() -or !$app.WaitForExit(10000)) { throw 'Close failed.' }
            $app.Dispose()
            $app = $null
            $app = Start-CheckedPilot @('--fixture','5','--width','1024','--lang',$Lang)
            [void](Wait-PilotControl 'HtmlReady')
            $expectedBody = Test-FixtureCitationSource
            $stage = "opening synthetic $actionId"
            $button = Get-PilotElements $actionId
            if ($null -eq $button -or (Get-PilotElements 'PilotLive')) { throw 'Unexpected mode.' }
            $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
            $field = Wait-PilotControl 'DraftTo'
            $stage = "checking synthetic $actionId recipients and quote"
            if (!(Get-PilotElements 'OriginalFrom').Current.Name.EndsWith('test@atelier.example') -or
                (Get-PilotElements 'OriginalSender') -or (Get-PilotElements 'OriginalReplyTo') -or
                (Get-PilotElements 'ApproveRecipients')) { throw 'Incorrect original sender or warning.' }
            $toValue = $field.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value
            if ($actionId -eq 'DraftForward') {
                if ($toValue.Length -ne 0) { throw 'Unexpected forward recipient.' }
            } elseif ($toValue -ne 'test@atelier.example') { throw 'Wrong recipient.' }
            $quote = (Get-PilotElements 'DraftCitation').Current.Name
            if (!$quote.Contains('Konec') -or !$quote.Contains('https://portal.example') -or
                $quote -match 'SKRYTO_|jiny-cil|javascript:|mereni\.example') { throw 'Unsafe quote.' }
            $stage = "comparing every quoted line after inspection for $actionId"
            $parts = ($quote -replace '\r\n?',"`n") -split "`n",2
            if ($parts.Count -ne 2 -or !$expectedBody.Equals($parts[1],[StringComparison]::Ordinal)) { throw 'Quote differs.' }
            Write-Host "PASS  Synthetic $actionId has visible text and the expected recipient set."
            Write-Host "PASS  $actionId matches every visible line before and after inspection."
        }
        $stage = 'opening narrow synthetic reply test'
        if ($Live -or !$owned -or !$app.CloseMainWindow() -or !$app.WaitForExit(10000)) { throw 'Close failed.' }
        $app.Dispose()
        $app = $null
        $app = Start-CheckedPilot @('--fixture','9','--width','360','--lang',$Lang)
        Assert-ReplyHeaders
    } else {
        # The original live window remains open and signed in. Never submit a login.
        $app.Dispose()
        $app = $null
        $app = Start-CheckedPilot @('--lang', 'en')
        $owned = $true
        Assert-Startup 'PilotLive'
        $stage = 'checking the restored account'
        if (((Wait-PilotControl 'PilotLive').Current.Name -split '\s+\u00b7\s+')[-1] -ine $expectedAccount) {
            throw 'Unexpected restored account.'
        }
        [void](Wait-PilotControl @('PilotMessage0', 'PilotEmpty'))
        Write-Host 'PASS  Live sign-in restored in a fresh process without interaction.'
        $stage = 'closing the restore check'
        if (!$app.CloseMainWindow() -or !$app.WaitForExit(10000)) { throw 'Close failed.' }
        $app.Dispose()
        $app = $null
        $app = Start-CheckedPilot @('--lang', 'cs', '--test-delivery')
        Assert-Startup 'PilotSignIn'
        $field = Wait-PilotControl 'TestAddress'
        $stage = 'checking saved address in the delivery form without submitting'
        $value = $field.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
        if ($value.Current.Value -ine $expectedAccount) { throw 'Address not restored.' }
        Write-Host 'PASS  Delivery address prefilled without submitting the form.'
    }
    $completed = $true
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
    if (!$completed -and $null -ne $testKey) {
        # Only the isolated synthetic credential generated for this invocation.
        & "$env:SystemRoot\System32\cmdkey.exe" "/delete:PetrMail.Test/$testKey" *> $null
    }
}
