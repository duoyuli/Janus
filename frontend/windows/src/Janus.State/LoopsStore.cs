using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>Every project's Loops with what each is doing now (`GET /api/loops`), in the order the server lists them: what needs the person first.</summary>
public sealed class LoopsStore(AppStore root) : Observable, IStreamListener
{
    public Many<Loop> All { get; private set => Set(ref field, value); } = [];

    public IEnumerable<Loop> Of(string project) => All.Where(l => l.Project == project);

    public Task Load() => root.Read("loops", "/api/loops", L.Text("读取值班失败"), j => All = [.. j["loops"].Array.Select(l => new Loop(l))]);

    /// <summary>A Loop changed, or something one dispatched did: its counts and its place in the list did too.</summary>
    public Task Heard(StreamNotice notice) =>
        notice is StreamNotice.Thing { What: StreamNotice.Things.Loop } or StreamNotice.Run { Loop: not null } ? Load() : Task.CompletedTask;

    public Task ReadAll() => Load();
}
