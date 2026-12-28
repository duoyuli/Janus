using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>What the person does to the whole of it.</summary>
public sealed partial class RecordModel
{
    /// <summary>Put a loose chat into <paramref name="project"/>: what was said and the files it wrote go along.</summary>
    public Task<bool> MoveTo(Project project) => Act(Json.Of(("type", "project"), ("project", project.Id)));

    public Task Delete() => root.Delete(Id, Owner, View.Title, Project?.Name, View.May("delete") is { Ok: false } may ? may.Why : null);

    /// <summary>Its whole log, where the person says.</summary>
    public async Task Export()
    {
        if (await root.Services.Effects.PickSave($"janus-{Id}.jsonl") is not { } path) return;
        try
        {
            await File.WriteAllBytesAsync(path, await root.Api.Data($"{this.path}/export", closed.Token));
            root.Show(L.Text($"已导出 {System.IO.Path.GetFileName(path)}"));
        }
        catch (Exception e) when (e is ApiException or IOException or UnauthorizedAccessException) { root.Fail(e, L.Text("导出失败")); }
        catch (OperationCanceledException) { /* The page is closed. */ }
    }
}
