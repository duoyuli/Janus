using Janus.Base;

namespace Janus.State;

/// <summary>A key a page takes for itself, in no menu: the page reads it here, and so does <see cref="KeyList"/>. Left out are the keys that mean the same in any app (Enter, Esc, Tab, Ctrl+W on a window of its
/// own) and those that work only in a list that is open.</summary>
/// <param name="Keys">As the menu writes them: `Ctrl+S`.</param>
public sealed record PageKey(KeyList.Part Part, string Keys, Func<string> Title, Func<string> When)
{
    public static readonly PageKey EventBack = new(KeyList.Part.Work, "←", () => L.Text("上一条、下一条事件"), () => L.Text("回放任务时"));
    public static readonly PageKey EventOn = EventBack with { Keys = "→" };
    public static readonly PageKey ProjectUp = new(KeyList.Part.Sidebar, "Alt+↑", () => L.Text("上移、下移项目"), () => L.Text("先点中项目"));
    public static readonly PageKey ProjectDown = ProjectUp with { Keys = "Alt+↓" };
    public static readonly PageKey PickAll = new(KeyList.Part.Pages, "Ctrl+A", () => L.Text("全选跟进"), () => L.Text("在管家的跟进里选几条一起处理时"));
    public static readonly PageKey SaveEmployee = new(KeyList.Part.Pages, "Ctrl+S", () => L.Text("保存数字员工"), () => L.Text("在设置 › 团队里改了还没保存时"));

    public static readonly IReadOnlyList<PageKey> All = [EventBack, EventOn, ProjectUp, ProjectDown, PickAll, SaveEmployee];
}

/// <summary>Settings › 通用 › 全部快捷键: every key the app has, made of the window's commands and the pages' own keys. A new one is in it once it is in either table; `KeyTests` finds one written anywhere else.</summary>
public static class KeyList
{
    /// <summary>In the order of the list.</summary>
    public enum Part { Start, Work, Look, Sidebar, Pages }

    /// <summary>What they do, when they work, and the keys for it.</summary>
    public sealed record Line(string Title, string When, IReadOnlyList<string> Keys);

    public static string Title(Part part) => part switch
    {
        Part.Start => L.Text("新建和打开"),
        Part.Work => L.Text("对话和任务"),
        Part.Look => L.Text("查看"),
        Part.Sidebar => L.Text("侧栏"),
        _ => L.Text("管家和团队"),
    };

    private static Part Of(WindowCommand.Places place) => place switch
    {
        WindowCommand.Places.Show => Part.Look,
        WindowCommand.Places.Task => Part.Work,
        _ => Part.Start,
    };

    public static IReadOnlyList<Line> Lines(Part part)
    {
        var commands = WindowCommand.All.Where(c => c.Keys.Length > 0 && Of(c.Place) == part)
            .Select(c => (Title: c.Listed?.Invoke() ?? c.Label(null)!.TrimEnd('…'), When: c.When?.Invoke() ?? "", c.Keys));
        var pages = PageKey.All.Where(k => k.Part == part).Select(k => (Title: k.Title(), When: k.When(), k.Keys));
        return [.. commands.Concat(pages).GroupBy(k => k.Title).Select(same => new Line(same.Key, same.First().When, [.. same.Select(k => k.Keys)]))];
    }
}
