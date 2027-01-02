using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>记录: everything the steward did, by day, the newest first, each to undo where that can be.</summary>
internal sealed partial class StewardActivity : View
{
    private readonly StewardStore store;
    private readonly KeyedPanel rows = new() { First = StewardPanel.InView };

    public StewardActivity(StewardStore store)
    {
        this.store = store;
        Content = rows;
        Watch(store, Draw, nameof(StewardStore.Read));
    }

    private void Draw()
    {
        if (store.View is { } view) rows.Show(Rows(view));
    }

    private IEnumerable<Keyed> Rows(StewardView view)
    {
        yield return new("intro", null, () => Parts.Intro(L.Text("管家做的每件事都记在这里，能撤销的在这里撤销。")));
        if (view.Activity.Count == 0) yield return new("none", null, () => Parts.Empty(L.Text("还没有。")));
        foreach (var (at, day) in view.Activity.Index())
        {
            yield return new($"day {day.Day}", at == 0, () =>
            {
                var title = Lines.Title(day.Day);
                title.Margin = new(0, at == 0 ? 8 : 22, 0, 6);
                return title;
            });
            foreach (var act in day.Rows) yield return new($"act {act.Id}", act, () => Row(act));
        }
    }

    private FrameworkElement Row(StewardAct act)
    {
        var line = StewardParts.Readable(act.Line);
        UIElement? end = null;
        if (act.Undone)
        {
            StewardParts.Struck(line);
            end = Parts.Text(act.Undo.Done, Face.Note, Theme.Faint);
        }
        else if (act.Undoes is { } id) end = StewardParts.Link(act.Undo.Do, L.Text($"{act.Undo.Do}：{act.Line}"), () => store.Undo(id));
        else if (act.Brief is { } brief) end = StewardParts.Link(L.Text("看"), L.Text($"{L.Text("看")}：{act.Line}"), () => store.ShowBrief(brief));
        else if (act.Routine is var (n, draft)) end = StewardParts.Link(L.Text("看"), L.Text($"{L.Text("看")}：{act.Line}"), () => store.ShowRoutine(n, draft));
        var at = Parts.Text(act.At, Face.MonoText, Theme.Faint);
        at.VerticalAlignment = VerticalAlignment.Top;
        var row = Lines.Line(at, Parts.Column(1, line, Parts.Text(act.Kind, Face.Note, Theme.Faint)), end);
        if (act.Detail.Length > 0) ToolTipService.SetToolTip(row, act.Detail);
        return row;
    }
}
