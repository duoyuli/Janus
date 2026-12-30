using Janus.Base;
using Janus.Design;
using Janus.State;
using Janus.Wire;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Steward;

/// <summary>今天: what waits for the person's go, the follow-ups due first, and what was handed off lately with how it stands.</summary>
internal sealed partial class StewardToday : View
{
    /// <summary>How many follow-ups show here; the rest are on their own tab.</summary>
    private const int Most = 3;

    private readonly StewardStore store;
    private readonly KeyedPanel rows = new();

    public StewardToday(StewardStore store)
    {
        this.store = store;
        Content = rows;
        Watch(store, Draw, nameof(StewardStore.Read), nameof(StewardStore.Changes));
        // The names in it.
        Watch(store.Root, Draw, nameof(AppStore.Setup));
    }

    private void Draw()
    {
        if (store.View is { } view) rows.Show(Rows(view));
    }

    private IEnumerable<Keyed> Rows(StewardView view)
    {
        var (work, follow) = (view.Handoffs, view.FollowUps);
        if (work.Drafts.Count + view.Plans.Count + view.Routines.Proposals.Count > 0)
        {
            yield return new("waiting", view.Waiting, () => Lines.Title(L.Text("等你确认"), view.Waiting));
            foreach (var d in work.Drafts)
            {
                var line = L.Text($"{store.Place(store.Choice(d).Project, d.ProjectName)}，{store.Doer(d) ?? L.Text("还没选交给谁")}");
                var ready = store.Doer(d) is not null;
                yield return new("draft " + d.Id, (d, line, ready), () => Draft(d, line, ready));
            }
            foreach (var p in view.Routines.Proposals) yield return RoutineParts.Proposal(store, p);
            foreach (var p in view.Plans) yield return new("plan " + p.Id, null, () => new TidyCard(store, p));
            yield return new("after waiting", null, () => new Border { Height = 26 });
        }
        var all = follow.Open.Count > Most ? follow.Open.Count : 0;
        yield return new("follow", all, () => Lines.Title(L.Text("要跟进的"), action: all == 0 ? null : Parts.Link(L.Text($"全部 {all} 条"), () => store.Tab = StewardTab.FollowUps)));
        if (follow.Open.Count == 0) yield return new("no follow-ups", follow.Line, () => Quiet(follow.Line));
        foreach (var f in follow.Open.Take(Most)) yield return StewardFollowUps.Row(store, f);
        yield return new("out", (work.Flow, work.DispatchedNote), () =>
        {
            var title = Lines.Title(L.Text("交出去的"), action: Parts.HowItWorks(L.Text("交活"), work.Flow));
            title.Margin = new(0, 26, 0, 6);
            ToolTipService.SetToolTip(title, work.DispatchedNote);
            return title;
        });
        if (work.Dispatched.Count == 0) yield return new("none out", null, () => Quiet(L.Text("最近没有。对它说一件要做的事，它写好要什么，交给接口人，或你点名的 Agent、团队。")));
        foreach (var d in work.Dispatched)
            yield return new("out " + d.Record.Id, d, () => Lines.Line(null, Lines.Two(d.Title, d.Line), Parts.Tag(d.State, d.Tone), d.Title, () => store.Open(d.Record.Id, d.Record.Owner)));
    }

    private FrameworkElement Draft(StewardDraft d, string line, bool ready)
    {
        var look = Parts.Named(Parts.Plain(L.Text("看看"), () => store.Seek(d.Id)), L.Text($"{L.Text("看看")}：{d.Title}"));
        Button go = null!;
        go = Parts.Named(Parts.Primary(L.Text("派出"), () => _ = StewardParts.Once(go, () => store.Dispatch(d))), L.Text($"{L.Text("派出")}：{d.Title}"));
        go.IsEnabled = ready;
        var acts = Parts.Line(8, look, go);
        acts.VerticalAlignment = VerticalAlignment.Center;
        return Lines.Line(null, Lines.Two(d.Title, line), acts);
    }

    private static TextBlock Quiet(string text) => Parts.Text(text, color: Theme.Dim, wrap: true);
}
