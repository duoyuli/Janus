using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;

namespace Janus.Steward;

/// <summary>What the steward suggests on a line the person wrote: the line as it is and as it would be, and why; taken or let go.</summary>
internal sealed partial class SuggestionCard : UserControl
{
    /// <param name="onItsPage">It is under the page it is on, which needs no naming.</param>
    public SuggestionCard(StewardStore store, WikiSuggestion s, bool onItsPage = false)
    {
        IsTabStop = false;
        Button take = null!, leave = null!;
        async void Answer(bool adopt)
        {
            (take.IsEnabled, leave.IsEnabled) = (false, false);
            await store.Answered(s, adopt);
            (take.IsEnabled, leave.IsEnabled) = (true, true);
        }
        take = Parts.Named(Parts.Primary(L.Text("采纳"), () => Answer(true)), L.Text($"{L.Text("采纳")}「{s.Title}」"));
        leave = Parts.Named(Parts.Plain(L.Text("不用"), () => Answer(false)), L.Text($"{L.Text("不用")}「{s.Title}」"));
        var lines = new Border { CornerRadius = Radius.Field, Child = Parts.Column(0, Side("−", s.Was, Theme.Del), Side("+", s.Text, Theme.Add)) };
        var head = new Flow { Across = 4, Children = { Parts.Text(s.Line, color: Theme.Dim) } };
        if (!onItsPage) head.Children.Add(StewardParts.Page(store.Wiki, new(s.Page, s.Title)));
        Content = new Border
        {
            Background = Theme.YouGround, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(16, 14, 16, 14), Margin = new(0, 0, 0, 8),
            Child = Parts.Column(8, head, lines,
                s.Why.Length == 0 ? null : Parts.Text(s.Why, color: Theme.Dim, wrap: true), Parts.Line(8, take, leave)),
        };
    }

    private static Grid? Side(string sign, string text, SolidColorBrush color)
    {
        if (text.Length == 0) return null;
        var mark = Parts.Text(sign, Face.Note);
        mark.VerticalAlignment = VerticalAlignment.Top;
        var words = Parts.Row(8, 1, mark, StewardParts.Readable(text, Face.Note));
        words.Padding = new(10, 4, 10, 4);
        return new() { Children = { new Border { Background = color, Opacity = 0.15 }, words } };
    }
}
