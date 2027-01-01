# Captures one window, not the screen, so nothing else on the desktop can end
# up in the picture. Dot-sourced by the screenshot scripts.
Add-Type -AssemblyName System.Drawing
if (-not ('FamilyShot' -as [type])) {
    Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class FamilyShot {
  public delegate bool Each(IntPtr h, IntPtr l);
  public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern bool EnumWindows(Each cb, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int a, out RECT r, int n);
  public static IntPtr Find(uint pid, string cls) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p);
      if (p != pid) return true;
      var s = new StringBuilder(64); GetClassName(h, s, 64);
      if (s.ToString() != cls) return true;
      found = h; return false;
    }, IntPtr.Zero);
    return found;
  }
}
"@
}
[FamilyShot]::SetProcessDPIAware() | Out-Null

# Save a process's window as a PNG, without the invisible frame round it.
function Save-AppWindow([System.Diagnostics.Process]$Process, [string]$Out) {
    $hwnd = [FamilyShot]::Find([uint32]$Process.Id, 'Zed::Window')
    if ($hwnd -eq [IntPtr]::Zero) { throw "the app has no window" }
    $w = New-Object FamilyShot+RECT
    $f = New-Object FamilyShot+RECT
    [FamilyShot]::GetWindowRect($hwnd, [ref]$w) | Out-Null
    # 9 = DWMWA_EXTENDED_FRAME_BOUNDS: the part you can see.
    if ([FamilyShot]::DwmGetWindowAttribute($hwnd, 9, [ref]$f, 16) -ne 0) { $f = $w }
    # No alpha: with it, GDI+ leaves pixels of one dark colour see-through.
    $bmp = New-Object System.Drawing.Bitmap ($w.R - $w.L), ($w.B - $w.T), ([System.Drawing.Imaging.PixelFormat]::Format24bppRgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $dc = $g.GetHdc()
    # 2 = PW_RENDERFULLCONTENT: what the GPU drew, not an empty frame.
    [FamilyShot]::PrintWindow($hwnd, $dc, 2) | Out-Null
    $g.ReleaseHdc($dc); $g.Dispose()
    $seen = New-Object System.Drawing.Rectangle ($f.L - $w.L), ($f.T - $w.T), ($f.R - $f.L), ($f.B - $f.T)
    $cut = $bmp.Clone($seen, $bmp.PixelFormat); $bmp.Dispose()
    $cut.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
    "wrote $Out ($($cut.Width) x $($cut.Height))"
    $cut.Dispose()
}
