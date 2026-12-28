using Janus.Base;

namespace Janus.State;

/// <summary>What of the person's own folder agents and MCP servers do not see (`/api/host-env`): everything else is linked into their HOME, and a command can be tried both ways.</summary>
public sealed class HostEnvStore(AppStore root) : Observable
{
    /// <summary>Why a path is hidden (`Why` in `backend/crates/janus-agents/src/host_env.rs`): an agent's own settings by default, or the person added it.</summary>
    public enum Why { Agent, Custom }

    public Loadable<Json> Now { get; private set => Set(ref field, value); } = new Loadable<Json>.Idle();
    /// <summary>The last command tried, as the person and as an agent.</summary>
    public Json? Tried { get; private set => Set(ref field, value); }

    public Task Load() => root.Load("host-env", "/api/host-env", L.Text("读取这台电脑的环境失败"), () => Now, n => Now = n, j => j);

    /// <summary>The paths hidden now.</summary>
    public IReadOnlyList<string> Hidden => [.. (Now.Value?["hidden"].Array ?? []).Select(h => h["path"].Str)];

    /// <summary>The list as the page shows it, under why each is on it: those on this computer, and those the person added, so one just added does not vanish.</summary>
    public IEnumerable<(Why Why, Many<Json> Paths)> Groups =>
        from why in Enum.GetValues<Why>()
        let paths = (Many<Json>)[.. (Now.Value?["hidden"].Array ?? []).Where(h => h["why"].Named(Why.Custom) == why && (h["here"].Truthy || why == Why.Custom))]
        where paths.Count > 0
        select (why, paths);

    /// <summary>Put <paramref name="paths"/> on the list, all or none. The server makes a full path relative to the person's folder and refuses one it cannot take.</summary>
    public Task Hide(IReadOnlyList<string> paths) => paths.All(Hidden.Contains) ? Task.CompletedTask : Keep(Json.List(Hidden.Union(paths).Select(p => (Json)p)));

    /// <summary>Take <paramref name="path"/> off the list: agents have it again.</summary>
    public Task Show(string path) => Keep(Json.List(Hidden.Where(p => p != path).Select(p => (Json)p)));

    public Task Defaults() => Keep(Json.Null);

    private async Task Keep(Json paths)
    {
        if (await root.Mutate(a => a.Put("/api/host-env", Json.Of(("paths", paths)))) is { } now) Now = new Loadable<Json>.Loaded(now);
    }

    public async Task Try(string command)
    {
        if (await root.Mutate(a => a.Post("/api/host-env/try", Json.Of(("command", command)), TimeSpan.FromSeconds(60))) is { } said) Tried = said;
    }
}
