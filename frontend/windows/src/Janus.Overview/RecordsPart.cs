using Janus.Base;
using Janus.Design;
using Janus.State;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Janus.Overview;

/// <summary>Every record of a list, read on at its end, those that wait on the person first.</summary>
public sealed partial class RecordsPart : View
{
    private readonly AppStore store;
    private readonly RecordPager pager;
    private readonly KeyedPanel list = new();
    private int read = -1;

    /// <param name="from">The list and its query, e.g. `/api/records?project=w1`.</param>
    public RecordsPart(AppStore store, string from)
    {
        this.store = store;
        pager = new(store.Api, from);
        Content = list;
        Watch(pager, Draw);
        Watch(store, Draw, nameof(AppStore.Renaming), nameof(AppStore.Setup));
        // The sidebar is read again whenever a record changes: so is this.
        Watch(store, Follow, nameof(AppStore.ListsReads));
    }

    private void Follow()
    {
        if (read == store.ListsReads) return;
        read = store.ListsReads;
        _ = pager.Refresh();
    }

    private void Draw()
    {
        var (waiting, rest) = (pager.Records.Where(r => r.Waiting > 0).ToList(), pager.Records.Where(r => r.Waiting == 0).ToList());
        var all = new List<Keyed>();
        if (waiting.Count > 0) all.Add(new("waiting", waiting.Count, () => Lines.Title(L.Text("等你"), waiting.Count)));
        all.AddRange(waiting.Select(r => RecordLine.Of(store, r)));
        if (rest.Count > 0)
            all.Add(new("rest", waiting.Count > 0, () => new Border { Child = Lines.Title(waiting.Count > 0 ? L.Text("其他") : L.Text("全部")), Margin = new(0, waiting.Count > 0 ? 26 : 0, 0, 0) }));
        all.AddRange(rest.Select(r => RecordLine.Of(store, r)));
        if (pager.Problem is { } problem) all.Add(new("problem", problem, () => new Border { Child = ProblemView.Note(problem, store, pager.Retry), Margin = new(0, 10, 0, 0) }));
        else if (pager.Next is { } next) all.Add(new("more", next, () => More(pager)));
        else if (!pager.Loaded) all.Add(new("reading", null, () => Parts.Reading()));
        else if (pager.Records.Count == 0) all.Add(new("none", null, () => Parts.Text(L.Text("还没有内容。在上面写一句就能开始。"), color: Theme.Dim, wrap: true)));
        list.Show(all);
    }

    /// <summary>The end of what is read: it reads on once it is scrolled to, not all pages at once. Made anew for each page, so one still in view reads the next.</summary>
    public static Border More(RecordPager pager)
    {
        var end = new Border { Child = new ProgressRing { Width = 16, Height = 16 }, Padding = new(0, 12, 0, 12) };
        end.EffectiveViewportChanged += (sender, e) => { if (e.BringIntoViewDistanceY < end.ActualHeight && e.EffectiveViewport.Height > 0) _ = pager.LoadMore(); };
        return Parts.Named(end, L.Text("正在读取…"));
    }
}
