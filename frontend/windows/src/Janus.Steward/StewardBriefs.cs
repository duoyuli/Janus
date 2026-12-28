using System.Globalization;
using Janus.Base;
using Janus.Design;
using Janus.People;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>简报: the latest few days side by side and the older ones in a menu, when the brief is written, then the one picked: what it says, what Janus lists for the person to act on, and what came of
/// it since. Briefs are kept until the person deletes them.</summary>
internal sealed partial class StewardBriefs : View
{
    /// <summary>How many days are side by side.</summary>
    private const int Near = 3;

    private readonly StewardStore store;
    private readonly Beside beside;
    private readonly KeyedPanel days = new(), older = new(), rows = new();
    private Segmented<string>? near;

    public StewardBriefs(StewardStore store, Beside beside)
    {
        (this.store, this.beside) = (store, beside);
        var bar = new Flow { Children = { new BriefClock(store) }, Margin = new(0, 0, 0, 14) };
        Content = Parts.Column(0, days, bar, rows);
        // Where there are none yet, no room is kept for them.
        days.Orientation = Orientation.Horizontal;
        (days.Spacing, days.Margin) = (6, new(0, 0, 0, 8));
        Watch(store, Draw, nameof(StewardStore.Read), nameof(StewardStore.Briefing));
    }

    private void Draw()
    {
        if (store.View is not { } view) return;
        var shown = view.Brief?.Id ?? "";
        days.Visibility = view.Briefs.Count == 0 ? Visibility.Collapsed : Visibility.Visible;
        days.Show(Days(view, shown));
        near?.Show(shown);
        rows.Show(Rows(view));
    }

    private IEnumerable<Keyed> Days(StewardView view, string shown)
    {
        if (view.Briefs.Count == 0) yield break;
        Many<BriefDay> latest = [.. view.Briefs.Take(Near)], rest = [.. view.Briefs.Skip(Near)];
        yield return new("near", latest, () => near = new(L.Text("哪天的简报"), latest.Select(b => (b.Id, b.Day)), shown, id => _ = store.ShowBrief(id)));
        if (rest.Count == 0) yield break;
        static string Named(BriefDay b) => $"{b.Day} {b.Weekday}";
        yield return new("older", (rest, shown), () => Parts.Choice(rest.FirstOrDefault(b => b.Id == shown) is { } old ? Named(old) : L.Text("更早"), L.Text("更早的简报"),
            rest.Select(b => Parts.Pick(Named(b), b.Id == shown, () => _ = store.ShowBrief(b.Id)))));
    }

    private IEnumerable<Keyed> Rows(StewardView view)
    {
        if (view.Working is { } work)
            yield return new("working", work, () =>
            {
                var line = Parts.Reading(work.Words);
                line.Margin = new(0, 0, 0, 12);
                return line;
            });
        if (view.Brief is not { } b)
        {
            yield return new("none", view.NoBrief, () => Parts.Empty(view.NoBrief));
            yield return new("acts", (store.Briefing, store.CanBrief), () => Under(12, Write()));
            yield break;
        }
        yield return new("title", (b.Title, b.Facts), () => Parts.Column(2, Parts.Heading(Parts.Text(b.Title, Face.PaneTitle, wrap: true)), Parts.Text(string.Join(L.Text("，"), b.Facts), Face.Note, Theme.Faint, wrap: true)));
        yield return new("text", b.Text, () =>
        {
            var words = new MarkdownView(store.Root.Services.Effects, beside: beside);
            words.Show(b.Text);
            return Under(12, words);
        });
        if (b.Result is { } result) yield return new("result", result, () => Under(12, Parts.Text(result, Face.Note, Theme.Dim, wrap: true)));
        yield return new("acts", (b.Id, b.Title, store.Briefing, store.CanBrief), () => Under(12, new Flow
        {
            Children = { Parts.Plain(L.Text("就这份问它"), () => store.Write(L.Text($"关于{b.Title}："))), Write(), Parts.Plain(L.Text("删除"), () => _ = store.DropBrief(b)) },
        }));
        if (b.Send.Count > 0) yield return new("send", null, () => Part(L.Text("可以派出去的")));
        foreach (var f in b.Send) yield return StewardFollowUps.Row(store, f);
        if (b.Review.Count > 0) yield return new("review", b.Review.Count, () => Part(L.Text("要你看一眼的"), b.Review.Count));
        foreach (var s in b.Review) yield return new("suggestion " + s.Id, s, () => new SuggestionCard(store, s));
        if (b.Changes.Count > 0) yield return new("changes", null, () => Part(L.Text("Wiki 的变化")));
        foreach (var c in b.Changes) yield return new("change " + c.Commit, c, () => Lines.Line(null, Lines.Two(c.Line, $"{c.Who} · {c.At}"), c.Page is { } page ? See(page, c.Line) : null));
        yield return new("after", null, () => Part(L.Text("那天之后")));
        yield return new("since", b.After, () => b.After.Count == 0 ? Parts.Empty(L.Text("之后还没有别的动静。")) : Parts.Column(6, [.. b.After.Select(line => Parts.Text(line, color: Theme.Dim, wrap: true))]));
    }

    private Button See(string page, string line)
    {
        var see = StewardParts.Link(L.Text("看"), L.Text($"看：{line}"), () => store.Wiki.Open(page));
        ToolTipService.SetToolTip(see, L.Text("打开 Wiki 里的这一页"));
        return see;
    }

    private Button Write()
    {
        var write = Parts.Plain(L.Text("现在写一份"), () => _ = store.WriteBrief());
        if (store.Briefing) Parts.Work(write, true, L.Text("正在写…"));
        else write.IsEnabled = store.CanBrief;
        ToolTipService.SetToolTip(write, L.Text("先收一遍新内容，再写一份新的简报"));
        return write;
    }

    private static Grid Part(string title, int waiting = 0) => Under(26, Lines.Title(title, waiting));

    private static T Under<T>(double room, T part) where T : FrameworkElement
    {
        part.Margin = new(part.Margin.Left, room, part.Margin.Right, part.Margin.Bottom);
        return part;
    }
}

/// <summary>When the brief is written each day: a switch, and beside it the time, which opens into the time and where else each brief goes.</summary>
internal sealed partial class BriefClock : View
{
    private readonly StewardStore store;
    private readonly TextBlock line = Parts.Text("", Face.Note);
    private readonly Button open;
    private readonly Switch daily;

    public BriefClock(StewardStore store)
    {
        this.store = store;
        open = Popover.Under(Parts.Plain(L.Text("什么时候写，还发到哪里"), () => { }), 340, close => new BriefClockForm(store, close));
        open.Content = Parts.Line(6, line, Parts.Symbol(Icon.ChevronDown, 10, Theme.Faint));
        ToolTipService.SetToolTip(open, L.Text("什么时候写，还发到哪里"));
        daily = new(L.Text("每天写简报"), false, on => _ = Turn(on));
        Content = Parts.Line(10, open, daily);
        Watch(store, Draw, nameof(StewardStore.Read));
    }

    private void Draw()
    {
        if (store.View?.Setup.Brief is not { } brief) return;
        line.Text = brief.Line;
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetItemStatus(open, brief.Line);
        open.IsEnabled = brief.On;
        daily.Show(brief.On);
    }

    /// <summary>Not taken, the switch goes back.</summary>
    private async Task Turn(bool on)
    {
        daily.Takes = false;
        await store.BriefDaily(on);
        daily.Takes = true;
        Draw();
    }
}

/// <summary>The time the brief is written and where else it goes, as the person changes them until 「保存」.</summary>
internal sealed partial class BriefClockForm : View
{
    private readonly TextBlock zone = Parts.Text("", Face.Note, Theme.Faint, wrap: true);
    private readonly StewardStore store;

    public BriefClockForm(StewardStore store, Action close)
    {
        this.store = store;
        var brief = store.View!.Setup.Brief;
        var at = TimeOnly.TryParseExact(brief.At, "HH:mm", CultureInfo.InvariantCulture, DateTimeStyles.None, out var now) ? now : new(8, 30);
        var (hour, minute, to) = (at.Hour, at.Minute, brief.To.ToDictionary(t => t.Field, t => t.On));
        Button save = null!;
        save = Parts.Primary(L.Text("保存"), () => _ = StewardParts.Once(save, async () =>
        {
            if (await store.BriefAt(hour, minute, to)) close();
        }));
        var ends = Parts.Line(8, Parts.Plain(L.Text("取消"), close), save);
        ends.HorizontalAlignment = HorizontalAlignment.Right;
        var column = Parts.Column(14, Parts.Row(12, 0, Parts.Text(L.Text("每天几点写"), Face.Strong), TimeFields.Of(hour, minute, (h, m) => (hour, minute) = (h, m))), zone);
        foreach (var t in brief.To)
            column.Children.Add(Parts.Row(12, 0, Lines.Two(L.Text($"也发到{t.Label}"), t.Note), new Switch(L.Text($"也发到{t.Label}"), t.On, on => to[t.Field] = on) { Takes = t.Takes }));
        column.Children.Add(ends);
        column.Padding = new(12);
        Content = column;
        Watch(store, Draw, nameof(StewardStore.Zone));
        _ = store.LoadZone();
    }

    private void Draw()
    {
        zone.Text = L.Text($"按 Janus 的时区（{store.Zone}）");
        zone.Visibility = store.Zone.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
    }
}
