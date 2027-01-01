using Janus.Base;

namespace Janus.Wire;

/// <summary>A command Janus answers itself (`JanusCommand`, `backend/crates/janus-view/src/suggest.rs`): it shows what the session has.</summary>
public enum JanusCommand { Mcp, Skills }

/// <summary>What the composer offers for a draft (`GET {record}/suggest`, `POST /api/start/suggest`): the agent's commands after `/`, the files it works on after `@`.</summary>
/// <param name="Before">The draft they are for, as it was before the caret.</param>
/// <param name="After">And after it.</param>
/// <param name="Ghost">What a command that is written still takes.</param>
/// <param name="Note">Over the commands when they may change once the session is open.</param>
/// <param name="Blocked">Why the draft cannot be sent: it begins with `/` and names no command.</param>
/// <param name="Janus">The draft is this command: nothing is sent.</param>
public sealed record Suggestions(string Before, string After, Many<Suggestions.Row> Rows, string? Ghost, string? Note, string? Blocked, JanusCommand? Janus)
{
    /// <param name="Group">The heading over it, where it starts a group.</param>
    /// <param name="From">Where a command comes from.</param>
    /// <param name="Completion">The draft once it is picked.</param>
    /// <param name="Caret">Where the caret is in it then.</param>
    public sealed record Row(string Label, string Detail, string? Group, string? From, JanusCommand? Janus, string Completion, int Caret);

    public string Draft => Before + After;

    /// <summary>Whether these are for the draft as <paramref name="now"/> has it, the caret where it is.</summary>
    public bool Fits((string Before, string After) now) => now == (Before, After);

    /// <summary>Whether the draft is still the word these were offered for, with a letter more or less.</summary>
    public bool Leads((string Before, string After) now)
    {
        var (less, more) = now.Before.Length < Before.Length ? (now.Before, Before) : (Before, now.Before);
        return now.After == After && more.StartsWith(less, StringComparison.Ordinal) && !more[less.Length..].Any(char.IsWhiteSpace);
    }

    public static Suggestions Of(Json j, string before, string after = "") => new(before, after,
        [.. j["rows"].Array.Select(r => new Row(r["label"].Str, r["detail"].Str, r["group"].String, r["from"].String, Command(r["janus"]), r["completion"].Str, r["caret"].Int ?? 0))],
        j["ghost"].String, j["note"].String, j["blocked"].String, Command(j["janus"]));

    private static JanusCommand? Command(Json j) => Enum.TryParse<JanusCommand>(j.Str, ignoreCase: true, out var command) ? command : null;
}

/// <summary>The newest message that can still be taken back, with its pictures' paths (`Retract`, `backend/crates/janus-view/src/aside.rs`).</summary>
public sealed record Retract(string Id, string Text, Many<string> Images)
{
    public static Retract? Of(Json j) => j.IsNull ? null : new(j["id"].Str, j["text"].Str, [.. j["images"].Strings]);
}
