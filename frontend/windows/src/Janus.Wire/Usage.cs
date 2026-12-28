using Janus.Base;

namespace Janus.Wire;

/// <summary>What a task used, in the server's words (`words` of `GET /api/runs/{id}/usage`, `backend/crates/janus-agents/src/usage/words.rs`). A number nobody reported is a word there, never 0.</summary>
/// <param name="Reminders">What of it stands out; null when nothing does.</param>
/// <param name="Sessions">Whose numbers these are and what is missing.</param>
public sealed record Usage(Many<string> Card, Many<string> Voice, int Elapsed, double? Took, string? Reminders, Many<Usage.Row> Rows, string Sessions, Many<Usage.Share> Subtasks, Many<Usage.Share> Members)
{
    public sealed record Row(string Label, string Value, string Help);
    /// <summary>What one subtask or one member used of it.</summary>
    public sealed record Share(string Id, string Text, string Help);

    public static Usage Of(Json j)
    {
        var words = j["words"];
        Many<Share> Shares(string of) => [.. words[of].Array.Select(s => new Share(s["id"].Str, s["text"].Str, s["help"].Str))];
        return new([.. words["card"].Strings], [.. words["voice"].Strings], words["elapsed"].Int ?? 0, j["run"]["durationMs"].Double, words["reminders"].String,
            [.. words["rows"].Array.Select(r => new Row(r["label"].Str, r["value"].Str, r["help"].Str))], words["sessions"].Str, Shares("subtasks"), Shares("members"));
    }

    /// <summary>The whole in a line, and with its numbers in full: how far the subtasks are (<paramref name="progress"/>), then what was used. While it goes on since <paramref name="since"/> (null
    /// once it does not) its time is counted on to <paramref name="now"/>, never below what is on record: a clock may be set back.</summary>
    public (string Line, string Voice) Total(string? progress, double now, double? since)
    {
        IEnumerable<string> Items(Many<string> all) => all.Select((item, i) => i == Elapsed && since is > 0 and { } start
            ? L.Text($"耗时 {L.Text($"{Format.Dur(Math.Max(Took ?? 0, Math.Max(0, now - start)))}（总时长）")}") : item).Prepend(progress ?? "").Where(s => s.Length > 0);
        return (string.Join(" · ", Items(Card)), string.Join(L.Text("，"), Items(Voice)));
    }
}
