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
        var badge = item["warmStatus"]["badge"];
        head = Parts.Bare(Parts.Row(10, 0, Parts.Column(1, Parts.Text(item["name"].Str, Face.MonoText), about, warning), badge.IsNull ? null : Badge(Pill.Of(badge)), arrow), item["name"].Str, () =>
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

    private static UIElement Badge(Pill pill) => pill.Tone == Tone.Red ? Parts.Text(pill.Text, Face.Note, pill.Tone.Brush()) : Parts.Tag(pill.Text, pill.Tone);

    /// <summary>A line that can be copied out.</summary>
    private static TextBlock Said(string words, Microsoft.UI.Xaml.Media.Brush color)
    {
        var line = Parts.Text(words, Face.Note, color, wrap: true);
        line.IsTextSelectionEnabled = true;
        return line;
    }

    private StackPanel Details()
    {
        var column = Parts.Column(6);
        foreach (var line in new[] { item["description"].Truthy ? item["endpoint"].Str : "", item["originText"].Str, item["varsText"].Str, server ? "" : LibraryStore.Usage(item, Format.NowMs()) })
            if (line.Length > 0) column.Children.Add(Said(line, Theme.Dim));
        // How findable the skill is: the agent picks it by its description alone.
        foreach (var hint in item["hintTexts"].Strings) column.Children.Add(Said(hint, Theme.You));
        if (server)
        {
            var status = item["warmStatus"];
            var tone = status["tone"].Named(Tone.Gray);
            column.Children.Add(Parts.Row(8, 0, Said(status["text"].Str, tone == Tone.Gray ? Theme.Dim : tone.Brush()), status["rewarm"].Truthy ? Parts.Link(L.Text("重新准备"), () => _ = store.Warm(item)) : null));
            if (item["tools"].Array.Count > 0) column.Children.Add(Parts.Fold(() => Parts.Text(item["toolsTitle"].Str, Face.Note, Theme.Dim), item["toolsTitle"].Str, false, _ => { }, Tools));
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

    /// <summary>What the server listed the last time it ran, each with what it says of itself.</summary>
    private StackPanel Tools()
    {
        var tools = Parts.Column(3);
        foreach (var tool in item["tools"].Array)
        {
            var says = Said(tool["description"].Str, Theme.Faint);
            (says.MaxLines, says.TextTrimming) = (2, TextTrimming.CharacterEllipsis);
            tools.Children.Add(Parts.Row(8, 1, Parts.Text(tool["name"].Str, Face.MonoText), says));
        }
        return tools;
    }
}
