using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using Janus.Platform;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.Win32;

namespace Janus.Shell;

/// <summary>Janus by the clock of the taskbar, for as long as the app runs. What Windows says of it, and of the session's end, comes to the main window, whose messages it reads before WinUI does.</summary>
internal sealed partial class TrayIcon : IDisposable
{
    private const uint Told = 0x8000 + 1; // WM_APP + 1: of the app's own.
    private readonly nint window;
    private readonly uint taskbarMade = RegisterWindowMessage("TaskbarCreated");
    private readonly GCHandle self;
    private nint icon;
    private (int Side, bool Light, bool Dot) drawn;
    private (string Hint, bool Dot) said = ("Janus", false);
    /// <summary>The taskbar is told on a thread of the pool, one thing at a time: busy, it keeps the caller waiting for seconds. <see cref="icon"/> and <see cref="drawn"/> are that thread's meanwhile.</summary>
    private Task<bool> told = Task.FromResult(false);
    private Task following = Task.CompletedTask;
    private bool changed, anew, over;
    /// <summary>While the taskbar has not taken the icon: a few times, as a busy one often took it after all.</summary>
    private readonly DispatcherTimer again = new() { Interval = TimeSpan.FromSeconds(3) };
    private int tries;

    public unsafe TrayIcon(Window over)
    {
        window = WinRT.Interop.WindowNative.GetWindowHandle(over);
        self = GCHandle.Alloc(this);
        SetWindowSubclass(window, &Hear, 1, GCHandle.ToIntPtr(self));
        again.Tick += (_, _) => Follow();
        Follow();
    }

    /// <summary>The person clicked it, or chose it with the keyboard.</summary>
    public event Action? Chosen;
    /// <summary>They ask for its menu, at this place of the screen.</summary>
    public event Action<int, int>? MenuAsked;
    /// <summary>Windows ends the session (the person signs out, or the computer shuts down): it waits for this to return, and then ends the app.</summary>
    public event Action? SessionEnds;

    /// <summary>Whether it is there: without it a window put away could not be brought back.</summary>
    public bool Shown { get; private set; }

    public void Say(string hint, bool dot)
    {
        said = (hint, dot);
        Follow();
    }

    /// <summary>Whether it is there; when it is not known to be, once the taskbar was asked.</summary>
    public async Task<bool> Stays()
    {
        if (!Shown) await (following.IsCompleted ? Follow() : following);
        return Shown;
    }

    /// <summary>Shows <paramref name="items"/> as Windows' own menu there, and gives the one chosen; null for none.</summary>
    public TrayItem? Choose(IReadOnlyList<TrayItem> items, int x, int y)
    {
        const uint separator = 0x800, grayed = 0x1, returned = 0x100, bottom = 0x20, rightButton = 0x2;
        FollowTaskbar();
        var menu = CreatePopupMenu();
        try
        {
            for (var i = 0; i < items.Count; i++)
                AppendMenu(menu, items[i] == TrayItem.Line ? separator : items[i].On ? 0 : grayed, i + 1, items[i].Text.Replace("&", "&&", StringComparison.Ordinal));
            // Else a click elsewhere would not close it.
            SetForegroundWindow(window);
            var chosen = TrackPopupMenuEx(menu, returned | bottom | rightButton, x, y, window, 0);
            return chosen > 0 ? items[chosen - 1] : null;
        }
        finally
        {
            DestroyMenu(menu);
        }
    }

    /// <summary>The app ends: its picture goes with it.</summary>
    public unsafe void Dispose()
    {
        over = true;
        again.Stop();
        RemoveWindowSubclass(window, &Hear, 1);
        // A taskbar too busy for it takes the icon away by itself, once the window is gone.
        told.ContinueWith(_ => Tell(Delete, said), TaskScheduler.Default).Wait(TimeSpan.FromSeconds(1));
        Shown = false;
        self.Free();
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static nint Hear(nint window, uint message, nint w, nint l, nuint id, nint of)
    {
        if (GCHandle.FromIntPtr(of).Target is TrayIcon tray && tray.Took(message, w, l)) return 0;
        return DefSubclassProc(window, message, w, l);
    }

    /// <summary>Whether the message is answered here. The session's end is asked about first (WM_QUERYENDSESSION), to which WinUI says yes: Janus does not hold up a shutdown with a question,
    /// and what was at work goes on the next time.</summary>
    private bool Took(uint message, nint w, nint l)
    {
        const uint endSession = 0x16, settingChange = 0x1a, scaleChanged = 0x2e0;
        const int contextMenu = 0x7b, select = 0x400, keySelect = 0x401;
        if (message == taskbarMade)
        {
            // Explorer started again, with none of the icons it had.
            (Shown, anew, tries) = (false, true, 0);
            Follow();
        }
        else if (message == endSession && w != 0)
        {
            SessionEnds?.Invoke();
            return true;
        }
        else if (message is settingChange or scaleChanged)
        {
            Follow();
        }
        else if (message == Told)
        {
            switch ((int)(l & 0xffff))
            {
                case select or keySelect: Chosen?.Invoke(); break;
                case contextMenu: MenuAsked?.Invoke((short)(w & 0xffff), (short)((w >> 16) & 0xffff)); break;
            }
            return true;
        }
        return false;
    }

    private const uint Create = 0, Modify = 1, Delete = 2, SetVersion = 4;

    /// <summary>Has the taskbar show what is <see cref="said"/>; done once it answered for the last of it.</summary>
    private Task Follow()
    {
        changed = true;
        return following.IsCompleted ? following = Run() : following;

        async Task Run()
        {
            again.Stop();
            while (changed && !over)
            {
                (changed, anew) = (false, false);
                var (words, there) = (said, Shown);
                var now = await (told = Task.Run(() => Put(words, there)));
                // Explorer started again meanwhile: it may have been the one before that took it.
                if (!anew) Shown = now;
            }
            const int most = 10;
            if (!Shown && !over && ++tries < most) again.Start();
        }
    }

    /// <summary>Whether it is there now. A busy taskbar lets the call time out and takes the icon later: a second one is then refused, and only a change to it tells that it is there.</summary>
    private bool Put((string Hint, bool Dot) words, bool there)
    {
        const int timedOut = 1460;
        if (there)
        {
            Tell(Modify, words);
            return true;
        }
        if (!Tell(Create, words) && (Marshal.GetLastPInvokeError() == timedOut || !Tell(Modify, words))) return false;
        // Before this it says a click in another way.
        Tell(SetVersion, words);
        return true;
    }

    private unsafe bool Tell(uint what, (string Hint, bool Dot) words)
    {
        const uint message = 0x1, picture = 0x2, tip = 0x4, showTip = 0x80;
        Draw(words.Dot);
        var data = new NotifyIconData { Size = (uint)sizeof(NotifyIconData), Window = window, Id = 1, Flags = message | picture | tip | showTip, Message = Told, Icon = icon, Version = 4 };
        // Its last letter is the end.
        words.Hint.AsSpan(0, Math.Min(words.Hint.Length, 127)).CopyTo(new Span<char>(data.Tip, 127));
        return ShellNotifyIcon(what, &data);
    }

    /// <summary>The picture as the taskbar is now: its size, its look, and whether something waits.</summary>
    private unsafe void Draw(bool dot)
    {
        const int smallIcon = 49;
        var side = GetSystemMetricsForDpi(smallIcon, GetDpiForWindow(window));
        (int Side, bool Light, bool Dot) now = (side, TaskbarIsLight, dot);
        if (icon != 0 && drawn == now) return;
        var (old, pixels) = (icon, TrayMark.Draw(side, now.Light, now.Dot));
        fixed (byte* p = pixels)
        fixed (byte* none = new byte[(side + 15) / 16 * 2 * side])
        {
            var info = new IconInfo { IsIcon = 1, Mask = CreateBitmap(side, side, 1, 1, none), Color = CreateBitmap(side, side, 1, 32, p) };
            icon = CreateIconIndirect(&info);
            DeleteObject(info.Mask);
            DeleteObject(info.Color);
        }
        drawn = now;
        if (old != 0) DestroyIcon(old);
    }

    private static bool TaskbarIsLight => Registry.GetValue(@"HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "SystemUsesLightTheme", 0) is 1;

    /// <summary>The menu as dark as the taskbar. The calls have no name, only a number that has stayed the same since Windows 10 1903; without them the menu is light.</summary>
    private static void FollowTaskbar()
    {
        const int forceDark = 2, forceLight = 3;
        try
        {
            _ = SetPreferredAppMode(TaskbarIsLight ? forceLight : forceDark);
            FlushMenuThemes();
        }
        catch (EntryPointNotFoundException)
        {
            // Light, then.
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    private unsafe struct NotifyIconData
    {
        public uint Size;
        public nint Window;
        public uint Id, Flags, Message;
        public nint Icon;
        public fixed char Tip[128];
        public uint State, StateMask;
        public fixed char Info[256];
        public uint Version;
        public fixed char InfoTitle[64];
        public uint InfoFlags;
        public Guid Item;
        public nint BalloonIcon;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct IconInfo
    {
        public int IsIcon;
        public uint X, Y;
        public nint Mask, Color;
    }

    [LibraryImport("shell32", EntryPoint = "Shell_NotifyIconW", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static unsafe partial bool ShellNotifyIcon(uint what, NotifyIconData* data);
    [LibraryImport("comctl32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static unsafe partial bool SetWindowSubclass(nint window, delegate* unmanaged[Stdcall]<nint, uint, nint, nint, nuint, nint, nint> hear, nuint id, nint of);
    [LibraryImport("comctl32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static unsafe partial bool RemoveWindowSubclass(nint window, delegate* unmanaged[Stdcall]<nint, uint, nint, nint, nuint, nint, nint> hear, nuint id);
    [LibraryImport("comctl32")]
    private static partial nint DefSubclassProc(nint window, uint message, nint w, nint l);
    [LibraryImport("user32", EntryPoint = "RegisterWindowMessageW", StringMarshalling = StringMarshalling.Utf16)]
    private static partial uint RegisterWindowMessage(string name);
    [LibraryImport("user32")]
    private static partial nint CreatePopupMenu();
    [LibraryImport("user32", EntryPoint = "AppendMenuW", StringMarshalling = StringMarshalling.Utf16)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool AppendMenu(nint menu, uint flags, nint id, string text);
    [LibraryImport("user32")]
    private static partial int TrackPopupMenuEx(nint menu, uint flags, int x, int y, nint window, nint parameters);
    [LibraryImport("user32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool DestroyMenu(nint menu);
    [LibraryImport("user32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool SetForegroundWindow(nint window);
    [LibraryImport("user32")]
    private static partial uint GetDpiForWindow(nint window);
    [LibraryImport("user32")]
    private static partial int GetSystemMetricsForDpi(int what, uint dpi);
    [LibraryImport("user32")]
    private static unsafe partial nint CreateIconIndirect(IconInfo* info);
    [LibraryImport("user32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool DestroyIcon(nint icon);
    [LibraryImport("gdi32")]
    private static unsafe partial nint CreateBitmap(int width, int height, uint planes, uint bits, void* pixels);
    [LibraryImport("gdi32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool DeleteObject(nint what);
    [LibraryImport("uxtheme", EntryPoint = "#135")]
    private static partial int SetPreferredAppMode(int mode);
    [LibraryImport("uxtheme", EntryPoint = "#136")]
    private static partial void FlushMenuThemes();
}
