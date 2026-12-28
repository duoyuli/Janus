using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>Tasks and chats read from the server a page at a time, newest first (`GET /api/records`): a project's, what a Loop handed out. The end of the list reads the
/// next page (`LoadMore`) until there is none, so every one can be reached. `Refresh` reads again what is already shown, in one request.</summary>
/// <param name="list">The list and its query, e.g. `/api/records?project=w1`.</param>
public sealed class RecordPager(Api api, string list, int pageSize = 50) : Observable
{
    /// <summary>The most the server gives at once.</summary>
    private const int Most = 500;

    private readonly ReadOrder order = new();
    private bool loading;

    public Many<RecordRow> Records { get; private set => Set(ref field, value); } = [];
    /// <summary>The cursor of the next page; null once the last page is in.</summary>
    public string? Next { get; private set => Set(ref field, value); }
    public bool Loaded { get; private set => Set(ref field, value); }
    /// <summary>Why the last read did not come back, until one does: shown where the list goes on, with 「重试」 (`Retry`).</summary>
    public Problem? Problem { get; private set => Set(ref field, value); }

    /// <summary>Read the newest again, as many as are shown (at least a page). A failed read keeps what was shown.</summary>
    public async Task Refresh()
    {
        var n = order.Begin(list);
        if (await Page(Math.Max(pageSize, Records.Count), null) is not { } page || !order.Land(list, n)) return;
        List<RecordRow> merged = [.. page["records"].Array.Select(r => new RecordRow(r))];
        var cursor = page["next"].String;
        // One request reads at most 500: what was read further down stays after the refreshed part, and the next page is still the one after it.
        if (cursor is not null && merged.Count > 0 && Records.ToList().FindIndex(r => r.Id == merged[^1].Id) is >= 0 and var i && i + 1 < Records.Count)
        {
            var seen = merged.Select(r => r.Id).ToHashSet();
            merged.AddRange(Records.Skip(i + 1).Where(r => !seen.Contains(r.Id)));
            cursor = Next;
        }
        Records = [.. merged];
        Next = cursor;
        Loaded = true;
    }

    /// <summary>Read the page after the last one shown, once at a time; nothing when all are in.</summary>
    public async Task LoadMore()
    {
        if (loading) return;
        loading = true;
        try
        {
            while (Next is { } cursor)
            {
                if (await Page(pageSize, cursor) is not { } page) return;
                // A refresh meanwhile moved on: this page is the old list's, and whoever asked for the new one's was turned away.
                if (cursor != Next) continue;
                var known = Records.Select(r => r.Id).ToHashSet();
                Records = [.. Records, .. page["records"].Array.Select(r => new RecordRow(r)).Where(r => !known.Contains(r.Id))];
                Next = page["next"].String;
                return;
            }
        }
        finally
        {
            loading = false;
        }
    }

    /// <summary>Read what failed again: the next page once the list is in, else the list.</summary>
    public Task Retry() => Loaded && Next is not null ? LoadMore() : Refresh();

    /// <summary>One page; null when it failed.</summary>
    private async Task<Json?> Page(int limit, string? cursor)
    {
        try
        {
            var page = await api.Get($"{list}&limit={Math.Min(limit, Most)}{(cursor is null ? "" : $"&cursor={Api.Q(cursor)}")}");
            Problem = null;
            return page;
        }
        catch (ApiException e)
        {
            Problem = Problem.Of(e) with { Context = L.Text("读取任务记录失败") };
            return null;
        }
    }
}
