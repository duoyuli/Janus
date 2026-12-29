using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>What a chat handed out: each piece is a record of its own, which opens beside the conversation.</summary>
public sealed partial class RecordModel
{
    /// <summary>Those opened here so far, by their id. Only the one that shows is followed; what was written in another is taken up when it is opened again.</summary>
    private readonly Dictionary<string, RecordModel> works = [];

    /// <summary>The one in the panel; null while there is none.</summary>
    public RecordModel? Work { get; private set => Set(ref field, value); }

    private void ShowWork(PanelTab.Work? tab)
    {
        if (tab is null ? Work is null : Work?.Id == tab.Id && Work.Owner == tab.Owner) return;
        Work?.Close();
        if (tab is null || closed.IsCancellationRequested)
        {
            Work = null;
            return;
        }
        var opened = new RecordModel(root, tab.Id, tab.Owner, within: true);
        if (works.TryGetValue(tab.Id, out var had)) opened.TakeDrafts(had);
        works[tab.Id] = opened;
        Work = opened;
        opened.Changed += what => { if (what == nameof(Loaded)) opened.Look(); };
        _ = opened.Follow();
    }

    /// <summary>The one in the panel goes with its record, once that is deleted. A chat others joined is a task from then on, under the same id: it is opened as that.</summary>
    private void FollowWork(DispatchedWork now)
    {
        if (Work is not { } shown) return;
        if (now.Item(shown.Id) is not { } item) Panel.Close();
        else if (item.Owner != shown.Owner) Panel.Show(new PanelTab.Work(item.Id, item.Owner));
    }

    /// <summary>Beside the conversation; from a panel, which has no room for another, on a page of its own.</summary>
    public void Open(IElsewhere other)
    {
        if (Panel.Home is null) Panel.Show(new PanelTab.Work(other.Id, other.Owner));
        else root.Open(new Screen.Record(other.Id, other.Owner));
    }

    public Task<bool> ActOn(IElsewhere to, Json body) => root.ActOn(to, body, then: () =>
    {
        News();
        return Task.CompletedTask;
    });

    /// <summary>Stop <paramref name="work"/>, once the person said so.</summary>
    public async Task Stop(Dispatched work)
    {
        var said = work.Owner == Owner.Run ? L.Text("所有会话都会结束，已有改动保留。停了就不能再继续。") : L.Text($"改到一半的内容留着，{Speaker(SessionTarget.Lead.Id).Person.Name}会知道它停了。");
        if (await root.Services.Effects.Ask(new(L.Text($"停下「{work.Title}」？"), said, L.Text("停止"))))
            await ActOn(work, work.Owner == Owner.Run ? Json.Of(("type", "cancel")) : SessionTarget.Lead.Action("interrupt"));
    }

    /// <summary>The lists show record <paramref name="id"/> differently: this one may have changed with no event of its own. The service says it of a chat too when work that
    /// chat handed out did.</summary>
    internal void Heard(string id)
    {
        if (id == Id) News();
        Work?.Heard(id);
    }

    /// <summary>What was written here for record <paramref name="id"/>: this one, or work opened beside it.</summary>
    internal RecordModel? Of(string id) => id == Id ? this : works.GetValueOrDefault(id);
}
