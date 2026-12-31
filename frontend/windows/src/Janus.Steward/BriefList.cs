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
        yield return new("more", more, () => Line(Parts.Row(6, 1, Parts.Symbol(Icon.Plus, 9), Parts.Text(L.Text("再加一份"), Face.Note, Theme.Dim)), L.Text("再加一份"), more, store.AskForBrief, 34));
    }

    /// <summary>What sets the others apart from the brief of each day: a line, and under it what they are, fainter than any of their names.</summary>
    private static StackPanel Asked()
    {
        var over = Parts.Column(10, new Border { Height = 1, Background = Theme.Line }, Parts.Heading(Parts.Text(L.Text("你另外让它写的"), Face.Fine, Theme.Faint)));
        over.Margin = new(8, 10, 8, 4);
        return over;
    }

    private Keyed Row(BriefRow r)
    {
        var on = store.BriefShown == r;
        return new($"brief {r.N}", (r.Kind, r.Name, r.Line, (r.On, r.Fresh, r.Failed), on), () =>
        {
            var asks = r.Kind == BriefKind.Proposal;
            var fresh = r.Fresh ? Parts.Text(L.Text("新"), Face.Fine, Theme.Accent) : null;
            if (fresh is not null) (fresh.VerticalAlignment, fresh.Margin) = (VerticalAlignment.Top, new(0, 6, 0, 0));
            var line = Parts.Row(6, 0, Words(r, on), fresh);
            var button = Line(line, r.Name, on, () => _ = store.ShowBrief(r), 48);
            if (asks && !on) line.Background = Theme.YouGround;
            var says = string.Join(L.Text("，"), new[] { r.Line, r.Fresh ? L.Text("新") : "" }.Where(s => s.Length > 0));
            AutomationProperties.SetHelpText(button, says);
            // Whole here, where the list cuts it short.
            ToolTipService.SetToolTip(button, $"{r.Name}\n{says}");
            return button;
        });
    }

    /// <summary>Its name, and under it when it is written and how it stands, which is as dark as it has to be on the ground of the one that shows (<paramref name="on"/>).</summary>
    public static StackPanel Words(BriefRow r, bool on = false, bool wrap = false)
    {
        var words = Parts.Column(2, Parts.Text(r.Name, Face.Strong, r.On ? Theme.Ink : Theme.Dim, wrap: wrap), Parts.Text(r.Line, Face.Fine, r.Failed || r.Kind == BriefKind.Proposal ? Theme.You : on ? Theme.Dim : Theme.Faint));
        words.VerticalAlignment = VerticalAlignment.Center;
        return words;
    }

    private Button Line(Grid line, string label, bool on, Action pick, double height) => StewardParts.Entry(line, label, on, () =>
    {
        pick();
        picked?.Invoke();
    }, height);
}
