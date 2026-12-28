using System.Runtime.InteropServices;
using Microsoft.UI.Xaml;

namespace Janus.Shell;

/// <summary>What the window is asked of the system itself.</summary>
internal static partial class NativeWindow
{
    public static double Scale(Window window) => GetDpiForWindow(WinRT.Interop.WindowNative.GetWindowHandle(window)) / 96.0;

    public static void Front(Window window) => SetForegroundWindow(WinRT.Interop.WindowNative.GetWindowHandle(window));

    public static bool IsFront(Window window) => GetForegroundWindow() == WinRT.Interop.WindowNative.GetWindowHandle(window);

    [LibraryImport("user32")]
    private static partial nint GetForegroundWindow();
    [LibraryImport("user32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool SetForegroundWindow(nint window);
    [LibraryImport("user32")]
    private static partial uint GetDpiForWindow(nint window);
}
