using Janus.Base;

namespace Janus.Wire;

/// <summary>Everything the steward's page and its settings show, in the server's words (`GET /api/steward`, `backend/crates/janus-steward/src/view/mod.rs`).</summary>
public sealed class StewardView(Json j) : Served(j)
{
    /// <summary>What it is called: the person's name for it, or Janus.</summary>
    public string Name { get; } = j["name"].Str;
    public StewardSetup Setup { get; } = new(j["setup"]);
    public Many<StewardMessage> Messages { get; } = [.. j["messages"].Array.Select(m => new StewardMessage(m))];
    /// <summary>What work it hears back from asks the person, each answered on its card.</summary>
    public Many<AskCard> Cards { get; } = [.. j["cards"].Array.Select(c => new AskCard(c))];
    /// <summary>What it is at right now; null while it is at nothing.</summary>
    public StewardWork? Working { get; } = j["working"].String is { } words ? new(words, j["workingSince"].Double) : null;
    /// <summary>Why it did not get done what it was last at.</summary>
    public Problem? Failure { get; } = Problem.Of(j["failure"]);
    /// <summary>It can be talked to.</summary>
    public bool Talkable { get; } = j["talkable"].Truthy;
    /// <summary>How many things of its wait on the person.</summary>
    public int Waiting { get; } = j["waiting"].Int ?? 0;
    /// <summary>What it did, by day, the newest first.</summary>
    public Many<StewardDay> Activity { get; } = [.. j["activity"].Array.Select(d => new StewardDay(d["day"].Str, [.. d["rows"].Array.Select(r => new StewardAct(r))]))];
    /// <summary>What it hands off: the goals waiting for the person's go, and what went out lately.</summary>
    public StewardHandoffs Handoffs { get; } = new(j["projects"]);
    public FollowUps FollowUps { get; } = new(j["followUps"]);
    public RoutinesView Routines { get; } = new(j["routines"]);
    /// <summary>All it writes from time to time, in the order of the list: the brief of each day, what it proposed, the others the person asked for.</summary>
    public Many<BriefRow> BriefRows { get; } = [.. j["briefRows"].Array.Select(BriefRow.Of)];
    /// <summary>Every daily brief kept, the newest first.</summary>
    public Many<BriefDay> Briefs { get; } = [.. j["briefs"].Array.Select(BriefDay.Of)];
    /// <summary>The one asked for, or the latest; null while there is none.</summary>
    public StewardBrief? Brief { get; } = j["brief"].IsNull ? null : new(j["brief"]);
    /// <summary>What is said where there is no brief.</summary>
    public string NoBrief { get; } = j["noBrief"].Str;
    public StewardChannels Channels { get; } = new(j["channels"]);
    public WikiView Wiki { get; } = new(j["wiki"]);
    public Many<StewardSource> Sources { get; } = [.. j["sources"].Array.Select(s => new StewardSource(s))];
    public Many<StewardSourcePart> Parts { get; } = [.. j["setup"]["parts"].Array.Select(p => new StewardSourcePart(p))];
    public Many<StewardPreset> Presets { get; } = [.. j["setup"]["presets"].Array.Select(p => new StewardPreset(p))];
    /// <summary>What the button that reads every source now says, and that it has to wait.</summary>
    public (string Label, bool Busy) Look { get; } = (j["look"]["label"].Str, j["look"]["busy"].Truthy);
    /// <summary>Which folders of an Agent's records can be picked.</summary>
    public string RecordsToPick { get; } = j["sessions"]["pick"].Str;
    /// <summary>The plans to tidy a folder waiting for the person's go.</summary>
    public Many<TidyPlan> Plans { get; } = [.. j["today"]["tidyPlans"].Array.Select(p => new TidyPlan(p))];
    /// <summary>What is said of how often it organizes what came in and when it reviews the wiki; null before the wiki is there.</summary>
    public (string Organize, string Revisit)? Keeping { get; } = j["wiki"]["status"] is { IsNull: false } s ? (s["note"].Str, s["revisitNote"].Str) : null;
}

/// <param name="Since">When it began, in milliseconds.</param>
public sealed record StewardWork(string Words, double? Since)
{
    /// <summary>What it is at, and for how long so far.</summary>
    public string Line(double nowMs) => Since is { } since ? $"{Words} · {Format.Dur(Math.Max(0, nowMs - since))}" : Words;
}

/// <summary>What setting it up is at: its model, the person's consent, its first source.</summary>
public enum StewardStep { Model, Consent, Sources }

public sealed class StewardSetup(Json j) : Served(j)
{
    /// <summary>A kind of endpoint its model can be reached at.</summary>
    public sealed record Api(string Id, string Label, string Detail, string UrlHint, string ModelHint);
    public sealed record Choice(string Id, string Label);
    /// <summary>Whether chats and tasks are told about the person.</summary>
    public sealed record About(bool On, string Label, string Note);
    /// <summary>A name or an address the person goes by; one of a connected account's (<paramref name="Auto"/>) goes with the account.</summary>
    public sealed record Me(string Text, string From, bool Auto);

    /// <summary>Null once it is set up.</summary>
    public StewardStep? Step { get; } = j["step"].String is null ? null : j["step"].Named(StewardStep.Sources);
    /// <summary>The page is where it is set up: it has no model yet, or no consent.</summary>
    public bool Holds => Step is StewardStep.Model or StewardStep.Consent;
    /// <summary>What the person calls it; empty for its own name.</summary>
    public string Name { get; } = j["name"].Str;
    public Many<Api> Apis { get; } = [.. j["apis"].Array.Select(a => new Api(a["api"].Str, a["label"].Str, a["detail"].Str, a["urlHint"].Str, a["modelHint"].Str))];
    public string ApiId { get; } = j["api"].Str;
    public string BaseUrl { get; } = j["baseUrl"].Str;
    public string Model { get; } = j["model"].Str;
    /// <summary>A key is kept; it is never sent back.</summary>
    public bool KeySet { get; } = j["keySet"].Truthy;
    public string Thinking { get; } = j["thinking"].Str;
    public Many<Choice> Thinkings { get; } = [.. j["thinkings"].Array.Select(t => new Choice(t["id"].Str, t["label"].Str))];
    public string ThinkingNote { get; } = j["thinkingNote"].Str;
    /// <summary>When the person agreed; null before.</summary>
    public string? Consented { get; } = j["consented"].String;
    /// <summary>What it does as the person without asking.</summary>
    public string ActsNote { get; } = j["actsNote"].Str;
    public string WithdrawNote { get; } = j["withdrawNote"].Str;
    public int OrganizeMinutes { get; } = j["organizeMinutes"].Int ?? 0;
    public Many<(int Minutes, string Label)> OrganizeChoices { get; } = [.. j["organizeChoices"].Array.Select(c => (c["minutes"].Int ?? 0, c["label"].Str))];
    public BriefTimes Brief { get; } = BriefTimes.Of(j);
    public string RevisitAt { get; } = j["revisitAt"].Str;
    public Many<Choice> RevisitChoices { get; } = [.. j["revisitChoices"].Array.Select(c => new Choice(c["at"].Str, c["label"].Str))];
    public About AboutYou { get; } = new(j["aboutYou"]["on"].Truthy, j["aboutYou"]["label"].Str,
        string.Join('\n', new[] { j["aboutYou"]["note"].Str, j["aboutYou"]["line"].Str }.Where(s => s.Length > 0)));
    public Many<Me> Known { get; } = [.. j["privacy"]["me"].Array.Select(m => new Me(m["text"].Str, m["from"].Str, m["auto"].Truthy))];
}

/// <summary>A row of the conversation with it (`MessageKind`); `Summary` is where the older part was folded into one.</summary>
public enum StewardMessageKind { User, Reply, Brief, Team, Due, Trouble, Upgrade, Routine, Summary }

public sealed class StewardMessage(Json j) : Served(j)
{
    public string Id { get; } = j["id"].Str;
    /// <summary>One this app does not know shows as a reply.</summary>
    public StewardMessageKind Kind { get; } = j["kind"].Named(StewardMessageKind.Reply);
    public string Text { get; } = j["text"].Str;
    public string At { get; } = j["at"].Str;
    public string Day { get; } = j["day"].Str;
    /// <summary>Where the person said it, when not here.</summary>
    public string? Via { get; } = j["viaLabel"].String;
    public StewardDelivery? Delivery { get; } = StewardDelivery.Of(j["delivery"]);
    /// <summary>The pictures' addresses at the service.</summary>
    public Many<string> Images { get; } = [.. j["images"].Array.Select(i => i["url"].Str)];
    /// <summary>The files the person sent from a chat app, or those it sent them there with this answer.</summary>
    public Many<StewardFile> Files { get; } = [.. j["files"].Array.Select(f => new StewardFile(f["name"].Str, f["size"].String, f["path"].String, f["ok"].Truthy, f["note"].String))];
    /// <summary>What it did while it answered.</summary>
    public Many<StewardKept> Kept { get; } = [.. j["kept"].Array.Select(k => new StewardKept(k))];
    /// <summary>What it did to work that is there already, and what it did not get to do.</summary>
    public Many<Shown.Act> Acts { get; } = [.. j["acts"].Array.Select(Shown.Act.Of)];
    /// <summary>The work it handed out, as it stands now.</summary>
    public Many<Dispatched> Dispatched { get; } = [.. j["dispatched"].Array.Select(d => new Dispatched(d))];
    /// <summary>What work it hears back from asks.</summary>
    public Many<Shown.Asked> Asked { get; } = [.. j["asked"].Array.Select(a => new Shown.Asked(a))];
    /// <summary>What was said, without those three: they change on their own.</summary>
    public Json Words { get; } = new[] { "acts", "dispatched", "asked" }.Aggregate(j, (all, part) => all[part].IsNull ? all : all.With(part, Json.Null));
    /// <summary>Where it looked: 「查了 GitHub 2 次」.</summary>
    public Many<string> Looked { get; } = [.. j["looked"].Array.Select(l => l["line"].Str)];
    /// <summary>How often it looked at how things stand and was turned back, 「看进展 2 次」, and each time; null for neither.</summary>
    public (string Line, Many<Shown.Act> Acts)? Calls { get; } = j["calls"]["line"].String is { } calls ? (calls, [.. j["calls"]["acts"].Array.Select(Shown.Act.Of)]) : null;
    /// <summary>The pages of the wiki it was given, after what that means; null for none.</summary>
    public (string Line, string Help, Many<WikiLink> Of)? Pages { get; } =
        j["pages"]["pages"].Array is { Count: > 0 } pages ? (j["pages"]["line"].Str, j["pages"]["help"].Str, [.. pages.Select(p => new WikiLink(p["page"].Str, p["title"].String ?? p["page"].Str))]) : null;
    /// <summary>What a task or a chat it handed off said, where Janus wrote this.</summary>
    public StewardNews? News { get; } = j["kind"].Str == "team" && !j["parts"].IsNull ? new(j["parts"]) : null;
    /// <summary>The brief this line is of, and what the button that shows it says.</summary>
    public (string Id, string Open)? Brief { get; } = j["parts"]["brief"].String is { } brief && j["parts"]["open"].String is { } open ? (brief, open) : null;
    /// <summary>What this is a draft of (<c>N</c> is null once that is deleted), and when it was written.</summary>
    public (int? N, string Title, string When)? Routine { get; } = j["kind"].Str == "routine" ? (j["parts"]["routine"].Int, j["parts"]["title"].Str, j["parts"]["when"].Str) : null;
    /// <summary>Of a summary: its line, and what is said about it.</summary>
    public string Line { get; } = j["line"].Str;
    public string Detail { get; } = j["detail"].Str;
}

/// <summary>A file of a message in a chat app.</summary>
/// <param name="Path">Where it is on this computer; null when it is not.</param>
/// <param name="Note">How far it got, or why it is not there.</param>
public sealed record StewardFile(string Name, string? Size, string? Path, bool Ok, string? Note);

/// <summary>How a message went back to the chat app it was asked in.</summary>
public sealed record StewardDelivery(string Text, bool Ok)
{
    public static StewardDelivery? Of(Json j) => j["text"].String is { } text ? new(text, j["ok"].Truthy) : null;
}

/// <summary>A task or a chat the steward handed off, and what its button says.</summary>
public sealed record HandedOff(string Id, Owner Owner, string Open)
{
    public static HandedOff? Of(Json j) => j["open"].String is not { } open ? null
        : j["solo"].String is { } solo ? new(solo, Owner.Solo, open) : j["run"].String is { } run ? new(run, Owner.Run, open) : null;
}

/// <summary>How something it did is undone (<paramref name="Do"/>), and what it says once it was.</summary>
public sealed record StewardUndo(string Do, string Done)
{
    public static StewardUndo Of(Json j) => new(j["do"].Str, j["done"].Str);
}

/// <summary>Something it did while it answered: a page written, a command run.</summary>
public sealed class StewardKept(Json j) : Served(j)
{
    public string Id { get; } = j["id"].Str;
    public string Line { get; } = $"{j["label"].Str} · {j["text"].Str}";
    /// <summary>The whole of it, where the line is a part.</summary>
    public string Detail { get; } = j["detail"].Str;
    public bool CanUndo { get; } = j["canUndo"].Truthy;
    public bool Undone { get; } = j["undone"].Truthy;
    public StewardUndo Undo { get; } = StewardUndo.Of(j["undo"]);
}

public sealed class StewardNews(Json j) : Served(j)
{
    public string Head { get; } = j["head"].Str;
    public string Source { get; } = j["src"].Str;
    public string Title { get; } = j["title"].Str;
    public string Words { get; } = j["words"].Str;
    /// <summary>Whether <see cref="Words"/> are an Agent's own, in Markdown.</summary>
    public bool Markdown { get; } = j["markdown"].Truthy;
    /// <summary>Null where several are told at once.</summary>
    public HandedOff? To { get; } = HandedOff.Of(j);
    public StewardDelivery? Delivery { get; } = StewardDelivery.Of(j["delivery"]);
}

public sealed record StewardDay(string Day, Many<StewardAct> Rows);

/// <summary>A row of what it did.</summary>
public sealed class StewardAct(Json j) : Served(j)
{
    public string Id { get; } = j["id"].Str;
    public string At { get; } = j["at"].Str;
    public string Kind { get; } = j["kind"].Str;
    public string Line { get; } = j["line"].Str;
    public string Detail { get; } = j["detail"].Str;
    /// <summary>What undoing it is asked with; null for what cannot be, or not any more.</summary>
    public string? Undoes { get; } = j["action"].Str == "undo" ? j["target"].String : null;
    /// <summary>The brief it wrote, while that is kept.</summary>
    public string? Brief { get; } = j["action"].Str == "brief" ? j["target"].String : null;
    /// <summary>The routine it wrote a draft for, and which one that is; the newest without.</summary>
    public (int N, string? Draft)? Routine { get; } = j["action"].Str == "routine" && j["routine"].Int is { } n ? (n, j["target"].String) : null;
    public bool Undone { get; } = j["undone"].Truthy;
    public StewardUndo Undo { get; } = StewardUndo.Of(j["undo"]);
}
