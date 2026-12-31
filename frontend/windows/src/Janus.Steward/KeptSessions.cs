using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>The conversations with Agents kept whole for the steward to look up: how many, a field to find one, and each to delete. Every line is the server's.</summary>
internal sealed partial class KeptSessions : View
{
    private readonly StewardStore store;
    private readonly string source;
    private readonly KeyedPanel head = new(), rows = new() { Spacing = 8 };
    private readonly TextField find;
    private int? count;

    public KeptSessions(StewardStore store, string source)
    {
        (this.store, this.source) = (store, source);
        find = new(L.Text("在存下的会话里找"), store.KeptWords, typed => _ = store.FindKept(typed), L.Text("在存下的会话里找")) { MaxWidth = 320, HorizontalAlignment = HorizontalAlignment.Left, MinWidth = 240 };
        var all = Parts.Column(8, head, find, rows);
        all.Margin = new(0, 12, 0, 0);
        Content = all;
        Watch(store, Draw, nameof(StewardStore.Read), nameof(StewardStore.Kept));
    }

    private void Draw()
    {
        if (store.View?.Sources.FirstOrDefault(s => s.Id == source)?.Kept is not { } kept) return;
        head.Show([new("head", kept, () => Parts.Column(1, Parts.Text(kept.Line), Parts.Text(kept.Note, Face.Note, Theme.Faint, wrap: true)))]);
        find.Visibility = rows.Visibility = kept.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        // More were read in, or some went: the list is another.
        if (count != kept.Count)
        {
            count = kept.Count;
            if (kept.Count > 0) _ = store.LoadKept(store.Kept.Value?.Rows.Count ?? 0);
        }
        rows.Show(Rows());
    }

    private IEnumerable<Keyed> Rows()
    {
        if (store.Kept.Problem is { } problem) yield return new("problem", problem, () => ProblemView.Note(problem, store.Root, () => store.LoadKept()));
        if (store.Kept.Value is not { } list) yield break;
        if (list.Empty is { } empty) yield return new("empty", empty, () => Parts.Text(empty, Face.Note, Theme.Faint));
        foreach (var session in list.Rows)
            yield return new($"kept {session.N}", session, () => Parts.Row(10, 0, Lines.Two(session.Title, session.Detail), StewardParts.Link(L.Text("删除"), L.Text($"{L.Text("删除")}「{session.Title}」"), () => store.DropKept(session))));
        if (list.Next is { } next) yield return new("more", next, () =>
        {
            Button more = null!;
            more = Parts.Plain(L.Text("显示更多"), () => _ = StewardParts.Once(more, () => store.LoadKept(next)));
            more.HorizontalAlignment = HorizontalAlignment.Left;
            return more;
        });
    }
}
