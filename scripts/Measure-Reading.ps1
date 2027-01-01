#Requires -Version 5.1
<#
.SYNOPSIS
  Sample native redraws while alternating between two preloaded HTML fixtures.
  Windows PowerShell 5.1 x64. No mailbox, clipboard or desktop capture.
  Optional -Keyboard requires an unlocked idle desktop and focuses fixture rows.
  UIA Invoke to PrintWindow is a diagnostic proxy, not input-to-display latency.
#>
param(
    [Parameter(Mandatory)][string]$Exe,
    [Parameter(Mandatory)][string]$OutputPath,
    [switch]$Keyboard,
    [ValidateRange(2,500)][int]$Count=50
)
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
if (Test-Path -LiteralPath $OutputPath) { throw 'Choose a new report file.' }
if ($PSVersionTable.PSEdition -ne 'Desktop' -or ![Environment]::Is64BitProcess) {throw 'Use Windows PowerShell 5.1 x64.'}
$binary=(Get-Item -LiteralPath $Exe).FullName
Add-Type -AssemblyName System.Windows.Forms
$machine=[ordered]@{
    sha256=(Get-FileHash -LiteralPath $binary).Hash
    windows=[Environment]::OSVersion.Version.ToString()
    cpu=@(Get-CimInstance Win32_Processor | ForEach-Object {$_.Name.Trim()})
    displays=@(Get-CimInstance Win32_VideoController|Select-Object Name,CurrentHorizontalResolution,CurrentVerticalResolution,CurrentRefreshRate)
    remote=[Windows.Forms.SystemInformation]::TerminalServerSession
}
Add-Type -AssemblyName WindowsBase,UIAutomationTypes,UIAutomationClient,System.Drawing
$refs=@('System.Drawing',[Windows.Automation.InvokePattern].Assembly.Location,[Windows.Automation.AutomationElementIdentifiers].Assembly.Location,[Windows.Rect].Assembly.Location)
Add-Type -ReferencedAssemblies $refs -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
public static class ReadingInput {
    public static System.Threading.Tasks.Task<double> Begin(System.Windows.Automation.InvokePattern action,System.Diagnostics.Stopwatch clock){
        return System.Threading.Tasks.Task.Factory.StartNew(delegate {
            action.Invoke();
            return clock.Elapsed.TotalMilliseconds;
        });
    }
}
public sealed class ReadingFrames : IDisposable {
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd,out uint pid);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hwnd,ref Point point);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr hwnd,IntPtr dc,uint flags);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr hwnd,out Rectangle rect);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);
    readonly IntPtr window;
    readonly int owner;
    readonly Bitmap image;
    readonly Rectangle bounds;
    readonly Point origin;
    readonly int[] pixels;
    int[] a,b;
    int[][] masks;
    public ReadingFrames(IntPtr hwnd,int pid) {
        window=hwnd; owner=pid;
        if(!GetClientRect(hwnd,out bounds)|| !ClientToScreen(hwnd,ref origin) ||
            bounds.Width<800 || bounds.Width>5000 || bounds.Height>4000) throw new Exception("Invalid window.");
        image=new Bitmap(bounds.Width,bounds.Height,PixelFormat.Format32bppRgb);
        pixels=new int[bounds.Width*bounds.Height];
    }
    public void Dispose(){image.Dispose();}
    public void Capture(){
        uint pid;
        Rectangle area;
        Point start=new Point();
        if(GetWindowThreadProcessId(window,out pid)==0||pid!=owner||
            !GetClientRect(window,out area)||area!=bounds||!ClientToScreen(window,ref start)||start!=origin)
            throw new Exception("Window owner or geometry changed.");
        using(Graphics g=Graphics.FromImage(image)){
            IntPtr dc=g.GetHdc();
            try{if(!PrintWindow(window,dc,3)) throw new Exception("PrintWindow failed.");}
            finally{g.ReleaseHdc(dc);}
        }
        var data=image.LockBits(bounds,ImageLockMode.ReadOnly,image.PixelFormat);
        try{Marshal.Copy(data.Scan0,pixels,0,pixels.Length);}
        finally{image.UnlockBits(data);}
    }
    public void Remember(bool first){
        Capture();
        if(first) a=(int[])pixels.Clone(); else b=(int[])pixels.Clone();
    }
    static int Distance(int x,int y){
        return Math.Max(Math.Abs((x&255)-(y&255)),Math.Max(Math.Abs(((x>>8)&255)-((y>>8)&255)),Math.Abs(((x>>16)&255)-((y>>16)&255))));
    }
    public int[] Prepare(Rectangle[] regions){
        masks=new int[regions.Length][];
        int[] counts=new int[regions.Length];
        for(int i=0;i<regions.Length;i++){
            Rectangle r=regions[i]; r.Offset(-origin.X,-origin.Y);
            if(!bounds.Contains(r)) throw new Exception("Region outside client area.");
            var points=new System.Collections.Generic.List<int>();
            for(int y=r.Top;y<r.Bottom;y++) for(int x=r.Left;x<r.Right;x++){
                int p=y*bounds.Width+x;
                // Invariant high-contrast edges outside the selection identify
                // blank list/toolbar frames even when the background is unchanged.
                if(i>=4) {
                    if(x>0 && Distance(a[p],b[p])<10 && Distance(a[p],a[p-1])>=80) points.Add(p);
                } else if(Distance(a[p],b[p])>=60) points.Add(p);
            }
            masks[i]=points.ToArray();counts[i]=points.Count;
        }
        return counts;
    }
    public int[] Match(bool first){
        Capture();
        return Compare(first);
    }
    public int[] Compare(bool first){
        int[] target=first?a:b;
        int[] result=new int[masks.Length];
        for(int i=0;i<masks.Length;i++){
            int matches=0;
            foreach(int p in masks[i]) if(Distance(pixels[p],target[p])<30) matches++;
            result[i]=100*matches/Math.Max(1,masks[i].Length);
        }
        return result;
    }
}
'@
function Find-ReadingControl([string]$Id) {
    $condition = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::AutomationIdProperty,$Id)
    $node = $root.FindFirst([Windows.Automation.TreeScope]::Descendants,$condition)
    if (!$node -or $node.Current.ProcessId -ne $app.Id -or $node.Current.IsOffscreen) {throw "Missing visible control $Id"}
    return $node
}
function Select-ReadingRow([int]$Index) {
    $node = Find-ReadingControl "PilotMessage$Index"
    $node.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
}
function Get-ReadingStats([double[]]$Values,[int]$Limit=0) {
    $sorted=@($Values|Sort-Object)
    $p95=$sorted[[Math]::Ceiling($sorted.Count*0.95)-1]
    $middle=($sorted[[Math]::Floor(($sorted.Count-1)/2)]+$sorted[[Math]::Floor($sorted.Count/2)])/2
    [ordered]@{count=$sorted.Count;medianMs=[Math]::Round($middle,2);p95Ms=[Math]::Round($p95,2);maxMs=[Math]::Round($sorted[-1],2)
        comparison=if(!$Limit){'overhead'}elseif($p95 -le $Limit){"sampled p95 <= $Limit ms"}else{"sampled p95 > $Limit ms"}}
}
$frames=$null
$app=Start-Process -FilePath $binary -ArgumentList '--fixture 1 --width 1280 --lang cs' -PassThru
try {
    $timer=[Diagnostics.Stopwatch]::StartNew()
    do {
        Start-Sleep -Milliseconds 200
        $app.Refresh()
        if ($app.HasExited -or $timer.Elapsed.TotalSeconds -gt 20) {throw 'Fixture startup failed.'}
    } while ($app.MainWindowHandle -eq [IntPtr]::Zero)
    Start-Sleep -Milliseconds 1400
    $root=[Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
    $frames=[ReadingFrames]::new($app.MainWindowHandle,$app.Id)
    $machine.dpi=[ReadingFrames]::GetDpiForWindow($app.MainWindowHandle)
    foreach($i in 4,3,4,3){
        Select-ReadingRow $i
        Start-Sleep -Milliseconds 450
        if (!(Find-ReadingControl HtmlReady).Current.Name.StartsWith("HTML $($i-2) ")) {throw 'Unexpected selection during warm-up.'}
        $frames.Remember($i -eq 3)
    }
    $body=(Find-ReadingControl HtmlBody).Current.BoundingRectangle
    $list=Find-ReadingControl Messages
    $identity=$list.GetRuntimeId() -join '.'
    $r3=(Find-ReadingControl PilotMessage3).Current.BoundingRectangle
    $r4=(Find-ReadingControl PilotMessage4).Current.BoundingRectangle
    $area=$list.Current.BoundingRectangle
    $regions=[Drawing.Rectangle[]]@(
        [Drawing.Rectangle]::new($r3.Left-5,$r3.Top+6,10,$r3.Height-12)
        [Drawing.Rectangle]::new($r4.Left-5,$r4.Top+6,10,$r4.Height-12)
        [Drawing.Rectangle]::new($body.Left+20,$body.Top+10,$body.Width-40,$body.Height*0.15)
        [Drawing.Rectangle]::new($body.Left+20,$body.Top+$body.Height*0.45,$body.Width-40,$body.Height*0.50)
        [Drawing.Rectangle]::new($area.Left+10,$area.Top+10,$area.Width-30,$r3.Top-$area.Top-20)
        [Drawing.Rectangle]::new($area.Left+10,$area.Top-60,$area.Width-30,55)
    )
    $counts=$frames.Prepare($regions)
    Write-Host "Calibration pixels $counts"
    if ($counts[0] -lt 30 -or $counts[1] -lt 30 -or $counts[2] -lt 100 -or $counts[3] -lt 500 -or
        $counts[4] -lt 100 -or $counts[5] -lt 30) { throw 'No distinct content or stable reference.' }
    $baseline=foreach($n in 1..20) {
        $timer.Restart()
        $check=$frames.Match($true)
        $timer.Elapsed.TotalMilliseconds
        if (($check|Measure-Object -Minimum).Minimum -lt 95) {throw 'Unstable reference frame.'}
    }
    if ($Keyboard) { [void][ReadingFrames]::SetForegroundWindow($app.MainWindowHandle) }
    $samples=foreach($n in 1..$Count){
        $index=3+($n%2)
        $row=Find-ReadingControl "PilotMessage$index"
        if ($Keyboard) {
            if ([ReadingFrames]::GetForegroundWindow() -ne $app.MainWindowHandle) {throw 'Fixture not in foreground.'}
            $row.SetFocus()
            Start-Sleep -Milliseconds 180
            $focus=[Windows.Automation.AutomationElement]::FocusedElement
            if ($app.HasExited -or !$focus -or $focus.Current.ProcessId -ne $app.Id -or
                $focus.Current.AutomationId -cne "PilotMessage$index" -or
                [ReadingFrames]::GetForegroundWindow() -ne $app.MainWindowHandle) {throw 'Wrong focus owner.'}
        } else {
            $pattern=$row.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern)
        }
        $first=$null
        $calls=0
        $trace=[Collections.Generic.List[object]]::new()
        $timer.Restart()
        # Sample while the automation provider is still processing Invoke.
        if ($Keyboard) {
            if ([ReadingFrames]::GetForegroundWindow() -ne $app.MainWindowHandle) {throw 'Lost foreground.'}
            [Windows.Forms.SendKeys]::SendWait('{ENTER}')
            $invoked=$timer.Elapsed.TotalMilliseconds
        } else {
            $pending=[ReadingInput]::Begin($pattern,$timer)
        }
        do {
            $start=$timer.Elapsed.TotalMilliseconds
            $scores=$frames.Match($index -eq 3)
            $ms=$timer.Elapsed.TotalMilliseconds
            $previous=$frames.Compare($index -ne 3)
            $trace.Add([ordered]@{startMs=$start;endMs=$ms;matchPercent=$scores;previousPercent=$previous})
            $calls++
            if ($null -eq $first -and ($scores[0] -ge 90 -or $scores[1] -ge 90 -or $scores[2] -ge 90)) {$first=$ms}
            if ($ms -gt 3000) {throw "Frame timeout at $n, scores $scores"}
        } while ($scores[0] -lt 95 -or $scores[1] -lt 95 -or $scores[2] -lt 95 -or $scores[3] -lt 95)
        if (!$Keyboard) {
            if (!$pending.Wait(5000)) {throw 'Automation invocation did not return.'}
            $invoked=$pending.Result
        }
        if (!(Find-ReadingControl HtmlReady).Current.Name.StartsWith("HTML $($index-2) ")) {throw 'Wrong message.'}
        if (((Find-ReadingControl Messages).GetRuntimeId() -join '.') -ne $identity) {throw 'List replaced.'}
        [pscustomobject]@{trial=$n;fixture=$index-2;invokeMs=$invoked;firstMs=$first;bodyMs=$ms;captures=$calls;trace=$trace.ToArray()}
        Start-Sleep -Milliseconds 110
    }
    $rapid=@((Find-ReadingControl PilotMessage3),(Find-ReadingControl PilotMessage4)) | ForEach-Object {
        $_.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern)
    }
    $burst=[Diagnostics.Stopwatch]::StartNew()
    foreach($n in 1..21){ $rapid[($Count+$n)%2].Invoke() }
    $burst.Stop()
    Start-Sleep -Milliseconds 1000
    $last=($Count+21)%2
    $final=$frames.Match($last -eq 0)
    if (!(Find-ReadingControl HtmlReady).Current.Name.StartsWith("HTML $($last+1) ") -or
        ($final[0..3]|Measure-Object -Minimum).Minimum -lt 95) {throw 'Rapid selection ended on the wrong content.'}
    $unstable=@($samples.trace|Where-Object {$_.matchPercent[4] -lt 90 -or $_.matchPercent[5] -lt 90}).Count
    $unknown=@($samples.trace|Where-Object {
        ($_.matchPercent[2] -lt 90 -and $_.previousPercent[2] -lt 90) -or
        ($_.matchPercent[3] -lt 90 -and $_.previousPercent[3] -lt 90)
    }).Count
    $mixed=@($samples.trace|Where-Object {
        ($_.matchPercent[2] -ge 90 -and $_.previousPercent[3] -ge 90) -or
        ($_.previousPercent[2] -ge 90 -and $_.matchPercent[3] -ge 90)
    }).Count
    $report=[ordered]@{
        unrecognizedReaderFrames=$unknown
        mixedReaderFrames=$mixed
        method=if($Keyboard){'Enter on focused synthetic row to PrintWindow. Focus time excluded. Burst uses UIA.'}else{'Concurrent UIA Invoke and PrintWindow from dispatch, local preloaded HTML 1 and 2, 1280 DIP, cs. Not display presentation timing.'}
        invokeReturn=Get-ReadingStats $samples.invokeMs
        readyBeforeReturn=@($samples|Where-Object {$_.bodyMs -lt $_.invokeMs}).Count
        environment=$machine
        regions='selection 1, selection 2, title, lower reader, invariant list, invariant list toolbar'
        calibrationPixels=$counts
        capture=Get-ReadingStats $baseline
        samplingIntervals=Get-ReadingStats @($samples.trace|ForEach-Object {$_.endMs-$_.startMs})
        firstReaction=Get-ReadingStats $samples.firstMs 100
        ready=Get-ReadingStats $samples.bodyMs 250
        sampledFrames=@($samples.trace).Count
        unstableChromeFrames=$unstable
        burst=@{inputs=21;elapsedMs=$burst.Elapsed.TotalMilliseconds;finalFixture=$last+1;finalMatch=$final}
        samples=$samples
    }
    $report|ConvertTo-Json -Depth 9|Set-Content -LiteralPath $OutputPath -Encoding utf8
    Write-Host "Measured $Count transitions. Unstable list or toolbar samples: $unstable"
    if ($unstable) {throw 'List or toolbar changed. Inspect the trace.'}
    Write-Host "Reader unrecognized: $unknown, mixed: $mixed"
    if ($unknown -or $mixed) {throw 'Reader transition needs inspection.'}
} finally {
    if ($frames) {$frames.Dispose()}
    if (!$app.HasExited) { [void]$app.CloseMainWindow(); [void]$app.WaitForExit(8000) }
    $app.Dispose()
}
