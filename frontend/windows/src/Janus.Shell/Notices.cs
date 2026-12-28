using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Shell;

/// <summary>What the app tells the person over the page: a word on something done, for a moment; what went wrong, with what to do, until it is closed; the service
/// gone for a while. While an editor covers the window, what goes wrong in it is told there.</summary>
internal sealed partial class Notices : View
{
    /// <summary>How long the service may be gone before it is said: a moment of it is a restart.</summary>
    private static readonly TimeSpan Patience = TimeSpan.FromSeconds(6);

    private readonly AppStore store;
    private readonly string? sheet;
    private readonly KeyedPanel cards = new() { Spacing = 8, MaxWidth = 380 };

    /// <param name="sheet">The editor it is in; null for the window's.</param>
    public Notices(AppStore store, string? sheet = null)
    {
        (this.store, this.sheet) = (store, sheet);
        if (sheet is not null) cards.MaxWidth = double.PositiveInfinity;
        Content = cards;
        Watch(store, Draw, nameof(AppStore.Toast), nameof(AppStore.Problems), nameof(AppStore.ServiceLostAt), nameof(AppStore.Sheet));
    }

    private void Draw()
    {
        var all = new List<Keyed>();
        if (store.Sheet?.Id != sheet)
        {
            cards.Show(all);
            return;
        }
        if (store.Toast is { } toast) all.Add(new("toast", toast, () => Told(Card(Parts.Text(toast, wrap: true)), toast)));
        if (store.ServiceLostAt is { } since)
        {
            var left = Patience - (DateTime.UtcNow - since);
            if (left > TimeSpan.Zero) Later(left);
            else all.Add(new("lost", null, () => Told(Card(Parts.Column(4, Parts.Text(L.Text("连不上 Janus 服务"), Face.Strong),
                Parts.Text(L.Text("一直连不上的话，退出 Janus 再打开；服务的日志里有原因。"), Face.Note, Theme.Dim, wrap: true))), L.Text("连不上 Janus 服务"))));
        }
        all.AddRange(store.ProblemsIn(sheet).Select(p => new Keyed(p.Key ?? $"asked {p.Problem.Title} {p.Problem.Context}", p, () => Told(Trouble(p), p.Problem.Title))));
        cards.Show(all);
    }

    private async void Later(TimeSpan wait)
    {
        await Task.Delay(wait);
        if (IsLoaded) Draw();
    }

    private Border Trouble(Raised raised)
    {
        var close = Parts.Symbol(Icon.Close, L.Text("关闭"), () => store.Dismiss(raised), Theme.Faint, 10);
        close.VerticalAlignment = VerticalAlignment.Top;
        return Card(Parts.Row(6, 0, new ProblemView(raised.Problem, store, raised.Retry), close));
    }

    private static Border Card(UIElement content) =>
        new() { Child = content, Background = Theme.Up, BorderBrush = Theme.Line2, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(14, 10, 12, 12), MinWidth = 220 };

    /// <summary>Read out as it comes.</summary>
    private static Border Told(Border card, string words)
    {
        AutomationProperties.SetLiveSetting(card, AutomationLiveSetting.Polite);
        return Parts.Named(card, words);
    }
}
