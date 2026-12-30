using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>A project's settings while the person changes them.</summary>
public sealed class ProjectDraft(AppStore store, Project project)
{
    public Project Project => project;
    public string Name { get; set; } = project.Name;
    public string Path { get; set; } = project.Path;
    /// <summary>The Agent its work goes to by default.</summary>
    public One? Who { get; set; } = project.Who;
    public Who? Keeper { get; set; } = Wire.Who.Alone(project.Keeper);
    public string SharedContext { get; set; } = project.SharedContext;
    public bool AboutYou { get; set; } = project.AboutYou;
    public bool ReadCommits { get; set; } = project.ReadCommits;
    /// <summary>What the folder in it is, once the server said.</summary>
    public FolderFound? Folder { get; set; }

    private Json Body => project.Body.With("name", Name).With("path", Path).With("who", Who?.Json ?? Json.Null).With("sharedContext", SharedContext).With("aboutYou", AboutYou)
        .With("readCommits", ReadCommits).With("keeper", Keeper?.Json ?? Json.Null);

    public bool Dirty => Body != project.Body;
    public bool TooLong => store.SharedContextLength(SharedContext, project).Long;

    /// <summary>Why it cannot be saved; null when it can.</summary>
    public string? Blocked => string.IsNullOrWhiteSpace(Name) ? L.Text("先起个名字")
        : Folder is { Exists: false } ? L.Text("这个文件夹不存在")
        : store.SharedContextLength(SharedContext, project).Savable ? null : L.Text($"共享资料最多 {store.SharedContextLimit} 字");

    public Task<bool> Save() => store.SaveProject(Body);
}
