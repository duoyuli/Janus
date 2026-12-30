using Janus.Base;
using Janus.Platform;
using Janus.Wire;

namespace Janus.State;

/// <summary>What a list does to a task or a chat: renaming and deleting it.</summary>
public sealed partial class AppStore
{
    /// <summary>Which list a title is edited in: a page can list one the sidebar lists too, and only the row that was clicked opens.</summary>
    public enum ListPlace { Sidebar, Page }

    private const string WholeKey = "janus.sessionDensity";

    /// <summary>The conversations lay out all the work of a turn that is over, not folded. One choice for all of them, kept on this machine.</summary>
    public bool WholeProcess
    {
        get;
        set
        {
            if (Set(ref field, value)) Services.Defaults.Set(WholeKey, value ? "detail" : "summary");
        }
    } = services.Defaults.String(WholeKey) == "detail";

    private const string DeleteUnasked = "janus.deleteRunNoConfirm";

    /// <summary>The record whose title is being edited, and in which list.</summary>
    public (string Id, ListPlace In)? Renaming { get; set => Set(ref field, value); }

    /// <summary>Whether to keep <paramref name="title"/>, which the person typed and left without Enter.</summary>
    public Task<bool> KeepTitle(string title) => Services.Effects.Ask(new(L.Text("保存新标题？"), L.Text($"改成「{title}」。"), L.Text("保存")) { No = L.Text("不保存") });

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

    /// <summary>Do <paramref name="body"/> to a record that is not open here: once, and as things stand there. Whether it was done; if not, why is said.</summary>
    public async Task<bool> ActOn(IElsewhere record, Json body, Func<Task>? then = null)
    {
        var answer = await Mutate(api => api.Post($"{record.Owner.Path(record.Id)}/actions", body.With("commandId", Guid.NewGuid().ToString())), then: then);
        // Settled elsewhere meanwhile: the server says so.
        if (answer?["note"].String is not { } note) return answer is not null;
        Show(note);
        return false;
    }

    /// <summary>Stop <paramref name="work"/>, once the person said so. <paramref name="handed"/> handed it out and hears of it.</summary>
    /// <param name="act">Sends the action to it.</param>
    internal async Task Stop(Dispatched work, string handed, Func<Json, Task> act)
    {
        var said = work.Owner == Owner.Run ? L.Text("所有会话都会结束，已有改动保留。停了就不能再继续。") : L.Text($"改到一半的内容留着，{handed}会知道它停了。");
        if (await Services.Effects.Ask(new(L.Text($"停下「{work.Title}」？"), said, L.Text("停止"))))
            await act(work.Owner == Owner.Run ? Json.Of(("type", "cancel")) : SessionTarget.Lead.Action("interrupt"));
    }

    public Task Delete(RecordRow record) => Delete(record.Id, record.Owner, record.Title, record.ProjectName, record.Undeletable);

    /// <summary>Delete record <paramref name="id"/> with everything Janus kept for it, once the person agrees; one the server says cannot go now says why instead
    /// (<paramref name="undeletable"/>). The project's own files stay.</summary>
    public async Task Delete(string id, Owner owner, string title, string? project, string? undeletable)
    {
        if (undeletable is { } why)
        {
            Show(why);
            return;
        }
        if (!await MayDelete(owner, title, project)) return;
        Json answer;
        try
        {
            answer = await Api.Delete(owner.Path(id));
        }
        catch (ApiException e)
        {
            Fail(e, L.Text("删除失败"));
            return;
        }
        await LoadSidebar();
        Leave(new Screen.Record(id, owner));
        // Where its uncommitted changes were kept, if it had some.
        Show(answer["note"].String ?? (owner == Owner.Solo ? L.Text("已删除对话") : L.Text("已删除任务")));
    }

    private Task<bool> MayDelete(Owner owner, string title, string? inProject)
    {
        if (owner == Owner.Solo)
        {
            var chat = title.Length == 0 ? L.Text("这个对话") : L.Text($"「{title}」");
            return Services.Effects.Ask(new(L.Text("删除对话？"), inProject is { } project
                ? L.Text($"{chat}的聊天记录和日志都会删除，找不回来；进行中的会话会停止。还没合并回分支的改动先存成补丁；项目 {project} 里的文件不受影响。")
                : L.Text($"{chat}的聊天记录、日志和专属工作目录（含 Agent 留下的文件）都会删除，找不回来；进行中的会话会停止。"), L.Text("删除")));
        }
        if (Services.Defaults.Bool(DeleteUnasked)) return Task.FromResult(true);
        var name = title.Length == 0 ? L.Text("这个任务") : L.Text($"「{title}」");
        return Services.Effects.Ask(new(L.Text("删除任务？"), L.Text($"{name}的记录、子任务、输出和日志都会删除，找不回来。还没合并回分支的改动先存成补丁；你的目录和已合并的结果不受影响。"),
            L.Text("删除")) { NeverAgain = () => Services.Defaults.Set(DeleteUnasked, true) });
    }
}
