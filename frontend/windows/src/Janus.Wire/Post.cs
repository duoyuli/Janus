using Janus.Base;

namespace Janus.Wire;

/// <summary>News of a team, as the server writes it (`Post`, `backend/crates/janus-view/src/feed.rs`): in the lead's conversation, and in the course of the subtask it is about.</summary>
public sealed class Post(Json j) : Served(j)
{
    /// <summary>Those drawn in a way of their own; any other is who says it and their words.</summary>
    public enum Kinds { Note, Dispatch, Start, Result, Ask, Delivery }

    /// <summary>A subtask handed out, and what it covers.</summary>
    public sealed record Piece(string Id, string Scope);

    public int Seq { get; } = j["seq"].Int ?? 0;
    public double At { get; } = j["ts"].Double ?? 0;
    public Kinds Kind { get; } = j["kind"].Named(Kinds.Note);
    /// <summary>A member's id, `user` or `janus`.</summary>
    public string By { get; } = j["by"].Str;
    public string? Subtask { get; } = j["subtask"].String;
    /// <summary>The card of what is asked (`AskCard.Key`).</summary>
    public string Key { get; } = j["key"].Str;
    /// <summary>It waits on the person now.</summary>
    public bool You { get; } = j["you"].Truthy;
    public string Title { get; } = j["title"].Str;
    public string Text { get; } = j["text"].Str;
    /// <summary>A result in one line; empty when it says nothing beyond its title.</summary>
    public string Brief { get; } = j["brief"].Str;
    public Many<string> Lines { get; } = [.. j["lines"].Strings];
    public Many<Piece> Subtasks { get; } = [.. j["subtasks"].Array.Select(s => new Piece(s["id"].Str, s["scope"].Str))];
    /// <summary>How what was asked was settled.</summary>
    public string Settled { get; } = j["settled"].Str;
    /// <summary>Which delivery it is.</summary>
    public int Number { get; } = j["n"].Int ?? 0;
    public Tone Tone { get; } = j["tone"].Named(Tone.Gray);
    /// <summary>There is more to it than a line says.</summary>
    public bool More => Text.Contains('\n', StringComparison.Ordinal) || Lines.Count > 0;
}

/// <summary>A step of a subtask's trace, as the server words it (`TraceRow`, `backend/crates/janus-view/src/page.rs`).</summary>
/// <param name="Try">The attempt that starts here: the step is the heading of those after it.</param>
/// <param name="Mark">What happened, by the server's name for its symbol.</param>
public sealed record Trace(int Seq, double At, Trace.Head? Try, string Mark, Tone Tone, string Who, string Text, Trace.Detail? Under)
{
    public enum Shows { Note, Call, Code }
    public sealed record Head(string Title, string Agent, string Session, string Place);
    public sealed record Detail(Shows Kind, string Text, Tone Tone);

    public static Trace Of(Json j)
    {
        var (a, d) = (j["attempt"], j["detail"]);
        return new(j["seq"].Int ?? 0, j["ts"].Double ?? 0, a.IsNull ? null : new(a["title"].Str, a["agentName"].Str, a["session"].Str, a["place"].Str), j["mark"]["icon"].Str, j["mark"]["tone"].Named(Tone.Gray),
            j["who"].Str, j["text"].Str, d.IsNull ? null : new(d["kind"].Named(Shows.Note), d["text"].Str, d["tone"].Named(Tone.Gray)));
    }
}
