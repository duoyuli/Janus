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

    /// <summary>The pointer to what is seen of <paramref name="on"/>: halfway down it, and <paramref name="along"/> of the way from its left, the middle where nothing else is said.</summary>
    public static async Task Point(MainWindow window, FrameworkElement on, double along = 0.5)
    {
        var handle = await Front(window);
        var page = window.Page;
        var seen = on.TransformToVisual(page).TransformBounds(new(0, 0, on.ActualWidth, on.ActualHeight));
        seen.Intersect(new Rect(0, 0, page.ActualWidth, page.ActualHeight));
        var at = page.TransformToVisual(null).TransformPoint(new(seen.X + seen.Width * along, seen.Y + seen.Height / 2));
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

    /// <summary>The first button of the mouse on <paramref name="on"/>, where `Point` puts it.</summary>
    public static async Task Click(MainWindow window, FrameworkElement on, double along = 0.5)
    {
        await Point(window, on, along);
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

    /// <summary>What is pressed goes <paramref name="down"/> the page's pixels from the middle of <paramref name="on"/>, as a hand moves it: with steps on the way.</summary>
    public static async Task Drag(MainWindow window, FrameworkElement on, double down)
    {
        await PressDown(window, on);
        GetCursorPos(out var from);
        var far = down * window.Page.XamlRoot.RasterizationScale;
        for (var i = 1; i <= 12; i++)
        {
            MoveHeld(from.X, from.Y + (int)(far * i / 12));
            await Task.Delay(25);
        }
        await Task.Delay(200);
    }

    /// <summary>As the mouse itself sends it: while a button is held, a page hears nothing of a pointer put elsewhere with `SetCursorPos`.</summary>
    private static void MoveHeld(int x, int y)
    {
        const uint move = 0x0001, absolute = 0x8000;
        // In parts of 65536 of the main screen, rounded up to come out at the same pixel.
        int Part(int at, int size) => (int)Math.Ceiling(at * 65536.0 / size);
        Send(new Input { Dx = Part(x, GetSystemMetrics(0)), Dy = Part(y, GetSystemMetrics(1)), MouseFlags = move | absolute });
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
    public static Task Press(MainWindow window, ushort key, ushort? with = null) => Press(window, key, with is { } one ? [one] : []);

    public static async Task Press(MainWindow window, ushort key, IReadOnlyList<ushort> with)
    {
        await Front(window);
        Send([.. with.Select(k => Key(k, up: false)), Key(key, up: false), Key(key, up: true), .. with.Reverse().Select(k => Key(k, up: true))]);
    }

    /// <summary>A key kept down for a second, which goes on being heard as a keyboard repeats it. Not all at once: Windows makes one of the repeats an app has not come to yet.</summary>
    public static async Task Hold(MainWindow window, ushort key, IReadOnlyList<ushort> with)
    {
        await Front(window);
        Send([.. with.Select(k => Key(k, up: false))]);
        for (var i = 0; i < 20; i++)
        {
            Send(Key(key, up: false));
            await Task.Delay(50);
        }
        Send([Key(key, up: true), .. with.Reverse().Select(k => Key(k, up: true))]);
    }

    /// <summary>Text as a keyboard of any language gives it, letter by letter.</summary>
    public static async Task Type(MainWindow window, string text)
    {
        const uint unicode = 4, up = 2;
        await Front(window);
        foreach (var letter in text) Send(new Input { Kind = 1, Scan = letter, KeyFlags = unicode }, new Input { Kind = 1, Scan = letter, KeyFlags = unicode | up });
    }

    /// <summary>The app's window in front of the others, as the person works in it. Windows may refuse that, or something else come in front for a moment; what is typed then
    /// goes there, and nothing says so. So this waits until the window, or one it owns, is in front, and `Missed` tells which one stayed there.</summary>
    public static async Task<nint> Front(MainWindow window)
    {
        if (Shared) throw new InvalidOperationException("this scenario runs beside others and has no keys, mouse or window in front: take `beside` off it");
        const uint rootOwner = 3;
        var handle = WinRT.Interop.WindowNative.GetWindowHandle(window);
        SetForegroundWindow(handle);
        for (var waited = 0; GetAncestor(GetForegroundWindow(), rootOwner) != handle; waited++)
        {
            if (waited == 50) throw new Missed($"the app's window did not come in front in five seconds; {InFront()} is");
            await Task.Delay(100);
            SetForegroundWindow(handle);
        }
        return handle;
    }

    /// <summary>The window in front: its kind, its title and whose it is.</summary>
    public static unsafe string InFront()
    {
        var front = GetForegroundWindow();
        if (front == 0) return "no window";
        char* kind = stackalloc char[128], title = stackalloc char[128];
        _ = GetWindowThreadProcessId(front, out var id);
        var whose = "";
        try
        {
            using var process = System.Diagnostics.Process.GetProcessById((int)id);
            whose = process.ProcessName;
        }
        catch (ArgumentException) { }
        return $"{new string(kind, 0, GetClassNameW(front, kind, 128))} 「{new string(title, 0, GetWindowTextW(front, title, 128))}」 of {whose} ({id})";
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
        [FieldOffset(8)] public int Dx;
        [FieldOffset(12)] public int Dy;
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
    private static partial int GetSystemMetrics(int which);
    [LibraryImport("user32")]
    private static partial nint WindowFromPoint(Place p);
    [LibraryImport("user32")]
    private static partial nint GetForegroundWindow();
    [LibraryImport("user32")]
    private static partial nint GetAncestor(nint window, uint which);
    [LibraryImport("user32")]
    private static partial uint GetWindowThreadProcessId(nint window, out uint process);
    [LibraryImport("user32")]
    private static unsafe partial int GetWindowTextW(nint window, char* text, int size);
    [LibraryImport("user32")]
    private static unsafe partial int GetClassNameW(nint window, char* name, int size);
    [LibraryImport("user32")]
    private static partial uint MapVirtualKeyW(uint code, uint type);
    [LibraryImport("user32", SetLastError = true)]
    private static partial uint SendInput(uint count, [In] Input[] inputs, int size);
}

/// <summary>What was typed or clicked did not get to where it was meant to. The rest of the batch is not run: it would be about something else.</summary>
internal sealed class Missed(string why) : Exception(why);
