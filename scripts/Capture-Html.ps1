#Requires -Version 5.1
<#
.SYNOPSIS
  Capture local HTML fixtures in the native Windows demo, using Windows PowerShell 5.1.
.EXAMPLE
  .\scripts\Capture-Html.ps1 -Exe .\dist\petr-mail.exe -OutputDir .\captures -FullScroll
.EXAMPLE
  .\scripts\Capture-Html.ps1 -Fixture 2,5 -Width 465 -Lang en
.NOTES
  Only PrintWindow is used on personal machines. -IsolatedRunner permits a cropped
  client-area fallback exclusively on an otherwise idle GitHub-hosted desktop.
  Use an empty output directory. Set a job timeout as UIA and PrintWindow are synchronous.
#>
[CmdletBinding()]
param(
    [string] $Exe = (Join-Path $PSScriptRoot '..\target\x86_64-pc-windows-msvc\release\petr-mail.exe'),
    [string] $OutputDir = (Join-Path $PSScriptRoot '..\captures'),
    [ValidateSet('cs', 'en')][string] $Lang = 'cs',
    [ValidateRange(1, 12)][int[]] $Fixture = (1..12),
    [ValidateSet('auto','light','dark')][string] $Theme = 'auto',
    [switch] $AllVariants,
    [ValidateSet('1280', '1024', '465')][int[]] $Width = @(1280, 465),
    [ValidateRange(5, 90)][int] $TimeoutSeconds = 20,
    [switch] $FullScroll,
    [switch] $ContentOnly,
    [switch] $IsolatedRunner
)
Set-StrictMode -Version Latest
if ($ContentOnly) {
    if ($IsolatedRunner) { throw 'ContentOnly cannot replace isolated runner captures.' }
    $FullScroll = $true
}
$reportName = if ($ContentOnly) { 'content-report.json' } else { 'report.json' }
$ErrorActionPreference = 'Stop'
$OutputDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDir)
[void][IO.Directory]::CreateDirectory($OutputDir)
if ([IO.Directory]::GetFileSystemEntries($OutputDir).Length) {
    throw 'Choose an empty capture directory so existing files cannot be overwritten or mistaken for new renders.'
}
if ($IsolatedRunner -and !$PSBoundParameters.ContainsKey('Lang') -and !$PSBoundParameters.ContainsKey('Theme')) { $AllVariants = $true }
$languages = @($Lang)
$themes = @($Theme)
if ($AllVariants) { $languages = @('cs','en'); $themes = @('light','dark') }
$report = [ordered]@{
    ok = $false
    contentOnly = [bool]$ContentOnly
    languages = $languages
    fullScroll = [bool]$FullScroll
    requested = $Fixture.Count * $Width.Count * $languages.Count * $themes.Count
    windows = [Environment]::OSVersion.Version.ToString()
    cases = @()
    error = $null
}
function Write-Report {
    $json = ConvertTo-Json -InputObject $report -Depth 7
    [IO.File]::WriteAllText((Join-Path $OutputDir $reportName), $json, [Text.UTF8Encoding]::new($false))
}

function Initialize-Capture {
    if ($env:OS -ne 'Windows_NT' -or $PSVersionTable.PSEdition -ne 'Desktop' -or ![Environment]::Is64BitProcess) {
        throw 'Run this script under 64-bit Windows PowerShell 5.1 (GitHub Actions shell: powershell).'
    }
    if (![Environment]::UserInteractive -or [Diagnostics.Process]::GetCurrentProcess().SessionId -eq 0) {
        throw 'No interactive Windows desktop. Use an unlocked user session, not a service in session 0.'
    }
    if ($IsolatedRunner -and ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted')) {
        throw 'The optional isolated desktop fallback is restricted to GitHub-hosted runners.'
    }
    Add-Type -AssemblyName WindowsBase, UIAutomationTypes, UIAutomationClient, System.Drawing
    if ('DemoCapture' -as [type]) { return }
    Add-Type -ReferencedAssemblies 'System.Drawing.dll' -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class DemoCapture {
    [StructLayout(LayoutKind.Sequential)] struct RECT {
        public int Left, Top, Right, Bottom;
        public Rectangle Bounds { get { return Rectangle.FromLTRB(Left,Top,Right,Bottom); } }
    }
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hwnd, out RECT rect);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hwnd, ref Point pt);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out int pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool IsHungAppWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr hwnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr hwnd, uint flag);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int index);
    [DllImport("user32.dll")] static extern IntPtr OpenInputDesktop(uint flags, bool inherit, uint access);
    [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr desktop);
    [DllImport("dwmapi.dll")] static extern int DwmFlush();

    public static bool Interactive() {
        IntPtr d = OpenInputDesktop(0,false,1); // DESKTOP_READOBJECTS
        return d != IntPtr.Zero && CloseDesktop(d);
    }
    public static Rectangle Client(IntPtr hwnd, int owner) {
        int pid; RECT client, window; Point origin = Point.Empty;
        if (GetWindowThreadProcessId(hwnd,out pid)==0 || pid!=owner || !IsWindowVisible(hwnd)
            || IsIconic(hwnd) || IsHungAppWindow(hwnd) || !GetWindowRect(hwnd,out window)
            || !GetClientRect(hwnd,out client) || !ClientToScreen(hwnd,ref origin))
            throw new InvalidOperationException("The selected demo window is unavailable.");
        Rectangle r = new Rectangle(origin,client.Bounds.Size);
        if (!window.Bounds.Contains(r) || r.Width<200 || r.Height<200 || r.Width>6144 || r.Height>4096)
            throw new InvalidOperationException("Invalid demo client bounds.");
        return r;
    }
    static bool Isolated(IntPtr hwnd, Rectangle client) {
        if (!Interactive() || GetForegroundWindow()!=hwnd || client.Left<0 || client.Top<0
            || client.Right>GetSystemMetrics(0) || client.Bottom>GetSystemMetrics(1)
            || client.Size==new Size(GetSystemMetrics(0),GetSystemMetrics(1))) return false;
        int guard=0;
        for (IntPtr other=GetWindow(hwnd,3); other!=IntPtr.Zero; other=GetWindow(other,3)) {
            if (++guard>512) return false; // GW_HWNDPREV, never read another window's pixels.
            RECT r;
            if (IsWindowVisible(other) && !IsIconic(other)
                && (!GetWindowRect(other,out r) || r.Bounds.IntersectsWith(client))) return false;
        }
        return true;
    }
    // Count sharp horizontal contrast changes inside the body, excluding the window
    // chrome, scrollbars and edges. A non-blank title bar alone must not pass.
    static int Edges(Bitmap image, Rectangle body) {
        body.Intersect(new Rectangle(Point.Empty,image.Size));
        body.Inflate(-10,-5);
        if (body.Width<40 || body.Height<10) return 0;
        int edges=0, rows=0;
        for (int y=body.Top; y<body.Bottom; y+=3) {
            int previous=-1, changes=0;
            for (int x=body.Left; x<body.Right; x+=2) {
                Color c=image.GetPixel(x,y);
                int luma=(c.R*3+c.G*6+c.B)/10;
                if (previous>=0 && Math.Abs(luma-previous)>=40) changes++;
                previous=luma;
            }
            if (changes>=4) { edges+=changes; rows++; }
        }
        return rows>=3 ? edges : 0;
    }
    public static int[] Save(IntPtr hwnd,int pid,Rectangle body,string path,bool fallback) {
        DwmFlush();
        Rectangle client=Client(hwnd,pid);
        Rectangle area=client;
        if (fallback) {
            if (!Isolated(hwnd,client)) throw new InvalidOperationException("No unoccluded isolated demo surface. Capture refused.");
            // Exclude rounded corners. Read only the interior of this client area.
            area.Inflate(-12,-12);
        }
        using (Bitmap image=new Bitmap(area.Width,area.Height,PixelFormat.Format32bppRgb)) {
            using (Graphics g=Graphics.FromImage(image)) {
                if (fallback) {
                    g.CopyFromScreen(area.Location,Point.Empty,area.Size,CopyPixelOperation.SourceCopy);
                } else {
                    IntPtr hdc=g.GetHdc();
                    try {
                        if (!PrintWindow(hwnd,hdc,3)) return null; // PW_CLIENTONLY | PW_RENDERFULLCONTENT
                    } finally { g.ReleaseHdc(hdc); }
                }
            }
            if (client!=Client(hwnd,pid) || (fallback && !Isolated(hwnd,client)))
                throw new InvalidOperationException("Demo moved or lost isolation during capture.");
            body.Offset(-area.X,-area.Y);
            int edges=Edges(image,body);
            if (edges<30) return null;
            body.Intersect(new Rectangle(Point.Empty,image.Size));
            long sum=0;
            int samples=0;
            for(int y=body.Top+4;y<body.Bottom;y+=13)
                for(int x=body.Left+4;x<body.Right;x+=13) {
                    Color c=image.GetPixel(x,y);
                    sum+=3*c.R+6*c.G+c.B;
                    samples++;
                }
            if(samples==0) return null;
            image.Save(path,ImageFormat.Png);
            return new int[]{image.Width,image.Height,edges,client.Width,client.Height,(int)(sum/(10*samples))};
        }
    }
}
'@
}

function Get-Sentinel($Root, [string] $Id, [int] $Owner) {
    $match = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::AutomationIdProperty, $Id)
    $node = $Root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $match)
    if ($null -eq $node) { return }
    $info = $node.Current
    if ($info.ProcessId -eq $Owner -and !$info.IsOffscreen -and !$info.BoundingRectangle.IsEmpty -and
        $info.BoundingRectangle.Width -gt 0 -and $info.BoundingRectangle.Height -gt 0) {
        return $node
    }
}

function Invoke-CaptureCase([int] $Number, [int] $Size, $Case) {
    $arguments = "--lang $($Case.language) --fixture $Number --width $Size"
    if ($Case.theme -eq 'dark') { $arguments += ' --dark' }
    $markers = $checks.PSObject.Properties["$Number"].Value
    $seen = @{}
    $info = [Diagnostics.ProcessStartInfo]::new($binary, $arguments)
    $info.UseShellExecute = $false
    $info.WorkingDirectory = [IO.Path]::GetDirectoryName($binary)
    $app = [Diagnostics.Process]::Start($info)
    try {
        # WinUI's custom TitleBar can replace the title of the top-level HWND.
        # Verify the subject inside the owned reader, never a transient frame caption.
        $prefix = "HTML $Number $([char]0x00b7) "
        $clock = [Diagnostics.Stopwatch]::StartNew()
        $body = $null
        $ready = $null
        $hwnd = [IntPtr]::Zero
        do {
            Start-Sleep -Milliseconds 180
            $app.Refresh()
            if ($app.HasExited) { throw "Demo exited ($($app.ExitCode)). Check Windows App Runtime 2.6.4 x64 and the demo CLI." }
            $hwnd = $app.MainWindowHandle
            if ($hwnd -eq [IntPtr]::Zero) { continue }
            try {
                $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
                $ready = Get-Sentinel $root 'HtmlReady' $app.Id
                $body = Get-Sentinel $root 'HtmlBody' $app.Id
                $Case.htmlReady = $null -ne $ready
                $Case.htmlBody = $null -ne $body
                if ($Case.htmlReady -and $Case.htmlBody -and $ready.Current.Name.StartsWith($prefix, [StringComparison]::Ordinal)) {
                    $Case.subjectMatched = $true
                    break
                }
            } catch [System.Windows.Automation.ElementNotAvailableException] { continue }
        } while ($clock.Elapsed.TotalSeconds -lt $TimeoutSeconds)
        if (!$Case.subjectMatched) { throw 'Fixture subject not found in the reader. Verify Windows App Runtime 2.6.4 x64, an unlocked desktop, and the HTML demo build.' }
        if (!$Case.htmlReady -or !$Case.htmlBody) { throw 'Visible UI Automation sentinels HtmlReady and HtmlBody were not both found.' }

        $sender = Get-Sentinel $root 'MessageFrom' $app.Id
        $expected = if ($Case.language -eq 'cs') { '^Od\s+' } else { '^From\s+' }
        if (!$sender -or $sender.Current.Name -notmatch $expected) { throw 'Incorrect sender header language.' }
        $imageWarning = Get-Sentinel $root 'ImageOnlyWarning' $app.Id
        if ($Number -eq 12) {
            $ending = if ($Case.language -eq 'cs') { "chyb$([char]0x11b)t." } else { 'may be missing.' }
            if (!$imageWarning -or !$imageWarning.Current.Name.EndsWith($ending)) { throw 'Image-only warning missing.' }
            $Case.imageWarning = $true
        } elseif ($imageWarning) { throw 'Unexpected image-only warning.' }
        if ($Number -eq 6) {
            $attachment = Get-Sentinel $root 'AttachmentName' $app.Id
            $details = Get-Sentinel $root 'AttachmentDetails' $app.Id
            $warning = Get-Sentinel $root 'AttachmentWarning' $app.Id
            if (!$attachment -or !$attachment.Current.Name.EndsWith('doklad[U+202E]fdp.exe') -or
                !$details -or !$details.Current.Name.EndsWith(".exe $([char]0x00b7) 1536 B") -or
                !$warning -or !$warning.Current.Name.Contains([char]0x00b7) -or
                $attachment.Current.Name.Contains([char]0x202e)) { throw 'Incorrect attachment metadata or warning.' }
            $Case.attachmentVerified = $true
        }
        if ($Number -in 5,6,8) {
            $tokens = @('HIDDEN','DISPLAY','VISIBILITY','WHITE','LINK','OPACITY','SMALL','CLIP','OUTSIDE','CLASS','PARENT','ALPHA','RGB','PAPER','CLEAR','INK','LAYER','TITLE','DEFINITION','ALT')
            $count = if ($Number -eq 5) { $tokens.Count } elseif ($Number -eq 6) { 3 } else { 1 }
            $panel = Get-Sentinel $root 'InspectionPanel' $app.Id
            if (!$panel -or !$panel.Current.Name.EndsWith("($count)")) { throw 'Unexpected hidden content count.' }
        }
        if ($Number -eq 5 -and $FullScroll) {
            $disclosure = $panel.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern)
            $disclosure.Expand()
            Start-Sleep -Milliseconds 550
            $filter = [System.Windows.Automation.PropertyCondition]::new(
                [System.Windows.Automation.AutomationElement]::AutomationIdProperty, 'InspectionFinding')
            $findings = $panel.FindAll([System.Windows.Automation.TreeScope]::Descendants, $filter)
            if ($findings.Count -ne $tokens.Count) { throw 'Missing inspection entries.' }
            $expectedPrefix = if ($Case.language -eq 'cs') { 'Upozorn' } else { 'Warning' }
            foreach ($token in $tokens) {
                $matchesForToken = @($findings | Where-Object {
                    $_.Current.ProcessId -eq $app.Id -and $_.Current.Name.StartsWith($expectedPrefix) -and
                    $_.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.IsReadOnly -and
                    $_.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value.EndsWith("SKRYTO_$token")
                })
                if ($matchesForToken.Count -ne 1) { throw "Missing or duplicate hidden sample $token." }
            }
            $Case.findings = $findings.Count
            $disclosure.Collapse()
            Start-Sleep -Milliseconds 450
        }
        $Case.dpi = [DemoCapture]::GetDpiForWindow($hwnd)
        if (!$Case.dpi) { throw 'Cannot determine window DPI.' }
        $scale = $Case.dpi / 96.0
        if ($Number -eq 12) {
            $offsets = @()
            foreach ($phase in 0,1,2) {
                $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
                $toggle = Get-Sentinel $root 'ImageLayout' $app.Id
                $body = Get-Sentinel $root 'HtmlBody' $app.Id
                $ready = Get-Sentinel $root 'HtmlReady' $app.Id
                if (!$toggle -or !$body -or !$ready -or !(Get-Sentinel $root 'ImageOnlyWarning' $app.Id)) { throw 'Missing image controls.' }
                $label = if ($Case.language -eq 'cs') {
                    if ($phase -eq 1) { 'Zachovat' } else { 'Zmen' }
                } else {
                    if ($phase -eq 1) { 'Reserve' } else { 'Compact' }
                }
                if (!$toggle.Current.Name.StartsWith($label)) { throw 'Image layout command mismatch.' }
                $first = Get-Sentinel $body 'HtmlNotice' $app.Id
                if (!$first -or !$first.Current.Name.Contains($markers[0])) { throw 'First image label missing.' }
                $offsets += [Math]::Round(($first.Current.BoundingRectangle.Top - $toggle.Current.BoundingRectangle.Bottom)/$scale,1)
                if ($phase -lt 2) {
                    $toggle.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
                    Start-Sleep -Milliseconds 650
                }
            }
            $Case.imageOffsets = $offsets
            # The first illustration is a 600 x 682 portrait. A fixed 320 DIP
            # cap puts its label too high at both standard test widths.
            if ($Size -in 465,1024 -and $offsets[0] - $offsets[1] -lt 160) {
                throw 'Portrait cover failed to reserve its scaled height.'
            }
            if ($offsets[0] - $offsets[1] -lt 45 -or [Math]::Abs($offsets[0] - $offsets[2]) -gt 2) {
                throw 'Compact mode did not reduce and restore image space.'
            }
        }
        $scroll = $null
        if ($FullScroll) {
            [void]$body.TryGetCurrentPattern([System.Windows.Automation.ScrollPattern]::Pattern, [ref]$scroll)
        }
        if ($FullScroll -and !$scroll) { throw 'No scroll pattern on reader.' }
        $page = 1
        $lastPosition = -1.0
        do {
            Start-Sleep -Milliseconds 500
            $app.Refresh()
            if ($app.HasExited -or $app.MainWindowHandle -ne $hwnd -or
                $body.Current.ProcessId -ne $app.Id -or !$ready.Current.Name.StartsWith($prefix, [StringComparison]::Ordinal)) {
                throw 'The expected demo window changed.'
            }
            $position = 0.0
            if ($scroll -and $scroll.Current.VerticallyScrollable) {
                $position = $scroll.Current.VerticalScrollPercent
                if ($position -le $lastPosition) { throw 'Scrolling did not advance.' }
            }
            $rect = $body.Current.BoundingRectangle
            # Verify actual rendered paragraphs, excluding subject, preview and message list.
            $contentId = if ($Number -eq 12) { 'HtmlNotice' } else { 'HtmlParagraph' }
            $cond = [System.Windows.Automation.PropertyCondition]::new(
                [System.Windows.Automation.AutomationElement]::AutomationIdProperty, $contentId)
            $paragraphs = $body.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond)
            if ($Number -eq 5) {
                $notices = [System.Windows.Automation.PropertyCondition]::new(
                    [System.Windows.Automation.AutomationElement]::AutomationIdProperty, 'HtmlNotice')
                foreach ($notice in $body.FindAll([System.Windows.Automation.TreeScope]::Descendants, $notices)) {
                    if ($notice.Current.Name.Contains('SKRYTO_')) { throw 'Hidden content reached an embedded label.' }
                    if ($notice.Current.Name.Contains('Popisek n') -and !$notice.Current.IsOffscreen -and
                        $notice.Current.BoundingRectangle.IntersectsWith($rect)) { $seen['svg-label'] = $true }
                }
            }
            if ($Number -eq 9) {
                foreach ($id in 'HtmlNotice','HtmlLinkTarget','HtmlLinkUnicode','LinkMismatch') {
                    $filter = [System.Windows.Automation.PropertyCondition]::new(
                        [System.Windows.Automation.AutomationElement]::AutomationIdProperty, $id)
                    foreach ($node in $body.FindAll([System.Windows.Automation.TreeScope]::Descendants, $filter)) {
                        $item = $node.Current
                        if ($item.IsOffscreen -or !$item.BoundingRectangle.IntersectsWith($rect) -or $item.ProcessId -ne $app.Id) { continue }
                        if ($id -eq 'LinkMismatch') {
                            $warningPrefix = if ($Case.language -eq 'cs') { 'Popisek ' } else { 'The label shows ' }
                            if ($item.Name.StartsWith($warningPrefix) -and $item.Name.EndsWith(' label.example')) { $Case.mismatch = $true }
                        }
                        if ($id -eq 'HtmlLinkTarget' -and $item.Name.EndsWith('destination.example')) { $Case.target = $true }
                        if ($id -eq 'HtmlLinkTarget' -and $item.Name.EndsWith(' xn--bcher-kva.example')) { $Case.asciiHost = $true }
                        if ($id -eq 'HtmlLinkUnicode' -and $item.Name.EndsWith((' b' + [char]0xfc + 'cher.example'))) { $Case.unicodeHost = $true }
                        if ($id -eq 'HtmlLinkTarget' -and $item.Name.EndsWith(' login.microsoft.com.example.org')) {
                            $pattern = $node.GetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern)
                            $line = $pattern.DocumentRange.GetText(-1)
                            $weights = foreach ($part in 'microsoft','example.org') {
                                $pos = $line.IndexOf($part)
                                if ($pos -lt 0) { throw 'Missing domain segment.' }
                                $range = $pattern.DocumentRange.Clone()
                                $ep = [System.Windows.Automation.Text.TextPatternRangeEndpoint]
                                $unit = [System.Windows.Automation.Text.TextUnit]::Character
                                [void]$range.MoveEndpointByUnit($ep::Start,$unit,($pos + 2))
                                $range.MoveEndpointByRange($ep::End,$range,$ep::Start)
                                [void]$range.MoveEndpointByUnit($ep::End,$unit,1)
                                [int]$range.GetAttributeValue([System.Windows.Automation.TextPattern]::FontWeightAttribute)
                            }
                            if ($weights[0] -ge $weights[1]) { throw 'Registrable domain is not emphasized.' }
                            $Case.domainWeights = @($weights)
                        }
                        if ($id -eq 'HtmlNotice') {
                            $form = if ($Case.language -eq 'cs') { 'Formul' } else { 'Form disabled' }
                            $button = if ($Case.language -eq 'cs') { 'Neaktivn' } else { 'Disabled button' }
                            if ($item.Name.StartsWith($form)) { $Case.form = $true }
                            if ($item.Name.StartsWith($button) -and $item.Name.EndsWith('POTVRDIT-TEST')) {
                                if ($item.ControlType -ne [System.Windows.Automation.ControlType]::Text) {
                                    throw 'Expected an inert button caption.'
                                }
                                $Case.button = $true
                            }
                        }
                    }
                }
            }
            $tops = @{}
            $footer = @{}
            foreach ($paragraph in $paragraphs) {
                $meta = $paragraph.Current
                $box = $meta.BoundingRectangle
                if ($meta.IsOffscreen -or $box.IsEmpty -or $box.Width -le 0 -or $box.Height -le 0 -or
                    !$box.IntersectsWith($rect) -or $meta.ProcessId -ne $app.Id) { continue }
                if ($Number -eq 2 -and $box.Top -gt $rect.Top -and $box.Bottom -lt $rect.Bottom) {
                    $value = $meta.Name
                    $money = $value -match '^\d[\d\u00a0]*,\d\d( K\u010d)?$'
                    if ($money -or $value -in 'Cena za kus', "Tisk bro$([char]0x17e)ury") {
                        $pattern = $paragraph.GetCurrentPattern([Windows.Automation.TextPattern]::Pattern)
                        $lines = @($pattern.DocumentRange.GetBoundingRectangles() | Where-Object Width -gt 0)
                        if ($lines.Count -ne 1 -or $lines[0].Left -lt $rect.Left -or $lines[0].Right -gt $rect.Right) {
                            throw 'Invoice amount, currency or short label wrapped or clipped.'
                        }
                        $Case.invoiceEdges[$value] = [Math]::Round(($lines[0].Right-$rect.Left)/$scale,1)
                    }
                }
                if ($Number -eq 8 -and $box.Top -gt $rect.Top -and $box.Bottom -lt $rect.Bottom) {
                    # Compare the feature heading to the final three paragraphs.
                    foreach ($slot in 2,-3,-2,-1) {
                        if ($meta.Name -eq $markers[$slot]) {
                            $footer["$slot"] = $box
                            $Case.footerXs["$slot"] = [Math]::Round(($box.Left-$rect.Left)/$scale,1)
                        }
                    }
                }
                if ($Number -eq 8 -and $meta.Name -match '^(25 GB|2 TB) ') {
                    $Case.planXs[$Matches[1]] = [Math]::Round(($box.Left-$rect.Left)/$scale,1)
                }
                if ($Number -eq 8 -and $Size -ge 1024 -and $box.Top -gt $rect.Top -and $box.Bottom -lt $rect.Bottom) {
                    if ($meta.Name -match '^(Klub Start|Klub Studio|Vybrat Start|Vybrat Studio|39 K|99 K)') {
                        $tops[$Matches[1]] = ($box.Top - $rect.Top) / $scale
                    }
                }
                if ($Number -eq 5 -and $meta.Name.Contains('SKRYTO_')) { throw 'Hidden content reached the body.' }
                foreach ($marker in $markers) {
                    if ($meta.Name.Contains($marker)) { $seen[$marker] = $true }
                }
            }
            if ($footer.ContainsKey('-2') -and $footer.ContainsKey('-1')) {
                $gap = ($footer['-1'].Top - $footer['-2'].Bottom) / $scale
                $Case.footerGap = [Math]::Round($gap,1)
                if ($gap -lt -1 -or $gap -gt 3) { throw 'Fine print overlaps or has excessive spacing.' }
            }
            foreach ($pair in @('Vybrat Start','39 K'),@('Vybrat Studio','99 K')) {
                if ($tops.ContainsKey($pair[0]) -and $tops.ContainsKey($pair[1])) {
                    $step = $tops[$pair[1]] - $tops[$pair[0]]
                    $Case.actionSteps[$pair[0]] = [Math]::Round($step,1)
                    if ($step -lt 56 -or $step -gt 66) { throw 'Unexpected spacing between plan actions.' }
                }
            }
            foreach ($row in @('Klub Start','Klub Studio'),@('Vybrat Start','Vybrat Studio'),@('39 K','99 K')) {
                if ($tops.ContainsKey($row[0]) -and $tops.ContainsKey($row[1])) {
                    $delta = [Math]::Abs($tops[$row[0]] - $tops[$row[1]])
                    $Case.rowOffsets[$row[0]] = [Math]::Round($delta,1)
                    if ($delta -gt 2) { throw "Offers misaligned at $($row[0]) by $delta DIP." }
                }
            }
            $Case.observed = @($seen.Keys | Sort-Object)
            $Case.missing = @($markers | Where-Object { !$seen.ContainsKey($_) })
            $client = [DemoCapture]::Client($hwnd, $app.Id)
            $Case.viewports += [ordered]@{
                scrollPercent = $position
                clientWidthDip = [Math]::Round($client.Width/$scale, 1)
                clientHeightDip = [Math]::Round($client.Height/$scale, 1)
            }
            if ([Math]::Abs($client.Width/$scale-$Size) -gt 16 -or [Math]::Abs($client.Height/$scale-800) -gt 48) {
                throw 'Client dimensions differ from requested size.'
            }
            if (!$ContentOnly) {
                $region = [Drawing.Rectangle]::FromLTRB([int]$rect.Left,[int]$rect.Top,[int]$rect.Right,[int]$rect.Bottom)
                $name = "html-$Number-$Size"
                if ($AllVariants) { $name = "$($Case.language)-$($Case.theme)-$name" }
                if ($page -gt 1) { $name += "-p$page" }
                $name += '.png'
                $path = Join-Path $OutputDir $name
                $method = 'PrintWindow'
                $pixels = [DemoCapture]::Save($hwnd, $app.Id, $region, $path, $false)
                if (!$pixels) {
                    Start-Sleep -Milliseconds 600
                    $pixels = [DemoCapture]::Save($hwnd, $app.Id, $region, $path, $false)
                }
                if (!$pixels -and $IsolatedRunner) {
                    $method = 'IsolatedClientCrop'
                    $pixels = [DemoCapture]::Save($hwnd, $app.Id, $region, $path, $true)
                }
                if (!$pixels) {
                    $Case.blank = $true
                    throw 'Blank, low-contrast or unavailable window surface. Verify an unlocked interactive desktop with working DWM.'
                }
                $Case.pages += [ordered]@{
                    file = $name; method = $method; widthPx = $pixels[0]; heightPx = $pixels[1]
                    bodyEdges = $pixels[2]; bodyLuma = $pixels[5]; scrollPercent = $position
                    clientWidthDip = [Math]::Round($pixels[3]/$scale, 1)
                    clientHeightDip = [Math]::Round($pixels[4]/$scale, 1)
                }
                if (($Case.theme -eq 'dark' -and $pixels[5] -gt 120) -or ($Case.theme -eq 'light' -and $pixels[5] -lt 135)) {
                    throw 'Body brightness inconsistent with requested theme.'
                }
                if ([Math]::Abs($pixels[3]/$scale-$Size) -gt 16 -or [Math]::Abs($pixels[4]/$scale-800) -gt 48) {
                    throw 'Client dimensions differ from requested size. Check desktop resolution, DPI and minimum window constraints.'
                }
            }
            if (!$scroll -or !$scroll.Current.VerticallyScrollable -or $position -ge 99.95) { break }
            if ($page -ge 32) { throw 'Reached the 32-page safety limit before the end of the fixture.' }
            $view = $scroll.Current.VerticalViewSize
            if ($view -le 0 -or $view -ge 100) { throw 'UI Automation returned an invalid scroll viewport.' }
            $lastPosition = $position
            $next = [Math]::Min(100.0, $position + 75.0*$view/(100.0-$view))
            $scroll.SetScrollPercent([System.Windows.Automation.ScrollPattern]::NoScroll, $next)
            $page++
        } while ($true)
        if ($FullScroll -and $Number -eq 5 -and !$seen.ContainsKey('svg-label')) { throw 'Missing visible SVG label.' }
        if ($FullScroll -and $Number -eq 12) {
            foreach ($index in 0,1) {
                $review = Get-Sentinel $body "ReviewLink$index" $app.Id
                if (!$review -or !$review.Current.Name.EndsWith($markers[2*$index],[StringComparison]::Ordinal)) {
                    throw 'Missing or misplaced image description in link review.'
                }
            }
        }
        if ($FullScroll -and $Number -eq 9 -and !($Case.target -and $Case.mismatch -and $Case.asciiHost -and $Case.unicodeHost -and $Case.domainWeights.Count -eq 2 -and $Case.form -and $Case.button)) {
            throw 'Missing link target or disabled control notices.'
        }
        if ($FullScroll -and $Number -eq 2) {
            $edges = $Case.invoiceEdges
            if ($edges.Count -ne 9) { throw 'Invoice labels or amounts missing.' }
            $unit = @('32,00','8,00')
            $totals = @($edges.Keys | Where-Object { $_ -match ',\d\d' -and $_ -notin $unit })
            if ($totals.Count -ne 5) { throw 'Missing totals.' }
            foreach ($key in $totals) {
                if ([Math]::Abs($edges[$key]-$edges['400,00']) -gt 2) { throw 'Invoice totals misaligned.' }
            }
            if ([Math]::Abs($edges['32,00']-$edges['8,00']) -gt 2 -or $edges['32,00'] -ge $edges['400,00']) {
                throw 'Invoice unit prices misaligned.'
            }
        }
        if ($FullScroll -and $Number -eq 8) {
            if ($null -eq $Case.footerGap) { throw 'Fine print not visible together.' }
            if ($Size -ge 1024 -and $Case.actionSteps.Count -ne 2) { throw 'Missing plan action spacing.' }
            if ($Case.footerXs.Count -ne 4) { throw 'Missing visible footer or feature heading.' }
            foreach ($slot in '-3','-2','-1') {
                if ([Math]::Abs($Case.footerXs[$slot]-$Case.footerXs['2']) -gt 2) { throw 'Incorrect footer margin.' }
            }
            if ($Size -ge 1024 -and $Case.rowOffsets.Count -ne 3) { throw 'Missing aligned price, action or monthly link.' }
            $dx = $Case.planXs['2 TB'] - $Case.planXs['25 GB']
            if ($Case.planXs.Count -ne 2 -or ($Size -eq 465 -and [Math]::Abs($dx) -gt 30) -or ($Size -ge 1024 -and $dx -lt 140)) {
                throw 'Incorrect plan arrangement.'
            }
        }
        if ($FullScroll -and $Case.missing.Count) {
            throw "Visible paragraphs missing in UI Automation: $($Case.missing -join ', ')"
        }
    } finally {
        try {
            if (!$app.HasExited) {
                [void]$app.CloseMainWindow()
                if (!$app.WaitForExit(1500) -and !$app.HasExited) { $app.Kill(); [void]$app.WaitForExit(3000) }
            }
        } finally { $app.Dispose() }
    }
}

$previousDpi = [IntPtr]::Zero
try {
    Initialize-Capture
    $checks = Get-Content -Raw -Encoding UTF8 (Join-Path $PSScriptRoot 'html-checkpoints.json') | ConvertFrom-Json
    if (!$ContentOnly -and ![DemoCapture]::Interactive()) { throw 'No accessible input desktop. Unlock the session before capture.' }
    $binary = (Get-Item -LiteralPath $Exe -ErrorAction Stop).FullName
    if ([IO.Path]::GetFileName($binary) -ne 'petr-mail.exe') { throw 'Only petr-mail.exe with packaged HTML fixtures is accepted.' }
    $previousDpi = [DemoCapture]::SetThreadDpiAwarenessContext([IntPtr](-4))
    if ($previousDpi -eq [IntPtr]::Zero) { throw 'Could not enable per-monitor DPI awareness.' }
    foreach ($locale in $languages) {
    foreach ($palette in $themes) {
    foreach ($number in $Fixture) {
        $mode = $palette
        if ($palette -eq 'auto') { $mode = if ($number -eq 7) { 'dark' } else { 'light' } }
        foreach ($size in $Width) {
            $case = [ordered]@{
                language = $locale; theme = $mode; planXs = @{}; rowOffsets = @{}; footerXs = @{}; footerGap = $null; actionSteps = @{}
                imageWarning = $false; imageOffsets = @(); findings = 0; attachmentVerified = $false
                target = $false; mismatch = $false; asciiHost = $false; unicodeHost = $false; domainWeights = @(); form = $false; button = $false
                fixture = $number; width = $size; height = 800; dpi = $null; ok = $false
                invoiceEdges = @{}
                subjectMatched = $false; htmlReady = $false; htmlBody = $false
                blank = $false; pages = @(); viewports = @(); error = $null; observed = @(); missing = @()
            }
            try {
                Invoke-CaptureCase $number $size $case
                $case.ok = $true
                Write-Host "$locale $mode HTML $number x $size - $($case.viewports.Count) viewport(s), $($case.pages.Count) capture(s)"
            } catch {
                $case.error = $_.Exception.Message
                Write-Warning "$locale $mode HTML $number x $size - $($case.error)"
            }
            $report.cases += $case
            Write-Report
        }
    }
    }
    }
    $report.ok = $report.cases.Count -eq $report.requested -and !($report.cases | Where-Object { !$_.ok })
    if (!$report.ok) { throw "One or more HTML fixture checks failed. See $reportName." }
} catch {
    $report.error = $_.Exception.Message
    throw
} finally {
    if ($previousDpi -ne [IntPtr]::Zero) { [void][DemoCapture]::SetThreadDpiAwarenessContext($previousDpi) }
    Write-Report
}
