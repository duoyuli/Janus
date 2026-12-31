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

    public Task Stop(Dispatched work) => root.Stop(work, work.Told ?? Speaker(SessionTarget.Lead.Id).Person.Name, body => ActOn(work, body));

    /// <summary>Another record as `Open` has it; a subtask in the panel, and an issue on the subtask it was found in, whose result lists it.</summary>
    public void Go(Shown.Place to)
    {
        if (to is IElsewhere other) Open(other);
        else if ((to is Shown.Place.Subtask(var id) ? id : to is Shown.Place.Issue(var issue) ? View.Team.IssueIn(issue) : null) is { } subtask) Panel.Show(new PanelTab.Subtask(subtask));
    }

    /// <summary>What <paramref name="talk"/> asks is answered over where the person writes in it. What it handed out asks whether this record is held or not.</summary>
    public bool Docks(Conversation talk) => Live || talk.Waiting.All(w => w.Card.Of is not null);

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
