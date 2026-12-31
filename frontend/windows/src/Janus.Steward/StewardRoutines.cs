using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>例行: what the person asked the steward once to do from then on. The proposals waiting first, then each routine with when it is done and what came of the last time; opened, what it looks at, what
/// it writes, and its history with the drafts.</summary>
internal sealed partial class StewardRoutines : View
{
    private readonly StewardStore store;
    private readonly KeyedPanel rows = new();
    /// <summary>The times opened to their draft.</summary>
    private readonly HashSet<string> read = [];

    public StewardRoutines(StewardStore store)
    {
        this.store = store;
        Content = rows;
        Watch(store, Draw, nameof(StewardStore.Read), nameof(StewardStore.OpenRoutines), nameof(StewardStore.Histories));
    }

    private void Draw()
    {
        if (store.View is { } view) rows.Show(Rows(view.Routines));
    }

    private IEnumerable<Keyed> Rows(RoutinesView view)
    {
        if (view.Proposals.Count > 0)
        {
            yield return new("waiting", view.Proposals.Count, () => Lines.Title(L.Text("等你同意"), view.Proposals.Count));
            foreach (var p in view.Proposals) yield return RoutineParts.Proposal(store, p);
            yield return new("after waiting", null, () => new Border { Height = 16 });
        }
        yield return new("routines", view.Note, () => Lines.Title(L.Text("例行"), action: Parts.HowItWorks(L.Text("例行"), view.Note)));
        if (view.List.Count == 0) yield return new("none", view.Empty, () => Parts.Empty(view.Empty));
        foreach (var r in view.List)
        {
            var open = store.OpenRoutines.Contains(r.N);
            yield return new($"routine {r.N}", (r, open), () => Row(r, open));
            if (open) yield return new($"opened {r.N}", (r, store.Histories.GetValueOrDefault(r.N)), () => Opened(r, store.Histories.GetValueOrDefault(r.N)));
        }
    }

    private Grid Row(Routine r, bool open)
    {
        var words = Lines.Two(r.Name, string.Join(" · ", new[] { r.When, r.Next }.OfType<string>()));
        if (r.Last is var (last, ok)) words.Children.Add(Parts.Text(last, Face.Note, ok ? Theme.Faint : Theme.You, wrap: true));
        var turn = open ? L.Text("收起") : L.Text("展开");
        FrameworkElement now = r.Doing is { } doing ? Parts.Text(doing, Face.Note, Theme.Dim) : Doing(r);
        var see = Parts.Named(Parts.Link(turn, () => _ = store.ShowRoutine(r.N, !open)), L.Text($"{turn}「{r.Name}」"));
        now.VerticalAlignment = see.VerticalAlignment = VerticalAlignment.Center;
        return Menus.Row(Lines.Line(null, words, Parts.Line(4, now, see)), L.Text($"{r.Name} 的更多操作"), () => Menu(r));
    }

    private Button Doing(Routine r)
    {
        Button run = null!;
        run = Parts.Named(Parts.Plain(L.Text("现在做一次"), () => _ = StewardParts.Once(run, () => store.Act(r, RoutineAct.Run))), L.Text($"{L.Text("现在做一次")}「{r.Name}」"));
        return run;
    }

    private IEnumerable<MenuFlyoutItemBase> Menu(Routine r)
    {
        yield return Menus.Item(L.Text("修改…"), () => store.Edit(r));
        yield return r.State == RoutineState.Paused ? Menus.Item(L.Text("恢复例行"), () => _ = store.Act(r, RoutineAct.Resume)) : Menus.Item(L.Text("暂停"), () => _ = store.Act(r, RoutineAct.Pause));
        yield return Menus.Item(L.Text("删除"), () => _ = store.Act(r, RoutineAct.Delete), destroys: true);
    }

    private StackPanel Opened(Routine r, RoutineHistory? history)
    {
        var inside = Parts.Column(12, RoutineParts.Terms(r));
        inside.Margin = new(8, 4, 8, 16);
        if (history is null) return inside;
        var times = Parts.Column(4, Parts.Heading(Parts.Text(L.Text("做过的"), Face.Note, Theme.Dim)));
        if (history.Runs.Count == 0) times.Children.Add(Parts.Text(history.Empty, Face.Note, Theme.Faint, wrap: true));
        foreach (var run in history.Runs) times.Children.Add(Time(run));
        inside.Children.Add(times);
        return inside;
    }

    /// <summary>One time it was done; its draft opens under it.</summary>
    private FrameworkElement Time(RoutineHistory.Run run)
    {
        TextBlock Line() => Parts.Text(run.Line, Face.Note, run.Ok ? Theme.Dim : Theme.You, wrap: true);
        return run.Draft is not { } draft ? Line()
            : Parts.Fold(Line, run.Line, read.Contains(run.Id), open => _ = open ? read.Add(run.Id) : read.Remove(run.Id), () => RoutineParts.Draft(store, draft));
    }
}

/// <summary>What a routine looks like wherever it shows: the page, the conversation, 「今天」.</summary>
internal static class RoutineParts
{
    /// <summary>A routine the steward proposed, or a change of one, as it understood it: the person agrees or not, and to have it another way says so.</summary>
    public static Keyed Proposal(StewardStore store, RoutineProposal p) => new($"proposal {p.N}", p, () =>
    {
        var title = L.Text($"例行提议 {p.N}：{p.Name}");
        Button Act(Func<string, Action, Button> make, string words, RoutineAct act)
        {
            Button button = null!;
            button = Parts.Named(make(words, () => _ = StewardParts.Once(button, () => store.Act(p, act))), L.Text($"{words}「{title}」"));
            return button;
        }
        var change = Parts.Link(L.Text("要改，跟它说"), () => store.Write(L.Text($"例行提议 {p.N}：")));
        change.VerticalAlignment = VerticalAlignment.Center;
        var acts = Parts.Line(8, Act(Parts.Primary, L.Text("同意"), RoutineAct.Agree), Act(Parts.Plain, L.Text("不要"), RoutineAct.Decline), change);
        var card = Ground(Parts.Column(10, Lines.Two(title, p.Changes ?? ""), Terms(p), acts));
        card.Margin = new(0, 0, 0, 10);
        return Parts.Named(card, title);
    });

    public static Grid Terms(RoutineTerms r) => Parts.Facts(
        (L.Text("什么时候"), StewardParts.Readable(r.Next is { } next ? L.Text($"{r.When}，{next}") : r.When)), (L.Text("看什么"), StewardParts.Readable(r.Look)), (L.Text("交什么"), StewardParts.Readable(r.Deliver)));

    /// <summary>A draft whole, on a ground of its own: words to take and use, not the steward speaking.</summary>
    public static Border Draft(StewardStore store, string text)
    {
        var words = new MarkdownView(store.Root.Services.Effects);
        words.Show(text);
        return Ground(words);
    }

    private static Border Ground(UIElement inside) => new() { Child = inside, Background = Theme.Up, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(16, 14, 16, 14) };
}
