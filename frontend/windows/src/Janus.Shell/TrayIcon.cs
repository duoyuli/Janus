using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using Janus.Platform;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.Win32;

namespace Janus.Shell;

/// <summary>Janus by the clock of the taskbar, for as long as the app runs. What Windows says of it, and of the session's end, comes to the main window, whose messages it reads before WinUI does.</summary>
internal sealed unsafe partial class TrayIcon : IDisposable
{
    private const uint Told = 0x8000 + 1; // WM_APP + 1: of the app's own.
    private readonly nint window;
    private readonly uint taskbarMade = RegisterWindowMessage("TaskbarCreated");
    private readonly GCHandle self;
    private nint icon;
    private (int Side, bool Light, bool Dot) drawn;
    private (string Hint, bool Dot) said = ("Janus", false);

    public TrayIcon(Window over)
    {
        window = WinRT.Interop.WindowNative.GetWindowHandle(over);
        self = GCHandle.Alloc(this);
        SetWindowSubclass(window, &Hear, 1, GCHandle.ToIntPtr(self));
        Add();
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
        if (Shown) Tell(Modify);
        else Add();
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

    public void Dispose()
    {
        RemoveWindowSubclass(window, &Hear, 1);
        if (Shown) Tell(Delete);
        Shown = false;
        if (icon != 0) DestroyIcon(icon);
        icon = 0;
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
            Shown = false;
            Add();
        }
        else if (message == endSession && w != 0)
        {
            SessionEnds?.Invoke();
            return true;
        }
        else if (message is settingChange or scaleChanged)
        {
            if (Shown) Tell(Modify);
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

    private void Add()
    {
        Shown = Tell(Create);
        if (Shown) Tell(SetVersion);
    }

    private bool Tell(uint what)
    {
        const uint message = 0x1, picture = 0x2, tip = 0x4, showTip = 0x80;
        Draw();
        var data = new NotifyIconData { Size = (uint)sizeof(NotifyIconData), Window = window, Id = 1, Flags = message | picture | tip | showTip, Message = Told, Icon = icon, Version = 4 };
        // Its last letter is the end.
        said.Hint.AsSpan(0, Math.Min(said.Hint.Length, 127)).CopyTo(new Span<char>(data.Tip, 127));
        return ShellNotifyIcon(what, &data);
    }

    /// <summary>The picture as the taskbar is now: its size, its look, and whether something waits.</summary>
    private void Draw()
    {
        const int smallIcon = 49;
        var side = GetSystemMetricsForDpi(smallIcon, GetDpiForWindow(window));
        var now = (side, TaskbarIsLight, said.Dot);
        if (icon != 0 && drawn == now) return;
        var (old, pixels) = (icon, TrayMark.Draw(side, now.TaskbarIsLight, now.Dot));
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
    private struct NotifyIconData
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

    [LibraryImport("shell32", EntryPoint = "Shell_NotifyIconW")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool ShellNotifyIcon(uint what, NotifyIconData* data);
    [LibraryImport("comctl32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool SetWindowSubclass(nint window, delegate* unmanaged[Stdcall]<nint, uint, nint, nint, nuint, nint, nint> hear, nuint id, nint of);
    [LibraryImport("comctl32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool RemoveWindowSubclass(nint window, delegate* unmanaged[Stdcall]<nint, uint, nint, nint, nuint, nint, nint> hear, nuint id);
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
    private static partial nint CreateIconIndirect(IconInfo* info);
    [LibraryImport("user32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool DestroyIcon(nint icon);
    [LibraryImport("gdi32")]
    private static partial nint CreateBitmap(int width, int height, uint planes, uint bits, void* pixels);
    [LibraryImport("gdi32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool DeleteObject(nint what);
    [LibraryImport("uxtheme", EntryPoint = "#135")]
    private static partial int SetPreferredAppMode(int mode);
    [LibraryImport("uxtheme", EntryPoint = "#136")]
    private static partial void FlushMenuThemes();
}
