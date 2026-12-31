using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Overview;

/// <summary>The inbox: everything, in any project, that waits on the person, each under what it belongs to with its answers right there. One can be put off (when nothing is
/// held up by it) or no longer shown. What is only working is listed last.</summary>
public sealed partial class InboxPage : View
{
    /// <summary>How much of what an entry says is shown before it is opened.</summary>
    private const int Said = 6;

    private readonly AppStore store;
    /// <summary>One answered is not followed by the keyboard on the next one's answers.</summary>
    private readonly KeyedPanel list = new() { Rests = true };

    private InboxModel Inbox => store.Inbox;

    public InboxPage(AppStores stores)
    {
        store = stores.Root;
        Content = Parts.Page(L.Text("收件箱"), list, width: 760);
        Watch(Inbox, Draw);
        Watch(store, Draw, nameof(AppStore.Sidebar), nameof(AppStore.Renaming));
    }

    private void Draw()
    {
        var (pending, later, working) = (Inbox.View.Pending, Inbox.View.Later, store.Sidebar.AtWork);
        var title = !Inbox.Loaded ? L.Text("正在读取…") : pending.Count == 0 ? L.Text("没有事等你") : L.Text($"{pending.Count} 件事等你");
        list.Show([
            new("title", title, () => Parts.Heading(Parts.Text(title, Face.Display))),
            .. Inbox.Loaded && pending.Count == 0
                ? [new Keyed("empty", null, () => Under(8, Parts.Text(L.Text("要你批准、回答的，和刚交付的，都会出现在这里。"), color: Theme.Dim, wrap: true)))] : Array.Empty<Keyed>(),
            .. pending.Select((e, i) => Entry(e, first: i == 0)),
            .. later.Count == 0 ? [] : later.Select(Later).Prepend(new("later", null, () => Under(32, Lines.Title(L.Text("已推迟"))))),
            .. working.Count == 0 ? [] : working.Select(r => RecordLine.Of(store, r, project: true)).Prepend(new("working", null, () => Under(32, Lines.Title(L.Text("干活中")))))
                .Append(new("working is", null, () => Under(8, Parts.Text(L.Text("需要你时会出现在上面。"), Face.Note, Theme.Faint)))),
        ]);
    }

    private static Border Under(double gap, UIElement what) => new() { Child = what, Margin = new(0, gap, 0, 0) };

    /// <summary>One entry: what it belongs to and the two ways to put it aside, then what is asked. Only the first has its answer as the main one: a page of main buttons has
    /// no first.</summary>
    private Keyed Entry(InboxEntry entry, bool first)
    {
        var (busy, people) = (Inbox.Answering.Contains(entry.Key), Inbox.View.People(entry.Record));
        return new("entry " + entry.Key, (entry, first, busy, people), () => Under(first ? 24 : 26, Parts.Column(8, Head(entry), entry.Actions.Count == 0 ? Seen(entry, people) : Ask(entry, first, busy))));
    }

    private Grid Head(InboxEntry entry)
    {
        var name = Parts.Row(8, 1, entry.ProjectName.Length == 0 ? null : Parts.Text(entry.ProjectName, color: Theme.Faint), Parts.Text(entry.RecordTitle, Face.Strong));
        name.MinHeight = 28;
        var open = Parts.Bare(name, entry.RecordTitle, () => Open(entry));
        open.HorizontalAlignment = HorizontalAlignment.Stretch;
        DropDownButton? put = null;
        if (entry.CanWait)
        {
            put = Parts.Choice(L.Text("推迟"), L.Text("推迟"),
            [
                Menus.Item(L.Text("1 小时后"), () => _ = Inbox.Snooze(entry.Key, DateTimeOffset.Now.AddHours(1))), Menus.Item(L.Text("4 小时后"), () => _ = Inbox.Snooze(entry.Key, DateTimeOffset.Now.AddHours(4))),
                Menus.Item(L.Text("明天上午 9 点"), () => _ = Inbox.Snooze(entry.Key, Format.TomorrowAt(9, Format.NowMs()))),
            ]);
            ToolTipService.SetToolTip(put, L.Text("先放一放，到点再提醒。没人在等，推迟不会卡住任务"));
        }
        var ignore = Parts.Link(L.Text("忽略"), () => _ = Inbox.Ignore(entry.Key));
        ToolTipService.SetToolTip(ignore, entry.CanWait ? L.Text("不再提醒，它保持原样，在它的页面里还能找到") : L.Text("不再提醒；对方会一直等着，在它的页面里还能处理"));
        return Parts.Row(6, 0, open, put, ignore);
    }

    /// <summary>Nothing to answer from here: what it is, and the way to it.</summary>
    private Border Seen(InboxEntry entry, Many<Person> people) => new()
    {
        Child = Lines.Line(new Avatars(store, people, 20, 3), Lines.Two(entry.Title, entry.Detail),
            Parts.Line(12, entry.Came > 0 ? Parts.Text(Format.Ago(entry.Came, Format.NowMs()), Face.Note, Theme.Faint) : null, Parts.Plain(L.Text("去看看"), () => Open(entry)))),
        BorderBrush = Theme.Line, BorderThickness = new(0, 0, 0, 1),
    };

    /// <summary>A question or an approval, answered right here: the one waiting on it goes on at once.</summary>
    private Border Ask(InboxEntry entry, bool first, bool busy)
    {
        var said = Parts.Column(10, Parts.Text(entry.Title, entry.Command ? Face.Text : Face.Strong, wrap: true));
        if (entry.Command)
        {
            var command = Parts.Text(entry.Text, Face.MonoText, wrap: true);
            (command.IsTextSelectionEnabled, command.Margin) = (true, new(12, 9, 12, 9));
            // All of it, to the letter: a long one scrolls in its place.
            said.Children.Add(new Border { Child = new ScrollViewer { Content = command, VerticalScrollBarVisibility = ScrollBarVisibility.Auto }, Background = Theme.Pane, CornerRadius = Radius.Field, MaxHeight = 130 });
        }
        if ((entry.Command ? entry.Sub : entry.Detail) is { Length: > 0 } more)
        {
            var detail = Parts.Text(more, entry.Command ? Face.Note : Face.Text, Theme.Dim, wrap: true);
            (detail.MaxLines, detail.TextTrimming) = (Said, TextTrimming.CharacterEllipsis);
            said.Children.Add(detail);
        }
        var answers = new Flow { Across = 8, Down = 8 };
        foreach (var action in entry.Actions)
        {
            void Give() => _ = Inbox.Act(entry, action);
            var button = action.Prominent && first ? Parts.Primary(action.Label, Give) : Parts.Plain(action.Label, Give);
            button.IsEnabled = !busy && !action.Disabled;
            // A button that is off shows no tip: what holds it does.
            var held = new Border { Child = button, Background = Theme.Clear };
            if (action.Help.Length > 0) ToolTipService.SetToolTip(held, action.Help);
            answers.Children.Add(held);
        }
        answers.Children.Add(Parts.Plain(L.Text("去看看"), () => Open(entry)));
        if (busy) answers.Children.Add(new ProgressRing { Width = 16, Height = 16, VerticalAlignment = VerticalAlignment.Center });
        said.Children.Add(answers);
        return new() { Child = said, Background = Theme.YouGround, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(16) };
    }

    private Keyed Later(InboxEntry entry) => new("later " + entry.Key, entry, () => Lines.Line(null,
        Lines.Two(entry.RecordTitle, string.Join(L.Text("，"), new[] { entry.ProjectName, L.Text($"到 {Format.When(entry.SnoozedUntil ?? 0, Format.NowMs())} 再提醒") }.Where(s => s.Length > 0))),
        Parts.Plain(L.Text("现在处理"), () => _ = Inbox.Wake(entry.Key))));

    private void Open(InboxEntry entry) => store.Open(new Screen.Record(entry.At.Id, entry.At.Owner));
}
