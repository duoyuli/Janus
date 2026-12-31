using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>A memory read or changed in its form.</summary>
public sealed record MemorySheet(Memory Memory) : Sheet("memory:" + Memory.Id);

/// <summary>What is remembered of each project whose memory has shown, and what each consolidation that has shown came to: read when a page shows it, and again when the server
/// says it changed: a consolidation only while it is on screen.</summary>
public sealed class MemoryStore(AppStore root) : Observable, IStreamListener
{
    private readonly Dictionary<string, Loadable<ProjectMemory>> read = [];
    private readonly Dictionary<string, ConsolidationChanges> changes = [];
    private readonly Dictionary<string, string> projects = [];

    /// <summary>What is remembered of <paramref name="project"/>; null until it was read.</summary>
    public ProjectMemory? Of(string project) => Reading(project).Value;
    public Loadable<ProjectMemory> Reading(string project) => read.GetValueOrDefault(project) ?? new Loadable<ProjectMemory>.Idle();

    /// <summary>Whose memory session <paramref name="solo"/> goes over; null until it was read.</summary>
    public string? ProjectOf(string solo) => projects.GetValueOrDefault(solo);

    /// <summary>What consolidation <paramref name="solo"/> changed; null until it was read.</summary>
    public ConsolidationChanges? Changes(string solo) => changes.GetValueOrDefault(solo);

    /// <summary>Which memories the page lists; everything again once it is left.</summary>
    public MemoryFilter Filter { get; set => Set(ref field, value); } = MemoryFilter.Everything;

    public Task Load(string project) => root.Load("memories " + project, $"/api/projects/{Api.Q(project)}/memories", L.Text("读取项目记忆失败"), () => Reading(project), now =>
    {
        if (now.Value is { } value && value.Equals(Of(project))) return;
        read[project] = now;
        Tell(nameof(Of));
    }, j => new ProjectMemory(j));

    /// <summary>Whether the server took it.</summary>
    public async Task<bool> Save(Memory memory, MemoryDraft draft) =>
        await root.Mutate(api => api.Put(Path(memory), draft.Json), L.Text("保存记忆失败"), () => Load(memory.Project)) is not null;

    /// <summary>Delete a memory and its versions, once the person agrees. Whether it went.</summary>
    public async Task<bool> Delete(Memory memory) =>
        await root.Services.Effects.Ask(new(L.Text($"删除记忆「{memory.Title}」？"), L.Text("它和以前的版本一起删掉，找不回来，之后做事的人不会再读到。"), L.Text("删除")))
        && await root.Mutate(api => api.Delete(Path(memory)), then: () => Load(memory.Project)) is not null;

    /// <summary>Open the project's shared context with a memory added as a line, as the server writes it.</summary>
    public Task AddToSharedContext(Memory memory) => root.EditSharedContext(memory.Project, memory.Line);

    /// <summary>The same from its form: what was changed there is saved first, as the line is the server's, of the memory as saved.</summary>
    public async Task AddToSharedContext(Memory memory, MemoryDraft draft)
    {
        if (draft != MemoryDraft.Of(memory) && !await Save(memory, draft)) return;
        await AddToSharedContext(Of(memory.Project)?.All.FirstOrDefault(m => m.Id == memory.Id) ?? memory);
    }

    /// <summary>The earlier versions of a memory, newest first, or why they did not come.</summary>
    public async Task<Loadable<List<Memory>>> History(Memory memory)
    {
        try { return new Loadable<List<Memory>>.Loaded([.. (await root.Api.Get(Path(memory) + "/history"))["versions"].Array.Select(v => new Memory(v))]); }
        catch (ApiException e) { return new Loadable<List<Memory>>.Failed(Problem.Of(e) with { Context = L.Text("读取历史版本失败") }); }
    }

    /// <summary>Put an earlier version of a memory back, or without one bring back a memory a consolidation took out. Whether the server did.</summary>
    public async Task<bool> Restore(Memory memory, Memory? version = null) =>
        await root.Mutate(api => api.Post(Path(memory) + "/restore", version is null ? Json.Of() : Json.Of(("seq", version.Version.Seq))), L.Text("恢复记忆失败"), () => Load(memory.Project)) is not null;

    /// <summary>Consolidate a project's memory now.</summary>
    public Task Consolidate(string project) =>
        root.Mutate(api => api.Post($"/api/projects/{Api.Q(project)}/memories/consolidate", Json.Of()), L.Text("开始整理失败"), () => Load(project));

    /// <summary>Read consolidation <paramref name="solo"/>: what it changed, and whose memory.</summary>
    public Task LoadConsolidation(string solo) => Task.WhenAll(LoadChanges(solo),
        // Its project stays the same.
        projects.ContainsKey(solo) ? Task.CompletedTask : root.Read("consolidation project " + solo, $"/api/solos/{Api.Q(solo)}?events=0", L.Text("读取整理的改动失败"), j =>
        {
            projects[solo] = j["run"]["snapshot"]["project"]["id"].Str;
            Tell(nameof(ProjectOf));
        }));

    private Task LoadChanges(string solo) => root.Read("consolidation changes " + solo, ChangesOf(solo), L.Text("读取整理的改动失败"), j =>
    {
        var now = new ConsolidationChanges(j);
        if (now.Equals(Changes(solo))) return;
        changes[solo] = now;
        Tell(nameof(Changes));
    });

    /// <summary>Undo a consolidation, once the person agrees: the memories it changed that nobody changed since go back.</summary>
    public async Task Undo(string solo)
    {
        if (!await root.Services.Effects.Ask(new(L.Text("撤销这次整理？"), L.Text("它改写的记忆回到整理之前，删掉的恢复，新写的移到「整理删掉的」。之后又被改过的记忆不动。"), L.Text("撤销")))) return;
        if (await root.Mutate(api => api.Post(ChangesOf(solo) + "/undo", Json.Of()), then: () => LoadChanges(solo)) is { } said) root.Show(said["text"].Str);
    }

    private static string Path(Memory memory) => "/api/memories/" + Api.Q(memory.Id);
    private static string ChangesOf(string solo) => "/api/memories/consolidations/" + Api.Q(solo);

    /// <summary>A project's memory changed, or a consolidation shown got further: what has shown of it is read again.</summary>
    public Task Heard(IReadOnlyList<StreamNotice> notices)
    {
        var projects = notices.OfType<StreamNotice.Memory>().Select(n => n.Project).ToHashSet();
        var shown = projects.Count > 0 ? OnScreen : OnScreen.Where(id => notices.Any(n => n is StreamNotice.Run run && run.Id == id));
        return Task.WhenAll([.. Known.Where(projects.Contains).Select(Load), .. shown.Select(LoadChanges)]);
    }

    /// <summary>The projects whose memory has shown and that are still there.</summary>
    private List<string> Known => [.. read.Keys.Where(p => root.Project(p) is not null)];

    /// <summary>The consolidation on screen, once read. Another is read when its page shows, and may be deleted by now.</summary>
    private List<string> OnScreen => root.Screen is Screen.Record(var id, _) && changes.ContainsKey(id) ? [id] : [];

    public Task ReadAll() => Task.WhenAll([.. Known.Select(Load), .. OnScreen.Select(LoadChanges)]);
}
