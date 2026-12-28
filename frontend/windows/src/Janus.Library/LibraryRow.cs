using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Library;

/// <summary>One skill or server: its name, a line on it, what keeps it from working, and its button; the row unfolds into the rest.</summary>
internal sealed partial class LibraryRow : UserControl
{
    private readonly AppStore root;
    private readonly LibraryStore store;
    private readonly Looking looking;
    private readonly Json item;
    private readonly bool server;
    private readonly Button head;
    private readonly TextBlock about;
    private readonly FontIcon arrow = Parts.Symbol(Icon.ChevronDown, 10, Theme.Faint);
    private readonly Border inside = new();

    public LibraryRow(AppStore root, LibraryStore store, Looking looking, Json item, FrameworkElement trail)
    {
        (this.root, this.store, this.looking, this.item) = (root, store, looking, item);
        server = LibraryStore.IsServer(item);
        IsTabStop = false;
        about = Quiet(item["description"].Truthy ? item["description"].Str : item["endpoint"].Str);
        var warning = item["warning"].Truthy ? Parts.Text(item["warning"].Str, Face.Note, Theme.You, wrap: true) : null;
        head = Parts.Bare(Parts.Row(10, 0, Parts.Column(1, Parts.Text(item["name"].Str, Face.MonoText), about, warning), Parts.WarmBadge(item["warmStatus"]["badge"]), arrow), item["name"].Str, () =>
        {
            if (!looking.Open.Remove(item["id"].Str)) looking.Open.Add(item["id"].Str);
            Lay();
        });
        head.HorizontalAlignment = HorizontalAlignment.Stretch;
        trail.VerticalAlignment = VerticalAlignment.Center;
        Content = Parts.Lined(Parts.Column(0, Parts.Row(14, 0, head, trail), inside));
        Lay();
    }

    private void Lay()
    {
        var open = looking.Open.Contains(item["id"].Str);
        arrow.Glyph = ((char)(open ? Icon.ChevronUp : Icon.ChevronDown)).ToString();
        about.TextWrapping = open ? TextWrapping.Wrap : TextWrapping.NoWrap;
        AutomationProperties.SetItemStatus(head, open ? L.Text("已展开") : L.Text("已收起"));
        ToolTipService.SetToolTip(head, open ? L.Text("收起") : L.Text("展开详情"));
        inside.Child = open ? Parts.Inset(Details()) : null;
        inside.Margin = new(0, open ? 10 : 0, 0, 0);
    }

    private static TextBlock Quiet(string words) => Parts.Text(words, Face.Note, Theme.Faint);

    private StackPanel Details()
    {
        var column = Parts.Column(6);
        foreach (var line in new[] { item["description"].Truthy ? item["endpoint"].Str : "", item["originText"].Str, item["varsText"].Str, server ? "" : LibraryStore.Usage(item, Format.NowMs()) })
            if (line.Length > 0) column.Children.Add(Parts.Copied(line, Theme.Dim));
        // How findable the skill is: the agent picks it by its description alone.
        foreach (var hint in item["hintTexts"].Strings) column.Children.Add(Parts.Copied(hint, Theme.You));
        if (server)
        {
            column.Children.Add(Parts.WarmLine(item["warmStatus"], () => _ = store.Warm(item)));
            if (Parts.ServerTools(item, false, _ => { }) is { } tools) column.Children.Add(tools);
            column.Children.Add(Act(L.Text("删除"), () => store.Remove(item)));
            return column;
        }
        var acts = new Flow { Margin = new(-4, 0, 0, 0) };
        if (LibraryStore.Written(item)) acts.Children.Add(Act(L.Text("编辑"), () => store.OpenSkill(item)));
        else acts.Children.Add(Act(L.Text("查看"), () => store.OpenSkill(item), L.Text("只读查看 SKILL.md")));
        if (item["origin"]["type"].Str == "folder") acts.Children.Add(Act(L.Text("刷新"), () => store.Refresh(item), L.Text("从原文件夹重新复制")));
        column.Children.Add(acts);
        return column;
    }

    private static Button Act(string words, Func<Task> run, string? tip = null)
    {
        var link = Parts.Link(words, () => _ = run());
        if (tip is not null) ToolTipService.SetToolTip(link, tip);
        return link;
    }
}
