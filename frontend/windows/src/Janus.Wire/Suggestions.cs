using Janus.Base;

namespace Janus.Wire;

/// <summary>A command Janus answers itself (`JanusCommand`, `backend/crates/janus-view/src/suggest.rs`): it shows what the session has.</summary>
public enum JanusCommand { Mcp, Skills }

/// <summary>What the composer offers for a draft (`GET {record}/suggest`): the agent's commands after `/`, the files it works on after `@`.</summary>
/// <param name="Draft">What they are for.</param>
/// <param name="Ghost">What a command that is written still takes.</param>
/// <param name="Note">Over the commands when they may change once the session is open.</param>
/// <param name="Blocked">Why the draft cannot be sent: it begins with `/` and names no command.</param>
/// <param name="Janus">The draft is this command: nothing is sent.</param>
public sealed record Suggestions(string Draft, Many<Suggestions.Row> Rows, string? Ghost, string? Note, string? Blocked, JanusCommand? Janus)
{
    /// <param name="Group">The heading over it, where it starts a group.</param>
    /// <param name="From">Where a command comes from.</param>
    /// <param name="Completion">The draft once it is picked.</param>
    public sealed record Row(string Label, string Detail, string? Group, string? From, JanusCommand? Janus, string Completion);

    public static Suggestions Of(Json j, string draft) => new(draft,
        [.. j["rows"].Array.Select(r => new Row(r["label"].Str, r["detail"].Str, r["group"].String, r["from"].String, Command(r["janus"]), r["completion"].Str))],
        j["ghost"].String, j["note"].String, j["blocked"].String, Command(j["janus"]));

    private static JanusCommand? Command(Json j) => Enum.TryParse<JanusCommand>(j.Str, ignoreCase: true, out var command) ? command : null;
}

/// <summary>The newest message that can still be taken back, with its pictures' paths (`Retract`, `backend/crates/janus-view/src/aside.rs`).</summary>
public sealed record Retract(string Id, string Text, Many<string> Images)
{
    public static Retract? Of(Json j) => j.IsNull ? null : new(j["id"].Str, j["text"].Str, [.. j["images"].Strings]);
}
