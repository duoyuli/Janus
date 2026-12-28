using System.Runtime.InteropServices;
using Microsoft.UI.Xaml;

namespace Janus.Design;

/// <summary>Janus's picture for a window, which Windows shows in its title bar, among the open windows and over the taskbar. WinUI gives a window none, and Windows does not take the program's for it.</summary>
public static partial class WindowIcon
{
    public static void Give(Window window)
    {
        const uint setIcon = 0x80;
        const int small = 0, big = 1, smallSide = 49, bigSide = 11;
        var handle = WinRT.Interop.WindowNative.GetWindowHandle(window);
        var dpi = GetDpiForWindow(handle);
        foreach (var (which, side) in new[] { (small, GetSystemMetricsForDpi(smallSide, dpi)), (big, GetSystemMetricsForDpi(bigSide, dpi)) })
        {
            var picture = Picture(side);
            SendMessage(handle, setIcon, which, picture);
            window.Closed += (_, _) => DestroyIcon(picture);
        }
    }

    /// <summary>The program's own (`ApplicationIcon`), under the number the compiler gives it.</summary>
    private static nint Picture(int side)
    {
        const nint program = 32512;
        const uint icon = 1;
        return LoadImage(GetModuleHandle(0), program, icon, side, side, 0);
    }

    [LibraryImport("user32")]
    private static partial uint GetDpiForWindow(nint window);
    [LibraryImport("user32")]
    private static partial int GetSystemMetricsForDpi(int what, uint dpi);
    [LibraryImport("user32", EntryPoint = "SendMessageW")]
    private static partial nint SendMessage(nint window, uint message, nint w, nint l);
    [LibraryImport("user32", EntryPoint = "LoadImageW")]
    private static partial nint LoadImage(nint module, nint name, uint kind, int width, int height, uint how);
    [LibraryImport("user32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool DestroyIcon(nint icon);
    [LibraryImport("kernel32", EntryPoint = "GetModuleHandleW")]
    private static partial nint GetModuleHandle(nint name);
}
