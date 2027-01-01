# Opens the demo and uses it like a person: click, type, drag, maximise, close.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public struct Box { public int L, T, R, B; }
public struct Dot { public int X, Y; }
public static class Win {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr w, out Box b);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr w, ref Dot d);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, int d, UIntPtr e);
}
'@
[void][Win]::SetProcessDPIAware()
[void](New-Item -ItemType Directory -Force shots)

function Shot($name) {
    $s = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $b = [System.Drawing.Bitmap]::new($s.Width, $s.Height)
    $g = [System.Drawing.Graphics]::FromImage($b)
    $g.CopyFromScreen(0, 0, 0, 0, $b.Size)
    $b.Save("$PWD/shots/$name.png")
    $g.Dispose(); $b.Dispose()
}
function Place {
    $c = [Box]::new(); $d = [Dot]::new()
    [void][Win]::GetClientRect($w, [ref]$c)
    [void][Win]::ClientToScreen($w, [ref]$d)
    [pscustomobject]@{ X = $d.X; Y = $d.Y; W = $c.R; H = $c.B }
}
function Go($x, $y) { $p = Place; [void][Win]::SetCursorPos($p.X + $x, $p.Y + $y); Start-Sleep -Milliseconds 120 }
function Button($f) { [Win]::mouse_event($f, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 80 }
function Click($x, $y) { Go $x $y; Button 2; Button 4 }
# The pixels of a part of the window, to see whether they change.
function Part($x, $y, $wide, $high) {
    $p = Place
    $b = [System.Drawing.Bitmap]::new($wide, $high)
    $g = [System.Drawing.Graphics]::FromImage($b)
    $g.CopyFromScreen($p.X + $x, $p.Y + $y, 0, 0, $b.Size)
    $m = [System.IO.MemoryStream]::new()
    $b.Save($m, [System.Drawing.Imaging.ImageFormat]::Bmp)
    $g.Dispose(); $b.Dispose()
    [Convert]::ToBase64String($m.ToArray())
}
function Check($ok, $what) { if (-not $ok) { Shot 'failed'; throw "failed: $what" }; Write-Host "ok: $what" }

$demo = Start-Process target/release/examples/demo.exe -PassThru
[void]$demo.Handle
for ($i = 0; $i -lt 40 -and $demo.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 250; $demo.Refresh() }
$w = $demo.MainWindowHandle
Check ($w -ne 0) 'the window opens'
[void][Win]::SetForegroundWindow($w)
Start-Sleep 2
$a = Place
Write-Host "place $a"
Check ($a.W -ge 700 -and $a.H -ge 500) 'it has its size'
Shot '1-open'

Click 700 225
Click 300 498
[System.Windows.Forms.SendKeys]::SendWait('^a')
[System.Windows.Forms.SendKeys]::SendWait('halo dunia')
[System.Windows.Forms.SendKeys]::SendWait('^a')
[System.Windows.Forms.SendKeys]::SendWait('^c')
Start-Sleep 1
Shot '2-typed'
Check ((Get-Clipboard) -eq 'halo dunia') 'typing and copying'

# The page "Kirim": a second line of text, and the menu of a file.
Click 230 22
Click 300 190
foreach ($k in '^a', 'satu', '{ENTER}', 'dua', '^a', '^c') { [System.Windows.Forms.SendKeys]::SendWait($k) }
Start-Sleep 1
Check (((Get-Clipboard) -join '|') -eq 'satu|dua') 'a second line of text'
# Below is no room for the menu, so it opens above the pointer.
Click 300 434
Start-Sleep -Milliseconds 300
$before = Part 310 340 140 50
Button 8; Button 16
Start-Sleep -Milliseconds 300
Shot '2-menu'
Check ((Part 310 340 140 50) -ne $before) 'a right click opens a menu'
[System.Windows.Forms.SendKeys]::SendWait('{ESC}')
Start-Sleep -Milliseconds 300
Check ((Part 310 340 140 50) -eq $before) 'Escape closes it'
Click 493 22

Go 150 20
Button 2
$at = [System.Windows.Forms.Cursor]::Position
for ($i = 1; $i -le 10; $i++) { [void][Win]::SetCursorPos($at.X + 6 * $i, $at.Y + 4 * $i); Start-Sleep -Milliseconds 40 }
Button 4
Start-Sleep 1
$b = Place
Write-Host "place $b"
Check ($b.X -ne $a.X -and $b.W -eq $a.W) 'dragging by the title bar'

Go 150 20
[Win]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [Win]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
[Win]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [Win]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
Start-Sleep 1
$c = Place
Write-Host "place $c"
Shot '3-maximised'
Check ($c.W -gt $b.W) 'a double click maximises'

$cpu = $demo.TotalProcessorTime
Start-Sleep 5
$demo.Refresh()
$used = ($demo.TotalProcessorTime - $cpu).TotalMilliseconds
Write-Host "at rest: $used ms of CPU in 5 s, $([int]($demo.WorkingSet64 / 1MB)) MB"
Check ($used -lt 250) 'it rests'

# Closing while the pretended transfer runs has to ask first.
Click 300 498
foreach ($k in '{TAB}', '{TAB}', '{ENTER}') { [System.Windows.Forms.SendKeys]::SendWait($k) }
Start-Sleep 1
[System.Windows.Forms.SendKeys]::SendWait('%{F4}')
Start-Sleep 1
Shot '4-question'
Check (-not $demo.HasExited) 'Alt+F4 asks while sending'
[System.Windows.Forms.SendKeys]::SendWait('{ESC}')
Click ($c.W - 23) 24
Start-Sleep -Milliseconds 300
Check (-not $demo.HasExited) 'the close button asks too'
foreach ($k in '+{TAB}', '{ENTER}') { [System.Windows.Forms.SendKeys]::SendWait($k) }
Check ($demo.WaitForExit(3000)) 'and then it closes'
Check ($demo.ExitCode -eq 0) 'it ends without an error'
