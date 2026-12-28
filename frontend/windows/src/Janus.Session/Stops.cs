using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Session;

/// <summary>What a record's state asks the person to know and to do, over the composer: it failed, Janus paused it, it stopped short and can go on, an Agent ran out of quota.</summary>
internal static class Stops
{
    public static IEnumerable<Keyed> Of(RecordModel run)
    {
        var view = run.View;
        // Out of quota a chat has failed, and may be waiting for its answer with its session closed: the card says both what went wrong and how it goes on.
        var asked = run.Replay is null && run.OutOfQuota.Count > 0;
        if (!asked && view is { Status: "failed", Problem: { } problem })
            yield return new("problem", problem, () => ProblemView.Note(run.Owner == Owner.Solo ? problem with { Context = L.Text("会话已结束") } : problem, run.Root));
        if (view.PauseNote is { } paused)
        {
            var may = view.May("resume").Ok;
            yield return new("paused", (paused, may), () => ProblemView.Note(paused, run.Root, may ? () => run.Act(Json.Of(("type", "resume"))) : null));
        }
        if (!asked && view.ResumeNote is { } words)
        {
            var may = view.May("resumeRun");
            yield return new("resume", (words, may), () =>
            {
                var go = Parts.Primary(L.Text("从中断处继续"), () => _ = run.Act(Json.Of(("type", "resumeRun"))));
                go.IsEnabled = may.Ok;
                return Slab(Parts.Row(12, 0, Parts.Text(words, Face.Note, wrap: true), Parts.Helped(go, may.Why)));
            });
        }
        if (view.TokenNote is { } tokens) yield return new("tokens", tokens, () => Parts.Text(tokens, Face.Note, Theme.Faint, wrap: true));
        // An earlier moment asks nothing.
        if (run.Replay is not null) yield break;
        foreach (var answer in run.OutOfQuota) yield return new($"quota {answer.Wait.Key}", answer.Wait, () => new QuotaCard(run, answer));
    }

    /// <summary>The ground of what waits on the person.</summary>
    public static Border Slab(UIElement inside) => new() { Child = inside, Background = Theme.YouGround, BorderBrush = Theme.Edge, BorderThickness = new(1), CornerRadius = Radius.Pane, Padding = new(16, 14, 16, 14) };
}
