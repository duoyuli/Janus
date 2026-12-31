using System.Collections.Immutable;
using Janus.Base;
using Janus.Wire;

namespace Janus.State;

/// <summary>「交给谁做」: a follow-up to pass on.</summary>
public sealed record FollowUpSheet(FollowUpSend Send) : Sheet("follow-up");

/// <summary>Handing work off: the goals the steward drafted, and the follow-ups, which the person passes on or settles.</summary>
public sealed partial class StewardStore
{
    /// <summary>The drafts the person changed and has not sent, by id.</summary>
    public ImmutableDictionary<string, Handoff> Changes { get; private set => Set(ref field, value); } = ImmutableDictionary<string, Handoff>.Empty;

    /// <summary>The drafts whose goal is being written, by id.</summary>
    public ImmutableHashSet<string> Writing { get; private set => Set(ref field, value); } = [];

    /// <summary>The draft to bring into view in the conversation; null once it was.</summary>
    public string? Sought { get; private set => Set(ref field, value); }

    /// <summary>Counts what was looked for: one that is not in the conversation any more stays <see cref="Sought"/>.</summary>
    public int Seeks { get; private set => Set(ref field, value); }

    /// <summary>The person wants to see <paramref name="draft"/> in the conversation.</summary>
    public void Seek(string draft)
    {
        Sought = draft;
        Seeks++;
    }

    /// <summary>It is in view.</summary>
    public void Found(string draft)
    {
        if (Sought == draft) Sought = null;
    }

    /// <summary>A draft as it goes when sent: as the steward wrote it, but for what the person changed.</summary>
    public Handoff Choice(StewardDraft draft) => Changes.GetValueOrDefault(draft.Id) ?? draft.Written;

    public void Choose(StewardDraft draft, Handoff to) => Changes = to == draft.Written ? Changes.Remove(draft.Id) : Changes.SetItem(draft.Id, to);

    /// <summary>Open the goal of a draft to write in it, or close it.</summary>
    public void WriteGoal(string draft, bool open) => Writing = open ? Writing.Add(draft) : Writing.Remove(draft);

    /// <summary>Where a piece of work is done, in words; <paramref name="known"/> is what the server called the project, for one that is not there.</summary>
    public string Place(string? project, string known = "") => project is null ? View?.Handoffs.Temporary ?? "" : Root.Project(project)?.Name ?? known;

    /// <summary>Who does a piece of work once it moves to <paramref name="project"/>: 项目主控; in a temporary chat, which one person alone can have, whoever it was when that is one other
    /// than 项目主控, else the one the server names.</summary>
    public Who? WhoIn(string? project, Who? was) =>
        project is not null ? View?.Handoffs.ProjectHub ?? was : was is Who.Single && was != View?.Handoffs.ProjectHub ? was : View?.FollowUps.TemporaryWho;

    /// <summary>Whether <paramref name="to"/> goes to 项目主控, who comes with the project.</summary>
    public bool ToProjectHub(Handoff to) => to is { Project: not null, Who: { } who } && who == View?.Handoffs.ProjectHub;

    /// <summary>Put <paramref name="draft"/> into <paramref name="project"/>, null for a temporary chat. What was for 项目主控 is for the one there; whom the person named, they named for
    /// where it was, and pick again.</summary>
    public void Move(StewardDraft draft, string? project)
    {
        var (to, was) = (Choice(draft), draft.Written);
        if (to.Project == project) return;
        Choose(draft, to with { Project = project, Who = project == was.Project ? was.Who : was.Who is { } who && who == View?.Handoffs.ProjectHub ? WhoIn(project, who) : null });
    }

    /// <summary>Who does <paramref name="draft"/> as it stands, in words; null while the person has yet to pick.</summary>
    public string? Doer(StewardDraft draft)
    {
        var to = Choice(draft);
        return to.Who is { } who ? Root.Name(who) : to.Project == draft.Written.Project && draft.WhoName.Length > 0 ? draft.WhoName : null;
    }

    /// <summary>That work goes to <paramref name="who"/> in <paramref name="place"/>, as <paramref name="to"/> says.</summary>
    public string Goes(Handoff to, string place, string who) => to.Project is null ? L.Text($"和 {who} 的 {place}") : ToProjectHub(to) ? L.Text($"交给 {place} 的 {who}") : L.Text($"在 {place} 里交给 {who}");

    /// <summary>Where <paramref name="draft"/> goes and to whom as it stands: in the server's words, but for what the person changed.</summary>
    public string Goes(StewardDraft draft)
    {
        var (to, was) = (Choice(draft), draft.Written);
        if ((to.Project, to.Who) == (was.Project, was.Who)) return draft.To;
        var place = Place(to.Project, draft.ProjectName);
        return Doer(draft) is { } who ? Goes(to, place, who) : L.Text($"{place}，{L.Text("还没选交给谁")}");
    }

    /// <summary>What to say under where <paramref name="draft"/> goes: what the person has to put right first (<c>Waits</c>), or what happens there, which the server says of it as
    /// written. Null for nothing.</summary>
    public (string Text, bool Waits)? Note(StewardDraft draft)
    {
        var (to, was) = (Choice(draft), draft.Written);
        if (Doer(draft) is null) return (L.Text("换了地方，重新选一下交给谁。"), true);
        if ((ToProjectHub(to) || to is { Who: null, Project: not null }) && View?.Handoffs.ProjectHubProblem is { } problem) return (problem, true);
        return to.Who == was.Who && to.Project is null == was.Project is null && draft.How.Length > 0 ? (draft.How, false) : null;
    }

    /// <summary>Send a draft as it stands, with only what the person changed.</summary>
    public async Task Dispatch(StewardDraft draft)
    {
        var (to, was) = (Choice(draft), draft.Written);
        List<(string, Json)> body = [];
        if (to.Goal != was.Goal) body.Add(("goal", to.Goal));
        if (to.Project != was.Project) body.Add(("project", to.Project ?? ""));
        // Who goes along to another place: the server would keep to whom the draft was for.
        if ((to.Who != was.Who || to.Project != was.Project) && to.Who is { } who) body.Add(("who", who.Json));
        if (await Change(api => api.Post($"/api/steward/dispatches/{Api.Q(draft.Id)}/send", Json.Of([.. body])), L.Text("没派出")) is null) return;
        Left(draft.Id);
        Root.Show(L.Text($"已交给 {(to.Who is { } went ? Root.Name(went) : draft.WhoName)}"));
    }

    public async Task Decline(StewardDraft draft)
    {
        if (await Change(api => api.Post($"/api/steward/dispatches/{Api.Q(draft.Id)}/decline", Json.Of()), L.Text("没存上")) is null) return;
        Left(draft.Id);
        Declined = [.. Declined, (draft.Id, draft.Title)];
    }

    /// <summary>The drafts just let go, by id with their titles: the conversation offers them back until the person says something else.</summary>
    public Many<(string Id, string Title)> Declined { get; private set => Set(ref field, value); } = [];

    /// <summary>A draft let go waits for the person's go again.</summary>
    public async Task Reopen(string draft)
    {
        if (await Change(api => api.Post($"/api/steward/dispatches/{Api.Q(draft)}/reopen", Json.Of()), L.Text("没存上")) is not null) Declined = [.. Declined.Where(d => d.Id != draft)];
    }

    private void Left(string draft) => (Changes, Writing) = (Changes.Remove(draft), Writing.Remove(draft));

    /// <summary>Tick a follow-up off, say it is none, or open it again; whether the server took it.</summary>
    public async Task<bool> Mark(FollowUp followUp, FollowUpState state) =>
        await Change(api => api.Put($"/api/steward/follow-ups/{Api.Q(followUp.Id)}", Json.Of(("state", state.ToString().ToLowerInvariant()))), L.Text("没存上")) is not null;

    public Task Drop(FollowUp followUp) => Change(api => api.Delete($"/api/steward/follow-ups/{Api.Q(followUp.Id)}"), L.Text("没删掉"));

    /// <summary>Open a follow-up to pass on: to whom Janus suggests, else to 项目主控 in its project.</summary>
    public void PassOn(FollowUp followUp)
    {
        var to = followUp.Suggested;
        Root.Show(new FollowUpSheet(new(this, followUp.Id, to with { Who = to.Who ?? WhoIn(to.Project, null) })));
    }

    /// <summary>Whether the server took it.</summary>
    internal async Task<bool> Send(string followUp, Handoff to)
    {
        List<(string, Json)> body = [("goal", to.Goal), ("project", to.Project ?? "")];
        if (to.Who is { } who) body.Add(("who", who.Json));
        if (await Change(api => api.Post($"/api/steward/follow-ups/{Api.Q(followUp)}/send", Json.Of([.. body])), L.Text("没交出")) is null) return false;
        Root.Show(to.Who is { } went ? L.Text($"已交给 {Root.Name(went)}") : L.Text("已交出"));
        return true;
    }
}

/// <summary>A follow-up as the person passes it on.</summary>
public sealed class FollowUpSend(StewardStore store, string id, Handoff written) : Observable
{
    private Handoff? changed;

    public string Id { get; } = id;
    public Handoff To
    {
        get => changed ?? written;
        private set => Set(ref changed, value);
    }
    /// <summary>The person changed it.</summary>
    public bool Dirty => To != written;

    public string Goal { get => To.Goal; set => To = To with { Goal = value }; }
    public Who? Who { get => To.Who; set => To = To with { Who = value }; }

    /// <summary>Put it into another project, null for none, which says who does it.</summary>
    public void Move(string? project) => To = To with { Project = project, Who = store.WhoIn(project, To.Who) };

    /// <summary>What is still to say; null when it can go. A project has someone its work goes to.</summary>
    public string? Missing => string.IsNullOrWhiteSpace(To.Goal) ? L.Text("先写下想做的事") : To.Project is null && To.Who is null ? L.Text("选一个") : null;

    /// <summary>Pass it on; what it is written in closes once the server took it.</summary>
    public async Task Send()
    {
        if (await store.Send(Id, To) && store.Root.Sheet is FollowUpSheet open && open.Send == this) store.Root.CloseSheet();
    }
}
