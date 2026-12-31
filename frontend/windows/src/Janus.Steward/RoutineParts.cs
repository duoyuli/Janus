using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>What the person asked the steward to write from then on, wherever it shows: the page of the briefs, the conversation, 「今天」. It goes by its own name there.</summary>
internal static class RoutineParts
{
    /// <summary>One the steward proposed, or a change of one, as it understood it, in the conversation and under 「今天」.</summary>
    public static Keyed Proposal(StewardStore store, RoutineProposal p) => new($"proposal {p.N}", p, () =>
    {
        var card = Ground(Parts.Column(10, Lines.Two(p.Name, p.Changes ?? ""), Terms(p), Answers(store, p)));
        card.Margin = new(0, 0, 0, 10);
        return Parts.Named(card, p.Name);
    });

    /// <summary>The person agrees or not, and to have it another way says so.</summary>
    public static Flow Answers(StewardStore store, RoutineProposal p)
    {
        Button Act(Func<string, Action, Button> make, string words, RoutineAct act)
        {
            Button button = null!;
            button = Parts.Named(make(words, () => _ = StewardParts.Once(button, () => store.Act(p, act))), L.Text($"{words}「{p.Name}」"));
            return button;
        }
        var change = Parts.Link(L.Text("要改，跟它说"), () => store.Write(L.Text($"关于「{p.Name}」：")));
        return new() { Children = { Act(Parts.Primary, L.Text("同意"), RoutineAct.Agree), Act(Parts.Plain, L.Text("不要"), RoutineAct.Decline), change } };
    }

    /// <summary>What it understood: when, what it looks at and what it writes.</summary>
    public static Grid Terms(RoutineTerms r) => Parts.Facts(
        (L.Text("什么时候"), StewardParts.Readable(r.Next is { } next ? L.Text($"{r.When}，{next}") : r.When)), (L.Text("看什么"), StewardParts.Readable(r.Look)), (L.Text("写成"), StewardParts.Readable(r.Deliver)));

    /// <summary>A draft whole, on a ground of its own: words to take and use, not the steward speaking.</summary>
    public static Border Draft(StewardStore store, string text)
    {
        var words = new MarkdownView(store.Root.Services.Effects);
        words.Show(text);
        return Ground(words);
    }

    private static Border Ground(UIElement inside) => new() { Child = inside, Background = Theme.Up, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(16, 14, 16, 14) };
}
