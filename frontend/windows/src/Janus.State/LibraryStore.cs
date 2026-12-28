using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>Skills that came from the same place: a GitHub source, a folder they were copied from, or written in Janus.</summary>
public sealed record SkillGroup(SkillGroup.Kind From, string Of, Many<Json> Skills)
{
    public enum Kind { Source, Folder, Created }

    /// <summary>Which group it is, among all.</summary>
    public string Key => $"{From} {Of}";
}

/// <summary>A skill as it is written in its editor: name, when to use it and how, when new; the whole SKILL.md when edited.</summary>
public sealed class SkillDraft(string id = "", string name = "", string content = "") : Observable
{
    /// <summary>Empty for a new one.</summary>
    public string Id { get; } = id;
    public string Name { get; set => Set(ref field, value); } = name;
    public string Description { get; set => Set(ref field, value); } = "";
    public string Content { get; set => Set(ref field, value); } = content;

    private readonly (string, string) saved = (name, content);
    public bool Dirty => (Name, Content) != saved || Description.Length > 0;
}

/// <summary>Settings › 资源库 and its requests: each one, then the library read again, so the pages only say what to do and show what came back.</summary>
public sealed class LibraryStore : Observable, IStreamListener
{
    /// <summary>How long a clone may take.</summary>
    private static readonly TimeSpan Clone = TimeSpan.FromSeconds(240);

    private readonly AppStore root;

    public LibraryStore(AppStore root)
    {
        this.root = root;
        Adding = new(root, this);
    }

    /// <summary>`GET /api/library`: the skills and servers, and the sources skills came from.</summary>
    public Loadable<Json> Library { get; private set => Set(ref field, value); } = new Loadable<Json>.Idle();

    /// <summary>推荐 on each tab, as the service lists it.</summary>
    public Json Recommended { get; private set => Set(ref field, value); } = Json.Null;

    /// <summary>Sources being fetched, and recommended things being added: every place shows the same progress.</summary>
    public Many<string> Busy { get; private set => Set(ref field, value); } = [];

    /// <summary>Skills on their way into the library.</summary>
    public SkillImports Adding { get; }

    /// <summary>The kind as the server names it.</summary>
    private static string Named(LibraryKind kind) => kind == LibraryKind.Mcp ? "mcp" : "skill";

    public Many<Json> Items(LibraryKind kind)
    {
        var name = Named(kind);
        return [.. (Library.Value?["resources"].Array ?? []).Where(i => i["kind"].Str == name)];
    }

    public static bool IsServer(Json item) => item["kind"].Str == Named(LibraryKind.Mcp);

    /// <summary>How much a skill was read, and when last.</summary>
    public static string Usage(Json skill, double nowMs) => skill["usageText"].Str + (skill["uses"]["lastAt"].Double is { } at ? $" · {L.Text($"最近一次：{Format.Ago(at, nowMs)}")}" : "");

    public IReadOnlyList<Json> Sources => Library.Value?["sources"].Array ?? [];
    public Json Source(string id) => Sources.FirstOrDefault(s => s["id"].Str == id) ?? Json.Null;

    /// <summary>Whether a search of the library finds this skill or server.</summary>
    public static bool Found(Json item, string words) => words.Length == 0 || $"{item["name"].Str} {item["description"].Str}".Contains(words, StringComparison.CurrentCultureIgnoreCase);

    /// <summary>The skills by where they came from, as the server folds them: each source, then each folder, then those written in Janus.</summary>
    public Many<SkillGroup> Groups
    {
        get
        {
            var skills = Items(LibraryKind.Skill).ToDictionary(s => s["id"].Str);
            return [.. (Library.Value?["skillGroups"].Array ?? []).Select(g => new SkillGroup(g["type"].Named(SkillGroup.Kind.Created), g["source"].String ?? g["path"].Str,
                [.. g["items"].Strings.Select(id => skills.GetValueOrDefault(id)).OfType<Json>()]))];
        }
    }

    /// <summary>The page came on screen.</summary>
    public Task Load() => Task.WhenAll(
        root.Load("library", "/api/library", L.Text("读取资源库失败"), () => Library, l => Library = l, j => j),
        root.Read("library.recommended", "/api/library/recommended", L.Text("读取资源库失败"), r => Recommended = r));

    private async Task Working(string id, Func<Task> run)
    {
        if (Busy.Contains(id)) return;
        Busy = [.. Busy, id];
        try { await run(); }
        finally { Busy = [.. Busy.Where(b => b != id)]; }
    }

    // MARK: Sources

    /// <summary>Sources whose remote moved on since they were fetched (the server checks every few hours).</summary>
    public Many<string> Outdated => [.. Sources.Where(s => s["updateAvailable"].Truthy).Select(s => s["id"].Str)];

    /// <summary>Whether a source with new commits is updated on its own; off until turned on.</summary>
    public bool AutoUpdate => Library.Value?["autoUpdate"].Truthy ?? false;

    /// <summary>Turned on, the server updates the sources already waiting.</summary>
    public Task SetAutoUpdate(bool on) => root.Mutate(a => a.Put("/api/library/settings", Json.Of(("autoUpdate", on))), then: Load);

    public const string Checking = "check";

    /// <summary>Ask every remote now. With auto-update on, the check fetches what moved on: as long as a few clones.</summary>
    public Task Check() => Working(Checking, async () =>
    {
        if (await root.Mutate(a => a.Post("/api/library/sources/check", Json.Of([]), TimeSpan.FromSeconds(600)), then: Load) is { } r) root.Show(r["text"].Str);
    });

    /// <summary>Fetch <paramref name="ids"/> again; what was imported from them follows. Each source's answer says what changed.</summary>
    public async Task Update(Many<string> ids)
    {
        // In the order asked for, whichever is done first; one being fetched already says so by itself.
        var said = new string?[ids.Count];
        await Task.WhenAll(ids.Select((id, i) => Working(id, async () =>
        {
            try { said[i] = (await root.Api.Post($"/api/library/sources/{Api.Q(id)}/update", Json.Of([]), Clone))["text"].Str; }
            catch (ApiException e) { said[i] = L.Text($"更新失败：{Problem.Of(e).Title}"); }
        })));
        await Load();
        if (said.Any(s => s is not null)) root.Show(string.Join('\n', said.OfType<string>()));
    }

    /// <summary>Delete a source with the copy of its repository, once the person agrees.</summary>
    public async Task RemoveSource(Json source)
    {
        if (!await root.Services.Effects.Ask(new(L.Text($"删除来源 {source["name"].Str}？"), L.Text("这台电脑上的仓库副本会一起删除。"), L.Text("删除")))) return;
        await root.Mutate(a => a.Delete($"/api/library/sources/{Api.Q(source["id"].Str)}"), then: Load);
    }

    // MARK: Skills and servers

    /// <summary>Delete a skill or a server, once the person agrees.</summary>
    public async Task<bool> Remove(Json item)
    {
        var note = IsServer(item) ? L.Text("已经开始的不受影响。这个服务器会停下，填过的值一起删除。") : L.Text("已经开始的不受影响，之后没有人再用到它。");
        if (!await root.Services.Effects.Ask(new(L.Text($"删除 {item["name"].Str}？"), note, L.Text("删除")))) return false;
        return await root.Mutate(a => a.Delete($"/api/library/resources/{Api.Q(item["id"].Str)}"), then: Load) is not null;
    }

    /// <summary>Copy a folder skill again; the server says whether it changed.</summary>
    public async Task Refresh(Json skill)
    {
        if (await root.Mutate(a => a.Post($"/api/library/resources/{Api.Q(skill["id"].Str)}/refresh", Json.Of([])), then: Load) is { } r) root.Show(r["text"].Str);
    }

    /// <summary>Show a skill's SKILL.md: to change when it was written in Janus, else to read.</summary>
    public async Task OpenSkill(Json skill)
    {
        if (await root.Mutate(a => a.Get($"/api/library/resources/{Api.Q(skill["id"].Str)}")) is not { } full) return;
        root.Show(Written(skill) ? new SkillSheet(new(full["id"].Str, full["name"].Str, full["content"].Str)) : new SkillTextSheet(full["name"].Str, full["content"].Str));
    }

    /// <summary>Whether it was written in Janus.</summary>
    public static bool Written(Json skill) => skill["origin"]["type"].Str == "created";

    /// <summary>Whether the server took it.</summary>
    public async Task<bool> SaveSkill(SkillDraft d)
    {
        var body = Json.Of(("name", d.Name), ("description", d.Description), ("content", d.Content));
        if (await root.Mutate(a => d.Id.Length == 0 ? a.Post("/api/library/skills", body) : a.Put($"/api/library/skills/{Api.Q(d.Id)}", body), then: Load) is not { } saved) return false;
        root.Show(L.Text($"已保存 Skill {saved["name"].Str}"));
        return true;
    }

    /// <summary>Prepare a server again: a command started once in its sandbox, a URL reached; its tools counted.</summary>
    public Task Warm(Json server) => root.Mutate(a => a.Post($"/api/library/mcp/{Api.Q(server["id"].Str)}/warm", Json.Of([])), then: Load);

    /// <summary>Open the editor on a new server, or on a saved one (<paramref name="item"/>).</summary>
    public async Task EditMcp(Json? item)
    {
        if (await root.Mutate(a => item is null ? a.Post("/api/library/mcp/draft", Json.Of(("draft", Json.Of([])))) : a.Get($"/api/library/mcp/{Api.Q(item["id"].Str)}/draft")) is { } start)
            root.Show(new McpSheet(new(root, this, start, item)));
    }

    // MARK: 推荐

    /// <summary>What is recommended on a tab, as far as <paramref name="words"/> finds it.</summary>
    public Many<Json> Suggested(LibraryKind kind, string words) =>
        [.. Recommended[kind == LibraryKind.Mcp ? "servers" : "skills"].Array.Where(r => r["search"].Str.Contains(words, StringComparison.OrdinalIgnoreCase))];

    /// <summary>Add a recommended skill or server: the service imports or adds it, or hands back the editor for a server that needs a key.</summary>
    public Task AddRecommended(LibraryKind kind, string id) => Working(id, async () =>
    {
        var added = await root.Mutate(a => a.Post("/api/library/recommended/add", Json.Of(("kind", Named(kind)), ("id", id)), Clone), then: Load);
        if (added is null) return;
        if (added["editor"].IsNull) root.Show(added["message"].Str);
        else root.Show(new McpSheet(new(root, this, added["editor"], null)));
    });

    // MARK: The stream

    async Task IStreamListener.Heard(StreamNotice notice)
    {
        if (notice is StreamNotice.Thing { What: StreamNotice.Things.Library } && Library.Asked) await Load();
    }

    async Task IStreamListener.ReadAll()
    {
        if (Library.Asked) await Load();
    }
}
