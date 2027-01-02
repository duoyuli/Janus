using Janus.Base;

namespace Janus.Wire;

/// <summary>Who a conversation is with, by the key the server has for it: a piece of work, or a member (the lead's is a chat's one).</summary>
public sealed record SessionTarget(SessionTarget.Kind What, string Id)
{
    public enum Kind { Member, Subtask }

    public static readonly SessionTarget Lead = new(Kind.Member, "lead");

    public string Key => $"{(What == Kind.Member ? "member" : "subtask")}:{Id}";

    /// <summary>The conversation the server names <paramref name="key"/>; null where it names none, or a kind this app does not know.</summary>
    public static SessionTarget? Of(string key) => key.Split(':', 2) switch
    {
        ["member", { Length: > 0 } id] => new(Kind.Member, id),
        ["subtask", { Length: > 0 } id] => new(Kind.Subtask, id),
        _ => null,
    };

    /// <summary>An action on it (`POST {record}/actions`) of type <paramref name="type"/>.</summary>
    public Json Action(string type) => Json.Of(("type", type), ("subtask", What == Kind.Subtask ? Id : ""), ("member", What == Kind.Member ? Id : ""));
}

/// <summary>Whether something can be done now, as the server says, and the reason when it cannot.</summary>
public readonly record struct Allowed(bool Ok, string Why);

/// <summary>A branch the result can go to, and the action that sends it there.</summary>
public sealed record MergeTarget(string Label, bool Chosen, Json Action);

/// <summary>An event of a record's log.</summary>
public sealed class RecordEvent(Json j) : Served(j)
{
    public int Seq { get; } = j["seq"].Int ?? 0;
    public string Type { get; } = j["type"].Str;
    /// <summary>What an agent said.</summary>
    public bool Says => Type == "member.message";
    /// <summary>What opens the record.</summary>
    public bool Opens => Type == "run.created";
    public string Text { get; } = j["text"].Str;
    public Json Data { get; } = j["data"];
    public double At { get; } = j["ts"].Double ?? 0;
    /// <summary>Who did it: a member's id, `user` or `janus`.</summary>
    public string Actor { get; } = j["actor"].Str;
    /// <summary>Who it was meant for.</summary>
    public string? To { get; } = j["to"].String;
    public string? Subtask { get; } = j["subtask"].String;
    public int? Attempt { get; } = j["attempt"].Int;
    /// <summary>What it says in a line; its type where it has no words.</summary>
    public string Line => Text.Length > 0 ? Text : Type;
}

/// <summary>Whether a task keeps to Janus's rules, as the server checks its log: in a line, and rule by rule.</summary>
public sealed record AuditRules(bool Ok, string Text, string Note, Many<AuditRules.Rule> All)
{
    public sealed record Rule(string Text, bool Ok, string Note);

    public static readonly AuditRules None = new(true, "", "", []);

    public static AuditRules Of(Json view) => new(view["auditLine"]["ok"].Bool ?? true, view["auditLine"]["text"].Str, view["auditLine"]["note"].Str,
        [.. view["audit"].Array.Select(r => new Rule(r["text"].Str, r["ok"].Truthy, r["note"].Str))]);
}

/// <summary>What a composer shows and offers, as the server works it out from its session.</summary>
public sealed record Mode(string State, Tone Tone, Many<Mode.Button> Buttons, string Placeholder, bool Enabled)
{
    public enum Act { Message, Interrupt, TakeOver, HandBack, Finish, ResumeRun }
    public sealed record Button(Act Act, string Label, bool Primary, bool Danger);

    public static Mode Of(Json j) => new(j["state"].Str, j["tone"].Named(Tone.Gray),
        // A button for something this app cannot do is left out.
        [.. j["buttons"].Array.Where(b => Enum.TryParse<Act>(b["act"].Str, ignoreCase: true, out _)).Select(b => new Button(b["act"].Named(Act.Message), b["label"].Str, b["primary"].Truthy, b["danger"].Truthy))],
        j["placeholder"].Str, j["enabled"].Truthy);
}

/// <summary>A choice an agent offers for its session, in its own terms: the model, the effort, the mode.</summary>
public sealed record Control(string Id, string Name, string Via, string Current, string Value, string Label, Many<Control.Option> Options)
{
    public sealed record Option(string Value, string Name);

    public static Control Of(Json j) => new(j["id"].Str, j["name"].Str, j["via"].Str, j["current"].Str, j["value"].Str, j["label"].Str,
        [.. j["options"].Array.Select(o => new Option(o["value"].Str, o["name"].Str))]);
}

/// <summary>A message on its way to the session, in the server's words.</summary>
/// <param name="Moving">It is being handed over now, rather than waiting for its turn.</param>
/// <param name="Images">Where the service keeps its pictures.</param>
/// <param name="Acts">What the person can still do to it.</param>
public sealed record Pending(string Id, string Text, string Label, Tone Tone, bool Moving, Many<string> Images, Many<WaitingButton> Acts)
{
    public static Pending Of(Json j) => new(j["id"].Str, j["text"].Str, j["label"].Str, j["tone"].Named(Tone.Gray), j["delivery"].Str == "pending", [.. j["images"].Strings],
        [.. j["acts"].Array.Select(WaitingButton.Of).OfType<WaitingButton>()]);
}

/// <summary>What the person does to a message that waits (`WaitingAct`, `backend/crates/janus-view/src/waiting.rs`).</summary>
public enum WaitingAct { SendNow, Edit, Delete }

public sealed record WaitingButton(WaitingAct Act, string Label, string Help)
{
    /// <summary>Null for one this app does not know.</summary>
    public static WaitingButton? Of(Json j) => Enum.TryParse<WaitingAct>(j["act"].Str, ignoreCase: true, out var act) ? new(act, j["label"].Str, j["help"].Str) : null;
}

/// <summary>A request of the session that waits on the person: its card's key, and the row of the conversation it is about.</summary>
public sealed record Waits(string Key, int? Row);

/// <summary>What a running turn that has sent nothing for a while is said to be, from <paramref name="From"/> on (ms).</summary>
public sealed record Quiet(double Since, double From, string Text, string Help)
{
    /// <summary>What it says at <paramref name="now"/> (ms); null while that is too soon.</summary>
    public string? At(double now) => now >= From ? $"{Text} · {Format.Dur(now - Since)}" : null;
}

/// <param name="Over">Nothing more comes of it.</param>
public sealed record PlanStep(string Text, PlanStep.States State, bool Over)
{
    public enum States { Pending, InProgress, Completed, Skipped, Failed }

    public static PlanStep Of(Json j) => new(j["content"].Str, j["status"].Str == "in_progress" ? States.InProgress : j["status"].Named(States.Pending), j["over"].Truthy);
}

/// <summary>How much of what it can hold a session has used, in the server's words.</summary>
/// <param name="Percent">Null when the agent gives no size: <paramref name="Meter"/> is the last turn's tokens then.</param>
/// <param name="Labels">The same for assistive technology.</param>
public sealed record ContextUse(int? Percent, string Meter, string Labels, string Help, Tone Tone);

/// <summary>One conversation as the server works it out (`SessionView`, `backend/crates/janus-view/src/sessions.rs`).</summary>
public sealed class SessionView(Json j) : Served(j)
{
    public enum Settings { Hidden, Ready, Opening }

    /// <summary>The rows as served (`Row.All` applies the person's clicks).</summary>
    public Json Rows { get; } = j["rows"];
    public bool Busy { get; } = j["busy"].Truthy;
    /// <summary>Whether the last line says that the agent is at it.</summary>
    public bool Working { get; } = j["working"].Truthy;
    public Quiet? Quiet { get; } = j["quiet"] is { IsNull: false } q ? new(q["since"].Double ?? 0, q["from"].Double ?? 0, q["text"].Str, q["help"].Str) : null;
    public Mode Mode { get; } = Mode.Of(j["mode"]);
    /// <summary>The repository, branch and commit it works from, in words; null without Git.</summary>
    public string? Git { get; } = j["git"].String;
    public Many<Control> Controls { get; } = [.. j["controls"].Array.Select(Control.Of)];
    public Settings ControlsState { get; } = j["controlsState"].Named(Settings.Hidden);
    public Many<Pending> Pending { get; } = [.. j["pending"].Array.Select(Wire.Pending.Of)];
    /// <summary>When the reply of each finished turn was said, by its row.</summary>
    public Json SaidAt { get; } = j["saidAt"];
    /// <summary>What the agent set out to do, step by step, and whether anything of it is left.</summary>
    public Many<PlanStep> Plan { get; } = [.. j["plan"].Array.Select(s => PlanStep.Of(s))];
    public bool PlanLeft { get; } = j["planLeft"].Truthy;
    /// <summary>How full its context is; null while the agent does not say.</summary>
    public ContextUse? Context { get; } = j["usage"] is { IsNull: false } u ? new(u["percent"].Int, u["meter"].Str, u["labels"].Str, u["help"].Str, u["tone"].Named(Tone.Gray)) : null;
    /// <summary>What its agent runs in the background, over the composer while it does.</summary>
    public Background? Background { get; } = Background.Of(j["background"]);
    /// <summary>What Esc in the empty composer takes back.</summary>
    public Retract? Retract { get; } = Retract.Of(j["retract"]);
    /// <summary>Oldest first.</summary>
    public Many<Waits> Requests { get; } = [.. j["requests"].Array.Select(r => new Waits(r["key"].Str, r["row"].Int))];
}

/// <summary>A record as the server works it out from its log (`GET {record}/view`), with the events the conversation asked for is drawn from.</summary>
public sealed class RecordView(Json j) : Served(j)
{
    public static readonly RecordView Empty = new(Json.Null);

    private readonly Dictionary<int, Piece> pieces = Pieces(j);

    /// <summary>The newest event the server folded in.</summary>
    public int Seq { get; } = j["seq"].Int ?? 0;
    public bool Live { get; } = j["live"].Truthy;
    public string Title { get; } = j["title"].Str;
    public bool Chat { get; } = j["run"]["kind"].Str == "chat";
    /// <summary>It is a Loop's own session.</summary>
    public bool Loop { get; } = j["run"]["kind"].Str == "loop";
    /// <summary>It is what the person asked for (`Goal`): not a chat, nor what a Loop or the project's memory began.</summary>
    public bool Task { get; } = j["run"]["kind"].Str == "goal";
    /// <summary>What it came to as a consolidation of a project's memory; null for any other.</summary>
    public ConsolidationOutcome? Consolidation { get; } = j["run"]["kind"].Str == "consolidation" ? new(j) : null;
    public string Status { get; } = j["run"]["status"].Str;
    /// <summary>What was asked for, as the person said it.</summary>
    public string Goal { get; } = j["run"]["goal"].Str;
    /// <summary>The pictures sent with it, as the service keeps them.</summary>
    public Many<string> GoalImages { get; } = [.. j["run"]["images"].Strings];
    /// <summary>The folder it works in.</summary>
    public string Workdir { get; } = j["run"]["workdir"].Str;
    /// <summary>What stopped it and what to do.</summary>
    public Problem? Problem { get; } = Problem.Of(j["run"]["problem"]);
    /// <summary>Why Janus paused it, and what to do.</summary>
    public Problem? PauseNote { get; } = Problem.Of(j["pauseNote"]);
    /// <summary>It stopped short and can go on: from where.</summary>
    public string? ResumeNote { get; } = j["resumeNote"].String;
    /// <summary>What it waits for in the queue, or that it was stopped there.</summary>
    public string? QueueNote { get; } = j["queueNote"].String;
    /// <summary>How much it used beside what was thought.</summary>
    public string? TokenNote { get; } = j["tokenNote"].String;
    /// <summary>The Agents out of quota someone waits on.</summary>
    public Many<QuotaWait> Quota { get; } = QuotaWait.All(j["board"]["pending"]);
    /// <summary>How it stands, in a word.</summary>
    public Pill Label { get; } = Pill.Of(j["capsule"]);
    /// <summary>How it stands where its title is. A chat that waits for nothing but the next message says nothing; the server words a chat as it does a team's task.</summary>
    public Pill? Standing => !Chat ? Label
        : Label.Tone is Tone.Amber or Tone.Red && (Status == "failed" || Cards.Count + Json["board"]["pending"].Array.Count > 0) ? Label : null;

    /// <summary>What waits on the person anywhere in it.</summary>
    public Many<AskCard> Cards { get; } = [.. j["cards"].Array.Select(c => new AskCard(c))];

    /// <summary>The rows of the conversation with the lead that wait on the person, oldest first.</summary>
    public Many<int> Mentions { get; } = [.. j["feed"]["mentions"].Array.Select(m => m.Int).OfType<int>()];

    /// <summary>What the title says of one that is only to read; null for any other.</summary>
    public string? Subtitle { get; } = j["page"]["subtitle"].String;

    /// <summary>The edits <paramref name="card"/> asks about.</summary>
    public Many<CallDiff> Diffs(AskCard card) => card.Of is null ? Diffs(card.Seq) : card.Diffs;

    /// <summary>The request event <paramref name="seq"/> of this record made, while it waits. One from work handed out counts its events by itself.</summary>
    public AskCard? Card(int seq) => Cards.FirstOrDefault(c => c.Of is null && c.Seq == seq);

    /// <summary>The edits event <paramref name="seq"/> made.</summary>
    public Many<CallDiff> Diffs(int seq) => [.. Json["diffs"][seq.ToString(System.Globalization.CultureInfo.InvariantCulture)].Array.Select(CallDiff.Of)];

    /// <summary>Whether <paramref name="action"/> can be done to it now, and why not.</summary>
    public Allowed May(string action) => new(Json["actions"][action]["ok"].Truthy, Json["actions"][action]["why"].Str);

    /// <summary>The delivery to look over, as text to pass on; null while there is none.</summary>
    public string? Summary { get; } = j["page"]["summary"].String;

    /// <summary>Who handed a team its goal; null when the person did.</summary>
    public HandedBy? GoalBy { get; } = HandedBy.Of(j["page"]["goalBy"]);
    /// <summary>The chat that handed this out; null for what the person began.</summary>
    public DispatchedFrom? From { get; } = j["page"]["from"].IsNull ? null : new(j["page"]["from"]);
    /// <summary>What it handed out.</summary>
    public DispatchedWork Dispatched { get; } = DispatchedWork.Of(j["page"]["dispatched"]);

    /// <summary>What is said beside where the person writes in a chat: what it does itself and what it hands out, or that it works in a copy of the repository. Null for
    /// nothing.</summary>
    public string? Note { get; } = j["page"]["note"].String ?? j["page"]["copy"]["note"].String;
    /// <summary>What that copy holds that the branch does not, in words; null with nothing.</summary>
    public string? LeftInCopy { get; } = j["page"]["copy"]["left"]["text"].String;

    /// <summary>The branches the result can go to.</summary>
    public Many<MergeTarget> MergeTargets { get; } = [.. j["page"]["git"]["targets"].Array.Select(t => new MergeTarget(t["label"].Str, t["chosen"].Truthy, t["body"]))];

    /// <summary>It as a team's page reads it, worked out once.</summary>
    public TeamView Team => field ??= new(Json);

    /// <summary>The conversation <paramref name="target"/>.</summary>
    public SessionView Session(SessionTarget target) => new(Json["sessions"][target.Key]);

    /// <summary>Event <paramref name="seq"/> with its line, among those the view brought.</summary>
    public Piece? Piece(int seq) => pieces.GetValueOrDefault(seq);

    /// <summary>The color <paramref name="member"/> goes by in it.</summary>
    public Hue Hue(string member) => Json["members"].Array.FirstOrDefault(m => m["id"].Str == member)?["hue"].Named(Base.Hue.Grey) ?? Base.Hue.Grey;

    /// <summary>The members who left it.</summary>
    public IReadOnlySet<string> Left => Json["members"].Array.Where(m => m["left"].Truthy).Select(m => m["id"].Str).ToHashSet();

    /// <summary>The newest words of an agent; empty before the first.</summary>
    public string LastSaid => pieces.Values.Select(p => p.Event).Where(e => e.Says).MaxBy(e => e.Seq)?.Data["text"].Str ?? "";

    private static Dictionary<int, Piece> Pieces(Json j)
    {
        var lines = j["lines"].Object;
        var made = new Dictionary<int, Piece>();
        foreach (var e in j["events"].Array.Select(e => new RecordEvent(e)))
            made[e.Seq] = new(e, lines.TryGetValue(e.Seq.ToString(System.Globalization.CultureInfo.InvariantCulture), out var line) ? Line.Of(line) : null);
        return made;
    }
}

/// <summary>What a session writes and runs right now, before it is on record (`live` frames of the record's stream).</summary>
/// <param name="Background">The last lines of what runs in the background, by its id.</param>
/// <param name="Subagents">The agents it handed work to by itself that are at work, by id: what each does now (`doing`), and how far it has got (`moved`).</param>
public sealed record LivePreview(string Text, string Thought, Json Tools, Json Background, Json Subagents, string? Heading = null)
{
    public static LivePreview? Of(Json j) => j.IsNull ? null : new(j["text"].Str, j["thought"].Str, j["tools"], j["background"], j["subagents"], j["heading"].String);
}
