using Janus.Base;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Design;

/// <summary>What went wrong, laid out the same wherever it shows (over the page, in a sheet, on an Agent's row): what happened, what to do, the buttons that do it, and
/// the details with copying and reporting them. Only the server's words, never the app's guesses.</summary>
public sealed partial class ProblemView : UserControl
{
    private readonly Problem problem;
    private readonly IProblemHost host;
    private readonly Func<Task>? retry;
    private readonly string? here;
    private bool detail;

    /// <param name="retry">What 「重试」 does here; null where there is none.</param>
    /// <param name="here">The place it is shown in, by the server's name: a button to it is left out.</param>
    public ProblemView(Problem problem, IProblemHost host, Func<Task>? retry = null, string? here = null)
    {
        (this.problem, this.host, this.retry, this.here) = (problem, host, retry, here);
        IsTabStop = false;
        Draw();
    }

    /// <summary>The same on a quiet ground of its own, under what it is about.</summary>
    public static Border Note(Problem problem, IProblemHost host, Func<Task>? retry = null, string? here = null) =>
        new() { Child = new ProblemView(problem, host, retry, here), Background = Theme.Alarm, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Control, Padding = new(10) };

    /// <summary>The server's buttons this place can do, and 「重试」 where it can try again and the server named no way to.</summary>
    private IEnumerable<Problem.Button> Buttons()
    {
        var shown = problem.Actions.Where(a => !(a.Target is Problem.Target.Open(var place, _) && place == here) && host.Can(a.Target, retry)).ToList();
        if (retry is not null && !shown.Any(a => a.Target is Problem.Target.Retry or Problem.Target.Resume)) shown.Add(new(L.Text("重试"), new Problem.Target.Retry()));
        return shown;
    }

    private void Draw()
    {
        // A fault not the person's: reporting it is offered beside the buttons, not only in the details.
        var reportable = problem.Owner is Problem.Party.Janus or Problem.Party.Unknown;
        var icon = problem.Owner switch { Problem.Party.Wait => Icon.Clock, Problem.Party.User => Icon.Warning, _ => Icon.Blocked };
        var title = Parts.Text(problem.Title, Face.NoteStrong, wrap: true);
        title.IsTextSelectionEnabled = true;
        var mark = Parts.Symbol(icon, 14, Theme.You);
        (mark.VerticalAlignment, mark.Margin) = (VerticalAlignment.Top, new(0, 2, 0, 0));
        var buttons = new Flow();
        foreach (var a in Buttons())
        {
            void Act() => _ = host.Perform(a.Target, retry);
            buttons.Children.Add(buttons.Children.Count == 0 ? Parts.Primary(a.Label, Act) : Parts.Plain(a.Label, Act));
        }
        if (reportable && !problem.HasDetail) buttons.Children.Add(Report());
        if (problem.HasDetail)
            buttons.Children.Add(Parts.Link(detail ? L.Text("收起详细信息") : L.Text("详细信息"), () =>
            {
                detail = !detail;
                Draw();
                this.Descendant<Button>(b => b.Content is TextBlock)?.Focus(FocusState.Programmatic);
            }));
        TextBlock? fix = null;
        if (problem.Fix.Length > 0)
        {
            fix = Parts.Text(problem.Fix, Face.Note, Theme.Dim, wrap: true);
            fix.IsTextSelectionEnabled = true;
        }
        var under = Parts.Column(6, fix, buttons.Children.Count == 0 ? null : buttons, detail ? Detail() : null);
        under.Margin = new(22, 0, 0, 0);
        Content = Parts.Column(6, problem.Context is { } context ? Parts.Text(context, Face.Fine, Theme.Dim, wrap: true) : null, Parts.Row(8, 1, mark, title), under.Children.Count == 0 ? null : under);
    }

    private Button Report() => Parts.Plain(L.Text("反馈这个问题"), () => _ = host.Report(problem));

    private Border Detail()
    {
        var text = Parts.Text(problem.Detail, Face.MonoText, Theme.Dim, wrap: true);
        text.IsTextSelectionEnabled = true;
        return new()
        {
            Child = Parts.Column(8, new ScrollViewer { Content = text, MaxHeight = 140 }, Parts.Line(8, Parts.Plain(L.Text("复制"), () => host.Copy(problem.Copied)), Report())),
            Background = Theme.Over, CornerRadius = Radius.Control, Padding = new(8),
        };
    }
}
