using System.Runtime.InteropServices;
using Microsoft.UI;
using Microsoft.UI.Windowing;

namespace Janus.Design;

/// <summary>How many of the screen's pixels make one of a page's, before there is a page to ask.</summary>
public static partial class Dpi
{
    public static double Of(AppWindow window) => GetDpiForWindow(Win32Interop.GetWindowFromWindowId(window.Id)) / 96.0;

    public static double Of(DisplayArea screen) => GetDpiForMonitor(Win32Interop.GetMonitorFromDisplayId(screen.DisplayId), 0, out var dpi, out _) == 0 ? dpi / 96.0 : 1;

    [LibraryImport("user32")]
    private static partial uint GetDpiForWindow(nint window);
    [LibraryImport("shcore")]
    private static partial int GetDpiForMonitor(nint screen, int kind, out uint x, out uint y);
}
