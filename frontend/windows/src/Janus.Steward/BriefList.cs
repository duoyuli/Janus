using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>What the steward writes from time to time, to pick one: the brief of each day, then what it proposed and the others the person asked for, and one more to ask for.</summary>
/// <remarks>It is at the left of the page, and where there is no room for that, under the button over it.</remarks>
internal sealed partial class BriefList : View
{
    private readonly StewardStore store;
    private readonly Action? picked;
    private readonly KeyedPanel rows = new() { Spacing = 1 };

    /// <param name="picked">Told as the person picks one.</param>
    public BriefList(StewardStore store, Action? picked = null)
    {
        (this.store, this.picked) = (store, picked);
        Content = rows;
        Watch(store, Draw, nameof(StewardStore.Read), nameof(StewardStore.BriefPage));
    }

    private void Draw()
    {
        if (store.View is { } view) rows.Show(Rows(view));
    }

    private IEnumerable<Keyed> Rows(StewardView view)
    {
        foreach (var r in view.BriefRows)
        {
            yield return Row(r);
            if (r.Kind == BriefKind.Daily) yield return new("asked", null, Asked);
        }
        var more = store.BriefPage is BriefPage.More;
        yield return new("more", more, () => Line(Parts.Row(8, 1, Parts.Symbol(Icon.Plus, 11), Parts.Text(L.Text("再加一份"), color: Theme.Dim)), L.Text("再加一份"), more, store.AskForBrief, 36));
    }

    private static TextBlock Asked()
    {
        var over = Parts.Heading(Parts.Text(L.Text("你另外让它写的"), Face.Note, Theme.Faint));
        over.Margin = new(8, 14, 8, 4);
        return over;
    }

    private Keyed Row(BriefRow r)
    {
        var on = store.BriefShown == r;
        return new($"brief {r.N}", (r.Kind, r.Name, r.Line, (r.On, r.Fresh, r.Failed), on), () =>
        {
            var asks = r.Kind == BriefKind.Proposal;
            var quiet = on ? Theme.Dim : Theme.Faint;
            var fresh = r.Fresh ? Parts.Text(L.Text("新"), Face.Fine, Theme.Accent) : null;
            if (fresh is not null) (fresh.VerticalAlignment, fresh.Margin) = (VerticalAlignment.Top, new(0, 6, 0, 0));
            var words = Parts.Column(1, Parts.Text(r.Name, Face.Strong, r.On ? Theme.Ink : quiet), Parts.Text(r.Line, Face.Note, asks || r.Failed ? Theme.You : quiet));
            words.VerticalAlignment = VerticalAlignment.Center;
            var line = Parts.Row(6, 0, words, fresh);
            var button = Line(line, r.Name, on, () => _ = store.ShowBrief(r), 48);
            if (asks && !on) line.Background = Theme.YouGround;
            var says = string.Join(L.Text("，"), new[] { r.Line, r.Fresh ? L.Text("新") : "" }.Where(s => s.Length > 0));
            AutomationProperties.SetHelpText(button, says);
            // Whole here, where the list cuts it short.
            ToolTipService.SetToolTip(button, $"{r.Name}\n{says}");
            return button;
        });
    }

    private Button Line(Grid line, string label, bool on, Action pick, double height) => StewardParts.Entry(line, label, on, () =>
    {
        pick();
        picked?.Invoke();
    }, height);
}
