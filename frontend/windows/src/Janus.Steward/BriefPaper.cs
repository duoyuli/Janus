using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>The one picked of what the steward writes, all the same way: its name, when it is written and whether it is; the days it was; what it says, and what can be done with that. Under the daily brief
/// is what Janus lists for the person to act on and what came of it since, under another how it is written. In place of one it can be a proposal of the steward's, or how to ask for one more.</summary>
internal sealed partial class BriefPaper : View
{
    /// <summary>How many days are side by side.</summary>
    private const int Near = 3;

    private readonly StewardStore store;
    private readonly Beside beside;
    private readonly KeyedPanel rows = new();
    /// <summary>What the person opened under a brief, kept as they go from one to the next.</summary>
    private readonly HashSet<string> open = [];

    public BriefPaper(StewardStore store, Beside beside)
    {
        (this.store, this.beside) = (store, beside);
        Content = rows;
        Watch(store, Draw, nameof(StewardStore.Read), nameof(StewardStore.BriefPage), nameof(StewardStore.Drafts), nameof(StewardStore.Briefing), nameof(StewardStore.Over));
        Watch(store.Root, See, nameof(AppStore.InFront), nameof(AppStore.ShowingSettings));
    }

    /// <summary>Its name is on the button over it already.</summary>
    public bool Narrow
    {
        get;
        set
        {
            if (field == value) return;
            field = value;
            Draw();
        }
    }

    private void Draw()
    {
        if (store.View is not { } view) return;
        rows.Show(Rows(view));
        See();
    }

    private void See()
    {
        if (IsLoaded) _ = store.SeeBrief();
    }

    private IEnumerable<Keyed> Rows(StewardView view)
    {
        if (store.BriefPage is BriefPage.More) return [new("more", (view.Routines.Add, store.Over), () => More(view.Routines.Add, store.Over))];
        return store.BriefShown switch
        {
            null => [],
            { Kind: BriefKind.Proposal, N: var n } => view.Routines.Proposals.Where(p => p.N == n).Select(p => new Keyed($"proposal {n}", (p, Narrow), () => Proposal(p))),
            { Kind: BriefKind.Daily } row => Daily(view, row),
            var row => view.Routines.List.Where(r => r.N == row.N).SelectMany(r => Asked(r, row)),
        };
    }

    // MARK: What every one has

    private Keyed Head(BriefRow row, Routine? routine) => new($"head {row.N}", (row.Name, row.When, row.On, routine, Narrow), () =>
    {
        var when = Parts.Text(row.When, Face.Note, Theme.Dim);
        ToolTipService.SetToolTip(when, row.When);
        var words = Parts.Row(6, 0, when, Parts.Symbol(Icon.ChevronDown, 10, Theme.Faint));
        // Changed in place for the daily one, in its form for another.
        var change = routine is null ? Popover.Under(Parts.Bare(words, L.Text("什么时候写，还发到哪里"), () => { }), 340, close => new BriefClockForm(store, close)) : Parts.Bare(words, row.When, () => store.Edit(routine));
        (change.Padding, change.VerticalAlignment) = (new(8, 4, 8, 5), VerticalAlignment.Center);
        AutomationProperties.SetItemStatus(change, row.When);
        AutomationProperties.SetHelpText(change, routine is null ? "" : L.Text("修改…"));
        var turn = new Switch(L.Text($"按时写「{row.Name}」"), row.On, on => store.TurnBrief(row, on)) { VerticalAlignment = VerticalAlignment.Center };
        var acts = Parts.Row(6, 0, change, turn, routine is null ? null : Menus.More(L.Text($"{row.Name} 的更多操作"), () => Menu(routine)));
        // Its words begin where the page does.
        if (Narrow)
        {
            (acts.HorizontalAlignment, acts.Margin) = (HorizontalAlignment.Left, new(-8, 0, 0, 0));
            return acts;
        }
        return new Ends(Parts.Heading(Parts.Text(row.Name, Face.PaneTitle, wrap: true)), acts);
    });

    private IEnumerable<MenuFlyoutItemBase> Menu(Routine r)
    {
        yield return Menus.Item(L.Text("修改…"), () => store.Edit(r));
        yield return Menus.Item(L.Text("删除"), () => _ = store.Act(r, RoutineAct.Delete), destroys: true);
    }

    /// <summary>The latest few days side by side, the older ones in a menu.</summary>
    private static IEnumerable<Keyed> Days(Many<BriefDay> days, string? shown, Action<string> show)
    {
        if (days.Count == 0) yield break;
        yield return new("days", (days, shown), () =>
        {
            Many<BriefDay> latest = [.. days.Take(Near)], rest = [.. days.Skip(Near)];
            static string Named(BriefDay b) => $"{b.Day} {b.Weekday}";
            var row = new Flow { Children = { new Segmented<string>(L.Text("哪天的"), latest.Select(b => (b.Id, b.Day)), shown ?? "", show) } };
            if (rest.Count > 0)
                row.Children.Add(Parts.Choice(rest.FirstOrDefault(b => b.Id == shown) is { } old ? Named(old) : L.Text("更早"), L.Text("更早"), rest.Select(b => Parts.Pick(Named(b), b.Id == shown, () => show(b.Id)))));
            return new Border { Child = row, BorderBrush = Theme.Line, BorderThickness = new(0, 0, 0, 1), Padding = new(0, 10, 0, 14) };
        });
    }

    /// <summary>What is said of the last time, or the first to come.</summary>
    private static IEnumerable<Keyed> Note(BriefRow row)
    {
        if (row.Note is not { } note) yield break;
        yield return new("note", note, () => Under(14, Parts.Row(8, 1, note.Busy ? Parts.Turning(14) : null, StewardParts.Readable(note.Text, Face.Note, note.Ok ? Theme.Dim : Theme.You))));
    }

    private static Keyed Meta(string meta, string detail = "") => new("meta", (meta, detail), () =>
    {
        var line = Parts.Text(meta, Face.Note, Theme.Faint, wrap: true);
        if (detail.Length > 0) ToolTipService.SetToolTip(line, detail);
        return Under(14, line);
    });

    private Keyed Words(string id, string text) => new("text " + id, text, () =>
    {
        var words = new MarkdownView(store.Root.Services.Effects, beside: beside);
        words.Show(text);
        return Under(12, words);
    });

    private Button Ask(string title) => Parts.Plain(L.Text("就这份问它"), () => store.Write(L.Text($"关于{title}：")));

    private Border Folded(string key, string title, Func<UIElement> inside) => Under(26, new Border
    {
        Child = Parts.Fold(() => Parts.Text(title, color: Theme.Dim), title, open.Contains(key), on => _ = on ? open.Add(key) : open.Remove(key), inside), BorderBrush = Theme.Line, BorderThickness = new(0, 1, 0, 0), Padding = new(0, 10, 0, 0),
    });

    // MARK: The brief of each day

    private IEnumerable<Keyed> Daily(StewardView view, BriefRow row)
    {
        yield return Head(row, null);
        foreach (var part in Days(view.Briefs, view.Brief?.Id, id => _ = store.ShowBrief(id)).Concat(Note(row))) yield return part;
        if (view.Brief is not { } b)
        {
            yield return new("none", view.NoBrief, () => Under(14, Parts.Empty(view.NoBrief)));
            yield return new("acts", (row.CanWrite, store.Briefing), () => Under(12, WriteDaily(row)));
            yield break;
        }
        yield return Meta(b.Meta, b.Detail);
        yield return Words(b.Id, b.Text);
        if (b.Result is { } result) yield return new("result", result, () => Under(12, Parts.Text(result, Face.Note, Theme.Dim, wrap: true)));
        yield return new("acts", (b.Id, b.Title, row.CanWrite, store.Briefing), () => Under(16, new Flow { Children = { Ask(b.Title), WriteDaily(row), Parts.Plain(L.Text("删除"), () => _ = store.DropBrief(b)) } }));
        if (b.Send.Count > 0) yield return new("send", null, () => Part(L.Text("可以派出去的")));
        foreach (var f in b.Send) yield return StewardFollowUps.Row(store, f);
        if (b.Review.Count > 0) yield return new("review", b.Review.Count, () => Part(L.Text("要你看一眼的"), b.Review.Count));
        foreach (var s in b.Review) yield return new("suggestion " + s.Id, s, () => new SuggestionCard(store, s));
        if (b.Changed is { } changed) yield return new("changes", (changed, b.Changes), () => Folded("changes", changed, () => Parts.Column(0, [.. b.Changes.Select(Change)])));
        yield return new("after", null, () => Part(L.Text("那天之后")));
        yield return new("since", b.After, () => b.After.Count == 0 ? Parts.Empty(L.Text("之后还没有别的动静。")) : Parts.Column(6, [.. b.After.Select(line => Parts.Text(line, color: Theme.Dim, wrap: true))]));
    }

    private Button WriteDaily(BriefRow row)
    {
        var write = Parts.Plain(L.Text("现在写一份"), () => _ = store.WriteBrief());
        if (store.Briefing) Parts.Work(write, true, L.Text("正在写…"));
        else write.IsEnabled = row.CanWrite;
        ToolTipService.SetToolTip(write, L.Text("先收一遍新内容，再写一份新的简报"));
        return write;
    }

    private FrameworkElement Change(WikiChange c)
    {
        Button? see = null;
        if (c.Page is { } page) ToolTipService.SetToolTip(see = StewardParts.Link(L.Text("看"), L.Text($"看：{c.Line}"), () => store.Wiki.Open(page)), L.Text("打开 Wiki 里的这一页"));
        return Lines.Line(null, Lines.Two(c.Line, $"{c.Who} · {c.At}"), see);
    }

    // MARK: Another the person asked for

    private IEnumerable<Keyed> Asked(Routine r, BriefRow row)
    {
        yield return Head(row, r);
        var drafts = store.Drafts;
        if (drafts.Value is null) yield return new("drafts", drafts, () => Under(14, (FrameworkElement)Parts.Loaded(drafts, store.Root, store.ReadDrafts, _ => new Border())));
        var draft = drafts.Value?.Draft;
        foreach (var part in Days(drafts.Value?.Days ?? [], draft?.Id, id => _ = store.ShowRoutine(r.N, id)).Concat(Note(row))) yield return part;
        if (draft is not null)
        {
            yield return Meta(draft.Meta);
            yield return Words(draft.Id, draft.Text);
        }
        yield return new("acts", (r, draft?.Title, row.CanWrite), () =>
        {
            var acts = Under(16, new Flow { Children = { Write(r, row) } });
            if (draft is not null) acts.Children.Insert(0, Ask(draft.Title));
            return acts;
        });
        yield return new("terms", r, () => Folded("terms", L.Text("它怎么写"), () => RoutineParts.Terms(r)));
    }

    private Button Write(Routine r, BriefRow row)
    {
        Button write = null!;
        write = Parts.Plain(L.Text("现在写一份"), () => _ = StewardParts.Once(write, () => store.Act(r, RoutineAct.Run)));
        write.IsEnabled = row.CanWrite;
        return write;
    }

    // MARK: Before there is one

    private StackPanel Proposal(RoutineProposal p) => Parts.Column(0, Narrow ? null : Parts.Heading(Parts.Text(p.Name, Face.PaneTitle, wrap: true)),
        Under(4, Parts.Text(string.Join(L.Text("，"), new[] { p.Changes, L.Text("管家提议的，你同意才开始") }.OfType<string>()), Face.Note, Theme.Faint, wrap: true)),
        Under(16, RoutineParts.Terms(p)), Under(20, RoutineParts.Answers(store, p)));

    /// <param name="over">The box is under this panel: it is gone to from here.</param>
    private StackPanel More(BriefInvite add, bool over)
    {
        var column = Parts.Column(0, Parts.Heading(Parts.Text(add.Title, Face.PaneTitle, wrap: true)), Under(4, Parts.Text(add.Note, Face.Note, Theme.Faint, wrap: true)));
        var examples = Under(12, Parts.Column(0));
        foreach (var example in add.Examples) examples.Children.Add(Lines.Line(null, Parts.Text(example, wrap: true), label: example, click: () => store.Write(example)));
        column.Children.Add(examples);
        if (!over) return column;
        var go = Under(16, Parts.Primary(L.Text("去对话里说"), () => store.Write(store.Draft)));
        go.HorizontalAlignment = HorizontalAlignment.Left;
        column.Children.Add(go);
        return column;
    }

    private static Grid Part(string title, int waiting = 0) => Under(26, Lines.Title(title, waiting));

    private static T Under<T>(double room, T part) where T : FrameworkElement
    {
        part.Margin = new(part.Margin.Left, room, part.Margin.Right, part.Margin.Bottom);
        return part;
    }
}
