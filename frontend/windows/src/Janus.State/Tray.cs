using Janus.Base;

namespace Janus.State;

/// <summary>What the menu of the icon by the clock does.</summary>
public enum TrayDoes { Inbox, Window, New, NewLoose, Settings, Updates, Logs, Quit }

/// <summary>A line of that menu: one that does nothing only says something, and one without words parts what is above it from what is below.</summary>
public sealed record TrayItem(string Text, TrayDoes? Does = null, bool On = true)
{
    public static readonly TrayItem Line = new("");
}

/// <summary>The icon by the clock while the app runs, as the Mac app's menu bar: how much waits, and the way back to the window.</summary>
public static class Tray
{
    public static bool Waits(AppStores? stores) => stores?.Root.Pending > 0;

    /// <summary>Said when the pointer rests on it, and by a screen reader.</summary>
    public static string Hint(AppStores? stores) => stores?.Root.Pending is > 0 and var n ? L.Text($"Janus，{n} 件待处理") : "Janus";

    /// <param name="stores">Null while no service answers: what needs one is there and off, as it is under an editor, which is closed first.</param>
    public static IReadOnlyList<TrayItem> Menu(AppStores? stores)
    {
        var (on, waiting, working) = (stores?.Root is { Sheet: null }, stores?.Root.Pending ?? 0, stores?.Root.Sidebar.AtWork.Count ?? 0);
        return
        [
            new(waiting > 0 ? L.Text($"收件箱：{waiting} 件待处理") : L.Text("收件箱：没有待处理"), TrayDoes.Inbox, on),
            new(L.Text("打开 Janus"), TrayDoes.Window),
            .. working > 0 ? [new TrayItem(L.Text($"{working} 件事在干活"), On: false)] : Array.Empty<TrayItem>(),
            TrayItem.Line,
            new(L.Text("新建"), TrayDoes.New, on),
            new(L.Text("新建临时对话"), TrayDoes.NewLoose, on),
            new(L.Text("设置…"), TrayDoes.Settings, on),
            new(L.Text("检查更新…"), TrayDoes.Updates, on),
            new(L.Text("打开日志"), TrayDoes.Logs),
            TrayItem.Line,
            new(L.Text("退出 Janus"), TrayDoes.Quit),
        ];
    }
}
