using Janus.Base;

namespace Janus.Wire;

/// <summary>The space above a row: turns stand apart, the blocks of one turn sit close.</summary>
public enum Gap { None, Round, Block, Half, Line, Loose }

/// <summary>An event with the line it is told in, if it has one.</summary>
public sealed record Piece(RecordEvent Event, Line? Line);

/// <summary>A file a turn changed, with its lines added and removed.</summary>
public sealed record EditedFile(string Path, int Added, int Removed);

/// <summary>One row of a conversation as it shows now (`Row`, `backend/crates/janus-view/src/turns.rs`). The server groups and words it; the
/// app applies only what the person opened and folded. Ids stay while events arrive.</summary>
public abstract record Row(int Id, Gap Gap)
{
    /// <summary>What opens a stretch of the conversation, with what Janus sent under it.</summary>
    public sealed record Section(int Id, Gap Gap, Piece Opening, Many<Piece> Injected) : Row(Id, Gap);
    /// <summary>What opened a turn, or any single event shown as itself.</summary>
    public sealed record Item(int Id, Gap Gap, Piece Piece) : Row(Id, Gap);
    /// <summary>The agent's line at the top of its turn. <paramref name="Open"/>: whether the work under it shows; null when there is none.
    /// <paramref name="Step"/>: the call a running turn is on.</summary>
    public sealed record Head(int Id, Gap Gap, string Member, bool Running, double Start, string Stats, string Summary, Piece? Step, bool? Open) : Row(Id, Gap);
    /// <summary>Calls and thinking in a row. <paramref name="Open"/> null: they show under no line of their own. Opened and still without
    /// <paramref name="Calls"/>: they are on their way.</summary>
    public sealed record Activity(int Id, Gap Gap, Many<Piece> Calls, string Summary, bool? Open) : Row(Id, Gap);
    /// <summary>The agent's words; <paramref name="Reply"/> when they ended the turn. <paramref name="Whole"/>: whether a long one shows in full; null when
    /// it always does.</summary>
    public sealed record Text(int Id, Gap Gap, string Words, bool Reply, bool? Whole) : Row(Id, Gap);
    public sealed record Edits(int Id, Gap Gap, Many<EditedFile> Files) : Row(Id, Gap);
    /// <summary>News of the team in the lead's conversation. <paramref name="Whole"/> as for <see cref="Text"/>.</summary>
    public sealed record Post(int Id, Gap Gap, string By, string Title, string Words, bool? Whole) : Row(Id, Gap);

    /// <summary>The rows <paramref name="served"/>, with what the person opened and folded by hand (<paramref name="hand"/>, by row). One of a kind
    /// this app does not know is left out.</summary>
    public static IReadOnlyList<Row> All(Json served, Func<int, Piece?> piece, IReadOnlyDictionary<int, bool> hand)
    {
        bool? Open(Json r) => r["open"].Bool is { } start ? hand.TryGetValue(r["id"].Int ?? 0, out var set) ? set : start : null;
        Many<Piece> Pieces(Json seqs) => [.. seqs.Array.Select(s => s.Int is { } seq ? piece(seq) : null).OfType<Piece>()];

        var folded = served.Array.Where(r => r["kind"].Str == "head" && Open(r) == false).Select(r => r["turn"].Int).ToHashSet();
        var rows = new List<Row>();
        foreach (var r in served.Array)
        {
            if (r["fold"].Truthy && folded.Contains(r["turn"].Int)) continue;
            var id = r["id"].Int ?? 0;
            var gap = r["gap"].Named(Gap.None);
            var one = r["seq"].Int is { } seq ? piece(seq) : null;
            Row? row = r["kind"].Str switch
            {
                "section" when one is not null => new Section(id, gap, one, Pieces(r["injected"])),
                "item" when one is not null => new Item(id, gap, one),
                "head" => new Head(id, gap, r["member"].Str, r["running"].Truthy, r["start"].Double ?? 0, r["stats"].Str, r["summary"].Str,
                    r["step"].Int is { } step ? piece(step) : null, Open(r)),
                "activity" when r["events"].Array.Count > 0 => new Activity(id, gap, Pieces(r["events"]), r["summary"].Str, Open(r)),
                "text" when Pieces(r["events"]) is { Count: > 0 } said => Said(id, gap, said, r, Open(r)),
                "edits" => new Edits(id, gap, [.. r["files"].Array.Select(f => new EditedFile(f["path"].Str, f["added"].Int ?? 0, f["removed"].Int ?? 0))]),
                "post" => News(id, gap, r["post"], Open(r)),
                _ => null,
            };
            if (row is not null) rows.Add(row);
        }
        return rows;
    }

    private static Text Said(int id, Gap gap, Many<Piece> said, Json r, bool? whole)
    {
        // Pieces keep their own whitespace, for a code block may be cut anywhere: joined as they came.
        var words = whole == false && r["summary"].String is { } brief ? brief : string.Concat(said.Select(p => p.Event.Data["text"].Str)).Trim();
        return new(id, gap, words, r["reply"].Truthy, whole);
    }

    private static Post News(int id, Gap gap, Json post, bool? whole) =>
        new(id, gap, post["by"].Str, post["title"].Str, whole == false ? post["brief"].Str : post["text"].Str, whole);
}
