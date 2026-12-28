using Janus.Base;
using Janus.Platform;
using Janus.Wire;

namespace Janus.State;

/// <summary>A project's settings.</summary>
public sealed record ProjectSheet(Project Project) : Sheet("project:" + Project.Id);

/// <summary>What everyone working in a project is given to read first, opened with <paramref name="Text"/> in it.</summary>
public sealed record SharedContextSheet(string Project, string Text) : Sheet("shared-context:" + Project);

/// <summary>Changing a project and deleting it.</summary>
public sealed partial class AppStore
{
    /// <summary>What folder <paramref name="path"/> is; null when the server did not say.</summary>
    public async Task<FolderFound?> Inspect(string path)
    {
        try { return FolderFound.Of(await Api.Get($"/api/projects/inspect?path={Api.Q(path)}", stop: closed.Token)); }
        catch (Exception e) when (e is ApiException or OperationCanceledException) { return null; }
    }

    /// <summary>Save a project as <paramref name="body"/> says. Whether the server took it.</summary>
    public async Task<bool> SaveProject(Json body)
    {
        try
        {
            await Api.Post("/api/setup/projects", body);
        }
        catch (ApiException e)
        {
            Fail(e);
            return false;
        }
        await Task.WhenAll(LoadSetup(), LoadSidebar());
        return true;
    }

    /// <summary>Save project <paramref name="id"/> as it is now, with one field changed.</summary>
    public async Task<bool> ChangeProject(string id, string field, Json value)
    {
        if (Project(id) is { } project) return await SaveProject(project.Body.With(field, value));
        Fail(new Problem(L.Text("这个项目已经不在了")));
        return false;
    }

    /// <summary>Delete <paramref name="project"/> with everything Janus kept for it, once the person agrees to what the server says goes; its folder is not touched. Whether
    /// it went.</summary>
    public async Task<bool> Delete(Project project)
    {
        var path = $"/api/setup/projects/{Api.Q(project.Id)}";
        // The lists may be read again, without them, before the server answers.
        var records = Sidebar.All.Where(r => r.Project == project.Id).Select(r => new Screen.Record(r.Id, r.Owner)).ToList();
        string? said = null;
        try
        {
            var asked = await Api.Get($"{path}/deletion");
            if (!await Services.Effects.Ask(new(asked["title"].Str, asked["text"].Str, L.Text("删除")) { Warnings = asked["warnings"].Strings })) return false;
            // A run at work is stopped and its changes kept before it goes, each in its own time.
            said = (await Api.Delete(path, TimeSpan.FromMinutes(30)))["note"].String ?? L.Text($"已删除项目「{project.Name}」");
        }
        catch (ApiException e)
        {
            Fail(e, L.Text("删除失败"));
        }
        await Task.WhenAll(LoadSetup(), LoadSidebar());
        // Gone from the lists also when some of it is still to go.
        if (Project(project.Id) is not null) return false;
        foreach (var page in records) Leave(page);
        foreach (var page in new Screen[] { new Screen.Project(project.Id), new Screen.Loops(project.Id), new Screen.Memory(project.Id), new Screen.Start(new(project.Id)) }) Leave(page);
        if (said is not null) Show(said);
        return true;
    }

    /// <summary>How long <paramref name="text"/> is, whether that is longer than a project's shared context may be, and whether it can be saved all the same: one that was over already may
    /// stay as long or get shorter.</summary>
    public (int Count, bool Long, bool Savable) SharedContextLength(string text, Project? project)
    {
        // Counted as the server counts it.
        static int Count(string s) => s.Trim().EnumerateRunes().Count();
        var n = Count(text);
        var over = n > Known.SharedContextLimit;
        return (n, over, !over || n <= Count(project?.SharedContext ?? ""));
    }

    public int SharedContextLimit => Known.SharedContextLimit;

    /// <summary>Open project <paramref name="id"/>'s shared context to write in, as the server has it now; with <paramref name="lines"/> (a memory) added at its end, unsaved, as the server
    /// writes them.</summary>
    public async Task EditSharedContext(string id, params string[] lines)
    {
        await LoadSetup();
        if (Project(id) is not { } project) return;
        if (lines.Length == 0) Show(new SharedContextSheet(id, project.SharedContext));
        else if (await Mutate(api => api.Post($"/api/projects/{Api.Q(id)}/shared-context/draft", Json.Of(("lines", Json.List(lines.Select(l => (Json)l))))), L.Text("打开共享资料失败")) is { } draft)
            Show(new SharedContextSheet(id, draft["text"].Str));
    }
}
