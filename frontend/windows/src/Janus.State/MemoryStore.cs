using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>What is remembered of each project whose memory has shown: read when a page shows it, and again when the server says it changed.</summary>
public sealed class MemoryStore(AppStore root) : Observable, IStreamListener
{
    private readonly Dictionary<string, ProjectMemory> read = [];

    /// <summary>What is remembered of <paramref name="project"/>; null until it was read.</summary>
    public ProjectMemory? Of(string project) => read.GetValueOrDefault(project);

    public Task Load(string project) => root.Read("memories " + project, $"/api/projects/{Api.Q(project)}/memories", L.Text("读取项目记忆失败"), j =>
    {
        var now = new ProjectMemory(j);
        if (now.Equals(Of(project))) return;
        read[project] = now;
        Tell(nameof(Of));
    });

    public Task Heard(StreamNotice notice) => notice is StreamNotice.Memory { Project: var project } && read.ContainsKey(project) ? Load(project) : Task.CompletedTask;

    public Task ReadAll() => Task.WhenAll(read.Keys.ToList().Select(Load));
}
