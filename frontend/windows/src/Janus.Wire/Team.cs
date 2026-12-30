using Janus.Base;

namespace Janus.Wire;

/// <summary>Who worked on what, when, in a task (`timeline` of the view, `backend/crates/janus-view/src/timeline.rs`).</summary>
/// <param name="Live">Time goes on: the app moves the present on from here.</param>
/// <param name="Line">Who is at work, or how long they were, in words.</param>
public sealed record Timeline(double From, double To, bool Live, string Line, Many<Timeline.Tick> Ticks, Many<Timeline.Gap> Gaps, Many<Timeline.Track> Tracks)
{
    public enum States { Done, Working, Waiting, Failed, Cancelled, Interrupted }

    public sealed record Tick(double At, string Label);
    /// <summary>A long stretch in which nobody worked: it takes <paramref name="Shown"/> of the axis, not its whole length.</summary>
    public sealed record Gap(double From, double To, double Shown, string Label);
    /// <summary>A stretch of someone's work, or of their waiting. <paramref name="Subtask"/>: null for the lead's own work; no <paramref name="Attempt"/> before one starts.</summary>
    public sealed record Segment(string? Subtask, int? Attempt, string Title, double From, double? To, States State, Pill Pill);
    public sealed record Track(string Member, string Name, Many<Segment> Segments);

    /// <summary>Null for a chat, and before a task starts.</summary>
    public static Timeline? Of(Json j) => j["from"].Double is not { } from || j["to"].Double is not { } to ? null : new(from, to, j["now"].Double is not null, j["line"].Str,
        [.. j["ticks"].Array.Select(t => new Tick(t["at"].Double ?? 0, t["label"].Str))],
        [.. j["gaps"].Array.Select(g => new Gap(g["from"].Double ?? 0, g["to"].Double ?? 0, g["shown"].Double ?? 0, g["label"].Str))],
        [.. j["tracks"].Array.Select(t => new Track(t["member"].Str, t["name"].Str, [.. t["segments"].Array.Select(s =>
            new Segment(s["subtask"].String, s["attempt"].Int, s["title"].Str, s["startedAt"].Double ?? 0, s["endedAt"].Double, s["state"].Named(States.Done), Pill.Of(s["pill"])))]))]);
}

/// <summary>A piece of a task's work, as the server says it stands.</summary>
public sealed class Subtask(Json j) : Served(j)
{
    /// <summary>One try at it. <paramref name="Problem"/>: why it failed and what to do.</summary>
    public sealed record Try(int N, Pill Pill, double Start, Problem? Problem);

    public string Id { get; } = j["id"].Str;
    public string Title { get; } = j["title"].Str;
    public string Description { get; } = j["description"].Str;
    public string Member { get; } = j["member"].Str;
    public Many<string> Deps { get; } = [.. j["deps"].Strings];
    /// <summary>What it is held to, as the lead wrote it.</summary>
    public Many<string> Accept { get; } = [.. j["accept"].Strings];
    public Pill Pill { get; } = Pill.Of(j["pill"]);
    /// <summary>Which try it is on, once tried more than once.</summary>
    public string? AttemptLabel { get; } = j["attemptLabel"].String;
    public Many<Try> Tries { get; } = [.. j["attempts"].Array.Select(a => new Try(a["n"].Int ?? 0, Pill.Of(a["pill"]), a["start"].Double ?? 0, Problem.Of(a["problem"])))];
    /// <summary>What came of it, in the words of who did it.</summary>
    public string Summary { get; } = j["summary"].Str;
    /// <summary>Its changes, and the files it handed in.</summary>
    public Many<Output> Outputs { get; } = [.. j["outputs"].Array.Select(o => new Output(o))];
    /// <summary>How it stands beside its name: the try it is on, then its state.</summary>
    public string Standing => string.Join(" · ", new[] { AttemptLabel, Pill.Text }.Where(s => !string.IsNullOrEmpty(s)));
}

/// <summary>What the page of one subtask says beside the subtask itself (`page.subtasks`).</summary>
public sealed class SubtaskPage(Json j) : Served(j)
{
    /// <summary>Something found wrong with the work: what, then what it rests on and who found it.</summary>
    public sealed record Issue(string Id, string Text, string Detail, Pill Pill)
    {
        public static Issue Of(Json j) => new(j["id"].Str, j["text"].Str, j["detail"].Str, Pill.Of(j["pill"]));
    }

    /// <summary>Those that wait for it.</summary>
    public Many<string> Downstream { get; } = [.. j["downstream"].Strings];
    public string Structure { get; } = j["structure"].Str;
    public Many<(string Label, string Value)> Setting { get; } = [.. j["env"].Array.Select(e => (e["label"].Str, e["value"].Str))];
    /// <summary>Everything that happened to it, from its hand-out on.</summary>
    public Many<Trace> Trace { get; } = [.. j["trace"].Array.Select(Wire.Trace.Of)];
    public Many<Issue> Issues { get; } = [.. j["issues"].Array.Select(Issue.Of)];
}

/// <summary>One of those on a task: how they run, what they do now, and how their work here went.</summary>
/// <param name="Setup">Their Agent, model, effort and permission mode, in words.</param>
/// <param name="Version">Which version of the digital employee they were made from.</param>
/// <param name="Left">No longer in the team: what they did stays.</param>
public sealed record MemberLine(string Id, string Setup, string? Version, bool Lead, bool Left, Pill Pill, string Line, string? Stats)
{
    public static MemberLine Of(Json j) => new(j["id"].Str, j["setup"].Str, j["version"].String, j["lead"].Truthy, j["left"].Truthy, Pill.Of(j["pill"]), j["line"].Str, j["stats"].String);

    /// <summary>What they are on, and how their subtasks went.</summary>
    public string Doing => string.Join(" · ", new[] { Line, Stats }.Where(s => !string.IsNullOrEmpty(s)));
}

/// <summary>Someone who was on a record when it was last put together.</summary>
/// <param name="Duty">What they are responsible for.</param>
/// <param name="Lead">They lead the others; the one of a chat leads nobody.</param>
/// <param name="One">Who they were made from: a digital employee, or an Agent itself.</param>
public sealed record Member(string Id, string Name, string Duty, bool Lead, One One)
{
    // One moved to another Agent for want of quota is still who they were.
    public static Member Of(Json j) => new(j["id"].Str, j["name"].Str, j["duty"].Str, j["lead"].Truthy,
        j["employee"].Str is { Length: > 0 } employee ? new(One.Kind.Employee, employee) : new(One.Kind.Agent, j["ownAgent"].String ?? j["agent"].Str));
}

/// <summary>The view of a task (`GET /api/runs/{id}/view`) as the team's page reads it: the pieces of work, who is on them, and what can be done to the whole.</summary>
public sealed class TeamView(Json j) : Served(j)
{
    public static TeamView Of(RecordView view) => view.Team;

    public Timeline? Timeline { get; } = Timeline.Of(j["timeline"]);
    /// <summary>In the lead's order.</summary>
    public Many<Subtask> Subtasks { get; } = [.. j["subtasks"].Array.Select(s => new Subtask(s))];
    public Many<MemberLine> Members { get; } = [.. j["members"].Array.Select(MemberLine.Of)];
    public string Status { get; } = j["run"]["status"].Str;
    public bool Paused { get; } = j["run"]["paused"].Truthy;
    public double Start { get; } = j["run"]["start"].Double ?? 0;
    /// <summary>The goal the lead works toward now.</summary>
    public string Goal { get; } = j["run"]["goalNow"].String ?? j["run"]["goal"].Str;
    /// <summary>How far the subtasks are, in words; null before there are any.</summary>
    public string? Progress { get; } = j["page"]["progress"].String;
    /// <summary>The goal it was started with, where the lead works toward another now.</summary>
    public string? FirstGoal { get; } = j["run"]["goalNow"].String is null ? null : j["run"]["goal"].Str;
    public bool AtWork { get; } = j["atWork"].Truthy;

    /// <summary>It waits for its turn, or was stopped while it did: there is no conversation yet.</summary>
    public bool Waits => Status == "queued" || Status == "cancelled" && Members.Count == 0;

    public Subtask? Subtask(string id) => Subtasks.FirstOrDefault(s => s.Id == id);
    public SubtaskPage Page(string id) => new(Json["page"]["subtasks"][id]);
    /// <summary>The subtask issue <paramref name="id"/> was found in; null for one of the whole task.</summary>
    public string? IssueIn(string id) => Subtasks.FirstOrDefault(s => Page(s.Id).Issues.Any(i => i.Id == id))?.Id;
    /// <summary>What was said about <paramref name="id"/>.</summary>
    public Many<Post> Course(string id) => [.. Json["feed"]["topics"][id].Array.Select(p => new Post(p))];
    public MemberLine? Line(string id) => Members.FirstOrDefault(m => m.Id == id);

    /// <summary>Whether <paramref name="action"/> (`pause`, `resume`, `cancel`, `start`…) can be done to it now.</summary>
    public bool May(string action) => Json["actions"][action]["ok"].Truthy;
    /// <summary>Why it cannot; empty when it can.</summary>
    public string WhyNot(string action) => Json["actions"][action]["why"].Str;
}
