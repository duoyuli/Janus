using Janus.Base;

namespace Janus.Wire;

/// <summary>What a wake came to (`WakeState`, `backend/crates/janus-solos/src/loops/log.rs`): it handed nothing out, it did, it could not look, or it is at it now.</summary>
public enum WakeState { Quiet, Dispatched, Failed, Awake }

/// <summary>Someone who looks at a project on a schedule, as the server words it (`GET /api/loops`, `backend/crates/janus-model/src/schedule/words.rs`). Its times are written
/// there, in Janus's time zone; the app converts none of them.</summary>
public sealed class Loop(Json j) : Served(j)
{
    public string Id { get; } = j["id"].Str;
    public string Project { get; } = j["project"].Str;
    public string Name { get; } = j["name"].Str;
    /// <summary>Its name, or the first line of what it looks at.</summary>
    public string Title { get; } = j["title"].Str;
    public string Prompt { get; } = j["prompt"].Str;
    /// <summary>Its own session, a solo's id: the same one from wake to wake.</summary>
    public string Solo { get; } = j["solo"].Str;
    public One? By { get; } = One.Of(j["by"]);
    public string ByName { get; } = j["byName"].Str;
    /// <summary>Who watches. The server leaves out the id a face is drawn from.</summary>
    public Person Person { get; } = Person.Of(j["byPerson"]) with { Id = One.Of(j["by"])?.Id ?? "" };
    /// <summary>Who gets what it finds; null for only the person.</summary>
    public Who? To { get; } = Who.Of(j["to"]);
    public Pill Pill { get; } = Pill.Of(j["pill"]);
    public bool Paused { get; } = j["state"].Str == "paused";
    /// <summary>It can be told to look now: it is not at it.</summary>
    public bool CanWake { get; } = j["canWake"].Truthy;
    /// <summary>The time it asked for itself and why, when that is what wakes it next.</summary>
    public string? Asked { get; } = j["asked"]["text"].String;
    /// <summary>Janus sees what it changes in the project's files: false where the folder is no Git repository.</summary>
    public bool WatchesFiles { get; } = j["status"]["watchesFiles"].Bool != false;
    /// <summary>Its cron expression; null for one that looks only when called.</summary>
    public string? Cron { get; } = j["schedule"]["cron"].String;
    /// <summary>The shape the server reads that in, for the form.</summary>
    public Json Shape { get; } = j["scheduleShape"];
    public LoopDay Day { get; } = new(j["day"]);

    /// <summary>When it looks, and when it does next, or what it is doing instead: 「每小时，今天 05:00 开工」, 「每小时，已暂停」.</summary>
    public string When => L.Text($"{Json["scheduleText"].Str}，{Json["wakes"].String ?? Pill.Text}");

    /// <summary>Who gets what it finds, in words: only the person, whoever watches, or 「交给 …」.</summary>
    public string Gives => To is null || By is { } by && To == new Who.Single(by) ? Json["toName"].Str : L.Text($"交给 {Json["toName"].Str}");
}

/// <summary>A Loop's day around the time it was read: when it looked, when it does, and the hours to mark along it.</summary>
public sealed class LoopDay(Json j) : Served(j)
{
    public Many<(double At, WakeState State)> Past { get; } = [.. j["past"].Array.Select(w => (w["at"].Double ?? 0, w["state"].Named(WakeState.Quiet)))];
    public Many<double> Ahead { get; } = [.. j["ahead"].Array.Select(at => at.Double ?? 0)];
    public Many<(double At, string Text)> Marks { get; } = [.. j["marks"].Array.Select(m => (m["at"].Double ?? 0, m["text"].Str))];
}

/// <summary>One time a Loop looked (`GET /api/loops/{id}/log`).</summary>
public sealed class LoopWake(Json j) : Served(j)
{
    /// <summary>What it handed out: a task or a chat.</summary>
    public sealed record Out(string Id, Owner Owner, string Title);

    public WakeState State { get; } = j["state"].Named(WakeState.Quiet);
    public Many<Out> Dispatched { get; } = [.. j["dispatched"].Array.Select(d => new Out(d["id"].Str, Owners.Of(d["owner"].Str), d["title"].Str))];
    /// <summary>What it said, or why it woke where it said nothing.</summary>
    public string Said => State == WakeState.Awake ? L.Text("正在看…") : Json["summary"].String is { Length: > 0 } said ? said : Json["reasonText"].Str;
    public string Time => State == WakeState.Failed ? L.Text($"{Json["time"].Str}，没看成") : Json["time"].Str;
}
