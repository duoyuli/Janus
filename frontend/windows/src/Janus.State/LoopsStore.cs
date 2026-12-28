using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>The form of a Loop: <paramref name="Loop"/>, or a new one in <paramref name="Project"/>.</summary>
public sealed record LoopSheet(string Project, Loop? Loop = null) : Sheet("loop:" + (Loop?.Id ?? "new"));

/// <summary>The last wakes of a Loop, newest first. There may be more when as many came as were asked for (<paramref name="Limit"/>).</summary>
public sealed record LoopLog(string Loop, int Limit, Many<LoopWake> Wakes)
{
    internal const int First = 20;
    /// <summary>The most the server gives.</summary>
    internal const int Most = 200;
    public bool More => Wakes.Count == Limit && Limit < Most;
}

/// <summary>Every project's Loops with what each is doing now (`GET /api/loops`), making and changing them, waking, pausing and deleting them, and what each did. A Loop's session is a solo, opened
/// like any record.</summary>
public sealed class LoopsStore(AppStore root) : Observable, IStreamListener
{
    /// <summary>In the order the server lists them: what needs the person first.</summary>
    public Many<Loop> All { get; private set => Set(ref field, value); } = [];

    /// <summary>The Loop its project's page shows under the timeline, by id: the first stands in when it is not the project's.</summary>
    public string? Picked { get; set => Set(ref field, value); }

    /// <summary>What the Loop on the page did; null while no page shows one.</summary>
    public LoopLog? Log { get; private set => Set(ref field, value); }

    /// <summary>The time zone schedules are read in, as the server uses it; empty until it said.</summary>
    public string Zone { get; private set => Set(ref field, value); } = "";

    public IEnumerable<Loop> Of(string project) => All.Where(l => l.Project == project);
    public Loop? Shown(string project) => Of(project).FirstOrDefault(l => l.Id == Picked) ?? Of(project).FirstOrDefault();

    public Task Load() => root.Read("loops", "/api/loops", L.Text("读取值班失败"), j => All = [.. j["loops"].Array.Select(l => new Loop(l))]);

    /// <summary>Go to a Loop's project's page, on it.</summary>
    public void Open(Loop loop)
    {
        Picked = loop.Id;
        root.Open(new Screen.Loops(loop.Project));
    }

    /// <summary>Which Loop the page shows the log of; an answer for another that comes late is not wanted.</summary>
    private string? following;

    /// <summary>Read what Loop <paramref name="id"/> did and keep it up to date, until <see cref="CloseLog"/>.</summary>
    public Task Follow(string id)
    {
        if (following != id) Log = null;
        following = id;
        return ReadLog(id, Log?.Limit ?? LoopLog.First);
    }

    /// <summary>All the wakes the server gives, not only the last few.</summary>
    public Task Earlier() => following is { } id ? ReadLog(id, LoopLog.Most) : Task.CompletedTask;

    public void CloseLog() => (following, Log) = (null, null);

    private Task ReadLog(string id, int limit) => root.Read("loop log", $"/api/loops/{Api.Q(id)}/log?limit={limit}", L.Text("读取值班的记录失败"), j =>
    {
        if (following == id) Log = new(id, limit, [.. j.Array.Select(w => new LoopWake(w))]);
    });

    /// <summary>When schedule <paramref name="cron"/> comes round next, as the server reads and words it (「接下来：今天 09:00 · …」), or why it is not a schedule.</summary>
    public async Task<(string Next, string? Wrong)> Preview(string cron)
    {
        try { return ((await root.Api.Get($"/api/loops/schedule?cron={Api.Q(cron)}"))["upcoming"].Str, null); }
        catch (ApiException e) { return ("", e.Status > 0 ? e.Message : Problem.Of(e).Title); }
    }

    /// <summary>Make a Loop in project <paramref name="project"/> and go to it, or change <paramref name="was"/>. Whether the server took it.</summary>
    public async Task<bool> Save(string project, Loop? was, Json body)
    {
        var failed = L.Text("保存值班失败");
        if (was is not null) return await root.Mutate(api => api.Put($"/api/loops/{Api.Q(was.Id)}", body), failed, Load) is not null;
        if (await root.Mutate(api => api.Post($"/api/projects/{Api.Q(project)}/loops", body), failed, () => Task.WhenAll(Load(), root.LoadSidebar())) is not { } made) return false;
        Open(new(made));
        return true;
    }

    public Task Wake(Loop loop) => Do(loop, "wake");
    public Task Pause(Loop loop) => Do(loop, "pause");
    public Task Resume(Loop loop) => Do(loop, "resume");

    private Task Do(Loop loop, string what) => root.Mutate(api => api.Post($"/api/loops/{Api.Q(loop.Id)}/{what}", Json.Of()), then: Load);

    /// <summary>Delete a Loop with its session, once the person agrees; what it dispatched stays.</summary>
    public async Task Delete(Loop loop)
    {
        if (!await root.Services.Effects.Ask(new(L.Text($"删除值班「{loop.Title}」？"), L.Text("时间表、它的会话和记录一起删掉，找不回来；派出去的事都留着。"), L.Text("删除")))) return;
        if (await root.Mutate(api => api.Delete($"/api/loops/{Api.Q(loop.Id)}"), then: () => Task.WhenAll(Load(), root.LoadSidebar())) is not null)
            root.Leave(new Screen.Record(loop.Solo, Owner.Solo));
    }

    /// <summary>A Loop changed, or something one dispatched did: its counts, its place in the list and its log did too.</summary>
    public Task Heard(StreamNotice notice) =>
        notice is StreamNotice.Thing { What: StreamNotice.Things.Loop } or StreamNotice.Run { Loop: not null } ? Task.WhenAll(Load(), Follow()) : Task.CompletedTask;

    public Task ReadAll() => Task.WhenAll(Load(), Follow(), root.Read("time zone", "/api/time-zone", null, j => Zone = j["using"].Str));

    private Task Follow() => following is { } id && (All.Count == 0 || All.Any(l => l.Id == id)) ? Follow(id) : Task.CompletedTask;
}
