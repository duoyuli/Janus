using Janus.Base;

namespace Janus.Wire;

/// <summary>What the steward hands off (`projects` of its view, `backend/crates/janus-steward/src/projects/view.rs`).</summary>
public sealed class StewardHandoffs(Json j) : Served(j)
{
    /// <summary>How handing off goes, a line each; last, what it sees and what goes to whom.</summary>
    public Many<string> Flow { get; } = [.. j["flow"].Array.Select(s => L.Text($"{s["title"].Str}：{s["detail"].Str}")), j["note"].Str];
    /// <summary>The goals it drafted, waiting for the person's go.</summary>
    public Many<StewardDraft> Drafts { get; } = [.. j["drafts"].Array.Select(d => new StewardDraft(d))];
    /// <summary>What a chat in no project is called where a project is picked.</summary>
    public string Temporary { get; } = j["temporary"].Str;
    /// <summary>项目主控, whom work in a project goes to; null once deleted.</summary>
    public Who? ProjectHub { get; } = Who.Of(j["projectHub"]["who"]);
    /// <summary>Why 项目主控 can take no work now and where that is put right; null while they can.</summary>
    public string? ProjectHubProblem { get; } = j["projectHub"]["problem"].String;
    /// <summary>What went out lately, the newest first.</summary>
    public Many<StewardDispatched> Dispatched { get; } = [.. j["dispatched"].Array.Select(d => new StewardDispatched(d))];
    public string DispatchedNote { get; } = j["dispatchedNote"].Str;
    public Many<StewardProject> Rows { get; } = [.. j["rows"].Array.Select(r => new StewardProject(r["id"].Str, r["autoDispatch"].Truthy))];
}

/// <summary>A project the steward can hand work to.</summary>
/// <param name="Direct">It starts there at once what the person asks; otherwise it drafts it first.</param>
public sealed record StewardProject(string Id, bool Direct);

/// <summary>A goal the steward drafted.</summary>
public sealed class StewardDraft(Json j) : Served(j)
{
    public string Id { get; } = j["id"].Str;
    /// <summary>What it is answered by in the conversation: 「派3」.</summary>
    public string Code { get; } = j["code"].Str;
    public string At { get; } = j["at"].Str;
    /// <summary>Where else it can be answered.</summary>
    public string Hint { get; } = j["hint"].Str;
    public string Title { get; } = j["title"].Str;
    /// <summary>The person's own words, which go with it.</summary>
    public string Words { get; } = j["words"].Str;
    /// <summary>The files that go with it, as written; null for none.</summary>
    public string? Files { get; } = j["files"].String;
    /// <summary>Where it goes and to whom, as written: 「交给 账本 项目的主控」.</summary>
    public string To { get; } = j["to"].Str;
    /// <summary>What happens to it where it goes, as written.</summary>
    public string How { get; } = j["how"].Str;
    public string ProjectName { get; } = j["projectName"].Str;
    public string WhoName { get; } = j["whoName"].Str;
    /// <summary>As the steward wrote it.</summary>
    public Handoff Written { get; } = new(j["goal"].Str, j["project"].String is { Length: > 0 } project ? project : null, Who.Of(j["who"]));
}

/// <summary>What is to be done, where and by whom.</summary>
/// <param name="Project">Null for a temporary chat.</param>
public sealed record Handoff(string Goal, string? Project, Who? Who);

/// <summary>A task or a chat the steward handed off, with how it stands.</summary>
public sealed class StewardDispatched(Json j) : Served(j)
{
    public string Title { get; } = j["title"].Str;
    /// <summary>To whom, where it was asked, and when.</summary>
    public string Line { get; } = $"{j["to"].Str} · {j["via"].Str} · {j["at"].Str}";
    public string State { get; } = j["state"].Str;
    public Tone Tone { get; } = j["tone"].Named(Tone.Gray);
    public (string Id, Owner Owner) Record { get; } = j["solo"].String is { } solo ? (solo, Owner.Solo) : (j["run"].Str, Owner.Run);
}

/// <summary>What there is to follow up (`followUps` of the steward's view).</summary>
public sealed class FollowUps(Json j) : Served(j)
{
    /// <summary>How many there are, in words; that there are none.</summary>
    public string Line { get; } = j["line"].Str;
    public string Note { get; } = j["note"].Str;
    /// <summary>The due ones first.</summary>
    public Many<FollowUp> Open { get; } = [.. j["open"].Array.Select(f => new FollowUp(f))];
    /// <summary>Those settled in the last 30 days.</summary>
    public Many<FollowUp> Settled { get; } = [.. j["settled"].Array.Select(f => new FollowUp(f))];
    /// <summary>Who a temporary chat is with unless the person says; null while no Agent can work.</summary>
    public Who? TemporaryWho { get; } = Who.Of(j["temporaryWho"]);
}

/// <summary>Where a follow-up is (`FollowUpState` in `backend/crates/janus-steward/src/store/wiki.rs`).</summary>
public enum FollowUpState { Open, Done, Dismissed, Closed, Deleted }

public sealed class FollowUp(Json j) : Served(j)
{
    public string Id { get; } = j["id"].Str;
    public string Text { get; } = j["text"].Str;
    public FollowUpState State { get; } = j["state"].Named(FollowUpState.Closed);
    /// <summary>How it was settled; null while it is open.</summary>
    public string? Closed { get; } = j["closed"].String;
    public string? Due { get; } = j["due"].String;
    public bool Overdue { get; } = j["overdue"].Truthy;
    /// <summary>What it hangs on: the project it is for, who noted it.</summary>
    public Many<string> About { get; } = [.. new[] { j["project"]["name"].String, j["sourceLabel"].String }.OfType<string>()];
    /// <summary>The page of the wiki it is about, by its title.</summary>
    public string? Page { get; } = j["page"].String is { Length: > 0 } page ? page : null;
    /// <summary>What it went out as, and how that stands.</summary>
    public (string To, string Line, HandedOff Record)? Sent { get; } = HandedOff.Of(j["sent"]) is { } record ? (j["sent"]["to"].Str, j["sent"]["line"].Str, record) : null;
    /// <summary>It can be passed on.</summary>
    public bool Sendable { get; } = j["sendable"].Truthy;
    /// <summary>What passing it on starts from: the goal Janus wrote, its project, and whom Janus suggests.</summary>
    public Handoff Suggested { get; } = new(j["goal"].Str, j["project"]["id"].String, Who.Of(j["suggest"]));
}
