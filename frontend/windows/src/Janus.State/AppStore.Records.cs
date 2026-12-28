using Janus.Base;
using Janus.Platform;
using Janus.Wire;

namespace Janus.State;

/// <summary>What a list does to a task or a chat: renaming and deleting it.</summary>
public sealed partial class AppStore
{
    /// <summary>Which list a title is edited in: a page can list one the sidebar lists too, and only the row that was clicked opens.</summary>
    public enum ListPlace { Sidebar, Page }

    private const string DeleteUnasked = "janus.deleteRunNoConfirm";

    /// <summary>The record whose title is being edited, and in which list.</summary>
    public (string Id, ListPlace In)? Renaming { get; set => Set(ref field, value); }

    /// <summary>Give record <paramref name="id"/> the title <paramref name="title"/>. One the server refuses (empty, too long) shows as a problem with its reason.</summary>
    public async Task Rename(string id, Owner owner, string title)
    {
        Renaming = null;
        try
        {
            await Api.Post($"{owner.Path(id)}/actions", Json.Of(("type", "rename"), ("title", title)));
        }
        catch (ApiException e)
        {
            Fail(e, L.Text("改名失败"));
            return;
        }
        await LoadSidebar();
    }

    /// <summary>Delete <paramref name="record"/> with everything Janus kept for it, once the person agrees; one the server says cannot go now says why instead. The project's
    /// own files stay.</summary>
    public async Task Delete(RecordRow record)
    {
        if (record.Undeletable is { } why)
        {
            Show(why);
            return;
        }
        if (!await MayDelete(record)) return;
        Json answer;
        try
        {
            answer = await Api.Delete(record.Owner.Path(record.Id));
        }
        catch (ApiException e)
        {
            Fail(e, L.Text("删除失败"));
            return;
        }
        await LoadSidebar();
        Leave(new Screen.Record(record.Id, record.Owner));
        // Where its uncommitted changes were kept, if it had some.
        Show(answer["note"].String ?? (record.Owner == Owner.Solo ? L.Text("已删除对话") : L.Text("已删除任务")));
    }

    private Task<bool> MayDelete(RecordRow record)
    {
        if (record.Owner == Owner.Solo)
        {
            var chat = record.Title.Length == 0 ? L.Text("这个对话") : L.Text($"「{record.Title}」");
            return Services.Effects.Ask(new(L.Text("删除对话？"), record.ProjectName is { } project
                ? L.Text($"{chat}的聊天记录和日志都会删除，找不回来；进行中的会话会停止。项目 {project} 里的文件不受影响。")
                : L.Text($"{chat}的聊天记录、日志和专属工作目录（含 Agent 留下的文件）都会删除，找不回来；进行中的会话会停止。"), L.Text("删除")));
        }
        if (Services.Defaults.Bool(DeleteUnasked)) return Task.FromResult(true);
        var name = record.Title.Length == 0 ? L.Text("这个任务") : L.Text($"「{record.Title}」");
        return Services.Effects.Ask(new(L.Text("删除任务？"), L.Text($"{name}的记录、子任务、输出和日志都会删除，找不回来。还没合并回分支的改动先存成补丁；你的目录和已合并的结果不受影响。"),
            L.Text("删除")) { NeverAgain = () => Services.Defaults.Set(DeleteUnasked, true) });
    }
}
