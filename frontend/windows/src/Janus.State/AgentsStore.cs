using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>Settings › Agent: checks, sign-ins, the runtimes and what is done with them. The server does the work and says on the global stream when it moved on; what it changed of an Agent is
/// the root's setup, read again there.</summary>
public sealed class AgentsStore : Observable, IStreamListener
{
    private readonly AppStore root;
    private HashSet<string> checking = [];
    private int waits;

    public AgentsStore(AppStore root)
    {
        this.root = root;
        root.Changed += property => { if (property == nameof(AppStore.Setup)) TellChecks(); };
    }

    /// <summary>The runtimes (`GET /api/runtimes`), once the page asked for them.</summary>
    public Loadable<Json> Runtimes { get; private set => Set(ref field, value); } = new Loadable<Json>.Idle();

    /// <summary>The runtime Agents of <paramref name="kind"/> start with; null before it was read, and for a kind without one.</summary>
    public Json? Runtime(string kind) => Runtimes.Value?["runtimes"].Array.FirstOrDefault(r => r["id"].Str == kind);

    /// <summary>The automatic updates whose word the person saw: not said again when the page comes back.</summary>
    public IReadOnlySet<string> SeenUpdates => seen;
    private readonly HashSet<string> seen = [];

    /// <summary>The page is left: what it said of an update that finished was seen.</summary>
    public void Leave()
    {
        foreach (var r in Runtimes.Value?["runtimes"].Array ?? [])
            if (r["line"]["autoUpdated"]["key"].String is { } key) seen.Add(key);
    }

    /// <summary>How each check that was under way ended, in the server's words (`checkNote`).</summary>
    private void TellChecks()
    {
        var agents = root.Setup?.Agents ?? [];
        foreach (var a in agents)
            if (checking.Contains(a["id"].Str) && a.Phase() != AgentPhase.Checking && a["checkNote"].String is { } note) root.Show(note);
        checking = [.. agents.Where(a => a.Phase() == AgentPhase.Checking).Select(a => a["id"].Str)];
    }

    // MARK: An Agent

    public Task Check(string id) => root.Mutate(a => a.Post($"/api/agents/{Api.Q(id)}/check", Json.Of()), L.Text("没法开始检查"), root.LoadSetup);

    /// <summary>Sign Agent <paramref name="id"/> in. An account every Agent of its kind shares here is changed only once the person agreed to what the server says that does
    /// (`loginLine.confirm`).</summary>
    public async Task Login(string id)
    {
        var asks = root.Agent(id)?["loginLine"]["confirm"] ?? Json.Null;
        if (!asks.IsNull && !await root.Services.Effects.Ask(new(asks["title"].Str, asks["text"].Str, asks["ok"].Str))) return;
        // The server checks the Agent itself once the sign-in worked.
        if (await root.Mutate(a => a.Post($"/api/agents/{Api.Q(id)}/login", Json.Of(("confirmed", !asks.IsNull))), then: root.LoadSetup) is not null)
            root.Show(L.Text("已开始登录：在打开的浏览器里完成，之后自动检查。"));
    }

    public Task CancelLogin(string id) => root.Mutate(a => a.Post($"/api/agents/{Api.Q(id)}/login/cancel", Json.Of()), then: root.LoadSetup);

    /// <summary>Its quota is back, the person says: it is not warned about until it runs out again.</summary>
    public Task QuotaBack(string id) => root.Mutate(a => a.Post($"/api/agents/{Api.Q(id)}/quota/clear", Json.Of()), then: root.LoadSetup);

    /// <summary>Get the program Codex Agents operate the computer with again; their lines follow the stream.</summary>
    public Task PrepareComputerUse() => root.Mutate(a => a.Post("/api/computer-use/prepare", Json.Of()), L.Text("没法重新准备操作电脑的程序"), root.LoadSetup);

    /// <summary>Delete it with its own folder, once the person agrees to who loses their Agent (`deleteNote`).</summary>
    public async Task Delete(string id)
    {
        if (root.Agent(id) is not { } agent) return;
        var name = agent["name"].Str;
        if (!await root.Services.Effects.Ask(new(L.Text($"删除「{name}」和它的独立目录（包括登录凭据）？"), agent["deleteNote"].Str, L.Text("删除")))) return;
        if (await root.Mutate(a => a.Delete($"/api/setup/agents/{Api.Q(id)}"), then: root.LoadSetup) is not null) root.Show(L.Text($"已删除 {name}"));
    }

    // MARK: Runtimes

    /// <summary>Read when the page opens, and again whenever the server says one moved on. An install the person asked for says how it ended; an automatic update finishes silently.</summary>
    public async Task LoadRuntimes()
    {
        var running = (Runtimes.Value?["runtimes"].Array ?? []).Where(AgentWire.JobRuns).Select(r => r["id"].Str).ToHashSet();
        await root.Load("runtimes", "/api/runtimes", L.Text("读取运行组件失败"), () => Runtimes, r => Runtimes = r, j => j);
        var now = Runtimes.Value?["runtimes"].Array ?? [];
        foreach (var r in now)
            if (running.Contains(r["id"].Str) && !r.JobRuns() && r["job"]["action"].Str != "auto") root.Show(L.Text($"{r["name"].Str}：{r["job"]["detail"].Str}"));
        // 「已自动更新」 shows until a moment the server gives: read again once the soonest passed.
        var ms = (double)DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();
        var until = now.Select(r => r["line"]["autoUpdated"]["until"].Double).Where(t => t > ms).Min();
        ReadAgain(until - ms);
    }

    private async void ReadAgain(double? after)
    {
        var mine = ++waits;
        if (after is not { } ms) return;
        await Task.Delay(TimeSpan.FromMilliseconds(ms + 500));
        if (mine == waits && !root.Closed) await LoadRuntimes();
    }

    public async Task Run(string runtime, RuntimeAction action, string? version = null)
    {
        var body = version is null ? Json.Of() : Json.Of(("version", version));
        if (await root.Mutate(a => a.Post($"/api/runtimes/{Api.Q(runtime)}/{action.ToString().ToLowerInvariant()}", body), then: LoadRuntimes) is not null && action == RuntimeAction.Use && version is not null)
            root.Show(L.Text($"已切到 {version}，下个会话开始用"));
    }

    /// <summary>An entry of a runtime's version menu, chosen.</summary>
    public Task Choose(string runtime, Json item) => Run(runtime, item["action"].Named(RuntimeAction.Install), item["version"].String);

    // MARK: The stream

    public Task Heard(IReadOnlyList<StreamNotice> notices) => notices.Any(n => n is StreamNotice.Thing { What: StreamNotice.Things.Runtimes }) && Runtimes.Asked ? LoadRuntimes() : Task.CompletedTask;

    /// <summary>What was said while the stream was away is gone: an install that ended meanwhile is seen here.</summary>
    public Task ReadAll() => Runtimes.Asked ? LoadRuntimes() : Task.CompletedTask;
}
