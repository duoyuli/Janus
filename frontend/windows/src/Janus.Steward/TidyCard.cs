using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>A plan to tidy a folder, to look at before it runs: what it does in sum, and once opened why, its changes grouped as the steward grouped them (a group's box keeps or leaves out all of it,
/// and it opens into its changes, each with its own box) and what running it never does.</summary>
internal sealed partial class TidyCard : View
{
    private readonly StewardStore store;
    private readonly string id;
    private readonly KeyedPanel rows = new();
    private readonly KeyedPanel changes = new() { Spacing = 10, Margin = new(8, 2, 8, 14) };
    private readonly HashSet<string> opened = [];
    private bool busy;

    public TidyCard(StewardStore store, TidyPlan plan)
    {
        (this.store, id) = (store, plan.Id);
        Content = rows;
        Watch(store, Draw, nameof(StewardStore.Read), nameof(StewardStore.Planned), nameof(StewardStore.LeftOut));
    }

    private TidyPlan? Plan => store.View?.Plans.FirstOrDefault(p => p.Id == id);

    private void Draw()
    {
        if (Plan is not { } plan) return;
        var open = store.Planned.Contains(id);
        rows.Show([
            new("head", (plan.Source, plan.Line, open), () =>
            {
                var words = open ? L.Text("收起") : L.Text("看方案");
                var turn = Parts.Named(Parts.Plain(words, () => store.ShowPlan(id, !open)), L.Text($"{words}「{plan.Source}」"));
                turn.VerticalAlignment = VerticalAlignment.Center;
                return Lines.Line(null, Lines.Two(L.Text($"收拾「{plan.Source}」"), plan.Line), turn);
            }),
            .. open ? [new Keyed("changes", null, () => changes)] : Array.Empty<Keyed>(),
        ]);
        if (open) changes.Show(Changes(plan));
    }

    private IEnumerable<Keyed> Changes(TidyPlan plan)
    {
        var without = store.Without(id);
        if (plan.Why.Length > 0) yield return new("why", plan.Why, () => Parts.Text(plan.Why, color: Theme.Dim, wrap: true));
        foreach (var g in plan.Groups)
        {
            var (kept, open) = (g.Changes.Count(c => !without.Contains(c.Index)), opened.Contains(g.Name));
            yield return new("group " + g.Name, (g, kept, open), () => Group(g, kept, open));
            if (!open) continue;
            foreach (var c in g.Changes) yield return new($"change {c.Index}", (c, without.Contains(c.Index)), () => Change(c, !without.Contains(c.Index)));
        }
        yield return new("keeps", plan.Keeps, () => Parts.Column(2, [.. plan.Keeps.Select(k => Parts.Text(k, Face.Note, Theme.Faint, wrap: true))]));
        var (all, on) = (plan.Groups.Sum(g => g.Changes.Count), plan.Groups.Sum(g => g.Changes.Count(c => !without.Contains(c.Index))));
        yield return new("acts", (all, on, busy), () =>
        {
            var run = Parts.Primary(busy ? L.Text("正在收拾…") : on == all ? L.Text("全部执行") : L.Text($"执行选中的 {on} 项"), () => Do(store.Run));
            var no = Parts.Plain(L.Text("不用了"), () => Do(store.Dismiss));
            (run.IsEnabled, no.IsEnabled) = (!busy && on > 0, !busy);
            return Parts.Line(8, run, no);
        });
    }

    private Grid Group(TidyPlan.Group g, int kept, bool open)
    {
        // Some of it left out, a click leaves out the rest.
        var box = StewardParts.Box(g.Name, kept > 0, on => store.Keep(id, g.Changes.Select(c => c.Index), on));
        var words = open ? L.Text("收起") : L.Text("看每一项");
        var turn = Parts.Named(Parts.Link(words, () =>
        {
            if (!opened.Remove(g.Name)) opened.Add(g.Name);
            Draw();
        }), L.Text($"{words}「{g.Name}」"));
        turn.VerticalAlignment = VerticalAlignment.Top;
        return Parts.Row(10, 1, box, Lines.Two(g.Name, kept > 0 && kept < g.Changes.Count ? L.Text($"{g.Line}，选了 {kept} 项") : g.Line), turn);
    }

    private Grid Change(TidyPlan.Change c, bool on)
    {
        var icon = Parts.Symbol(c.Kind switch { TidyChange.Mkdir => Icon.NewFolder, TidyChange.Trash => Icon.Trash, _ => Icon.MoveTo }, 13, Theme.Faint);
        (icon.VerticalAlignment, icon.Margin) = (VerticalAlignment.Top, new(0, 3, 0, 0));
        var row = Parts.Row(8, 2, StewardParts.Box(c.Line, on, to => store.Keep(id, [c.Index], to)), icon, StewardParts.Readable(c.Line, Face.MonoText));
        row.Margin = new(28, 0, 0, 0);
        return row;
    }

    private async void Do(Func<TidyPlan, Task> run)
    {
        if (busy || Plan is not { } plan) return;
        busy = true;
        Draw();
        try { await run(plan); }
        finally
        {
            busy = false;
            Draw();
        }
    }
}
