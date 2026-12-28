using System.Runtime.InteropServices;
using Janus.Shell;
using Microsoft.UI.Xaml;
using Windows.Foundation;

namespace Janus.Driver;

/// <summary>The mouse and the keyboard as Windows has them, for what only they show: which part of the page a wheel turns, what Enter does in a field. They go to the
/// window in front, which this makes the app's.</summary>
internal static partial class Hand
{
    private const uint LeftDown = 0x0002, LeftUp = 0x0004;

    /// <summary>Other tests' windows are open too, so what is typed or clicked could go to one of them.</summary>
    private static readonly bool Shared = Environment.GetEnvironmentVariable("JANUS_SNAPSHOT_BESIDE") is not null;

    /// <summary>The pointer to the middle of what is seen of <paramref name="on"/>.</summary>
    public static async Task Point(MainWindow window, FrameworkElement on)
    {
        var handle = Front(window);
        var page = window.Page;
        var seen = on.TransformToVisual(page).TransformBounds(new(0, 0, on.ActualWidth, on.ActualHeight));
        seen.Intersect(new Rect(0, 0, page.ActualWidth, page.ActualHeight));
        var at = page.TransformToVisual(null).TransformPoint(new(seen.X + seen.Width / 2, seen.Y + seen.Height / 2));
        var scale = page.XamlRoot.RasterizationScale;
        var p = new Place { X = (int)(at.X * scale), Y = (int)(at.Y * scale) };
        ClientToScreen(handle, ref p);
        SetCursorPos(p.X, p.Y);
        await Task.Delay(100);
    }

    /// <summary>Where the pointer is, and the kind of window that lies there.</summary>
    public static unsafe string Whereabouts()
    {
        GetCursorPos(out var at);
        var name = stackalloc char[128];
        return $"{at.X},{at.Y} over {new string(name, 0, GetClassNameW(WindowFromPoint(at), name, 128))}";
    }

    /// <summary><paramref name="notches"/> of the wheel, up for more than none.</summary>
    public static async Task Wheel(int notches)
    {
        const uint wheel = 0x0800;
        for (var i = 0; i < Math.Abs(notches); i++)
        {
            Send(new Input { MouseData = 120 * Math.Sign(notches), MouseFlags = wheel });
            await Task.Delay(16);
        }
    }

    /// <summary>The first button of the mouse, in the middle of <paramref name="on"/>.</summary>
    public static async Task Click(MainWindow window, FrameworkElement on)
    {
        await Point(window, on);
        Send(new Input { MouseFlags = LeftDown }, new Input { MouseFlags = LeftUp });
        await Task.Delay(200);
    }

    /// <summary>The first button of the mouse goes down in the middle of <paramref name="on"/> and stays so until `Release`.</summary>
    public static async Task PressDown(MainWindow window, FrameworkElement on)
    {
        await Point(window, on);
        Send(new Input { MouseFlags = LeftDown });
        await Task.Delay(100);
    }

    public static async Task Release()
    {
        Send(new Input { MouseFlags = LeftUp });
        await Task.Delay(200);
    }

    /// <summary>The other button of the mouse, in the middle of <paramref name="on"/>.</summary>
    public static async Task RightClick(MainWindow window, FrameworkElement on)
    {
        const uint down = 0x0008, up = 0x0010;
        await Point(window, on);
        Send(new Input { MouseFlags = down }, new Input { MouseFlags = up });
    }

    /// <summary>A key, with the one held down meanwhile.</summary>
    public static void Press(MainWindow window, ushort key, ushort? with = null) => Press(window, key, with is { } one ? [one] : []);

    public static void Press(MainWindow window, ushort key, IReadOnlyList<ushort> with)
    {
        Front(window);
        Send([.. with.Select(k => Key(k, up: false)), Key(key, up: false), Key(key, up: true), .. with.Reverse().Select(k => Key(k, up: true))]);
    }

    /// <summary>A key kept down for a second, which goes on being heard as a keyboard repeats it. Not all at once: Windows makes one of the repeats an app has not come to yet.</summary>
    public static async Task Hold(MainWindow window, ushort key, IReadOnlyList<ushort> with)
    {
        Front(window);
        Send([.. with.Select(k => Key(k, up: false))]);
        for (var i = 0; i < 20; i++)
        {
            Send(Key(key, up: false));
            await Task.Delay(50);
        }
        Send([Key(key, up: true), .. with.Reverse().Select(k => Key(k, up: true))]);
    }

    /// <summary>Text as a keyboard of any language gives it, letter by letter.</summary>
    public static void Type(MainWindow window, string text)
    {
        const uint unicode = 4, up = 2;
        Front(window);
        foreach (var letter in text) Send(new Input { Kind = 1, Scan = letter, KeyFlags = unicode }, new Input { Kind = 1, Scan = letter, KeyFlags = unicode | up });
    }

    /// <summary>The app's window in front of the others, as the person works in it.</summary>
    public static nint Front(MainWindow window)
    {
        if (Shared) throw new InvalidOperationException("this scenario runs beside others and has no keys, mouse or window in front: take `beside` off it");
        var handle = WinRT.Interop.WindowNative.GetWindowHandle(window);
        SetForegroundWindow(handle);
        return handle;
    }

    private static Input Key(ushort key, bool up) => new() { Kind = 1, Key = key, Scan = (ushort)MapVirtualKeyW(key, 0), KeyFlags = (up ? 2u : 0) | (key is >= 0x21 and <= 0x28 ? 1u : 0) };

    private static void Send(params Input[] inputs)
    {
        var sent = SendInput((uint)inputs.Length, inputs, Marshal.SizeOf<Input>());
        if (sent != inputs.Length) throw new InvalidOperationException($"Windows took {sent} of {inputs.Length} inputs ({Marshal.GetLastPInvokeError()})");
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct Place { public int X, Y; }

    /// <summary>`INPUT` of a 64-bit process: a mouse's or, over the same bytes, a key's.</summary>
    [StructLayout(LayoutKind.Explicit, Size = 40)]
    private struct Input
    {
        [FieldOffset(0)] public uint Kind;
        [FieldOffset(8)] public ushort Key;
        [FieldOffset(10)] public ushort Scan;
        [FieldOffset(12)] public uint KeyFlags;
        [FieldOffset(16)] public int MouseData;
        [FieldOffset(20)] public uint MouseFlags;
    }

    [LibraryImport("user32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool SetForegroundWindow(nint window);
    [LibraryImport("user32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool ClientToScreen(nint window, ref Place p);
    [LibraryImport("user32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool SetCursorPos(int x, int y);
    [LibraryImport("user32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool GetCursorPos(out Place p);
    [LibraryImport("user32")]
    private static partial nint WindowFromPoint(Place p);
    [LibraryImport("user32")]
    private static unsafe partial int GetClassNameW(nint window, char* name, int size);
    [LibraryImport("user32")]
    private static partial uint MapVirtualKeyW(uint code, uint type);
    [LibraryImport("user32", SetLastError = true)]
    private static partial uint SendInput(uint count, [In] Input[] inputs, int size);
}
