using System.Runtime.InteropServices;
using Janus.Base;
using Janus.State;

namespace Janus.Driver;

/// <summary>The icon by the clock and the ends of the window and of the session, asked for as Windows asks: by messages to the window.</summary>
public sealed partial class Snapshots
{
    private const uint CloseWindow = 0x10, QueryEnd = 0x11, End = 0x16, FromTray = 0x8001;
    private const nint Clicked = 0x400, MenuAsked = 0x7b;

    private nint Handle => WinRT.Interop.WindowNative.GetWindowHandle(window);

    private Json TrayState() => Json.Of(("shown", window.InTray), ("hint", Tray.Hint(model.Stores)), ("windowShown", window.AppWindow.IsVisible),
        ("menu", Json.List(Tray.Menu(model.Stores).Where(i => i != TrayItem.Line).Select(i => Json.Of(("text", i.Text), ("on", i.On && i.Does is not null))))));

    /// <summary>Whether <paramref name="name"/> is one of these; then it is done.</summary>
    private async Task<bool> FromWindows(string name, string arg)
    {
        switch (name)
        {
            case "close-window": PostMessage(Handle, CloseWindow, 0, 0); break;
            // As at a shutdown: every window is asked first, and told once all agreed.
            case "end-session": if (SendMessage(Handle, QueryEnd, 0, 0) != 0) SendMessage(Handle, End, 1, 0); break;
            case "tray" when arg.Length == 0: PostMessage(Handle, FromTray, 0, Clicked); break;
            case "tray":
                if (Tray.Menu(model.Stores).FirstOrDefault(i => i.Text == arg) is not { On: true, Does: { } what }) throw new InvalidOperationException($"nothing to choose called 「{arg}」 by the clock");
                window.Do(what);
                break;
            case "shot-tray":
                const int across = 420, down = 520;
                PostMessage(Handle, FromTray, across | (down << 16), MenuAsked);
                await Task.Delay(800);
                await Picture.OfDesktop(Path.Combine(dir, arg + ".png"));
                EndMenu();
                break;
            default: return false;
        }
        await Task.Delay(300);
        return true;
    }

    [LibraryImport("user32", EntryPoint = "PostMessageW")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool PostMessage(nint window, uint message, nint w, nint l);
    [LibraryImport("user32", EntryPoint = "SendMessageW")]
    private static partial nint SendMessage(nint window, uint message, nint w, nint l);
    [LibraryImport("user32")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool EndMenu();
}
