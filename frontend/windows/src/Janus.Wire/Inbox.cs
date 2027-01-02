using Janus.Base;

namespace Janus.Wire;

/// <summary>Where what waits is opened: the chat that handed the work out, where that is one, else the work's own page.</summary>
public sealed record OpensAt(string Id, Owner Owner)
{
    public static OpensAt Of(Json j) => j["at"] is { IsNull: false } at ? new(at["id"].Str, Owners.Of(at["owner"].Str)) : new(j["run"].Str, Owners.Of(j["owner"].Str));
}

/// <summary>One thing waiting on the person, from anything in any project, as the server words it (`GET /api/inbox`,
/// `backend/crates/janus-view/src/inbox.rs`).</summary>
public sealed class InboxEntry(Json j) : Served(j), IElsewhere
{
    /// <summary>`&lt;record id&gt;/&lt;what&gt;`: stable while the request is open, so a snooze sticks to it.</summary>
    public string Key { get; } = j["key"].Str;
    public string Record { get; } = j["run"].Str;
    string IElsewhere.Id => Record;
    /// <summary>Whose it is: where it is answered.</summary>
    public Owner Owner { get; } = Owners.Of(j["owner"].Str);
    public OpensAt At { get; } = OpensAt.Of(j);
    /// <summary>What its record is called in the lists.</summary>
    public string RecordTitle { get; } = j["runTitle"].Str;
    /// <summary>The name of its project now; empty for a temporary chat.</summary>
    public string ProjectName { get; } = j["projectName"].Str;
    public string Title { get; } = j["title"].Str;
    public string Text { get; } = j["text"].Str;
    public string Sub { get; } = j["sub"].Str;
    /// <summary>When it arrived (ms); 0 when the server does not say.</summary>
    public double Came { get; } = j["ts"].Double ?? 0;
    /// <summary>Nothing is held up while it waits, so it may be put off. An approval, a form or a collaborator's question keeps an agent waiting, and cannot. Any
    /// entry can still be ignored.</summary>
    public bool CanWait { get; } = j["canWait"].Truthy;
    public Tone Tone { get; } = j["tone"].Named(Tone.Amber);
    /// <summary>The answers of one click, when it asks something; none for what is only to be looked at.</summary>
    public Many<QuickAction> Actions { get; } = [.. j["actions"].Array.Select(a => new QuickAction(a))];
    /// <summary>An approval: its text is the command, shown as it is.</summary>
    public bool Command { get; } = j["kind"].Str == "approval" && j["text"].Str.Length > 0;
    /// <summary>A task delivered: its page shows the delivery, and nothing else waits.</summary>
    public bool Delivered { get; } = j["kind"].Str == "delivered";
    /// <summary>Put off until then (ms).</summary>
    public double? SnoozedUntil { get; } = j["snoozedUntil"].Double;

    /// <summary>What is said under its title.</summary>
    public string Detail => string.Join('\n', new[] { Text, Sub }.Where(s => s.Length > 0));
}

/// <summary>Something new the server says is worth a system notification, worded by it: what waits in the inbox, or a chat's reply waiting for an answer.</summary>
/// <param name="Key">The same while it stands; gone from the list once it is handled on any client.</param>
/// <param name="At">Where a click opens it.</param>
public sealed record Alert(string Key, OpensAt At, string Title, string Text)
{
    public static Alert Of(Json j) => new(j["key"].Str, OpensAt.Of(j), j["title"].Str, j["body"].Str);
}

/// <summary>The inbox as the server keeps it, the same on every client (`GET /api/inbox`).</summary>
public sealed class InboxView(Json j) : Served(j)
{
    public static readonly InboxView Empty = new(Json.Null);

    /// <summary>What waits now, newest first.</summary>
    public Many<InboxEntry> Pending { get; } = [.. j["pending"].Array.Select(e => new InboxEntry(e))];
    /// <summary>What the person put off, the soonest back first.</summary>
    public Many<InboxEntry> Later { get; } = [.. j["later"].Array.Select(e => new InboxEntry(e))];
    /// <summary>What a system notification says of what waits.</summary>
    public Many<Alert> Alerts { get; } = [.. j["alerts"].Array.Select(Alert.Of)];
    /// <summary>When the next one put off comes back (ms).</summary>
    public double? NextWake { get; } = j["nextWake"].Double;

    /// <summary>Who is in record <paramref name="id"/>, the lead first, while something waits there.</summary>
    public Many<Person> People(string id) => [.. Json["byRun"][id]["people"].Array.Select(Person.Of)];
}
