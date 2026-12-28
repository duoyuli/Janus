using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>Skills on their way into the library: from a GitHub link, or from a folder looked through; and which of those a source or a folder offers are picked.</summary>
public sealed class SkillImports(AppStore root, LibraryStore library) : Observable
{
    /// <summary>The GitHub link as written.</summary>
    public string Link { get; set => Set(ref field, value); } = "";

    /// <summary>A repository is being fetched.</summary>
    public bool Fetching { get; private set => Set(ref field, value); }

    /// <summary>A folder is being looked through, or copied from.</summary>
    public bool Copying { get; private set => Set(ref field, value); }

    /// <summary>What the folder offers, to choose from; null when none was looked through.</summary>
    public Json? Folder { get; private set => Set(ref field, value); }

    // Those picked, by the source's id (empty for the folder); one listed here shows what it offers.
    private readonly Dictionary<string, HashSet<string>> picks = [];

    /// <summary>Whether what source <paramref name="id"/> still offers is listed to pick from.</summary>
    public bool Choosing(string id) => picks.ContainsKey(id);

    public void Choose(string id, bool on)
    {
        if (on) picks.TryAdd(id, []);
        else picks.Remove(id);
        Tell(nameof(Choosing));
    }

    public bool Picked(string id, string path) => picks.GetValueOrDefault(id)?.Contains(path) == true;

    public void Pick(string id, IEnumerable<string> paths, bool on)
    {
        if (!picks.TryGetValue(id, out var had)) return;
        if (on) had.UnionWith(paths);
        else had.ExceptWith(paths);
        Tell(nameof(Picked));
    }

    /// <summary>Add the repository of <see cref="Link"/>: it is only read, to list the skills in it. All of them start picked.</summary>
    public async Task Fetch()
    {
        var url = Link.Trim();
        if (url.Length == 0 || Fetching) return;
        Fetching = true;
        try
        {
            if (await root.Mutate(a => a.Post("/api/library/sources", Json.Of(("url", url)), TimeSpan.FromSeconds(240)), then: library.Load) is not { } source) return;
            Link = "";
            picks[source["id"].Str] = Offered(source["offers"]);
            Tell(nameof(Choosing));
            root.Show(L.Text($"找到 {source["offers"].Array.Count} 个 Skill，选择要导入的"));
        }
        finally { Fetching = false; }
    }

    private static HashSet<string> Offered(Json offers) => [.. offers.Array.Select(o => o["path"].Str)];

    /// <summary>Import what is picked of source <paramref name="id"/>.</summary>
    public async Task Import(string id)
    {
        var paths = Paths(id, library.Source(id)["pending"]);
        if (await root.Mutate(a => a.Post($"/api/library/sources/{Api.Q(id)}/import", Json.Of(("paths", paths))), then: library.Load) is not { } imported) return;
        Choose(id, false);
        Said(imported);
    }

    /// <summary>Those picked that are still offered, in the order offered.</summary>
    private Json Paths(string id, Json offers) => Json.List(offers.Array.Select(o => o["path"]).Where(p => Picked(id, p.Str)));

    /// <summary>Look through a folder the person picks: a skill's, or one with several in it.</summary>
    public async Task Scan()
    {
        if (Copying || await root.Services.Effects.PickFolder() is not { } path) return;
        Copying = true;
        try
        {
            if (await root.Mutate(a => a.Post("/api/library/skills/scan", Json.Of(("path", path)))) is not { } found) return;
            picks[""] = Offered(found["offers"]);
            Folder = found;
        }
        finally { Copying = false; }
    }

    public void LeaveFolder()
    {
        picks.Remove("");
        Folder = null;
    }

    /// <summary>Copy what is picked of the folder. Warnings keep it listed, with what was imported marked.</summary>
    public async Task ImportFolder()
    {
        if (Copying || Folder is not { } from) return;
        Copying = true;
        try
        {
            if (await root.Mutate(a => a.Post("/api/library/skills/import", Json.Of(("path", from["path"]), ("paths", Paths("", from["offers"])))), then: library.Load) is not { } done) return;
            Said(done["imported"]);
            if (done["warnings"].Array.Count == 0) LeaveFolder();
            else Folder = from.With("imported", Json.List(from["imported"].Array.Concat(done["imported"].Array))).With("warnings", done["warnings"]);
        }
        finally { Copying = false; }
    }

    private void Said(Json imported)
    {
        if (imported.Array.Count > 0) root.Show(L.Text($"已导入 {string.Join(L.Text("、"), imported.Array.Select(i => i["name"].Str))}"));
    }
}
