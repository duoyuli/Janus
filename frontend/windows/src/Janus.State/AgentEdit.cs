using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>The editor of an Agent: one there is (<paramref name="Agent"/>), or a new one of a kind.</summary>
public sealed record AgentSheet(string? Agent, string Kind = "", string? Auth = null) : Sheet($"agent {Agent ?? "new"}");

/// <summary>The log of a runtime's installs (`GET /api/runtimes/{id}/log`).</summary>
public sealed record LogSheet(string Of, string Title) : Sheet($"log {Of}");

/// <summary>An Agent as it is written down in its editor: what it is, how it signs in, its keys, which stay apart until they are saved, and its environment.</summary>
public sealed class AgentEdit : Observable
{
    private readonly AppStore root;
    private readonly Dictionary<string, string> secrets = [];
    /// <summary>The environment text of each place it can be typed, so one kind's keys never show up in another's.</summary>
    private readonly Dictionary<string, Json> environments = [];
    private Json saved;
    private bool ownId;
    private int asked;

    public AgentEdit(AppStore root, AgentSheet sheet)
    {
        this.root = root;
        var there = sheet.Agent is null ? null : root.Agent(sheet.Agent);
        Editing = there is not null;
        Draft = saved = there ?? New(sheet.Kind, sheet.Auth);
    }

    private Json New(string kind, string? auth) => Json.Of(("kind", kind), ("auth", auth ?? Kind(kind)["auths"][0]["id"].Str), ("name", Kind(kind)["name"]), ("api", "openai-completions"), ("prompt", ""), ("envText", ""));

    public bool Editing { get; }
    public Json Draft { get; private set => Set(ref field, value); }
    public string Id => Draft["id"].Str;

    /// <summary>The Agent as it is now, for its check and its sign-in.</summary>
    public Json? Now => Editing ? root.Agent(Id) : null;

    // MARK: The catalog (`kinds` of `GET /api/meta`)

    /// <summary>Those an Agent can be of on this computer.</summary>
    public IReadOnlyList<Json> Kinds => [.. root.Meta["kinds"].Array.Where(k => k["unavailable"].IsNull || k["id"] == Draft["kind"])];
    public Json Kind(string id) => root.Meta["kinds"].Array.FirstOrDefault(k => k["id"].Str == id) ?? Json.Null;
    public Json OfKind => Kind(Draft["kind"].Str);
    /// <summary>How it signs in, as the catalog describes it.</summary>
    public Json Auth => AuthOf(Draft["kind"].Str, Draft["auth"].Str);
    private Json AuthOf(string kind, string id) => Kind(kind)["auths"] is var ways && ways.Array.FirstOrDefault(a => a["id"].Str == id) is { } one ? one : ways[0];

    /// <summary>Copies what this computer's own agent has.</summary>
    public bool Imports => Auth["id"].Str == "import";
    /// <summary>Set up by its environment lines (Claude Code's custom API, Pi's keys), which are then its whole form.</summary>
    public bool ByEnvironment => Auth["env"].Truthy;

    // MARK: Writing

    public void Write(string key, string value) => Draft = Draft.With(key, value);

    public string Secret(string key) => secrets.GetValueOrDefault(key, "");
    public void WriteSecret(string key, string value)
    {
        secrets[key] = value;
        Tell(nameof(Draft));
    }

    /// <summary>The person's own ID, which no suggestion replaces; none asks for one again.</summary>
    public void WriteId(string id)
    {
        ownId = id.Length > 0;
        Write("newId", id);
    }

    /// <summary>Another kind keeps the name the person typed, the prompt and who takes over.</summary>
    public void PickKind(string kind)
    {
        if (kind == Draft["kind"].Str) return;
        var (was, next) = (Draft, New(kind, null));
        var named = was["name"].Truthy && was["name"] != OfKind["name"];
        next = next.With("envText", Environment(kind, next["auth"].Str)).With("prompt", was["prompt"]);
        if (named) next = next.With("name", was["name"]);
        if (was["standIn"].Truthy) next = next.With("standIn", was["standIn"]);
        if (ownId) next = next.With("newId", was["newId"]);
        (Draft, Source) = (next, new Loadable<Json>.Idle());
    }

    public void PickAuth(string auth) => Draft = Draft.With("envText", Environment(Draft["kind"].Str, auth)).With("auth", auth);

    /// <summary>The environment text for <paramref name="kind"/> on <paramref name="auth"/>: what is typed now is put away for its own.</summary>
    private Json Environment(string kind, string auth)
    {
        string Place(string k, string a) => $"{k}/{(AuthOf(k, a)["env"].Truthy ? "auth" : "advanced")}";
        var (from, to) = (Place(Draft["kind"].Str, Draft["auth"].Str), Place(kind, auth));
        if (from == to) return Draft["envText"];
        environments[from] = Draft["envText"];
        return environments.GetValueOrDefault(to, "");
    }

    /// <summary>Closing would lose something. The suggested ID fills in by itself, so it does not count.</summary>
    public bool Dirty => Draft.With("newId", Json.Null) != saved.With("newId", Json.Null) || ownId && !Editing || secrets.Values.Any(s => s.Length > 0);

    // MARK: What the service knows

    /// <summary>What importing would copy (`GET /api/agents/local-config`), or why it cannot be read.</summary>
    public Loadable<Json> Source { get; private set => Set(ref field, value); } = new Loadable<Json>.Idle();

    public Task ReadSource() => root.Load("local-config", $"/api/agents/local-config?kind={Api.Q(Draft["kind"].Str)}&source={Api.Q(Draft["source"].Str)}", L.Text("读不到本机配置"),
        // Another place is read anew: what the one before has is not shown for it.
        () => new Loadable<Json>.Idle(), read => Source = read, j => j);

    /// <summary>The ID the service suggests for the kind and the name, once the person stopped typing.</summary>
    public async Task SuggestId()
    {
        if (Editing || ownId) return;
        var mine = ++asked;
        await Task.Delay(200);
        if (mine != asked) return;
        try
        {
            var id = (await root.Api.Get($"/api/agents/new-id?kind={Api.Q(Draft["kind"].Str)}&name={Api.Q(Draft["name"].Str)}"))["id"];
            if (mine == asked && !ownId) Draft = Draft.With("newId", id);
        }
        catch (ApiException)
        {
            // The service picks one itself when it is saved without.
        }
    }

    /// <summary>The private values could not be read: their lines are names alone, which keep them.</summary>
    public bool ValuesUnread { get; private set => Set(ref field, value); }

    /// <summary>Janus is local first: the environment shows every value, read from this computer's own service when the editor opens. The text opened with names in place of private values; it
    /// changes only if nobody typed meanwhile.</summary>
    public async Task ReadValues()
    {
        if (!Editing || !Draft["env"].Object.Values.Any(v => v.IsNull)) return;
        try
        {
            var text = (await root.Api.Get($"/api/agents/{Api.Q(Id)}/env"))["envText"];
            var untouched = Draft["envText"] == saved["envText"];
            saved = saved.With("envText", text);
            if (untouched) Draft = Draft.With("envText", text);
        }
        catch (ApiException) { ValuesUnread = true; }
    }

    /// <summary>The variables of the way it signs in that the text does not set yet, after what is there.</summary>
    public async Task FillTemplate()
    {
        var asks = Json.Of(("text", Draft["envText"]), ("kind", Draft["kind"]), ("auth", Draft["auth"]));
        if (await root.Mutate(a => a.Post("/api/agents/env-template", asks)) is { } filled) Draft = Draft.With("envText", filled["text"]);
    }

    /// <summary>Save, and then always check: the editor closes and the Agent's row shows the check, or the sign-in that comes before it. Whether it was saved.</summary>
    public async Task<bool> Save(AgentsStore agents)
    {
        var body = secrets.Where(s => s.Value.Length > 0).Aggregate(Draft, (j, s) => j.With(s.Key, s.Value));
        if (await root.Mutate(a => a.Post("/api/setup/agents", body), then: root.LoadSetup) is not { } agent) return false;
        var id = agent["id"].Str;
        root.Show(L.Text($"已保存 {agent["name"].Str}，正在检查配置"));
        root.CloseSheet();
        // The sign-in checks after.
        await (root.Agent(id)?.Phase() is AgentPhase.LoggedOut or AgentPhase.LoggingIn ? agents.Login(id) : agents.Check(id));
        return true;
    }
}
